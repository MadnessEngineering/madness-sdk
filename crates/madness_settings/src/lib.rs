//! Settings the Madness way (`spec/README.md`, "Settings spec").
//!
//! - [`Registry`]: every setting an app or tool reads, with its type, default
//!   and meaning. It lives with the code that reads the settings.
//! - [`Layer`]: a flat JSON object of overrides, `local` (a file here) or
//!   `remote` (pushed from elsewhere and cached).
//! - [`resolve`]: a setting's value from its default and the layers, lowest
//!   first, with where it came from, what it covered and what it ignored.
//! - [`Setting::parse`] and [`Setting::check`]: for writers and for tools that
//!   show settings. Readers take stored values as written.
//! - [`read_layer`] and [`write_layer`]: layer files on disk.

mod layer;
mod registry;

pub use layer::{
    Layer, LayerKind, Resolved, Shadow, Source, read_layer, remove_key, resolve, resolve_all,
    write_layer,
};
pub use registry::{Error, Kind, Registry, Setting};
