//! A registry file (`spec/settings.schema.json`): every setting one app reads.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value};

/// What a setting holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Bool,
    Enum,
    String,
    Integer,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Bool => "bool",
            Kind::Enum => "enum",
            Kind::String => "string",
            Kind::Integer => "integer",
        }
    }
}

/// One setting's definition.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    /// The registry key; filled in from the `settings` object.
    #[serde(skip)]
    pub key: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub default: Value,
    /// An enum's allowed values, as stored.
    #[serde(default)]
    pub choices: Vec<String>,
    pub description: String,
    #[serde(default)]
    pub group: Option<String>,
    /// Whether a remote layer may set it.
    #[serde(default = "yes")]
    pub remote: bool,
}

fn yes() -> bool {
    true
}

impl Setting {
    /// Whether a stored value matches this setting's type.
    pub fn check(&self, value: &Value) -> bool {
        match self.kind {
            Kind::Bool => value.is_boolean(),
            Kind::Enum => value
                .as_str()
                .is_some_and(|s| self.choices.iter().any(|c| c == s)),
            Kind::String => value.is_string(),
            Kind::Integer => value.is_i64() || value.is_u64(),
        }
    }

    /// A writer's input (a command-line word) as the value to store.
    pub fn parse(&self, input: &str) -> Result<Value, Error> {
        let bad = || Error::BadValue {
            key: self.key.clone(),
            input: input.to_string(),
            expected: self.expected(),
        };
        match self.kind {
            Kind::Bool => match input.to_ascii_lowercase().as_str() {
                "true" | "on" | "yes" | "1" => Ok(Value::Bool(true)),
                "false" | "off" | "no" | "0" => Ok(Value::Bool(false)),
                _ => Err(bad()),
            },
            Kind::Enum => self
                .choices
                .iter()
                .find(|c| c.eq_ignore_ascii_case(input))
                .map(|c| Value::String(c.clone()))
                .ok_or_else(bad),
            Kind::Integer => {
                let digits = input.strip_prefix('-').unwrap_or(input);
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(bad());
                }
                input.parse::<i64>().map(Value::from).map_err(|_| bad())
            }
            Kind::String => Ok(Value::String(input.to_string())),
        }
    }

    /// What `parse` accepts, for messages.
    pub fn expected(&self) -> String {
        match self.kind {
            Kind::Bool => "on or off".to_string(),
            Kind::Enum => format!("one of {}", self.choices.join(", ")),
            Kind::Integer => "an integer".to_string(),
            Kind::String => "any text".to_string(),
        }
    }
}

/// Every setting one app or tool reads, in display order.
#[derive(Clone, Debug)]
pub struct Registry {
    pub name: String,
    pub description: Option<String>,
    settings: Vec<Setting>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRegistry {
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    name: String,
    #[serde(default)]
    description: Option<String>,
    settings: Map<String, Value>,
}

impl Registry {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let raw: RawRegistry =
            serde_json::from_str(text).map_err(|e| Error::Json("registry".into(), e))?;
        if !is_name(&raw.name) {
            return Err(Error::Invalid(format!(
                "registry name {:?} isn't lowercase kebab-case",
                raw.name
            )));
        }
        let mut settings = Vec::with_capacity(raw.settings.len());
        for (key, value) in raw.settings {
            if !is_key(&key) {
                return Err(Error::Invalid(format!(
                    "setting key {key:?} isn't snake_case"
                )));
            }
            let mut setting: Setting = serde_json::from_value(value)
                .map_err(|e| Error::Json(format!("setting {key}"), e))?;
            setting.key = key;
            validate(&setting)?;
            settings.push(setting);
        }
        Ok(Registry {
            name: raw.name,
            description: raw.description,
            settings,
        })
    }

    pub fn from_path(path: &Path) -> Result<Self, Error> {
        let text =
            std::fs::read_to_string(path).map_err(|e| Error::Io(path.to_path_buf(), e))?;
        Self::from_json(&text).map_err(|e| e.at(path))
    }

    pub fn get(&self, key: &str) -> Option<&Setting> {
        self.settings.iter().find(|s| s.key == key)
    }

    pub fn settings(&self) -> &[Setting] {
        &self.settings
    }
}

fn validate(setting: &Setting) -> Result<(), Error> {
    let key = &setting.key;
    match setting.kind {
        Kind::Enum => {
            if setting.choices.is_empty() {
                return Err(Error::Invalid(format!("enum {key} has no choices")));
            }
            for (i, choice) in setting.choices.iter().enumerate() {
                if choice.is_empty() || setting.choices[..i].contains(choice) {
                    return Err(Error::Invalid(format!(
                        "enum {key} has an empty or repeated choice"
                    )));
                }
            }
        }
        _ if !setting.choices.is_empty() => {
            return Err(Error::Invalid(format!(
                "{key} has choices but isn't an enum"
            )));
        }
        _ => {}
    }
    if setting.description.trim().is_empty() {
        return Err(Error::Invalid(format!("{key} has no description")));
    }
    if !setting.check(&setting.default) {
        return Err(Error::Invalid(format!(
            "{key}'s default {} isn't a valid {}",
            setting.default,
            setting.kind.as_str()
        )));
    }
    Ok(())
}

fn is_name(s: &str) -> bool {
    let mut bytes = s.bytes();
    bytes
        .next()
        .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_key(s: &str) -> bool {
    let mut bytes = s.bytes();
    bytes.next().is_some_and(|b| b.is_ascii_lowercase())
        && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[derive(Debug)]
pub enum Error {
    Io(PathBuf, io::Error),
    /// Where (a path, "registry", "setting x"), and the JSON error.
    Json(String, serde_json::Error),
    /// A registry or layer that breaks the spec.
    Invalid(String),
    /// Writer input that doesn't parse as the setting's type.
    BadValue {
        key: String,
        input: String,
        expected: String,
    },
}

impl Error {
    /// Name the file an error came from.
    pub(crate) fn at(self, path: &Path) -> Self {
        match self {
            Error::Json(what, e) => Error::Json(format!("{} ({what})", path.display()), e),
            Error::Invalid(msg) => Error::Invalid(format!("{}: {msg}", path.display())),
            other => other,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(path, e) => write!(f, "{}: {e}", path.display()),
            Error::Json(what, e) => write!(f, "{what}: {e}"),
            Error::Invalid(msg) => f.write_str(msg),
            Error::BadValue {
                key,
                input,
                expected,
            } => write!(f, "{key}: {input:?} isn't {expected}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(_, e) => Some(e),
            Error::Json(_, e) => Some(e),
            _ => None,
        }
    }
}
