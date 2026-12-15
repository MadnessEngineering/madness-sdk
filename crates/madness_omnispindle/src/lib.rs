//! A small client for [Omnispindle](https://github.com/MadnessEngineering/Omnispindle),
//! the Madness apps' shared todo and lesson service, over its public MCP
//! endpoint (JSON-RPC over streamable HTTP, a bearer token).
//!
//! ```no_run
//! use madness_omnispindle::{Client, NewTodo};
//!
//! let mut omni = Client::from_env().with_client_name("tinker");
//! let id = omni.add_todo(&NewTodo::new("Toolbar gear opens nothing", "tinker").priority("Low"))?;
//! let todos = omni.list_project_todos("tinker", 5)?;
//! # Ok::<(), madness_omnispindle::Error>(())
//! ```
//!
//! [`Client::call_tool`] reaches any Omnispindle tool; the typed calls cover
//! the ones apps use most. Blocking: from an async app, call it on a
//! blocking thread.

mod client;
mod error;
mod sse;
mod todo;

pub use client::{Client, DEFAULT_URL, PROTOCOL_VERSION, ServerInfo};
pub use error::Error;
pub use todo::NewTodo;
