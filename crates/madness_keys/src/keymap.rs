//! An app's actions plus the user's overrides, resolved for one platform.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use crate::spec::{self, SharedSpec};
use crate::{Binding, Keystroke, Platform};

/// The context that applies everywhere. Actions in two different non-global
/// contexts may share a key; a global action conflicts with any other.
pub const GLOBAL: &str = "global";

/// One action an app can bind.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionDef {
    pub id: String,
    pub label: String,
    pub category: String,
    pub context: String,
    /// `None` means unbound by default.
    pub default_binding: Option<Binding>,
    /// The Mac's own default, when it differs: `Some(None)` unbinds it there.
    pub darwin_default_binding: Option<Option<Binding>>,
}

impl ActionDef {
    /// An app's own action, unbound and global until told otherwise.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        category: impl Into<String>,
    ) -> ActionDef {
        ActionDef {
            id: id.into(),
            label: label.into(),
            category: category.into(),
            context: GLOBAL.to_string(),
            default_binding: None,
            darwin_default_binding: None,
        }
    }

    /// A shared action, with the spec's label, category and defaults.
    pub fn shared(id: &str) -> Option<ActionDef> {
        let action = spec::shared().action(id)?;
        Some(ActionDef {
            id: action.id.clone(),
            label: action.label.clone(),
            category: action.category.clone(),
            context: GLOBAL.to_string(),
            default_binding: action.default_binding.clone(),
            darwin_default_binding: action.darwin_default_binding.clone(),
        })
    }

    pub fn with_binding(mut self, binding: Binding) -> ActionDef {
        self.default_binding = Some(binding);
        self
    }

    pub fn with_darwin_binding(mut self, binding: Option<Binding>) -> ActionDef {
        self.darwin_default_binding = Some(binding);
        self
    }

    pub fn with_context(mut self, context: impl Into<String>) -> ActionDef {
        self.context = context.into();
        self
    }

    pub fn with_label(mut self, label: impl Into<String>) -> ActionDef {
        self.label = label.into();
        self
    }

    pub fn default_for(&self, platform: Platform) -> Option<&Binding> {
        match (&self.darwin_default_binding, platform) {
            (Some(darwin), Platform::Mac) => darwin.as_ref(),
            _ => self.default_binding.as_ref(),
        }
    }

    fn overlaps(&self, other: &ActionDef) -> bool {
        self.context == other.context || self.context == GLOBAL || other.context == GLOBAL
    }
}

/// The user's changes: action id to binding, or `None` to unbind. On disk it
/// is the flat JSON object Madness Desktop exports as madness-keybindings.json.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overrides(BTreeMap<String, Option<Binding>>);

impl Overrides {
    pub fn new() -> Overrides {
        Overrides::default()
    }

    /// Read an overrides file. Only a file that isn't a JSON object fails; an
    /// entry that won't parse is left out and reported, so one typo doesn't
    /// cost the user every other shortcut.
    pub fn parse(json: &str) -> Result<(Overrides, Vec<Problem>), serde_json::Error> {
        let raw: BTreeMap<String, serde_json::Value> = serde_json::from_str(json)?;
        let mut overrides = Overrides::new();
        let mut problems = Vec::new();
        for (action, value) in raw {
            match value {
                serde_json::Value::Null => {
                    overrides.0.insert(action, None);
                }
                serde_json::Value::String(text) => match text.parse::<Binding>() {
                    Ok(binding) => {
                        overrides.0.insert(action, Some(binding));
                    }
                    Err(e) => problems.push(Problem::InvalidBinding {
                        action,
                        text,
                        error: e.to_string(),
                    }),
                },
                other => problems.push(Problem::InvalidBinding {
                    action,
                    text: other.to_string(),
                    error: "expected a binding string or null".to_string(),
                }),
            }
        }
        Ok((overrides, problems))
    }

