//! Registries that break the spec are refused at load, and layer files
//! round-trip without losing key order.

use madness_settings::{Layer, Registry, read_layer, remove_key, resolve_all, write_layer};
use serde_json::{Value, json};

fn load(settings: Value) -> Result<Registry, String> {
    Registry::from_json(&json!({ "name": "t", "settings": settings }).to_string())
        .map_err(|e| e.to_string())
}

#[test]
fn keeps_display_order() {
    let reg = load(json!({
        "zeta": { "type": "bool", "default": true, "description": "z" },
        "alpha": { "type": "bool", "default": false, "description": "a" }
    }))
    .unwrap();
    let keys: Vec<_> = reg.settings().iter().map(|s| s.key.as_str()).collect();
    assert_eq!(keys, ["zeta", "alpha"]);
    assert!(reg.get("zeta").unwrap().remote, "remote defaults to true");
}

#[test]
fn refuses_broken_registries() {
    let cases = [
        json!({ "x": { "type": "enum", "choices": ["a"], "default": "b", "description": "d" } }),
        json!({ "x": { "type": "enum", "default": "a", "description": "d" } }),
        json!({ "x": { "type": "enum", "choices": ["a", "a"], "default": "a", "description": "d" } }),
        json!({ "x": { "type": "bool", "choices": ["a"], "default": true, "description": "d" } }),
        json!({ "x": { "type": "bool", "default": "on", "description": "d" } }),
        json!({ "x": { "type": "integer", "default": 1.5, "description": "d" } }),
        json!({ "x": { "type": "bool", "default": true, "description": " " } }),
        json!({ "x": { "type": "bool", "default": true, "description": "d", "colour": 1 } }),
        json!({ "x": { "type": "float", "default": 1.0, "description": "d" } }),
        json!({ "Bad-Key": { "type": "bool", "default": true, "description": "d" } }),
    ];
    for settings in cases {
        assert!(load(settings.clone()).is_err(), "accepted {settings}");
    }
    assert!(Registry::from_json(r#"{"name":"Bad Name","settings":{}}"#).is_err());
}

#[test]
fn unknown_keys_come_last() {
    let reg =
        load(json!({ "a": { "type": "bool", "default": true, "description": "d" } })).unwrap();
    let local = json!({ "typo_flag": false, "a": false });
    let layers = [Layer::local("local", local.as_object().unwrap().clone())];
    let all = resolve_all(&reg, &layers);
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].key.as_str(), all[0].known), ("a", true));
    assert_eq!((all[1].key.as_str(), all[1].known), ("typo_flag", false));
    assert_eq!(all[1].valid, None);
}

#[test]
fn layer_files_round_trip_in_order() {
    let dir = std::env::temp_dir().join(format!("madness_settings_{}", std::process::id()));
    let path = dir.join("nested").join("layer.json");
    assert!(
        read_layer(&path).unwrap().is_empty(),
        "missing file is an empty layer"
    );

    let mut values = json!({ "c": 1, "a": true, "b": "x" })
        .as_object()
        .unwrap()
        .clone();
    write_layer(&path, &values).unwrap();
    assert_eq!(remove_key(&mut values, "a"), Some(Value::Bool(true)));
    write_layer(&path, &values).unwrap();
    let back = read_layer(&path).unwrap();
    let keys: Vec<_> = back.keys().map(String::as_str).collect();
    assert_eq!(keys, ["c", "b"]);
    assert!(std::fs::read_to_string(&path).unwrap().ends_with("}\n"));

    std::fs::write(&path, "[1]").unwrap();
    assert!(read_layer(&path).is_err(), "a non-object layer is refused");
    std::fs::remove_dir_all(&dir).unwrap();
}
