//! Advisory, read-only AI access layer. Disabled unless `--features ai` and
//! `KHOROS_CANTATA_AI=1`. Never writes workspaces or data files.

use crate::error::{CantataError, Result};
use crate::workspace_runtime::{HistoricalWorkspaceParser, NativeOperatorRegistry};
use serde_json::{json, Value as Json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;

pub fn ai_enabled() -> bool {
    std::env::var("KHOROS_CANTATA_AI").ok().as_deref() == Some("1")
}

pub fn require_ai() -> Result<()> {
    if ai_enabled() {
        Ok(())
    } else {
        Err(CantataError::msg(
            "AI features are disabled. Set KHOROS_CANTATA_AI=1 to enable advisory read-only tools.",
        ))
    }
}

pub fn mcp_tools() -> Json {
    json!({
        "tools": [
            {"name": "parse_workspace", "description": "Parse a .wksp/.wk file and return glyphs, connections, variables, parse notes"},
            {"name": "list_operators", "description": "List native operator registry entries"},
            {"name": "explain_workspace", "description": "Describe the workspace DAG"},
            {"name": "diagnose_parse", "description": "Diagnose parse issues across historical line layouts"},
            {"name": "operator_docs", "description": "Look up operator documentation"}
        ]
    })
}

pub fn parse_workspace_tool(path: &Path) -> Result<Json> {
    require_ai()?;
    match HistoricalWorkspaceParser::parse_path(path) {
        Ok(ws) => Ok(json!({
            "glyphs": ws.glyphs.iter().map(|g| json!({
                "toolbox": g.toolbox, "oname": g.oname, "ident": g.ident, "command": g.command
            })).collect::<Vec<_>>(),
            "connections": ws.connections.iter().map(|c| json!({
                "out_id": c.out_id, "out_port": c.out_port, "in_id": c.in_id, "in_port": c.in_port
            })).collect::<Vec<_>>(),
            "variables": ws.variables.iter().map(|(k,v)| json!({"name": k, "value": v.to_json()})).collect::<Vec<_>>(),
            "annotations": ws.annotations,
        })),
        Err(e) => Ok(json!({"error": e.to_string()})),
    }
}

pub fn explain_workspace(path: &Path) -> Result<String> {
    require_ai()?;
    let ws = HistoricalWorkspaceParser::parse_path(path)?;
    let mut s = format!(
        "Workspace DAG with {} glyphs and {} connections.\n",
        ws.glyphs.len(),
        ws.connections.len()
    );
    for g in &ws.glyphs {
        s.push_str(&format!("- node {} is {}:{} command={:?}\n", g.ident, g.toolbox, g.oname, g.command));
    }
    for c in &ws.connections {
        s.push_str(&format!(
            "- connection {}:{} -> {}:{}\n",
            c.out_id, c.out_port, c.in_id, c.in_port
        ));
    }
    s.push_str("Advisory only: no files were modified.\n");
    Ok(s)
}

pub fn diagnose_parse(path: &Path) -> Result<Json> {
    require_ai()?;
    let text = std::fs::read_to_string(path)?;
    let ws = HistoricalWorkspaceParser::parse_text(&text);
    let mut notes = Vec::new();
    if ws.glyphs.is_empty() {
        notes.push("no glyphs recognized; check Glyph:/#GlyphBegin layouts");
    }
    if text.contains("NodeConnection:") && ws.connections.is_empty() {
        notes.push("NodeConnection lines present but none parsed; check #GlyphEnd handling");
    }
    Ok(json!({
        "glyphs": ws.glyphs.len(),
        "connections": ws.connections.len(),
        "notes": notes,
        "layouts_supported": ["Glyph: explicit", "Khoros 2 empty label", "compact glyph mode", "Connection:", "NodeConnection:", "bare connection mode"]
    }))
}

pub fn operator_docs(name: &str) -> Result<Json> {
    require_ai()?;
    let docs = [
        ("kabs", "Absolute value of the input."),
        ("kneg", "Negate the input."),
        ("kadd", "Add two inputs i1 and i2."),
        ("kfft", "Khoros-scaled FFT; options -dir -scale -center -w."),
        ("kgsin", "Multidimensional sine generator."),
        ("kclip", "Clamp to optional -lc/-uc bounds; 0 is a real bound."),
        ("kema", "Exponential moving average."),
        ("identity", "Pass input through unchanged."),
    ];
    let found = docs.iter().find(|(n, _)| *n == name);
    Ok(json!({
        "name": name,
        "doc": found.map(|(_, d)| *d).unwrap_or("No local documentation entry; registry membership can still be queried."),
        "registered": NativeOperatorRegistry::new().resolve("*", name).is_some()
    }))
}

pub fn list_operators() -> Result<Json> {
    require_ai()?;
    Ok(json!({"note": "NativeOperatorRegistry resolves DATAMANIP defaults plus a clean-room operator subset.", "star_kabs": NativeOperatorRegistry::new().resolve("*", "kabs").is_some()}))
}

pub fn openai_compatible_chat(prompt: &str) -> Result<String> {
    require_ai()?;
    let base = std::env::var("OPENAI_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:11434/v1".into());
    let key = std::env::var("OPENAI_API_KEY").unwrap_or_else(|_| "local".into());
    let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "local-model".into());
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let body = json!({
        "model": model,
        "messages": [
            {"role": "system", "content": "You are an advisory assistant for Cantata workspaces. Read-only. Never instruct automatic file changes."},
            {"role": "user", "content": prompt}
        ]
    });
    match http_post_json(&url, &key, &body.to_string()) {
        Ok(text) => Ok(text),
        Err(e) => Ok(format!(
            "Advisory fallback (backend unavailable: {e}). Local explanation only.\n{prompt}"
        )),
    }
}

