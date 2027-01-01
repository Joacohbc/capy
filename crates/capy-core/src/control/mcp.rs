//! `capy mcp`: the same commands as MCP tools, one JSON-RPC message per line. Speaks the current
//! revision, which has no handshake, and the previous ones, which start with `initialize`.

use super::{catalog, check_guest, check_space, check_target, find, schema, validate, Reply, Request, CONTROL_PROTOCOL};
use serde_json::{json, Map, Value};
use std::io::{BufRead, Read, Write};
use std::path::Path;

const MODERN: &str = "2026-07-28";
/// Revisions with a handshake, newest first.
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_MESSAGE: u64 = 4 * 1024 * 1024;
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const UNSUPPORTED_VERSION: i64 = -32022;

/// Serves until `input` closes. `send` carries one request to the window.
pub fn serve(mut input: impl BufRead, mut output: impl Write, cwd: &Path, mut send: impl FnMut(&Request) -> Reply) -> std::io::Result<()> {
    loop {
        let mut line = Vec::new();
        if input.by_ref().take(MAX_MESSAGE).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.last() != Some(&b'\n') && line.len() as u64 == MAX_MESSAGE {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "message too large"));
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if let Some(answer) = answer(&line, cwd, &mut send) {
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
    }
}

fn error(id: Value, code: i64, message: &str, data: Value) -> Value {
    let mut error = json!({ "code": code, "message": message });
    if !data.is_null() {
        error["data"] = data;
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": error })
}

/// The answer to one message; `None` for a notification.
fn answer(line: &[u8], cwd: &Path, send: &mut impl FnMut(&Request) -> Reply) -> Option<Value> {
    let Ok(message) = serde_json::from_slice::<Value>(line) else {
        return Some(error(Value::Null, PARSE_ERROR, "Parse error", Value::Null));
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // An answer to something we never asked, or not a message at all.
        let is_reply = message.get("result").is_some() || message.get("error").is_some();
        return (!is_reply).then(|| error(Value::Null, INVALID_REQUEST, "Invalid request", Value::Null));
    };
    let id = message.get("id").cloned()?;
    let params = message.get("params").cloned().unwrap_or_default();
    let version = params.get("_meta").and_then(|meta| meta.get(VERSION_KEY)).cloned();
    if let Some(requested) = version.as_ref().filter(|v| v.as_str() != Some(MODERN)) {
        let data = json!({ "supported": [MODERN, LEGACY[0]], "requested": requested });
        return Some(error(id, UNSUPPORTED_VERSION, "Unsupported protocol version", data));
    }
    let result = match method {
        "initialize" => Ok(initialize(&params)),
        "server/discover" => Ok(cacheable(json!({ "supportedVersions": [MODERN, LEGACY[0]], "capabilities": { "tools": {} }, "instructions": catalog().instructions }))),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(cacheable(json!({ "tools": tools() }))),
        "tools/call" => call(&params, cwd, send),
        _ => Err((METHOD_NOT_FOUND, format!("Method not found: {method}"))),
    };
    Some(match result {
        Ok(mut result) => {
            if version.is_some() || method == "server/discover" {
                result["resultType"] = "complete".into();
            }
            json!({ "jsonrpc": "2.0", "id": id, "result": result })
        }
        Err((code, message)) => error(id, code, &message, Value::Null),
    })
}

/// The tools change only with the program, so a client may keep them for a while.
fn cacheable(mut result: Value) -> Value {
    result["ttlMs"] = 3_600_000.into();
    result["cacheScope"] = "public".into();
    result
}

fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
    let version = LEGACY.iter().find(|known| **known == asked).unwrap_or(&LEGACY[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "capy", "version": env!("CARGO_PKG_VERSION") },
        "instructions": catalog().instructions,
    })
}

fn tools() -> Vec<Value> {
    let tool = |command: &super::Command| {
        json!({
            "name": command.name,
            "description": command.description,
            "inputSchema": schema(command),
            "annotations": { "readOnlyHint": command.read_only, "destructiveHint": false, "openWorldHint": command.name.starts_with("web-") },
        })
    };
    catalog().commands.iter().map(tool).collect()
}

fn call(params: &Value, cwd: &Path, send: &mut impl FnMut(&Request) -> Reply) -> Result<Value, (i64, String)> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    let command = find(name).ok_or_else(|| (INVALID_PARAMS, format!("Unknown tool: {name}")))?;
    let mut args = match params.get("arguments") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(args)) => args.clone(),
        Some(_) => return Err((INVALID_PARAMS, "arguments must be an object".into())),
    };
    let space = args.remove("space").filter(|s| !s.is_null()).map(|s| check_space(s.as_str().unwrap_or_default())).transpose();
    let guest = match args.remove("as").filter(|s| !s.is_null()) {
        None => Ok(None),
        Some(Value::String(code)) => check_guest(command, Some(code)),
        Some(Value::Number(number)) => check_guest(command, Some(number.to_string())),
        Some(_) => Err(format!("{} needs as to be one line of text", command.name)),
    };
    let checked = space.and_then(|space| {
        check_target(command, space.as_deref())?;
        let guest = guest?;
        let args = validate(command, args, cwd)?;
        Ok((space, args, guest))
    });
    let reply = match checked {
        Ok((space, args, guest)) => send(&Request { v: CONTROL_PROTOCOL, command: name.into(), args, space, cwd: Some(cwd.into()), guest }),
        // Shown to the model, which can correct itself.
        Err(message) => Reply::refused(message),
    };
    let mut result = json!({ "content": [{ "type": "text", "text": reply.message }], "isError": !reply.ok });
    if let Some(image) = super::picture(&reply) {
        result["content"] = json!([{ "type": "image", "data": image, "mimeType": "image/jpeg" }]);
    } else if !reply.data.is_null() {
        result["structuredContent"] = reply.data;
    }
    Ok(result)
}
