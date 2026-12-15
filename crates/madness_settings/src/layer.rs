//! Layers of overrides, and resolving a setting through them.

use std::path::Path;

use serde_json::{Map, Value};

use crate::{Error, Registry};

/// Where a layer comes from. Remote layers are skipped for `remote: false`
/// settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerKind {
    Local,
    Remote,
}

/// A flat object of key to value. `null` means "not set here".
#[derive(Clone, Debug)]
pub struct Layer {
    pub name: String,
    pub kind: LayerKind,
    pub values: Map<String, Value>,
}

impl Layer {
    pub fn local(name: impl Into<String>, values: Map<String, Value>) -> Self {
        Layer {
            name: name.into(),
            kind: LayerKind::Local,
            values,
        }
    }

    pub fn remote(name: impl Into<String>, values: Map<String, Value>) -> Self {
        Layer {
            name: name.into(),
            kind: LayerKind::Remote,
            values,
        }
    }
}

/// Where a resolved value came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Default,
    Layer(String),
}

impl Source {
    pub fn as_str(&self) -> &str {
        match self {
            Source::Default => "default",
            Source::Layer(name) => name,
        }
    }
}

/// A value a layer holds that didn't win.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadow {
    pub layer: String,
    pub value: Value,
}

/// A setting's value and its provenance.
#[derive(Clone, Debug)]
pub struct Resolved {
    pub key: String,
    pub value: Value,
    pub source: Source,
    /// Lower layers whose values this one covered, lowest first.
    pub overridden: Vec<Shadow>,
    /// Remote values skipped because the setting is `remote: false`.
    pub ignored: Vec<Shadow>,
    /// Whether the registry lists the key.
    pub known: bool,
    /// Whether the value passes the setting's check; `None` for unknown keys.
    pub valid: Option<bool>,
}

/// Resolve one key: the registry default (or `caller_default` for a key the
/// registry doesn't list), then each layer, lowest first.
pub fn resolve(
    registry: &Registry,
    layers: &[Layer],
    key: &str,
    caller_default: Option<Value>,
) -> Resolved {
    let setting = registry.get(key);
    let remote_ok = setting.is_none_or(|s| s.remote);
    let mut value = match setting {
        Some(s) => s.default.clone(),
        None => caller_default.unwrap_or(Value::Null),
    };
    let mut source = Source::Default;
    let mut overridden = Vec::new();
    let mut ignored = Vec::new();
    for layer in layers {
        let Some(found) = layer.values.get(key) else {
            continue;
        };
        if found.is_null() {
            continue;
        }
        if layer.kind == LayerKind::Remote && !remote_ok {
            ignored.push(Shadow {
                layer: layer.name.clone(),
                value: found.clone(),
            });
            continue;
        }
        if let Source::Layer(prev) = &source {
            overridden.push(Shadow {
                layer: prev.clone(),
                value: value.clone(),
            });
        }
        value = found.clone();
        source = Source::Layer(layer.name.clone());
    }
    Resolved {
        key: key.to_string(),
        valid: setting.map(|s| s.check(&value)),
        known: setting.is_some(),
        value,
        source,
        overridden,
        ignored,
    }
}

/// Every registry setting in order, then any key a layer holds that the
/// registry doesn't list (a typo, or a setting from newer code).
pub fn resolve_all(registry: &Registry, layers: &[Layer]) -> Vec<Resolved> {
    let mut out: Vec<Resolved> = registry
        .settings()
        .iter()
        .map(|s| resolve(registry, layers, &s.key, None))
        .collect();
    let mut strangers: Vec<&str> = Vec::new();
    for layer in layers {
        for key in layer.values.keys() {
            if registry.get(key).is_none() && !strangers.contains(&key.as_str()) {
                strangers.push(key);
            }
        }
    }
    out.extend(
        strangers
            .into_iter()
            .map(|key| resolve(registry, layers, key, None)),
    );
    out
}

/// A layer file. A missing file is an empty layer.
pub fn read_layer(path: &Path) -> Result<Map<String, Value>, Error> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(Error::Io(path.to_path_buf(), e)),
    };
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str(&text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err(Error::Invalid(format!(
            "{}: a layer must be a JSON object",
            path.display()
        ))),
        Err(e) => Err(Error::Json(path.display().to_string(), e)),
    }
}

/// Write a layer file atomically (temp file, then rename), two-space indent.
pub fn write_layer(path: &Path, values: &Map<String, Value>) -> Result<(), Error> {
    let io = |e| Error::Io(path.to_path_buf(), e);
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let mut text = serde_json::to_string_pretty(values)
        .map_err(|e| Error::Json(path.display().to_string(), e))?;
    text.push('\n');
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.tmp-{}", std::process::id()));
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io(e)
    })
}

/// Remove a key and keep the rest in order. Returns the value it held.
pub fn remove_key(values: &mut Map<String, Value>, key: &str) -> Option<Value> {
    values.shift_remove(key)
}
