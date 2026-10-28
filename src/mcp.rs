//! MCP stdio surface: the gate's three tools over the rmcp SDK,
//! behind the era guard ([`crate::guard`]), modern era only
//! (2026-07-28) since v0.2.
//!
//! Contract:
//! - The domain dispatch ([`Gate::call_tool`]) is unchanged from
//!   the hand-rolled era: execution failures of a well-formed call
//!   (bad arguments, oversize subject, unwritable audit log) return
//!   a tool result with `isError: true` carrying the typed message;
//!   successful calls return the decision payload as both the text
//!   block (compact JSON, as the baseline served it) and
//!   `structuredContent`.
//! - Framing — era admission, malformed-frame errors, the frame
//!   bound, notification handling — belongs to the guard and the
//!   SDK; see [`crate::guard`] for the contract and its deltas
//!   against the hand-rolled baseline.
//! - The gate itself never panics on wire input: argument handling
//!   is the same total, typed code the CLI exercises.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ProtocolVersion, ServerCapabilities,
    ServerConfig as RmcpServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};

use crate::audit;
use crate::core::{AssetSubject, Subject, decide, decide_asset, decide_upload};
use crate::rules::{LoadedPack, sha256_hex};
use crate::status::gate_status;

/// Maximum bytes in one JSON-RPC frame (subject bound plus envelope).
/// The bound itself is owned by the era guard since v0.2; this name
/// is kept as the surface's public handle on it.
pub const FRAME_BYTES_MAX: usize = crate::guard::FRAME_BYTES_MAX;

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

    /// Dispatch one tool call against the loaded pack. This is the
    /// domain layer the hand-rolled transport called; its results
    /// and error strings are the pre-migration contract, unchanged.
    ///
    /// # Errors
    /// Returns the baseline's typed error strings (unknown tool,
    /// unknown lane, missing argument, audit failure, …); the RPC
    /// layer renders them as `isError` tool results.
    pub fn call_tool(&self, name: &str, arguments: &Value) -> Result<Value, String> {
        match name {
            "pratique_gate_status" => Ok(self.status()),
            "pratique_check_text" => self.check_text(arguments),
            "pratique_check_asset" => self.check_asset(arguments),
            _ => Err(format!("unknown tool: {name}")),
        }
    }

    /// The served tool definitions, exactly as authored: full
    /// schemas with explicit `properties` and annotations from
    /// birth. The rmcp handler converts these values mechanically,
    /// so the wire payload cannot drift from this source.
    #[must_use]
    pub fn tool_definitions() -> Value {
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
}

// ---------------------------------------------------------------------------
// rmcp handler (v0.2): framing only. The gate logic above — pack
// loading, decide(), audit — is untouched by the SDK swap.
// ---------------------------------------------------------------------------

/// The rmcp handler: a thin framing shell over [`Gate`]. The gate
/// is immutable after load (one pack, one audit path; `decide()`
/// is pure and the audit append is file bookkeeping), so calls
/// dispatch on `&Gate` without a lock — the sequential answer
/// order the baseline had is the guard's ordering tracker's job,
/// not a dispatch lock's.
pub struct PratiqueHandler {
    gate: Arc<Gate>,
}

impl PratiqueHandler {
    /// Wrap a loaded gate for SDK serving.
    pub fn new(gate: Gate) -> PratiqueHandler {
        PratiqueHandler {
            gate: Arc::new(gate),
        }
    }
}

/// The served tool surface as rmcp [`Tool`] values, converted from
/// the hand-written definitions so the wire payload cannot drift
/// from [`Gate::tool_definitions`]. Conversion failure is a
/// build-time class bug (the definitions are compiled in), surfaced
/// as an internal error, never a silent drop.
fn rmcp_tools() -> Result<Vec<Tool>, String> {
    let definitions = Gate::tool_definitions();
    let mut tools = Vec::new();
    for def in definitions.as_array().cloned().unwrap_or_default() {
        let tool: Tool =
            serde_json::from_value(def).map_err(|e| format!("tool definition: {e}"))?;
        tools.push(tool);
    }
    Ok(tools)
}

