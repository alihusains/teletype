//! A local, read-only Model Context Protocol server for Teletype.
//!
//! It speaks JSON-RPC 2.0 over stdio, one message per line, and exposes five
//! read tools over the data the app already keeps on this machine: history,
//! insights and the dictionary.
//!
//! Two rules hold everywhere in this crate:
//!
//! 1. **Read only.** The server opens SQLite read-only and never writes a
//!    file. There is no tool that changes or deletes anything.
//! 2. **Text only.** Audio never leaves the machine. The server does not
//!    return a recording path, does not open a recording, and makes no network
//!    call.
//!
//! Run it with `teletype-mcp` (stdio). `TELETYPE_DATA_DIR` overrides the data
//! directory; otherwise the platform default for `com.teletype.app` is used.

pub mod data;
pub mod tools;

use std::path::Path;

use serde_json::{json, Value};

/// Name shown to the client in `serverInfo`.
pub const SERVER_NAME: &str = "teletype";

/// Version shown to the client; follows the crate version.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The protocol revision this server answers with when the client does not
/// name one it supports.
const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

/// Protocol revisions this server understands. The shapes it sends are
/// unchanged between them.
const SUPPORTED_PROTOCOL_VERSIONS: [&str; 3] = ["2024-11-05", "2025-03-26", "2025-06-18"];

/// Text the client sees before it calls a tool. It states the limits so a
/// model does not promise the user something this surface cannot do.
const INSTRUCTIONS: &str = "Read-only access to the Teletype data on this machine: \
dictation history, usage insights and the dictionary. Nothing is written, \
nothing is sent to the network, and audio is never exposed. Dictation text can \
be personal; only quote it when the user asks for it.";

/// Handles one decoded JSON-RPC message. Returns `None` for a notification,
/// which has no reply.
pub fn dispatch(message: &Value, dir: &Path) -> Option<Value> {
    let id = message.get("id").cloned().unwrap_or(Value::Null);
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        if message.get("id").is_none() {
            return None;
        }
        return Some(error(id, -32600, "Invalid Request: no method"));
    };
    if method.starts_with("notifications/") {
        return None;
    }
    let outcome = match method {
        "initialize" => Ok(initialize(message)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::list() })),
        "tools/call" => tools_call(message, dir),
        // Some clients probe these before using tools. Answer, do not fail.
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        other => Err((-32601, format!("Method not found: {other}"))),
    };
    Some(match outcome {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => error(id, code, &message),
    })
}

/// Parses one line and returns the reply line, if there is one.
pub fn handle_line(line: &str, dir: &Path) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Ok(message) = serde_json::from_str::<Value>(trimmed) else {
        return Some(error(Value::Null, -32700, "Parse error").to_string());
    };
    dispatch(&message, dir).map(|reply| reply.to_string())
}

fn initialize(message: &Value) -> Value {
    let requested = message
        .get("params")
        .and_then(|p| p.get("protocolVersion"))
        .and_then(Value::as_str);
    let version = match requested {
        Some(v) if SUPPORTED_PROTOCOL_VERSIONS.contains(&v) => v,
        _ => DEFAULT_PROTOCOL_VERSION,
    };
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": SERVER_NAME, "version": SERVER_VERSION },
        "instructions": INSTRUCTIONS,
    })
}

fn tools_call(message: &Value, dir: &Path) -> Result<Value, (i32, String)> {
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or((-32602, "tools/call needs params.name".to_string()))?;
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    Ok(match tools::call(name, &arguments, dir) {
        Ok(payload) => json!({
            "content": [{ "type": "text", "text": pretty(&payload) }],
            "isError": false,
        }),
        Err(message) => json!({
            "content": [{ "type": "text", "text": message }],
            "isError": true,
        }),
    })
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

fn error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(dir: &Path, line: &str) -> Value {
        let text = handle_line(line, dir).expect("a reply");
        serde_json::from_str(&text).expect("valid json")
    }

    #[test]
    fn initialize_echoes_a_supported_version() {
        let dir = tempfile::tempdir().unwrap();
        let out = reply(
            dir.path(),
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        );
        assert_eq!(out["result"]["protocolVersion"], "2024-11-05");
        assert_eq!(out["result"]["serverInfo"]["name"], "teletype");
    }

    #[test]
    fn initialize_falls_back_on_an_unknown_version() {
        let dir = tempfile::tempdir().unwrap();
        let out = reply(
            dir.path(),
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}"#,
        );
        assert_eq!(out["result"]["protocolVersion"], DEFAULT_PROTOCOL_VERSION);
    }

    #[test]
    fn tools_list_has_the_five_read_tools() {
        let dir = tempfile::tempdir().unwrap();
        let out = reply(
            dir.path(),
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        );
        let names: Vec<&str> = out["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "history_list",
                "history_search",
                "history_get",
                "insights_summary",
                "dictionary_list"
            ]
        );
    }

    #[test]
    fn empty_history_is_an_empty_list_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let out = reply(
            dir.path(),
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"history_list","arguments":{"limit":5}}}"#,
        );
        assert_eq!(out["result"]["isError"], false);
        assert_eq!(
            out["result"]["content"][0]["text"].as_str().unwrap().trim(),
            "[]"
        );
    }

    #[test]
    fn unknown_tool_is_an_error_result() {
        let dir = tempfile::tempdir().unwrap();
        let out = reply(
            dir.path(),
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"delete_everything","arguments":{}}}"#,
        );
        assert_eq!(out["result"]["isError"], true);
    }

    #[test]
    fn notifications_get_no_reply() {
        let dir = tempfile::tempdir().unwrap();
        assert!(handle_line(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            dir.path()
        )
        .is_none());
    }

    #[test]
    fn a_broken_line_is_a_parse_error() {
        let dir = tempfile::tempdir().unwrap();
        let out = reply(dir.path(), "{ not json");
        assert_eq!(out["error"]["code"], -32700);
    }
}
