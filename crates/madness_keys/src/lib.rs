//! Shortcuts the Madness way, for the Rust apps (Tinker, Shellomancy).
//!
//! - [`Binding`]: what a shortcut file says, `CmdOrCtrl+Shift+T`. Electron
//!   accelerators and Warp's dash form (`cmdorctrl-shift-t`) both parse;
//!   bindings are written in Electron form, the one Madness Desktop and
//!   Inventorium store.
//! - [`Keystroke`]: what a platform delivers for a binding (Cmd+Shift+T on a
//!   Mac, Ctrl+Shift+T elsewhere), for matching key events and for display.
//! - [`spec::shared`]: the actions every Madness app spells the same way, and
//!   the reserved keys, from `spec/shared-actions.json`.
//! - [`Keymap`]: an app's actions plus the user's [`Overrides`], resolved for a
//!   platform, with every [`Problem`] found on the way (bad strings, unknown
//!   ids, reserved keys, conflicts).

mod binding;
mod keymap;
mod platform;
pub mod spec;

pub use binding::{Binding, Key, Keystroke, ParseError};
pub use keymap::{ActionDef, GLOBAL, Keymap, Overrides, Problem};
pub use platform::Platform;
