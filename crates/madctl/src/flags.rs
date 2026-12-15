//! `madctl flags`: the claude-prime hooks' switches.
//!
//! Registry `~/.claude/hooks/flags.json`; local layer `~/.claude/hooks_config.json`;
//! remote layer = the retained message on `status/<device>/claude/hooks_config`,
//! which the hooks cache at session start in `~/.claude/hooks_config.remote.json`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use madness_settings::{
    Layer, Registry, Resolved, Setting, Source, read_layer, remove_key, resolve, resolve_all,
    write_layer,
};
use serde_json::{Map, Value, json};

use crate::Fail;
use crate::mqtt::{Broker, TIMEOUT};

pub struct Ctx {
    pub home: PathBuf,
    pub claude_dir: PathBuf,
    pub registry_path: PathBuf,
    pub registry: Registry,
    /// This machine's name on the broker: `$DeNa`, as the hooks use it.
    pub device: String,
    pub broker: Broker,
}

/// Which layers to read.
pub enum View {
    /// This machine: local file + remote layer (the hooks' cache, or `live`
    /// from the broker).
    Here { live: bool },
    /// Another machine: defaults + its remote layer, live. Its local file is
    /// on that machine.
    Device(String),
}

impl View {
    pub fn new(device: Option<String>, live: bool, ctx: &Ctx) -> View {
        match device {
            Some(d) if d != ctx.device => View::Device(d),
            Some(_) => View::Here { live: true },
            None => View::Here { live },
        }
    }
}

impl Ctx {
    fn local_path(&self) -> PathBuf {
        self.claude_dir.join("hooks_config.json")
    }

    fn cache_path(&self) -> PathBuf {
        self.claude_dir.join("hooks_config.remote.json")
    }

    fn topic(device: &str) -> String {
        format!("status/{device}/claude/hooks_config")
    }

    fn tilde(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// A device's remote layer from the broker. `Err` if the broker can't be
    /// asked or holds something that isn't a JSON object.
    fn fetch_remote(&self, device: &str) -> Result<Map<String, Value>, Fail> {
        let topic = Self::topic(device);
        let payload = self
            .broker
            .fetch_retained(&topic, TIMEOUT)
            .map_err(|e| Fail::runtime(format!("can't read {topic} from {}: {e}", self.broker)))?;
        match payload {
            None => Ok(Map::new()),
            Some(bytes) if bytes.iter().all(u8::is_ascii_whitespace) => Ok(Map::new()),
            Some(bytes) => match serde_json::from_slice(&bytes) {
                Ok(Value::Object(map)) => Ok(map),
                _ => Err(Fail::runtime(format!(
                    "the retained message on {topic} isn't a JSON object; fix or clear it by hand"
                ))),
            },
        }
    }

    /// The layers for a view, and a line saying where the remote one came from.
    fn layers(&self, view: &View) -> Result<(Vec<Layer>, String), Fail> {
        match view {
            View::Here { live } => {
                let local = read_layer(&self.local_path())?;
                let cached = || -> Result<_, Fail> { Ok(read_layer(&self.cache_path())?) };
                let (remote, note) = if *live {
                    match self.fetch_remote(&self.device) {
                        Ok(map) => (map, "remote layer live from the broker".to_string()),
                        Err(e) => {
                            eprintln!("madctl: {} — showing the cached remote layer", e.msg);
                            (
                                cached()?,
                                "remote layer cached at session start".to_string(),
                            )
                        }
                    }
                } else {
                    (
                        cached()?,
                        "remote layer cached at session start".to_string(),
                    )
                };
                Ok((
                    vec![
                        Layer::local("local", local),
                        Layer::remote("remote", remote),
                    ],
                    note,
                ))
            }
            View::Device(device) => Ok((
                vec![Layer::remote("remote", self.fetch_remote(device)?)],
                format!("local layer lives on {device}; showing defaults and its remote layer"),
            )),
        }
    }

    fn device_name<'a>(&'a self, view: &'a View) -> &'a str {
        match view {
            View::Here { .. } => &self.device,
            View::Device(d) => d,
        }
    }

    fn unknown(&self, key: &str) -> Fail {
        let mut msg = format!(
            "unknown switch {key:?} (not in {})",
            self.tilde(&self.registry_path)
        );
        if let Some(near) = nearest(key, self.registry.settings().iter().map(|s| s.key.as_str())) {
            msg.push_str(&format!("; did you mean {near}?"));
        }
        Fail::usage(msg)
    }
}

// ── list / get / show ───────────────────────────────────────────────────────

pub fn list(ctx: &Ctx, view: &View, as_json: bool) -> Result<(), Fail> {
    let (layers, note) = ctx.layers(view)?;
    let all = resolve_all(&ctx.registry, &layers);
    if as_json {
        let items: Vec<Value> = all.iter().map(|r| to_json(ctx, r)).collect();
        println!("{}", serde_json::to_string_pretty(&items).expect("json"));
        return Ok(());
    }
    println!("{} · {} · {note}", ctx.registry.name, ctx.device_name(view));
    let width = all.iter().map(|r| r.key.len()).max().unwrap_or(0);
    let mut group: Option<String> = None;
    for r in &all {
        let setting = ctx.registry.get(&r.key);
        let this_group = match setting {
            Some(s) => s.group.clone().unwrap_or_else(|| "other".into()),
            None => "not in flags.json".into(),
        };
        if group.as_deref() != Some(this_group.as_str()) {
            println!("\n{this_group}");
            group = Some(this_group);
        }
        let pin = if setting.is_some_and(|s| !s.remote) {
            "  local-only"
        } else {
            ""
        };
        println!(
            "  {:width$}  {:8} {}{pin}",
            r.key,
            show_value(r),
            r.source.as_str()
        );
        for line in notes(ctx, r) {
            println!("  {:width$}    {line}", "");
        }
    }
    Ok(())
}

pub fn get(ctx: &Ctx, view: &View, key: &str, as_json: bool) -> Result<(), Fail> {
    let (layers, _) = ctx.layers(view)?;
    let r = resolve(&ctx.registry, &layers, key, None);
    if !r.known && r.source == Source::Default {
        return Err(ctx.unknown(key));
    }
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&to_json(ctx, &r)).expect("json")
        );
    } else {
        match &r.value {
            Value::String(s) => println!("{s}"),
            other => println!("{other}"),
        }
    }
    Ok(())
}

