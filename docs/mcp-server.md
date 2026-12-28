# Teletype MCP server (local, read-only)

`teletype-mcp` lets a local AI client read your Teletype data: history,
insights and the dictionary. It is a Model Context Protocol server that speaks
JSON-RPC 2.0 over stdio, in the crate `crates/teletype-mcp`.

## The two hard rules

1. **Read only.** The server opens the database read-only. It has no tool that
   writes, edits or deletes anything.
2. **Audio never leaves the machine.** The server does not return a recording
   path, does not open a recording, and makes no network call. Tools return
   text only.

The dictation text is personal. A client should quote it only when the user
asks. The server states this in its `initialize` instructions.

## Tools

| Tool | Arguments | Returns |
|---|---|---|
| `history_list` | `limit` (1–200, default 20), `sinceMs`, `untilMs` | Recent dictations, newest first |
| `history_search` | `query` (required), `limit` | Matching dictations, best match first |
| `history_get` | `id` (required) | One dictation, or `null` |
| `insights_summary` | none | The same payload the Insights screen shows |
| `dictionary_list` | `query`, `limit` (default 50) | Words from `dictionary.json` plus learned terms |

Each entry carries `id`, `createdAt`, `createdAtMs`, `text`, `wordCount`,
`durationMs`, `app`, `appId`, `appType`, `asrModel` and `polishModel`.

## Build and run

```sh
cargo build --release -p teletype-mcp
./target/release/teletype-mcp
```

The server reads `<data dir>/teletype.db` and
`<data dir>/learning/learning.sqlite`, plus `<data dir>/dictionary.json`.
The default data dir comes from the app id `com.teletype.app`:

- macOS: `~/Library/Application Support/com.teletype.app`
- Windows: `%APPDATA%\com.teletype.app`
- Linux: `$XDG_DATA_HOME/com.teletype.app` or `~/.local/share/com.teletype.app`

Set `TELETYPE_DATA_DIR` to point the server somewhere else.

## Connect a client

Claude Desktop (`claude_desktop_config.json`):

```json
{
  "mcpServers": {
    "teletype": {
      "command": "/absolute/path/to/teletype-mcp"
    }
  }
}
```

Codex (`~/.codex/config.toml`):

```toml
[mcp_servers.teletype]
command = "/absolute/path/to/teletype-mcp"
```

## Test it by hand

```sh
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"history_list","arguments":{"limit":2}}}' \
  | ./target/release/teletype-mcp
```
