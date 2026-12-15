//! Compiles a MadnessThemes checkout into two compact JSON files in OUT_DIR:
//! `voices.json` (each voice's sections for the enabled features, flattened to
//! dotted keys) and `palettes.json` (each palette's core colours and terminal
//! block). Only what the app asks for is embedded, not every app's strings.
//!
//! The checkout is `MADNESS_THEMES_DIR` when set, so an app can pin its own
//! (`.cargo/config.toml`: `[env] MADNESS_THEMES_DIR = { value = "madness-themes",
//! relative = true }`), else this repo's `themes` submodule.
//!
//! Moved from Shellomancy's crates/madness_themes (7d1ca53f8).

use std::path::{Path, PathBuf};
use std::{env, fs};

use serde_json::{Map, Value, json};

/// Voice sections by Cargo feature: (feature env var, section in the files).
const SECTIONS: &[(&str, &str)] = &[("CARGO_FEATURE_SHELLOMANCY", "shellomancy")];

fn main() {
    println!("cargo:rerun-if-env-changed=MADNESS_THEMES_DIR");
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = match env::var("MADNESS_THEMES_DIR") {
        Ok(dir) => manifest.join(dir),
        Err(_) => manifest.join("../../themes"),
    };
    println!("cargo:rerun-if-changed={}", dir.display());
    if !dir.join("standard.json").is_file() {
        panic!(
            "no MadnessThemes checkout at {}. Run `git submodule update --init` in madness-sdk, \
             or point MADNESS_THEMES_DIR at one",
            dir.display()
        );
    }

    let sections: Vec<&str> = SECTIONS
        .iter()
        .filter(|(feature, _)| env::var_os(feature).is_some())
        .map(|(_, section)| *section)
        .collect();

    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();

    let mut voices = Vec::new();
    let mut palettes = Vec::new();
    for path in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        let data: Value = serde_json::from_str(&fs::read_to_string(path).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if let Some(id) = stem.strip_suffix("-colors") {
            if let Some(terminal) = data.get("terminal") {
                palettes.push(json!({
                    "id": id,
                    "name": data.get("displayName").cloned().unwrap_or(json!(id)),
                    "mode": data.get("mode").cloned().unwrap_or(json!("")),
                    "core": core(&data, path),
                    "terminal": terminal,
                }));
            }
        } else {
            let mut strings = Map::new();
            for section in &sections {
                if let Some(value) = data.get(*section) {
                    flatten(section, value, &mut strings, path);
                }
            }
            voices.push(json!({
                "id": stem,
                "name": data.get("displayName").cloned().unwrap_or(json!(stem)),
                "description": data.get("description").cloned().unwrap_or(json!("")),
                "strings": strings,
            }));
        }
    }

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(
        out.join("voices.json"),
        serde_json::to_string(&voices).unwrap(),
    )
    .unwrap();
    fs::write(
        out.join("palettes.json"),
        serde_json::to_string(&palettes).unwrap(),
    )
    .unwrap();
}

/// The colours a frame around content needs (a browser's toolbar, say), as
/// the palette writes them: plain colours, rgba() or a gradient.
fn core(data: &Value, path: &Path) -> Value {
    let colors = &data["colors"];
    let token = |pointer: &str| -> Value {
        match colors.pointer(pointer) {
            Some(Value::String(s)) => json!(s),
            _ => panic!(
                "{}: colors{pointer} is missing; every palette carries it",
                path.display()
            ),
        }
    };
    json!({
        "background": token("/background/main"),
        "text": token("/text/primary"),
        "accent": token("/primary"),
        "focus": token("/secondary"),
        "border": token("/border/primary"),
    })
}

fn flatten(prefix: &str, value: &Value, out: &mut Map<String, Value>, path: &Path) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                flatten(&format!("{prefix}.{k}"), v, out, path);
            }
        }
        Value::String(s) => {
            out.insert(prefix.to_owned(), Value::String(s.clone()));
        }
        other => panic!("{}: {prefix} must be a string, got {other}", path.display()),
    }
}
