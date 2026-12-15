use std::time::Duration;

use serde_json::{Value, json};

use crate::{Error, NewTodo, sse};

/// The hosted Omnispindle MCP endpoint.
pub const DEFAULT_URL: &str = "https://mcp.madnessinteractive.cc/api/mcp/";
/// The MCP revision this client speaks (widely supported, has `initialize`).
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// Who answered `initialize`.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    /// The revision the server agreed to.
    pub protocol_version: String,
    pub instructions: Option<String>,
}

/// An Omnispindle connection. Connects (MCP `initialize`) on the first call
/// and keeps the session the server hands out.
pub struct Client {
    url: String,
    token: Option<String>,
    client_name: String,
    agent: ureq::Agent,
    session: Option<String>,
    server: Option<ServerInfo>,
    next_id: u64,
}

impl Client {
    pub fn new(url: impl Into<String>) -> Client {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build()
            .into();
        Client {
            url: url.into(),
            token: None,
            client_name: "madness_omnispindle".to_string(),
            agent,
            session: None,
            server: None,
            next_id: 1,
        }
    }

    /// `OMNISPINDLE_URL` (else the hosted endpoint) and `OMNISPINDLE_TOKEN`.
    pub fn from_env() -> Client {
        let url = std::env::var("OMNISPINDLE_URL").unwrap_or_else(|_| DEFAULT_URL.to_string());
        let client = Client::new(url);
        match std::env::var("OMNISPINDLE_TOKEN") {
            Ok(token) if !token.trim().is_empty() => client.with_token(token.trim()),
            _ => client,
        }
    }

    /// A bearer token: an Omnispindle API key or an Auth0 access token.
    pub fn with_token(mut self, token: impl Into<String>) -> Client {
        self.token = Some(token.into());
        self
    }

