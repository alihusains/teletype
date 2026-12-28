//! `teletype-mcp` — the stdio entry point of the local MCP server.
//!
//! Reads one JSON-RPC message per line from stdin and writes one reply per
//! line to stdout. Diagnostics go to stderr, so a client that parses stdout
//! never sees them.

use std::io::{BufRead, Write};

fn main() {
    let dir = match teletype_mcp::data::resolve_data_dir() {
        Ok(dir) => dir,
        Err(message) => {
            eprintln!("teletype-mcp: {message}");
            std::process::exit(2);
        }
    };

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if let Some(reply) = teletype_mcp::handle_line(&line, &dir) {
            if writeln!(stdout, "{reply}").is_err() {
                break;
            }
            let _ = stdout.flush();
        }
    }
}
