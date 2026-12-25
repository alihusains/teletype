//! The tool surface: what a client can ask this server to read.
//!
//! Five read-only tools. Each one returns JSON text. None of them writes,
//! none of them reaches the network, and none of them returns an audio path.

use std::path::Path;

use serde_json::{json, Value};

use crate::data;

/// Highest `limit` a caller may ask for, so one call cannot return the whole
/// database by accident.
const MAX_LIMIT: usize = 200;

/// The tools this server advertises, in `tools/list` shape.
pub fn list() -> Value {
    json!([
        {
            "name": "history_list",
            "description": "List recent dictations, newest first. Text only: no audio path is returned.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": MAX_LIMIT, "description": "How many entries to return (default 20)." },
                    "sinceMs": { "type": "integer", "description": "Only entries at or after this epoch time in milliseconds." },
                    "untilMs": { "type": "integer", "description": "Only entries at or before this epoch time in milliseconds." }
                }
            }
        },
        {
            "name": "history_search",
            "description": "Search dictation text. Returns the matching entries, best match first.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Words to search for." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": MAX_LIMIT, "description": "How many entries to return (default 20)." }
                },
                "required": ["query"]
            }
        },
        {
            "name": "history_get",
            "description": "Read one dictation by its id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "The dictation id." }
                },
                "required": ["id"]
            }
        },
        {
            "name": "insights_summary",
            "description": "The local usage insights: totals, time saved, top apps and phrases, streaks and the daily series.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "dictionary_list",
            "description": "List dictionary words (the lexicon), heaviest first. Optional substring filter on the term.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Only terms containing this text." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": MAX_LIMIT, "description": "How many terms to return (default 50)." }
                }
            }
        }
    ])
}

/// Runs one tool. `Ok` carries the JSON payload the client sees as text.
pub fn call(name: &str, args: &Value, dir: &Path) -> Result<Value, String> {
    match name {
        "history_list" => {
            let since = arg_u64(args, "sinceMs");
            let until = arg_u64(args, "untilMs");
            let window = match (since, until) {
                (None, None) => None,
                (from, to) => Some((from.unwrap_or(0), to.unwrap_or(u64::MAX))),
            };
            Ok(json!(data::history_list(dir, limit(args, 20), window)?))
        }
        "history_search" => {
            let query = arg_str(args, "query").ok_or("history_search needs a `query`")?;
            Ok(json!(data::history_search(dir, query, limit(args, 20))?))
        }
        "history_get" => {
            let id = arg_str(args, "id").ok_or("history_get needs an `id`")?;
            Ok(data::history_get(dir, id)?)
        }
        "insights_summary" => data::insights_summary(dir),
        "dictionary_list" => {
            let query = arg_str(args, "query").unwrap_or("");
            Ok(json!(data::dictionary_list(dir, query, limit(args, 50))?))
        }
        other => Err(format!("unknown tool: {other}")),
    }
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn arg_u64(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(Value::as_u64)
}

fn limit(args: &Value, default: usize) -> usize {
    arg_u64(args, "limit")
        .map(|n| (n as usize).clamp(1, MAX_LIMIT))
        .unwrap_or(default)
}