    /// The name this client gives the server (`clientInfo.name`), e.g. "tinker".
    pub fn with_client_name(mut self, name: impl Into<String>) -> Client {
        self.client_name = name.into();
        self
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// Connect: MCP `initialize`, then `notifications/initialized`. Calls do
    /// this themselves the first time; call it to check a connection.
    pub fn connect(&mut self) -> Result<ServerInfo, Error> {
        let result = self.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": self.client_name, "version": env!("CARGO_PKG_VERSION") },
            }),
        )?;
        let info = ServerInfo {
            name: result["serverInfo"]["name"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            version: result["serverInfo"]["version"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            protocol_version: result["protocolVersion"]
                .as_str()
                .unwrap_or(PROTOCOL_VERSION)
                .to_string(),
            instructions: result["instructions"].as_str().map(str::to_string),
        };
        self.server = Some(info.clone());
        self.notify("notifications/initialized")?;
        Ok(info)
    }

    /// Names of the tools the server offers this caller.
    pub fn list_tools(&mut self) -> Result<Vec<String>, Error> {
        self.ensure_connected()?;
        let result = self.request("tools/list", json!({}))?;
        Ok(result["tools"]
            .as_array()
            .map(|tools| {
                tools
                    .iter()
                    .filter_map(|t| t["name"].as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// Call any Omnispindle tool. The result is the tool's structured content
    /// when it sends one, else its text parsed as JSON when it is JSON, else
    /// the text as a string. A result marked `isError` is [`Error::Tool`].
    pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value, Error> {
        self.ensure_connected()?;
        let result = self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )?;
        let text: String = result["content"]
            .as_array()
            .map(|parts| {
                parts
                    .iter()
                    .filter(|p| p["type"] == "text")
                    .filter_map(|p| p["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default();
        if result["isError"].as_bool() == Some(true) {
            return Err(Error::Tool(if text.is_empty() {
                result.to_string()
            } else {
                text
            }));
        }
        if let Some(structured) = result.get("structuredContent").filter(|v| !v.is_null()) {
            return Ok(structured.clone());
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    /// Create a todo; returns its id.
    pub fn add_todo(&mut self, todo: &NewTodo) -> Result<String, Error> {
        let result = self.call_tool("add_todo", todo.arguments())?;
        id_in(&result).ok_or_else(|| Error::Protocol(format!("add_todo returned no id: {result}")))
    }

    pub fn get_todo(&mut self, id: &str) -> Result<Value, Error> {
        self.call_tool("get_todo", json!({ "todo_id": id }))
    }

    /// A project's recent open todos (newest first), at most `limit`.
    pub fn list_project_todos(&mut self, project: &str, limit: u32) -> Result<Vec<Value>, Error> {
        let result = self.call_tool(
            "list_project_todos",
            json!({ "project": project, "limit": limit }),
        )?;
        Ok(items_in(result))
    }

    /// Todos whose description or project match `query`, at most `limit`.
    pub fn search_todos(&mut self, query: &str, limit: u32) -> Result<Vec<Value>, Error> {
        let result = self.call_tool("search_todos", json!({ "query": query, "limit": limit }))?;
        Ok(items_in(result))
    }

    /// Mark a todo done, saying what was accomplished.
    pub fn complete_todo(&mut self, id: &str, comment: &str) -> Result<(), Error> {
        self.call_tool(
            "complete_todo",
            json!({ "todo_id": id, "comment": comment }),
        )
        .map(drop)
    }

    fn ensure_connected(&mut self) -> Result<(), Error> {
        if self.server.is_none() {
            self.connect()?;
        }
        Ok(())
    }

    /// One JSON-RPC request; its `result`, or the error it carried.
    fn request(&mut self, method: &str, params: Value) -> Result<Value, Error> {
        let id = self.next_id;
        self.next_id += 1;
        let body = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let (event_stream, text) = self.post(&body)?;
        let reply = sse::response_for(&text, event_stream, id).ok_or_else(|| {
            Error::Protocol(format!("no response to {method} in: {}", snippet(&text)))
        })?;
        if let Some(error) = reply.get("error") {
            let message = error["message"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| error.to_string());
            return Err(Error::Tool(message));
        }
        reply.get("result").cloned().ok_or_else(|| {
            Error::Protocol(format!("{method} reply has no result: {}", snippet(&text)))
        })
    }

    fn notify(&mut self, method: &str) -> Result<(), Error> {
        self.post(&json!({ "jsonrpc": "2.0", "method": method }))
            .map(drop)
    }

    /// POST a JSON-RPC message; (is it an event stream, the body text).
    fn post(&mut self, message: &Value) -> Result<(bool, String), Error> {
        let mut request = self
            .agent
            .post(&self.url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        if let Some(token) = &self.token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        if let Some(session) = &self.session {
            request = request.header("mcp-session-id", session.as_str());
        }
        if let Some(server) = &self.server {
            request = request.header("mcp-protocol-version", server.protocol_version.as_str());
        }
        let mut response = request
            .send(message.to_string())
            .map_err(|e| Error::Transport(e.to_string()))?;
        let status = response.status().as_u16();
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        if let Some(session) = header("mcp-session-id") {
            self.session = Some(session);
        }
        let event_stream =
            header("content-type").is_some_and(|t| t.starts_with("text/event-stream"));
        let text = response.body_mut().read_to_string().unwrap_or_default();
        match status {
            200..=299 => Ok((event_stream, text)),
            401 | 403 => Err(Error::Unauthorized),
            _ => Err(Error::Http {
                status,
                body: snippet(&text),
            }),
        }
    }
}

/// A todo id in a tool result: `{"id": ...}` or `{"todo_id": ...}`.
fn id_in(result: &Value) -> Option<String> {
    ["id", "todo_id", "_id"]
        .iter()
        .find_map(|k| result.get(*k).and_then(Value::as_str))
        .map(str::to_string)
}

/// A list result's rows: `{"items": [...]}`, or the array itself.
fn items_in(result: Value) -> Vec<Value> {
    match result {
        Value::Array(items) => items,
        Value::Object(mut map) => match map.remove("items") {
            Some(Value::Array(items)) => items,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn snippet(text: &str) -> String {
    let text = text.trim();
    if text.chars().count() > 300 {
        format!("{}…", text.chars().take(300).collect::<String>())
    } else {
        text.to_string()
    }
}
