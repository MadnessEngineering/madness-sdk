//! The client against a stand-in Omnispindle: a local HTTP server that answers
//! MCP the way the real one does (event-stream and JSON replies, a session id,
//! text results holding JSON), records every request, and refuses a wrong
//! token. Nothing here touches the real service.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use madness_omnispindle::{Client, Error, NewTodo};
use serde_json::{Value, json};

#[derive(Debug, Clone)]
struct Seen {
    headers: Vec<(String, String)>,
    body: Value,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Start the stand-in; returns its URL and the requests it has seen.
fn stand_in() -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api/mcp/", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut headers = Vec::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                if let Some((k, v)) = h.split_once(':') {
                    headers.push((k.trim().to_string(), v.trim().to_string()));
                }
            }
            let length: usize = headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.parse().ok())
                .unwrap_or(0);
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let request = Seen {
                headers,
                body: body.clone(),
            };
            let (status, content_type, extra, reply) = answer(&request);
            log.lock().unwrap().push(request);
            let response = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n{reply}",
                reply.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (url, seen)
}

/// What the stand-in answers: (status line, content type, extra headers, body).
fn answer(request: &Seen) -> (&'static str, &'static str, String, String) {
    if request.header("authorization") != Some("Bearer good-token") {
        return (
            "401 Unauthorized",
            "application/json",
            String::new(),
            r#"{"detail":"Not authenticated"}"#.into(),
        );
    }
    let id = request.body["id"].clone();
    let rpc = |result: Value| json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string();
    let text = |value: Value| json!({ "content": [{ "type": "text", "text": value.to_string() }] });
    match request.body["method"].as_str().unwrap_or("") {
        "initialize" => (
            "200 OK",
            "text/event-stream",
            "mcp-session-id: s-123\r\n".into(),
            format!(
                "event: message\ndata: {}\n\n",
                rpc(json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "Omnispindle", "version": "9.9.9" },
                    "instructions": "todos and lessons",
                }))
            ),
        ),
        "notifications/initialized" => (
            "202 Accepted",
            "application/json",
            String::new(),
            String::new(),
        ),
        "tools/list" => (
            "200 OK",
            "application/json",
            String::new(),
            rpc(json!({ "tools": [{ "name": "add_todo" }, { "name": "list_project_todos" }] })),
        ),
        "tools/call" => {
            let args = &request.body["params"]["arguments"];
            let result = match request.body["params"]["name"].as_str().unwrap_or("") {
                "add_todo" => text(json!({ "id": "todo-42", "project": args["project"] })),
                "list_project_todos" => {
                    text(json!({ "items": [{ "id": "a" }, { "id": "b" }], "count": 2 }))
                }
                "search_todos" => {
                    json!({ "content": [], "structuredContent": [{ "id": "found" }] })
                }
                "get_todo" if args["todo_id"] == "missing" => {
                    json!({ "content": [{ "type": "text", "text": "Todo missing not found" }], "isError": true })
                }
                "get_todo" => text(json!({ "id": args["todo_id"], "description": "x" })),
                "complete_todo" => text(json!({ "id": args["todo_id"] })),
                other => {
                    return (
                        "200 OK",
                        "application/json",
                        String::new(),
                        json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": format!("Unknown tool: {other}") } })
                            .to_string(),
                    );
                }
            };
            (
                "200 OK",
                "text/event-stream",
                String::new(),
                format!("data: {}\n\n", rpc(result)),
            )
        }
        _ => (
            "400 Bad Request",
            "application/json",
            String::new(),
            "{}".into(),
        ),
    }
}

#[test]
fn connects_and_keeps_the_session() {
    let (url, seen) = stand_in();
    let mut omni = Client::new(&url)
        .with_token("good-token")
        .with_client_name("tinker");
    let info = omni.connect().unwrap();
    assert_eq!(info.name, "Omnispindle");
    assert_eq!(info.protocol_version, "2025-06-18");
    assert_eq!(
        omni.list_tools().unwrap(),
        vec!["add_todo", "list_project_todos"]
    );

    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].body["method"], "initialize");
    assert_eq!(seen[0].body["params"]["clientInfo"]["name"], "tinker");
    assert_eq!(seen[0].header("mcp-session-id"), None);
    assert_eq!(seen[1].body["method"], "notifications/initialized");
    assert!(seen[1].body.get("id").is_none(), "a notification has no id");
    for later in &seen[1..] {
        assert_eq!(later.header("mcp-session-id"), Some("s-123"));
        assert_eq!(later.header("mcp-protocol-version"), Some("2025-06-18"));
    }
    assert!(
        seen[0]
            .header("accept")
            .unwrap()
            .contains("text/event-stream")
    );
}

#[test]
fn typed_calls() {
    let (url, seen) = stand_in();
    let mut omni = Client::new(&url).with_token("good-token");

    let id = omni
        .add_todo(
            &NewTodo::new("Gear opens nothing", "Tinker")
                .priority("Low")
                .tag("ui"),
        )
        .unwrap();
    assert_eq!(id, "todo-42");
    let ids: Vec<Value> = omni
        .list_project_todos("tinker", 5)
        .unwrap()
        .into_iter()
        .map(|t| t["id"].clone())
        .collect();
    assert_eq!(ids, vec![json!("a"), json!("b")]);
    assert_eq!(omni.search_todos("gear", 3).unwrap()[0]["id"], "found");
    assert_eq!(omni.get_todo("todo-42").unwrap()["id"], "todo-42");
    omni.complete_todo("todo-42", "fixed in 0.2.1").unwrap();

    let seen = seen.lock().unwrap();
    let add = seen
        .iter()
        .find(|s| s.body["params"]["name"] == "add_todo")
        .unwrap();
    assert_eq!(
        add.body["params"]["arguments"]["project"], "tinker",
        "project names go lowercase"
    );
    assert_eq!(
        add.body["params"]["arguments"]["metadata"]["tags"],
        json!(["ui"])
    );
    // One initialize for the whole run, not one per call.
    assert_eq!(
        seen.iter()
            .filter(|s| s.body["method"] == "initialize")
            .count(),
        1
    );
}

#[test]
fn errors_say_what_happened() {
    let (url, _) = stand_in();
    let mut omni = Client::new(&url).with_token("good-token");
    match omni.get_todo("missing") {
        Err(Error::Tool(message)) => assert!(message.contains("not found"), "{message}"),
        other => panic!("expected a tool error, got {other:?}"),
    }
    match omni.call_tool("no_such_tool", json!({})) {
        Err(Error::Tool(message)) => assert!(message.contains("Unknown tool"), "{message}"),
        other => panic!("expected a JSON-RPC error, got {other:?}"),
    }

    let mut anonymous = Client::new(&url);
    assert_eq!(anonymous.connect().unwrap_err(), Error::Unauthorized);
    let mut wrong = Client::new(&url).with_token("bad-token");
    assert_eq!(
        wrong.list_project_todos("tinker", 1).unwrap_err(),
        Error::Unauthorized
    );
}

#[test]
fn unreachable_is_a_transport_error() {
    // Bind and drop: the port is free, nothing listens.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut omni =
        Client::new(format!("http://127.0.0.1:{port}/api/mcp/")).with_token("good-token");
    assert!(matches!(omni.connect(), Err(Error::Transport(_))));
}
