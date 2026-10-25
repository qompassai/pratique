//! Hand-rolled MCP stdio server: newline-delimited JSON-RPC 2.0.
//!
//! Contract:
//! - Methods: `initialize`, `ping`, `tools/list`, `tools/call`.
//!   Notifications (no `id`) are accepted and never answered.
//! - Malformed frames get JSON-RPC errors; the server never panics and
//!   keeps serving after a bad frame.
//! - Execution failures of a well-formed call (bad arguments, oversize
//!   subject, unwritable audit log) return a tool result with
//!   `isError: true`; protocol faults return JSON-RPC errors.
//! - Frames are bounded at [`FRAME_BYTES_MAX`]; an oversize frame is
//!   consumed through its newline, answered with an error, and the
//!   stream stays in sync.

use std::io::{BufRead, Write};
use std::path::PathBuf;

use serde_json::{Value, json};

use crate::audit;
use crate::core::{AssetSubject, Subject, decide, decide_asset, decide_upload};
use crate::rules::{LoadedPack, sha256_hex};
use crate::status::gate_status;

/// Maximum bytes in one JSON-RPC frame (subject bound plus envelope).
pub const FRAME_BYTES_MAX: usize = 2 * 1_048_576;

/// Protocol version answered when the client does not offer one.
pub const PROTOCOL_VERSION: &str = "2024-11-05";

/// Server state: exactly one loaded pack and its audit log path.
pub struct Gate {
    pack: LoadedPack,
    audit_log: PathBuf,
}

impl Gate {
    /// Assemble the server state.
    #[must_use]
    pub fn new(pack: LoadedPack, audit_log: PathBuf) -> Self {
        Self { pack, audit_log }
    }

    fn status(&self) -> Value {
        gate_status(&self.pack, &self.audit_log)
    }

    fn check_text(&self, arguments: &Value) -> Result<Value, String> {
        let text = arguments
            .get("text")
            .and_then(Value::as_str)
            .ok_or("missing or non-string argument: text")?
            .to_string();
        let lane = arguments
            .get("lane")
            .and_then(Value::as_str)
            .ok_or("missing or non-string argument: lane")?;
        if lane != "ntranch" && lane != "qompass" {
            return Err(format!("unknown lane: {lane}"));
        }
        let kind = arguments
            .get("kind")
            .and_then(Value::as_str)
            .ok_or("missing or non-string argument: kind")?
            .to_string();
        let subject = Subject::new(text, lane.to_string(), kind).map_err(|err| err.to_string())?;
        let decision = decide(&self.pack, &subject).map_err(|err| err.to_string())?;
        let subject_hash = sha256_hex(subject.text.as_bytes());
        let records = audit::records_for(&decision, &subject_hash, &audit::now_timestamp());
        audit::append_records(&self.audit_log, &records)
            .map_err(|err| format!("audit log write failed: {err}"))?;
        serde_json::to_value(&decision).map_err(|err| err.to_string())
    }

