//! Streamable HTTP may answer a JSON-RPC request with a plain JSON body or
//! with a short `text/event-stream`. Either way, find the response for `id`.

use serde_json::Value;

/// The JSON-RPC response for `id` in `body`, a JSON object or an event stream
/// (`data:` lines; events are separated by blank lines).
pub fn response_for(body: &str, event_stream: bool, id: u64) -> Option<Value> {
    if !event_stream {
        return serde_json::from_str(body).ok();
    }
    let mut data = String::new();
    let mut found = None;
    let mut flush = |data: &mut String| {
        if !data.is_empty() {
            if let Ok(message) = serde_json::from_str::<Value>(data)
                && found.is_none()
                && message.get("id").and_then(Value::as_u64) == Some(id)
            {
                found = Some(message);
            }
            data.clear();
        }
    };
    for line in body.lines() {
        if let Some(rest) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        } else if line.trim().is_empty() {
            flush(&mut data);
        }
    }
    flush(&mut data);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_json() {
        let v = response_for(r#"{"jsonrpc":"2.0","id":3,"result":{}}"#, false, 3).unwrap();
        assert_eq!(v["id"], 3);
    }

    #[test]
    fn picks_the_matching_event() {
        let body = "event: message\ndata: {\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}\n\n\
                    id: 0\nretry: 3000\ndata: \n\n\
                    data: {\"jsonrpc\":\"2.0\",\"id\":7,\n\
                    data: \"result\":{\"ok\":true}}\n\n";
        let v = response_for(body, true, 7).unwrap();
        assert_eq!(v["result"]["ok"], true);
        assert!(response_for(body, true, 8).is_none());
    }
}