    /// The file form: canonical Electron bindings, sorted by action id.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self.0).expect("strings and nulls always serialize")
    }

    pub fn set(&mut self, action: impl Into<String>, binding: Option<Binding>) {
        self.0.insert(action.into(), binding);
    }

    /// Forget the user's change, back to the default.
    pub fn reset(&mut self, action: &str) {
        self.0.remove(action);
    }

    /// `None`: not overridden. `Some(None)`: unbound by the user.
    pub fn get(&self, action: &str) -> Option<Option<&Binding>> {
        self.0.get(action).map(Option::as_ref)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, Option<&Binding>)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_ref()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Something wrong with a keymap, reported rather than fatal.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// An override that isn't a binding. The default stays.
    InvalidBinding {
        action: String,
        text: String,
        error: String,
    },
    /// An override for an action the app doesn't have.
    UnknownAction { action: String },
    /// An override onto a reserved key. Refused; the default stays.
    Reserved {
        action: String,
        binding: Binding,
        reason: String,
    },
    /// One keystroke bound to several actions that can be live at once.
    /// Every binding is kept; the first action listed wins a key press.
    Conflict {
        keystroke: String,
        actions: Vec<String>,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::InvalidBinding {
                action,
                text,
                error,
            } => {
                write!(
                    f,
                    "{action}: `{text}` is not a binding ({error}); keeping the default"
                )
            }
            Problem::UnknownAction { action } => write!(f, "{action}: no such action"),
            Problem::Reserved {
                action,
                binding,
                reason,
            } => {
                write!(
                    f,
                    "{action}: {binding} is reserved ({reason}); keeping the default"
                )
            }
            Problem::Conflict { keystroke, actions } => {
                write!(f, "{keystroke} is bound to {}", actions.join(", "))
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Entry {
    def: ActionDef,
    binding: Option<Binding>,
    keystroke: Option<Keystroke>,
    overridden: bool,
}

/// An app's actions with the user's overrides applied, for one platform.
#[derive(Clone, Debug)]
pub struct Keymap {
    platform: Platform,
    entries: Vec<Entry>,
}

impl Keymap {
    /// Resolve `actions` (in the order the app lists them) against
    /// `overrides`, checking reserved keys against the shared spec.
    pub fn new(
        actions: Vec<ActionDef>,
        overrides: &Overrides,
        platform: Platform,
    ) -> (Keymap, Vec<Problem>) {
        Keymap::with_spec(actions, overrides, platform, spec::shared())
    }

    pub fn with_spec(
        actions: Vec<ActionDef>,
        overrides: &Overrides,
        platform: Platform,
        spec: &SharedSpec,
    ) -> (Keymap, Vec<Problem>) {
        let mut problems = Vec::new();

        for (action, _) in overrides.iter() {
            if !actions.iter().any(|a| a.id == action) {
                problems.push(Problem::UnknownAction {
                    action: action.to_string(),
                });
            }
        }

        let entries: Vec<Entry> = actions
            .into_iter()
            .map(|def| {
                let default = def.default_for(platform).cloned();
                let (binding, overridden) = match overrides.get(&def.id) {
                    None => (default, false),
                    Some(None) => (None, true),
                    Some(Some(wanted)) => match spec.reserved_for(wanted, platform) {
                        Some(reserved) => {
                            problems.push(Problem::Reserved {
                                action: def.id.clone(),
                                binding: wanted.clone(),
                                reason: reserved.reason.clone(),
                            });
                            (default, false)
                        }
                        None => (Some(wanted.clone()), true),
                    },
                };
                let keystroke = binding.as_ref().map(|b| b.on(platform));
                Entry {
                    def,
                    binding,
                    keystroke,
                    overridden,
                }
            })
            .collect();

        problems.extend(conflicts(&entries, platform));
        (Keymap { platform, entries }, problems)
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    pub fn binding(&self, action: &str) -> Option<&Binding> {
        self.entry(action).and_then(|e| e.binding.as_ref())
    }

    pub fn keystroke(&self, action: &str) -> Option<&Keystroke> {
        self.entry(action).and_then(|e| e.keystroke.as_ref())
    }

    /// The binding as this platform shows it (`⌘T`), for menus and help.
    pub fn display(&self, action: &str) -> Option<String> {
        self.keystroke(action).map(|k| k.display(self.platform))
    }

    /// Whether the user changed this action's binding.
    pub fn is_overridden(&self, action: &str) -> bool {
        self.entry(action).is_some_and(|e| e.overridden)
    }

    /// The action a key press means in `context`: one bound in that context
    /// first, then a global one, each in the app's order.
    pub fn action_for(&self, keystroke: &Keystroke, context: &str) -> Option<&ActionDef> {
        let bound = |want: &str| {
            self.entries
                .iter()
                .find(|e| e.def.context == want && e.keystroke.as_ref() == Some(keystroke))
                .map(|e| &e.def)
        };
        bound(context).or_else(|| bound(GLOBAL))
    }

    /// Every action, in the app's order, with what it's bound to now.
    pub fn actions(&self) -> impl Iterator<Item = (&ActionDef, Option<&Binding>)> {
        self.entries.iter().map(|e| (&e.def, e.binding.as_ref()))
    }

    fn entry(&self, action: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.def.id == action)
    }
}

/// Group bound actions by keystroke, then report each group whose actions
/// can be live at the same time.
fn conflicts(entries: &[Entry], platform: Platform) -> Vec<Problem> {
    let mut by_keystroke: HashMap<&Keystroke, Vec<&ActionDef>> = HashMap::new();
    let mut order: Vec<&Keystroke> = Vec::new();
    for entry in entries {
        if let Some(keystroke) = &entry.keystroke {
            let group = by_keystroke.entry(keystroke).or_default();
            if group.is_empty() {
                order.push(keystroke);
            }
            group.push(&entry.def);
        }
    }

    let mut problems = Vec::new();
    for keystroke in order {
        let group = &by_keystroke[keystroke];
        let clashing: Vec<String> = group
            .iter()
            .filter(|a| group.iter().any(|b| a.id != b.id && a.overlaps(b)))
            .map(|a| a.id.clone())
            .collect();
        if clashing.len() > 1 {
            problems.push(Problem::Conflict {
                keystroke: keystroke.display(platform),
                actions: clashing,
            });
        }
    }
    problems
}