    fn check_asset(&self, arguments: &Value) -> Result<Value, String> {
        let lane = arguments
            .get("lane")
            .and_then(Value::as_str)
            .ok_or("missing or non-string argument: lane")?;
        if lane != "ntranch" && lane != "qompass" {
            return Err(format!("unknown lane: {lane}"));
        }
        let purpose = arguments
            .get("purpose")
            .and_then(Value::as_str)
            .unwrap_or("asset");
        if purpose != "asset" && purpose != "upload" {
            return Err(format!("unknown purpose: {purpose}"));
        }
        let optional_string = |name: &str| -> Result<Option<String>, String> {
            match arguments.get(name) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(value)) => Ok(Some(value.clone())),
                Some(_) => Err(format!("non-string argument: {name}")),
            }
        };
        let models = match arguments.get("models") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(items)) => {
                let mut models = Vec::with_capacity(items.len());
                for item in items {
                    models.push(
                        item.as_str()
                            .ok_or("non-string entry in argument: models")?
                            .to_string(),
                    );
                }
                models
            }
            Some(_) => return Err("non-array argument: models".to_string()),
        };
        let subject = AssetSubject::new(
            lane.to_string(),
            optional_string("stamp")?,
            optional_string("character")?,
            models,
            optional_string("family")?,
        )
        .map_err(|err| err.to_string())?;
        let decision = if purpose == "upload" {
            decide_upload(&self.pack, &subject)
        } else {
            decide_asset(&self.pack, &subject)
        }
        .map_err(|err| err.to_string())?;
        let records = audit::records_for(&decision, &subject.audit_hash(), &audit::now_timestamp());
        audit::append_records(&self.audit_log, &records)
            .map_err(|err| format!("audit log write failed: {err}"))?;
        serde_json::to_value(&decision).map_err(|err| err.to_string())
    }
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "pratique_check_text",
            "description": "Run the loaded rule pack's text checks over one subject and return per-check verdicts. Writes an audit record (subject SHA-256 only, never raw text). In audit mode findings report would_deny and the overall verdict stays allow; in enforce mode findings deny.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Subject text, at most 1048576 bytes." },
                    "lane": { "type": "string", "enum": ["ntranch", "qompass"], "description": "Subject lane tag." },
                    "kind": { "type": "string", "enum": ["strobe", "generic", "estate-docs"], "description": "Subject kind tag; decides which checks apply." }
                },
                "required": ["text", "lane", "kind"],
                "additionalProperties": false
            },
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": true
            }
        },
        {
            "name": "pratique_check_asset",
            "description": "Run the loaded rule pack's asset checks over one asset's structured metadata and return per-check verdicts. purpose \"asset\" runs the registration checks (lane stamp, two-model); purpose \"upload\" additionally runs the license record check and is the gate the upload path invokes before an upload. A separate tool from pratique_check_text because asset subjects are structured metadata, not text: the text tool's contract (required text, text kind tags) cannot express them without going optional-everything. Writes an audit record (subject SHA-256 only, never the raw metadata).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "lane": { "type": "string", "enum": ["ntranch", "qompass"], "description": "Subject lane tag." },
                    "purpose": { "type": "string", "enum": ["asset", "upload"], "description": "Gate entry point: registration checks, or the upload gate. Default asset." },
                    "stamp": { "type": "string", "description": "The lane/profile stamp the asset carries, spelled as carried. Omit when unstamped." },
                    "character": { "type": "string", "description": "Character the asset names, if any. Omit for non-character assets." },
                    "models": { "type": "array", "items": { "type": "string" }, "description": "Model identifiers the asset references." },
                    "family": { "type": "string", "description": "Model/dataset family the asset derives from (upload gate). Omit when no family is claimed." }
                },
                "required": ["lane"],
                "additionalProperties": false
            },
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": true
            }
        },
        {
            "name": "pratique_gate_status",
            "description": "Report the loaded pack: identity, lane, check wiring and modes, and rule provenance with per-file SHA-256 hashes.",
            "inputSchema": {
                "type": "object",
                "properties": {}
            },
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true
            }
        }
    ])
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn tool_result(payload: &Value, is_error: bool) -> Value {
    let text = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": payload,
        "isError": is_error
    })
}