pub fn show(ctx: &Ctx, view: &View, key: &str) -> Result<(), Fail> {
    let (layers, note) = ctx.layers(view)?;
    let r = resolve(&ctx.registry, &layers, key, None);
    let Some(setting) = ctx.registry.get(key) else {
        if r.source == Source::Default {
            return Err(ctx.unknown(key));
        }
        println!("{key}  (not in {})", ctx.tilde(&ctx.registry_path));
        println!("  value   {}  ({})", show_value(&r), r.source.as_str());
        return Ok(());
    };
    let kind = match setting.kind {
        madness_settings::Kind::Enum => format!("enum: {}", setting.choices.join(" | ")),
        k => k.as_str().to_string(),
    };
    let group = setting.group.as_deref().unwrap_or("other");
    let pin = if setting.remote { "" } else { ", local-only" };
    println!("{key}  ({kind}; group {group}{pin})");
    println!("  {}", setting.description);
    println!("  value    {}  ({})", show_value(&r), r.source.as_str());
    println!("  default  {}", friendly(&setting.default));
    for layer in &layers {
        let held = layer.values.get(key).map_or("—".to_string(), |v| match v {
            Value::Null => "null (not set)".to_string(),
            v if setting.check(v) => friendly(v),
            v => format!("{v}  (invalid: expected {})", setting.expected()),
        });
        let place = match layer.name.as_str() {
            "local" => ctx.tilde(&ctx.local_path()),
            _ => Ctx::topic(ctx.device_name(view)),
        };
        println!("  {:8} {held}    {place}", layer.name);
    }
    for line in notes(ctx, &r) {
        println!("  {line}");
    }
    println!("  ({note})");
    Ok(())
}

// ── set / unset ────────────────────────────────────────────────────────────

pub fn set(
    ctx: &Ctx,
    key: &str,
    input: &str,
    device: Option<&str>,
    force: bool,
) -> Result<(), Fail> {
    let setting = ctx.registry.get(key);
    let value = match setting {
        Some(s) => s.parse(input)?,
        None if force => {
            serde_json::from_str(input).unwrap_or_else(|_| Value::String(input.into()))
        }
        None => {
            let mut fail = ctx.unknown(key);
            fail.msg.push_str(" (--force writes it anyway)");
            return Err(fail);
        }
    };
    match device {
        None => {
            let path = ctx.local_path();
            let mut local = read_layer(&path)?;
            local.insert(key.to_string(), value.clone());
            write_layer(&path, &local)?;
            println!(
                "{key} = {}  (local: {})",
                friendly(&value),
                ctx.tilde(&path)
            );
            warn_if_covered(ctx, key)
        }
        Some(device) => {
            if let Some(s) = setting.filter(|s| !s.remote) {
                return Err(Fail::usage(format!(
                    "{} is local-only (remote: false), so the hooks would ignore a remote value. \
                     Set it on {device} itself: madctl flags set {key} {input}",
                    s.key
                )));
            }
            remote_edit(ctx, device, |map| {
                map.insert(key.to_string(), value.clone());
            })?;
            println!(
                "{key} = {}  (remote: {})",
                friendly(&value),
                Ctx::topic(device)
            );
            Ok(())
        }
    }
}

pub fn unset(ctx: &Ctx, key: &str, device: Option<&str>) -> Result<(), Fail> {
    match device {
        None => {
            let path = ctx.local_path();
            let mut local = read_layer(&path)?;
            if remove_key(&mut local, key).is_none() {
                println!("{key} isn't set in the local layer ({})", ctx.tilde(&path));
                return Ok(());
            }
            write_layer(&path, &local)?;
            let now = resolve(&ctx.registry, &here_layers(ctx)?, key, None);
            println!(
                "{key} removed from the local layer; now {}  ({})",
                show_value(&now),
                now.source.as_str()
            );
            Ok(())
        }
        Some(device) => {
            let mut held = false;
            remote_edit(ctx, device, |map| held = remove_key(map, key).is_some())?;
            if held {
                println!("{key} removed from {}", Ctx::topic(device));
            } else {
                println!("{key} isn't set on {}", Ctx::topic(device));
            }
            Ok(())
        }
    }
}

