//! The shared action list and reserved keys, from `spec/shared-actions.json`
//! at the root of this repo. The TypeScript apps read the same file.

use std::sync::LazyLock;

use serde::{Deserialize, Deserializer};

use crate::{Binding, Platform};

/// An action every Madness app spells the same way.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SharedAction {
    pub id: String,
    pub label: String,
    pub category: String,
    #[serde(default)]
    pub description: Option<String>,
    /// `None` means unbound by default.
    pub default_binding: Option<Binding>,
    /// The Mac's own default, when it differs: `Some(None)` unbinds it there.
    #[serde(default, deserialize_with = "present")]
    pub darwin_default_binding: Option<Option<Binding>>,
}

impl SharedAction {
    pub fn default_for(&self, platform: Platform) -> Option<&Binding> {
        match (&self.darwin_default_binding, platform) {
            (Some(darwin), Platform::Mac) => darwin.as_ref(),
            _ => self.default_binding.as_ref(),
        }
    }
}

/// A binding no app lets a user take, because the OS (or every app) already
/// means something by it.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reserved {
    pub binding: Binding,
    /// Electron platform names; absent means every platform.
    #[serde(default)]
    pub platforms: Option<Vec<String>>,
    pub reason: String,
}

impl Reserved {
    pub fn applies_to(&self, platform: Platform) -> bool {
        match &self.platforms {
            None => true,
            Some(names) => names.iter().any(|n| n == platform.electron_name()),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct SharedSpec {
    pub version: u32,
    pub actions: Vec<SharedAction>,
    pub reserved: Vec<Reserved>,
}

impl SharedSpec {
    pub fn action(&self, id: &str) -> Option<&SharedAction> {
        self.actions.iter().find(|a| a.id == id)
    }

    /// The reserved entry `binding` hits on `platform`, if any.
    pub fn reserved_for(&self, binding: &Binding, platform: Platform) -> Option<&Reserved> {
        let keystroke = binding.on(platform);
        self.reserved
            .iter()
            .find(|r| r.applies_to(platform) && r.binding.on(platform) == keystroke)
    }
}

/// The spec as text, for anything that wants to pass it on.
pub const SHARED_ACTIONS_JSON: &str = include_str!("../../../spec/shared-actions.json");

static SHARED: LazyLock<SharedSpec> = LazyLock::new(|| {
    serde_json::from_str(SHARED_ACTIONS_JSON)
        .expect("spec/shared-actions.json is checked by the crate's tests")
});

/// The shared spec compiled into this build.
pub fn shared() -> &'static SharedSpec {
    &SHARED
}

/// Tell a missing field (`None`) from an explicit `null` (`Some(None)`).
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}