fn http_post_json(url: &str, key: &str, body: &str) -> Result<String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    let url = url.strip_prefix("http://").ok_or_else(|| {
        CantataError::msg("only http:// OpenAI-compatible backends are supported in this clean-room client")
    })?;
    let (hostport, path) = url.split_once('/').unwrap_or((url, ""));
    let path = format!("/{path}");
    let mut stream = TcpStream::connect(hostport)?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: {hostport}\r\nAuthorization: Bearer {key}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes())?;
    let mut resp = String::new();
    stream.read_to_string(&mut resp)?;
    Ok(resp)
}

pub fn serve_chat(bind: &str) -> Result<()> {
    require_ai()?;
    let listener = TcpListener::bind(bind)?;
    eprintln!("read-only advisory chat UI on http://{bind} (no workspace writes)");
    for stream in listener.incoming() {
        let mut stream = stream?;
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf)?;
        let req = String::from_utf8_lossy(&buf[..n]);
        let body = if req.starts_with("POST") {
            let prompt = req.split("\r\n\r\n").nth(1).unwrap_or("");
            openai_compatible_chat(prompt).unwrap_or_else(|e| e.to_string())
        } else {
            html_page()
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(resp.as_bytes())?;
    }
    Ok(())
}

fn html_page() -> String {
    r#"<!doctype html><html><head><meta charset="utf-8"><title>Cantata advisory chat</title></head>
<body>
<h1>Cantata advisory chat (read-only)</h1>
<p>This UI never modifies workspaces. A human must approve any change.</p>
<form method="post"><textarea name="q" rows="6" cols="60" placeholder="Ask about a workspace"></textarea><br>
<button type="submit">Ask</button></form>
</body></html>"#
        .into()
}

pub fn mcp_stdio_once(line: &str) -> Result<String> {
    require_ai()?;
    let v: Json = serde_json::from_str(line).unwrap_or(json!({}));
    let method = v.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let result = match method {
        "tools/list" => mcp_tools(),
        "tools/call" => {
            let name = v.pointer("/params/name").and_then(|s| s.as_str()).unwrap_or("");
            match name {
                "list_operators" => list_operators()?,
                "operator_docs" => {
                    let n = v.pointer("/params/arguments/name").and_then(|s| s.as_str()).unwrap_or("kabs");
                    operator_docs(n)?
                }
                _ => json!({"error": "unknown tool or missing path"}),
            }
        }
        _ => mcp_tools(),
    };
    Ok(json!({"jsonrpc": "2.0", "id": v.get("id").cloned().unwrap_or(json!(1)), "result": result}).to_string())
}