fn here_layers(ctx: &Ctx) -> Result<Vec<Layer>, Fail> {
    Ok(ctx.layers(&View::Here { live: false })?.0)
}

/// After a local set: say so if the remote layer still wins.
fn warn_if_covered(ctx: &Ctx, key: &str) -> Result<(), Fail> {
    let r = resolve(&ctx.registry, &here_layers(ctx)?, key, None);
    if r.source.as_str() == "remote" {
        eprintln!(
            "madctl: warning: the remote layer sets {key} = {} and wins over local. \
             Clear it with: madctl flags unset {key} --device {}",
            show_value(&r),
            ctx.device
        );
    }
    Ok(())
}

/// Read-modify-write a device's retained config, then read it back.
fn remote_edit(
    ctx: &Ctx,
    device: &str,
    edit: impl FnOnce(&mut Map<String, Value>),
) -> Result<(), Fail> {
    let topic = Ctx::topic(device);
    let mut map = ctx.fetch_remote(device).map_err(|mut e| {
        e.msg.push_str(&format!(
            ". Nothing published: a blind publish would drop {device}'s other remote switches."
        ));
        e
    })?;
    edit(&mut map);
    let payload = if map.is_empty() {
        Vec::new() // clears the retained message
    } else {
        serde_json::to_vec(&map).expect("json")
    };
    ctx.broker
        .publish_retained(&topic, &payload, TIMEOUT)
        .map_err(|e| Fail::runtime(format!("publish to {topic} on {} failed: {e}", ctx.broker)))?;

    let mut seen = None;
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(150));
        match ctx.fetch_remote(device) {
            Ok(back) if back == map => {
                seen = Some(back);
                break;
            }
            Ok(back) => seen = Some(back),
            Err(_) => {}
        }
    }
    match seen {
        Some(back) if back == map => {}
        Some(back) => {
            return Err(Fail::runtime(format!(
                "published to {topic}, but the broker reads back {}",
                Value::Object(back)
            )));
        }
        None => {
            return Err(Fail::runtime(format!(
                "published to {topic}, but couldn't read it back to check"
            )));
        }
    }

    if device == ctx.device {
        write_layer(&ctx.cache_path(), &map)?;
        eprintln!("madctl: {device} is this machine: cache updated, in effect now");
    } else {
        eprintln!("madctl: {device} picks this up at its next Claude session start");
    }
    Ok(())
}

// ── display ────────────────────────────────────────────────────────────────

fn friendly(v: &Value) -> String {
    match v {
        Value::Bool(true) => "on".into(),
        Value::Bool(false) => "off".into(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Friendly unless invalid: then the raw JSON, so `"off"` (a string) doesn't
/// pass for `off` (a bool).
fn show_value(r: &Resolved) -> String {
    if r.valid == Some(false) {
        r.value.to_string()
    } else {
        friendly(&r.value)
    }
}

fn notes(ctx: &Ctx, r: &Resolved) -> Vec<String> {
    let mut out = Vec::new();
    let setting: Option<&Setting> = ctx.registry.get(&r.key);
    if r.valid == Some(false) {
        let expected = setting.map(Setting::expected).unwrap_or_default();
        out.push(format!(
            "✗ invalid: expected {expected}; the hooks read it as written"
        ));
    }
    for s in &r.overridden {
        out.push(format!("! covers {} = {}", s.layer, friendly(&s.value)));
    }
    for s in &r.ignored {
        out.push(format!(
            "{} = {} ignored: local-only",
            s.layer,
            friendly(&s.value)
        ));
    }
    if !r.known {
        out.push(format!(
            "not a known switch; remove with: madctl flags unset {}",
            r.key
        ));
    }
    out
}

fn to_json(ctx: &Ctx, r: &Resolved) -> Value {
    let setting = ctx.registry.get(&r.key);
    let shadows = |list: &[madness_settings::Shadow]| -> Value {
        list.iter()
            .map(|s| json!({ "layer": s.layer, "value": s.value }))
            .collect()
    };
    json!({
        "key": r.key,
        "value": r.value,
        "source": r.source.as_str(),
        "known": r.known,
        "valid": r.valid,
        "default": setting.map(|s| s.default.clone()),
        "type": setting.map(|s| s.kind.as_str()),
        "choices": setting.filter(|s| !s.choices.is_empty()).map(|s| s.choices.clone()),
        "group": setting.and_then(|s| s.group.clone()),
        "remote": setting.map(|s| s.remote),
        "description": setting.map(|s| s.description.clone()),
        "overridden": shadows(&r.overridden),
        "ignored": shadows(&r.ignored),
    })
}

/// The closest key within edit distance 3, for "did you mean".
fn nearest<'a>(key: &str, keys: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    keys.map(|k| (distance(key, k), k))
        .filter(|(d, _)| *d <= 3)
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}
