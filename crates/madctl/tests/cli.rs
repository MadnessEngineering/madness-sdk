//! madctl end to end: temp config dirs, and a tiny in-process MQTT broker
//! that keeps retained messages, so --device paths run offline.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

const REGISTRY: &str = r#"{
  "name": "test-hooks",
  "settings": {
    "a_bool": { "type": "bool", "default": true, "group": "g", "description": "A switch." },
    "pinned": { "type": "bool", "default": true, "group": "g", "remote": false, "description": "Local only." },
    "mode": { "type": "enum", "choices": ["off", "once", "always"], "default": "once", "description": "Pick one." }
  }
}"#;

type Store = Arc<Mutex<HashMap<String, Vec<u8>>>>;

struct Env {
    dir: PathBuf,
    port: u16,
    store: Store,
}

impl Env {
    fn new(name: &str) -> Env {
        let dir = std::env::temp_dir().join(format!("madctl_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        std::fs::write(dir.join("flags.json"), REGISTRY).unwrap();
        let (port, store) = fake_broker();
        Env { dir, port, store }
    }

    fn claude(&self, file: &str) -> PathBuf {
        self.dir.join(".claude").join(file)
    }

    fn write(&self, file: &str, v: Value) {
        std::fs::write(self.claude(file), v.to_string()).unwrap();
    }

    fn read(&self, file: &str) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.claude(file)).unwrap()).unwrap()
    }

    fn retained(&self, device: &str) -> Option<Value> {
        let topic = format!("status/{device}/claude/hooks_config");
        self.store
            .lock()
            .unwrap()
            .get(&topic)
            .map(|b| serde_json::from_slice(b).unwrap())
    }

    fn seed(&self, device: &str, v: Value) {
        let topic = format!("status/{device}/claude/hooks_config");
        self.store
            .lock()
            .unwrap()
            .insert(topic, v.to_string().into_bytes());
    }

    fn run_with_port(&self, port: u16, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_madctl"))
            .arg("flags")
            .args(args)
            .arg("--claude-dir")
            .arg(self.dir.join(".claude"))
            .arg("--registry")
            .arg(self.dir.join("flags.json"))
            .env("HOME", &self.dir)
            .env("DeNa", "testbox")
            .env("MADNESS_MQTT_HOST", "127.0.0.1")
            .env("MADNESS_MQTT_PORT", port.to_string())
            .output()
            .unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with_port(self.port, args)
    }
}

fn ok(out: &Output) -> String {
    assert!(out.status.success(), "failed: {}", text(&out.stderr));
    text(&out.stdout)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn by_key(list: &Value, key: &str) -> Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == key)
        .cloned()
        .unwrap_or_else(|| panic!("{key} not listed"))
}

#[test]
fn list_reports_sources_and_problems() {
    let env = Env::new("list");
    env.write(
        "hooks_config.json",
        json!({ "a_bool": false, "mode": "off", "stray": 1 }),
    );
    env.write(
        "hooks_config.remote.json",
        json!({ "mode": "always", "pinned": false }),
    );
    let list: Value = serde_json::from_str(&ok(&env.run(&["--json"]))).unwrap();

    assert_eq!(by_key(&list, "a_bool")["source"], "local");
    let mode = by_key(&list, "mode");
    assert_eq!(
        (mode["value"].clone(), mode["source"].clone()),
        (json!("always"), json!("remote"))
    );
    assert_eq!(
        mode["overridden"],
        json!([{ "layer": "local", "value": "off" }])
    );
    let pinned = by_key(&list, "pinned");
    assert_eq!(pinned["source"], "default");
    assert_eq!(
        pinned["ignored"],
        json!([{ "layer": "remote", "value": false }])
    );
    assert_eq!(by_key(&list, "stray")["known"], false);

    env.write("hooks_config.json", json!({ "a_bool": "off" }));
    let out = ok(&env.run(&[]));
    assert!(out.contains("\"off\"") && out.contains("invalid"), "{out}");
}

#[test]
fn set_and_unset_local() {
    let env = Env::new("local");
    env.write("hooks_config.json", json!({ "keep": "me", "a_bool": true }));
    ok(&env.run(&["set", "a_bool", "OFF"]));
    assert_eq!(
        env.read("hooks_config.json"),
        json!({ "keep": "me", "a_bool": false })
    );
    assert_eq!(ok(&env.run(&["get", "a_bool"])).trim(), "false");

    let bad = env.run(&["set", "a_bool", "maybe"]);
    assert_eq!(bad.status.code(), Some(2));
    let typo = env.run(&["set", "a_bol", "on"]);
    assert_eq!(typo.status.code(), Some(2));
    assert!(text(&typo.stderr).contains("did you mean a_bool"));

    ok(&env.run(&["set", "brand_new", "5", "--force"]));
    assert_eq!(env.read("hooks_config.json")["brand_new"], 5);
    ok(&env.run(&["unset", "brand_new"]));
    ok(&env.run(&["unset", "keep"]));
    assert_eq!(env.read("hooks_config.json"), json!({ "a_bool": false }));
    assert!(ok(&env.run(&["unset", "keep"])).contains("isn't set"));
}

