//! Check a connection, read-only:
//!
//!     OMNISPINDLE_TOKEN=... cargo run -p madness_omnispindle --example probe [project]
//!
//! Connects, names the server, and with a project lists its three newest todos.

use madness_omnispindle::Client;

fn main() {
    let mut omni = Client::from_env().with_client_name("madness_omnispindle probe");
    println!("endpoint: {}", omni.url());
    match omni.connect() {
        Ok(info) => println!(
            "connected: {} {} (MCP {})",
            info.name, info.version, info.protocol_version
        ),
        Err(e) => {
            println!("not connected: {e}");
            std::process::exit(1);
        }
    }
    if let Some(project) = std::env::args().nth(1) {
        match omni.list_project_todos(&project, 3) {
            Ok(todos) => {
                for todo in todos {
                    println!(
                        "  {}  {}",
                        todo["id"].as_str().unwrap_or("?"),
                        todo["description"].as_str().unwrap_or("")
                    );
                }
            }
            Err(e) => println!("list_project_todos failed: {e}"),
        }
    }
}
