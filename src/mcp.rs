//! Model Context Protocol server over stdio (newline-delimited JSON-RPC 2.0), built into the exe.
//! Start with `holly-qr mcp`. Every tool maps 1:1 onto the CLI command of the same name.

use crate::api::{dispatch, png_b64};
use serde_json::{json, Value};
use std::io::{BufRead, Write};

fn tools() -> Value {
    let cfg_note = "Any Config field (see the `schema` tool) may be given at top level or inside `config`; `preset` picks a starting point (see `presets`).";
    let common = json!({
        "text": {"type": "string", "description": "payload to encode"},
        "image": {"type": "string", "description": "path to the picture the code should look like"},
        "preset": {"type": "string", "enum": ["classic", "dots", "low-contrast", "halftone", "qart", "luminance", "ghost", "overlay"]},
        "config": {"type": "object", "description": "Config patch (deep-merged)"},
        "out": {"type": "string", "description": "output path (.png or .svg)"},
        "svg": {"type": "boolean", "description": "also write an SVG next to the PNG"},
        "scenarios": {"description": "'standard' | 'near' | 'harsh' | 'clean' | list of {name, ops:[...]}"},
        "return_image": {"type": "boolean", "description": "return the PNG inline"}
    });
    let mut gen = common.clone();
    gen["verify"] = json!({"type": "boolean", "description": "score with built-in decoders under simulated captures (default true)"});
    let mut opt = common.clone();
    opt["goal"] = json!({"type": "object", "description": "{min_rate: {decoder: fraction}, cores: [..], steps, tune_patterns}. Decoders: zxing-cpp, rxing, rqrr"});
    let mut anim = common.clone();
    anim["frame_ms"] = json!({"type": "integer"});
    json!([
        {"name": "generate", "description": format!("Render a QR code that tries not to look like one, and score its scannability. {cfg_note}"),
         "inputSchema": {"type": "object", "properties": gen, "required": ["text"]}},
        {"name": "optimize", "description": format!("Push a design to the limit: search for the least visible settings that still meet a scan goal. {cfg_note}"),
         "inputSchema": {"type": "object", "properties": opt, "required": ["text"]}},
        {"name": "decode", "description": "Decode an image file with every built-in decoder (zxing-cpp, rxing, rqrr).",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}, "backdrop": {"type": "string", "description": "colour behind transparent pixels, #rrggbb"}}, "required": ["path"]}},
        {"name": "evaluate", "description": "Score any image file: decoders × simulated camera captures.",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}, "text": {"type": "string", "description": "expected payload"},
            "module_px_capture": {"type": "number", "description": "module size in the file, px (estimated if omitted)"}, "scenarios": {}, "backdrop": {"type": "string"}}, "required": ["path", "text"]}},
        {"name": "capacity", "description": "For a payload: minimum version per ECC level and how many free (picture-steerable) bits each version gives.",
         "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
        {"name": "presets", "description": "List named techniques with their config patches.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "schema", "description": "Default Config (every knob), default optimiser goal and standard capture scenarios.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "animate", "description": "Exploration: complementary-frame flicker GIF whose average is the picture. Needs image.",
         "inputSchema": {"type": "object", "properties": anim, "required": ["text", "image"]}}
    ])
}

pub fn serve() -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let r = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}});
                writeln!(stdout, "{r}")?;
                stdout.flush()?;
                continue;
            }
        };
        let Some(id) = msg.get("id").cloned() else { continue }; // notification
        let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(json!({}));
        let result: Result<Value, (i64, String)> = match method {
            "initialize" => Ok(json!({
                "protocolVersion": params.get("protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "holly-qr", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "holly-qr makes QR codes that look as little like QR codes as possible while still scanning. Typical flow: capacity -> generate (preset 'ghost' with an image) -> optimize -> evaluate."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                match dispatch(name, &args) {
                    Ok(o) => {
                        let mut content = vec![json!({"type": "text", "text": serde_json::to_string_pretty(&o.json).unwrap()})];
                        if let Some(png) = o.png {
                            content.push(json!({"type": "image", "data": png_b64(&png), "mimeType": "image/png"}));
                        }
                        Ok(json!({"content": content, "isError": false}))
                    }
                    Err(e) => Ok(json!({"content": [{"type": "text", "text": format!("error: {e:#}")}], "isError": true})),
                }
            }
            _ => Err((-32601, format!("method not found: {method}"))),
        };
        let resp = match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((c, m)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": c, "message": m}}),
        };
        writeln!(stdout, "{resp}")?;
        stdout.flush()?;
    }
    Ok(())
}