#[test]
fn local_set_warns_when_remote_wins() {
    let env = Env::new("warn");
    env.write("hooks_config.remote.json", json!({ "mode": "always" }));
    let out = env.run(&["set", "mode", "off"]);
    assert!(out.status.success());
    assert!(
        text(&out.stderr).contains("wins over local"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn remote_edits_keep_other_keys_and_clear_when_empty() {
    let env = Env::new("remote");
    env.seed("otherbox", json!({ "a_bool": false }));

    ok(&env.run(&["set", "mode", "always", "--device", "otherbox"]));
    assert_eq!(
        env.retained("otherbox"),
        Some(json!({ "a_bool": false, "mode": "always" }))
    );
    assert_eq!(
        ok(&env.run(&["get", "mode", "--device", "otherbox"])).trim(),
        "always"
    );

    ok(&env.run(&["unset", "a_bool", "--device", "otherbox"]));
    ok(&env.run(&["unset", "mode", "--device", "otherbox"]));
    assert_eq!(
        env.retained("otherbox"),
        None,
        "empty config clears the retained message"
    );
    assert!(
        !env.claude("hooks_config.remote.json").exists(),
        "another device's edit touched our cache"
    );
}

#[test]
fn remote_edit_of_this_machine_updates_the_cache() {
    let env = Env::new("self");
    ok(&env.run(&["set", "mode", "always", "--device", "testbox"]));
    assert_eq!(
        env.read("hooks_config.remote.json"),
        json!({ "mode": "always" })
    );
}

#[test]
fn local_only_switch_refused_for_devices() {
    let env = Env::new("pinned");
    let out = env.run(&["set", "pinned", "off", "--device", "otherbox"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("local-only"));
    assert_eq!(env.retained("otherbox"), None);
}

#[test]
fn broker_down_publishes_nothing() {
    let env = Env::new("down");
    let dead = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let out = env.run_with_port(dead, &["set", "mode", "always", "--device", "otherbox"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("Nothing published"));

    env.write("hooks_config.remote.json", json!({ "mode": "off" }));
    let live = env.run_with_port(dead, &["get", "mode", "--live"]);
    assert_eq!(text(&live.stdout).trim(), "off", "falls back to the cache");
}

// ── a broker just big enough for madctl ─────────────────────────────────────

fn fake_broker() -> (u16, Store) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let store: Store = Arc::default();
    let shared = store.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = serve(stream, &shared);
        }
    });
    (port, store)
}

fn serve(mut s: TcpStream, store: &Store) -> std::io::Result<()> {
    loop {
        let (header, body) = read_packet(&mut s)?;
        match header >> 4 {
            1 => s.write_all(&[0x20, 0x02, 0x00, 0x00])?,
            8 => {
                let topic = utf8_at(&body, 2);
                s.write_all(&[0x90, 0x03, body[0], body[1], 0x00])?;
                if let Some(payload) = store.lock().unwrap().get(&topic).cloned() {
                    let mut out = (topic.len() as u16).to_be_bytes().to_vec();
                    out.extend(topic.as_bytes());
                    out.extend(payload);
                    write_packet(&mut s, 0x31, &out)?;
                }
            }
            3 => {
                let topic = utf8_at(&body, 0);
                let payload = body[2 + topic.len()..].to_vec();
                if header & 0x01 == 1 {
                    let mut store = store.lock().unwrap();
                    if payload.is_empty() {
                        store.remove(&topic);
                    } else {
                        store.insert(topic, payload);
                    }
                }
            }
            14 => return Ok(()),
            _ => {}
        }
    }
}

fn utf8_at(body: &[u8], at: usize) -> String {
    let len = u16::from_be_bytes([body[at], body[at + 1]]) as usize;
    String::from_utf8(body[at + 2..at + 2 + len].to_vec()).unwrap()
}

fn read_packet(s: &mut TcpStream) -> std::io::Result<(u8, Vec<u8>)> {
    let mut b = [0u8; 1];
    s.read_exact(&mut b)?;
    let header = b[0];
    let (mut len, mut shift) = (0usize, 0);
    loop {
        s.read_exact(&mut b)?;
        len |= ((b[0] & 0x7F) as usize) << shift;
        if b[0] & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    let mut body = vec![0; len];
    s.read_exact(&mut body)?;
    Ok((header, body))
}

fn write_packet(s: &mut TcpStream, header: u8, body: &[u8]) -> std::io::Result<()> {
    let mut out = vec![header];
    let mut n = body.len();
    loop {
        let byte = (n % 128) as u8;
        n /= 128;
        out.push(if n > 0 { byte | 0x80 } else { byte });
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(body);
    s.write_all(&out)
}
