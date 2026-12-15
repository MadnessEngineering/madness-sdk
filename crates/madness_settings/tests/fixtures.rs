//! The conformance cases in spec/settings-fixtures.json. The claude-hooks
//! Python reader runs the same `resolve` cases.

use madness_settings::{Layer, Registry, Shadow, Source, resolve};
use serde_json::{Map, Value};

const FIXTURES: &str = include_str!("../../../spec/settings-fixtures.json");

fn fixtures() -> Value {
    serde_json::from_str(FIXTURES).expect("fixtures parse")
}

fn registry(f: &Value) -> Registry {
    Registry::from_json(&f["registry"].to_string()).expect("fixture registry is valid")
}

fn object(v: &Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap_or_default()
}

fn shadows(v: &Value) -> Vec<Shadow> {
    v.as_array()
        .map(|items| {
            items
                .iter()
                .map(|s| Shadow {
                    layer: s["layer"].as_str().unwrap().to_string(),
                    value: s["value"].clone(),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn resolve_cases() {
    let f = fixtures();
    let reg = registry(&f);
    for case in f["resolve"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let layers = [
            Layer::local("local", object(&case["local"])),
            Layer::remote("remote", object(&case["remote"])),
        ];
        let caller = case.get("callerDefault").cloned();
        let got = resolve(&reg, &layers, case["key"].as_str().unwrap(), caller);
        let expect = &case["expect"];
        assert_eq!(got.value, expect["value"], "{name}: value");
        let source = match expect["source"].as_str().unwrap() {
            "default" => Source::Default,
            layer => Source::Layer(layer.to_string()),
        };
        assert_eq!(got.source, source, "{name}: source");
        assert_eq!(
            got.overridden,
            shadows(&expect["overridden"]),
            "{name}: overridden"
        );
        assert_eq!(got.ignored, shadows(&expect["ignored"]), "{name}: ignored");
    }
}

#[test]
fn parse_cases() {
    let f = fixtures();
    let reg = registry(&f);
    for case in f["parse"].as_array().unwrap() {
        let key = case["key"].as_str().unwrap();
        let input = case["input"].as_str().unwrap();
        let got = reg.get(key).unwrap().parse(input);
        if case["error"].as_bool() == Some(true) {
            assert!(got.is_err(), "{key} {input:?} should fail, got {got:?}");
        } else {
            assert_eq!(got.unwrap(), case["value"], "{key} {input:?}");
        }
    }
}

#[test]
fn check_cases() {
    let f = fixtures();
    let reg = registry(&f);
    for case in f["check"].as_array().unwrap() {
        let key = case["key"].as_str().unwrap();
        let valid = case["valid"].as_bool().unwrap();
        assert_eq!(
            reg.get(key).unwrap().check(&case["value"]),
            valid,
            "{key} {}",
            case["value"]
        );
    }
}