/// Handle one parsed frame. Returns `None` for notifications.
fn handle_frame(gate: &Gate, frame: &Value) -> Option<Value> {
    let id = frame.get("id").cloned();
    let method = frame.get("method").and_then(Value::as_str);
    let Some(method) = method else {
        return id.map(|id| rpc_error(id, -32600, "invalid request: missing method"));
    };
    match method {
        "initialize" => {
            let offered = frame
                .get("params")
                .and_then(|params| params.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            Some(rpc_result(
                id.unwrap_or(Value::Null),
                json!({
                    "protocolVersion": offered,
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "pratique",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }),
            ))
        }
        "ping" => Some(rpc_result(id.unwrap_or(Value::Null), json!({}))),
        "tools/list" => Some(rpc_result(
            id.unwrap_or(Value::Null),
            json!({ "tools": tool_definitions() }),
        )),
        "tools/call" => Some(handle_tools_call(gate, frame, id.unwrap_or(Value::Null))),
        _ => id.map(|id| rpc_error(id, -32601, "method not found")),
    }
}

fn handle_tools_call(gate: &Gate, frame: &Value, id: Value) -> Value {
    let params = frame.get("params");
    let name = params
        .and_then(|params| params.get("name"))
        .and_then(Value::as_str);
    let Some(name) = name else {
        return rpc_error(id, -32602, "invalid params: missing tool name");
    };
    let arguments = params
        .and_then(|params| params.get("arguments"))
        .cloned()
        .unwrap_or_else(|| json!({}));
    match name {
        "pratique_gate_status" => rpc_result(id, tool_result(&gate.status(), false)),
        "pratique_check_text" => match gate.check_text(&arguments) {
            Ok(decision) => rpc_result(id, tool_result(&decision, false)),
            Err(message) => rpc_result(id, tool_result(&json!({ "error": message }), true)),
        },
        "pratique_check_asset" => match gate.check_asset(&arguments) {
            Ok(decision) => rpc_result(id, tool_result(&decision, false)),
            Err(message) => rpc_result(id, tool_result(&json!({ "error": message }), true)),
        },
        _ => rpc_error(id, -32602, "unknown tool"),
    }
}

enum Frame {
    Line(Vec<u8>),
    TooLarge,
    Eof,
}

/// Read one newline-terminated frame with bounded memory: bytes past the
/// bound are consumed and discarded so the stream stays in sync.
fn read_frame<R: BufRead>(reader: &mut R) -> std::io::Result<Frame> {
    let mut buffer: Vec<u8> = Vec::new();
    let mut too_large = false;
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            return Ok(if too_large {
                Frame::TooLarge
            } else if buffer.is_empty() {
                Frame::Eof
            } else {
                Frame::Line(buffer)
            });
        }
        if let Some(position) = available.iter().position(|byte| *byte == b'\n') {
            if !too_large {
                if buffer.len() + position > FRAME_BYTES_MAX {
                    too_large = true;
                } else {
                    buffer.extend_from_slice(&available[..position]);
                }
            }
            reader.consume(position + 1);
            return Ok(if too_large {
                Frame::TooLarge
            } else {
                Frame::Line(buffer)
            });
        }
        if !too_large {
            if buffer.len() + available.len() > FRAME_BYTES_MAX {
                too_large = true;
                buffer.clear();
            } else {
                buffer.extend_from_slice(available);
            }
        }
        let consumed = available.len();
        reader.consume(consumed);
    }
}

/// Serve MCP over stdio until EOF. Per-frame failures are answered, never
/// propagated; only transport I/O failures end the loop.
///
/// # Errors
/// Returns an I/O error when reading or writing the transport fails.
pub fn serve<R: BufRead, W: Write>(
    mut reader: R,
    mut writer: W,
    gate: &Gate,
) -> std::io::Result<()> {
    loop {
        let response = match read_frame(&mut reader)? {
            Frame::Eof => return Ok(()),
            Frame::TooLarge => Some(rpc_error(Value::Null, -32600, "frame exceeds size bound")),
            Frame::Line(bytes) => {
                if bytes.iter().all(|byte| byte.is_ascii_whitespace()) {
                    None
                } else {
                    match serde_json::from_slice::<Value>(&bytes) {
                        Ok(frame) => handle_frame(gate, &frame),
                        Err(_) => Some(rpc_error(Value::Null, -32700, "parse error")),
                    }
                }
            }
        };
        if let Some(response) = response {
            let text = serde_json::to_string(&response)
                .unwrap_or_else(|_| "{\"jsonrpc\":\"2.0\",\"id\":null}".to_string());
            writer.write_all(text.as_bytes())?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
}