impl ServerHandler for PratiqueHandler {
    /// Modern era only: `server/discover` advertises exactly this
    /// one version and the SDK validates every request's `_meta`
    /// against it.
    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(&[ProtocolVersion::V_2026_07_28])
    }

    fn get_info(&self) -> RmcpServerConfig {
        RmcpServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("pratique", env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools = rmcp_tools()
            .map_err(|e| ErrorData::internal_error(format!("internal error: {e}"), None))?;
        Ok(ListToolsResult {
            tools,
            ..Default::default()
        })
    }

    /// Tool failures stay MCP `isError` results (never RPC errors),
    /// with the same payloads the hand-rolled transport produced:
    /// compact-JSON text + `structuredContent` on success, the
    /// typed refusal message on failure. The one addition is the
    /// modern spec's `resultType` discriminator, set by the SDK
    /// constructors.
    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let args = request
            .arguments
            .map(Value::Object)
            .unwrap_or_else(|| json!({}));
        match self.gate.call_tool(&request.name, &args) {
            Ok(value) => {
                let text = serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_string());
                let mut result = CallToolResult::success(vec![ContentBlock::text(text)]);
                result.structured_content = Some(value);
                Ok(result.into())
            }
            Err(message) => Ok(CallToolResult::error(vec![ContentBlock::text(message)]).into()),
        }
    }
}

/// Duplex buffer between the era guard and the SDK service. The
/// SDK consumes incrementally, so this only needs to cover
/// request/response bursts, not whole payloads.
const DUPLEX_BUFFER_BYTES: usize = 1024 * 1024;

/// Serve until stdin EOF: the era guard owns stdio, the SDK
/// service sits behind an in-process duplex, and a pump copies
/// its responses back to stdout through the same lock the guard
/// writes with. The `RunningService` is kept alive on
/// `waiting()` for the whole session — dropping it would close
/// the server after the first request.
async fn serve_modern(handler: PratiqueHandler) -> std::io::Result<()> {
    let (client_side, server_side) = tokio::io::duplex(DUPLEX_BUFFER_BYTES);
    let (server_read, server_write) = tokio::io::split(server_side);
    let (client_read, client_write) = tokio::io::split(client_side);
    let stdout: crate::guard::SharedStdout = Arc::new(tokio::sync::Mutex::new(tokio::io::stdout()));

    let ordering = crate::guard::Ordering::new();
    let serve = tokio::spawn(async move {
        let transport = AsyncRwTransport::new_server(server_read, server_write);
        match handler.serve(transport).await {
            Ok(running) => running
                .waiting()
                .await
                .map(|_| ())
                .map_err(|e| std::io::Error::other(e.to_string())),
            // The client closed the connection before selecting a
            // lifecycle (a probe, a spawn check, a client that only
            // ever wanted the refusal): bare EOF is a clean end of
            // session, as it was when the transport was hand-rolled.
            Err(rmcp::service::ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(e) => Err(std::io::Error::other(e.to_string())),
        }
    });
    let mut pump = tokio::spawn(crate::guard::pump(
        client_read,
        Arc::clone(&stdout),
        Arc::clone(&ordering),
    ));

    // When stdin reaches EOF the guard shuts the duplex write side
    // down, which ends the SDK service; the pump ends when the
    // service's transport drops. The pump wait is bounded as a
    // backstop: a response still in flight when the service ends
    // gets its chance to drain, but a wedged pump cannot hang exit.
    let guard_result = crate::guard::run(tokio::io::stdin(), client_write, stdout, ordering).await;
    let serve_result = match serve.await {
        Ok(result) => result,
        Err(e) => Err(std::io::Error::other(e.to_string())),
    };
    if tokio::time::timeout(std::time::Duration::from_secs(2), &mut pump)
        .await
        .is_err()
    {
        pump.abort();
    }
    guard_result.and(serve_result)
}

/// Run the stdio MCP server until EOF on stdin.
///
/// stdout is the protocol channel — diagnostics go to stderr only.
/// Lines over [`FRAME_BYTES_MAX`] are refused by the era guard
/// with a typed error and the server keeps serving. The gate is
/// loaded synchronously by the caller; only the framing runs on
/// the async runtime, so the CLI's synchronous command paths are
/// untouched.
///
/// # Errors
/// Returns an I/O error when the runtime cannot start or the
/// transport fails unrecoverably.
pub fn serve_stdio(gate: Gate) -> std::io::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(serve_modern(PratiqueHandler::new(gate)))
}
