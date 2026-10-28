//! Era battery: the migrated server's wire contract, proven against
//! the real binary over stdio.
//!
//! Since the rmcp migration (v0.2), framing lives in the era guard +
//! the SDK, so the framing assertions the domain suites used to make
//! through the hand-rolled in-process transport live here instead:
//! modern-era admission, the designed `-32022` refusal of legacy
//! contact, notification discipline, pipelined ordering, and clean
//! EOF shutdown. Domain payloads remain the domain suites' business;
//! this battery only checks that the wire carries them unchanged.

#[allow(dead_code)]
mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use pratique::mcp::Gate;
use serde_json::{Value, json};

use common::{manifest_dir, temp_dir};

const MODERN: &str = "2026-07-28";

fn meta(version: &str) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": version,
        "io.modelcontextprotocol/clientInfo": { "name": "era-battery", "version": "0" },
        "io.modelcontextprotocol/clientCapabilities": {}
    })
}

/// One running server process with line-based stdio access.
struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    audit_log: std::path::PathBuf,
    next_id: u64,
}

impl Session {
    fn start(tag: &str) -> Session {
        let audit_log = temp_dir(tag).join("audit.jsonl");
        let mut child = Command::new(env!("CARGO_BIN_EXE_pratique"))
            .arg("--pack")
            .arg(manifest_dir().join("packs").join("ntranch"))
            .arg("serve")
            .env("PRATIQUE_AUDIT_LOG", &audit_log)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("server must spawn");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = child.stdout.take().expect("stdout");
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if tx.send(line.trim_end().to_string()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        Session {
            child,
            stdin: Some(stdin),
            lines: rx,
            audit_log,
            next_id: 0,
        }
    }

    fn send_raw(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().expect("stdin open");
        writeln!(stdin, "{line}").expect("write must succeed");
        stdin.flush().expect("flush must succeed");
    }

    fn recv(&self) -> Value {
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(30))
            .expect("server must answer within 30s");
        serde_json::from_str(&line).unwrap_or_else(|err| panic!("bad frame {line:?}: {err}"))
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let frame = json!({
            "jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params
        });
        self.send_raw(&frame.to_string());
        let response = self.recv();
        assert_eq!(response["id"], self.next_id, "response id must match");
        response
    }

    fn modern(&mut self, method: &str, params: Value) -> Value {
        let mut params = params;
        params["_meta"] = meta(MODERN);
        self.request(method, params)
    }

    fn audit_lines(&self) -> usize {
        std::fs::read_to_string(&self.audit_log).map_or(0, |text| text.lines().count())
    }

    fn close(mut self) -> ExitStatus {
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match self.child.try_wait().expect("try_wait") {
                Some(status) => return status,
                None => {
                    assert!(Instant::now() < deadline, "server must exit on EOF");
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
}

fn discover(session: &mut Session) -> Value {
    session.modern("server/discover", json!({}))
}

#[test]
fn era_discover_advertises_modern_only() {
    let mut session = Session::start("era-discover");
    let response = discover(&mut session);
    let versions = response["result"]["supportedVersions"]
        .as_array()
        .expect("supportedVersions must be an array")
        .iter()
        .map(|v| v.as_str().expect("version string").to_string())
        .collect::<Vec<_>>();
    assert_eq!(versions, vec![MODERN.to_string()]);
    // In the modern DiscoverResult the server identity rides the
    // result's _meta under its namespaced key.
    let info = &response["result"]["_meta"]["io.modelcontextprotocol/serverInfo"];
    assert_eq!(info["name"], "pratique");
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    assert!(session.close().success());
}

#[test]
fn era_initialize_refused_for_legacy_and_modern_alike() {
    let mut session = Session::start("era-init");
    for version in ["2024-11-05", "2025-06-18", "2025-11-25", "2026-07-28"] {
        let response = session.request(
            "initialize",
            json!({
                "protocolVersion": version, "capabilities": {},
                "clientInfo": { "name": "era-battery", "version": "0" }
            }),
        );
        assert_eq!(response["error"]["code"], -32022, "version {version}");
        assert_eq!(response["error"]["data"]["requested"], version);
        assert_eq!(response["error"]["data"]["supported"], json!([MODERN]));
    }
    // The refusal is not a teardown: modern frames still answer.
    let response = discover(&mut session);
    assert!(response.get("result").is_some());
    assert!(session.close().success());
}

#[test]
fn era_ping_pre_lifecycle_answered_post_lifecycle_refused() {
    // Measured SDK behavior, two phases: the service layer answers
    // a ping that arrives before any lifecycle-selecting request
    // with an empty result (the spec permits ping before
    // initialize); once a modern request has selected the era, the
    // handler dispatch refuses ping as method-not-found. The
    // baseline answered {} in both phases — the post-lifecycle
    // refusal is the migration delta.
    let mut session = Session::start("era-ping");
    let response = session.modern("ping", json!({}));
    assert_eq!(response["result"], json!({}));
    let response = session.modern("tools/list", json!({}));
    assert!(response.get("result").is_some());
    let response = session.modern("ping", json!({}));
    assert_eq!(response["error"]["code"], -32601);
    assert!(session.close().success());
}

#[test]
fn era_tools_list_matches_authored_definitions() {
    let mut session = Session::start("era-list");
    let response = session.modern("tools/list", json!({}));
    assert_eq!(
        response["result"]["tools"],
        Gate::tool_definitions(),
        "the wire list must equal the authored definitions exactly"
    );
    assert_eq!(response["result"]["resultType"], "complete");
    assert!(session.close().success());
}

#[test]
fn era_legacy_meta_call_refused() {
    let mut session = Session::start("era-legacy-meta");
    let mut params = json!({ "name": "pratique_gate_status", "arguments": {} });
    params["_meta"] = meta("2025-06-18");
    let response = session.request("tools/call", params);
    assert_eq!(response["error"]["code"], -32022);
    assert!(session.close().success());
}

#[test]
fn era_request_without_meta_refused() {
    let mut session = Session::start("era-no-meta");
    let response = session.request("tools/list", json!({}));
    assert_eq!(response["error"]["code"], -32602);
    assert!(session.close().success());
}

#[test]
fn era_malformed_line_answered_and_server_survives() {
    let mut session = Session::start("era-malformed");
    session.send_raw("this is not json");
    let response = session.recv();
    assert_eq!(response["error"]["code"], -32700);
    assert_eq!(response["id"], Value::Null);
    let response = discover(&mut session);
    assert!(response.get("result").is_some());
    assert!(session.close().success());
}

#[test]
fn era_notification_tools_call_never_executes() {
    let mut session = Session::start("era-notification");
    // Warm the audit log with one real call so the count is nonzero.
    let response = session.modern(
        "tools/call",
        json!({ "name": "pratique_gate_status", "arguments": {} }),
    );
    assert!(response.get("result").is_some());
    let before = session.audit_lines();
    // A notification-shaped check_text would write audit records if
    // executed (the baseline executed it and answered id null).
    session.send_raw(
        &json!({
            "jsonrpc": "2.0",
            "method": "tools/call",
            "params": {
                "name": "pratique_check_text",
                "arguments": { "text": "Ondine walks in.", "lane": "ntranch", "kind": "strobe" },
                "_meta": meta(MODERN)
            }
        })
        .to_string(),
    );
    // The next response must belong to this follow-up request, and
    // the audit log must not have grown.
    let response = discover(&mut session);
    assert!(response.get("result").is_some());
    assert_eq!(session.audit_lines(), before);
    assert!(session.close().success());
}

#[test]
fn era_pipelined_burst_all_answered_and_correlated() {
    // Pipelined startup: every frame of a burst written in one go
    // is answered, correlated by JSON-RPC id. The SDK dispatches
    // pipelined requests concurrently, so answer order is not
    // request order (the fleet contract since lupin; clients
    // correlate by id) — completeness and correlation are what
    // this battery asserts.
    let mut session = Session::start("era-pipeline");
    let mut frames = Vec::new();
    for method in ["server/discover", "tools/list", "tools/call"] {
        session.next_id += 1;
        let mut params = if method == "tools/call" {
            json!({ "name": "pratique_gate_status", "arguments": {} })
        } else {
            json!({})
        };
        params["_meta"] = meta(MODERN);
        frames.push(
            json!({ "jsonrpc": "2.0", "id": session.next_id, "method": method, "params": params })
                .to_string(),
        );
    }
    session.send_raw(&frames.join("\n"));
    let mut by_id = std::collections::HashMap::new();
    for _ in 0..3 {
        let response = session.recv();
        let id = response["id"].as_u64().expect("numeric id");
        by_id.insert(id, response);
    }
    assert_eq!(by_id.len(), 3, "every burst frame must be answered");
    assert_eq!(
        by_id[&1]["result"]["supportedVersions"],
        json!(["2026-07-28"])
    );
    assert_eq!(by_id[&2]["result"]["tools"], Gate::tool_definitions());
    assert_eq!(
        by_id[&3]["result"]["structuredContent"]["pack_id"],
        "ntranch"
    );
    assert!(session.close().success());
}

#[test]
fn era_unknown_tool_is_error_result_not_rpc_error() {
    let mut session = Session::start("era-unknown");
    let response = session.modern(
        "tools/call",
        json!({ "name": "pratique_nope", "arguments": {} }),
    );
    assert!(response.get("error").is_none(), "must not be an RPC error");
    assert_eq!(response["result"]["isError"], true);
    let text = response["result"]["content"][0]["text"]
        .as_str()
        .expect("error text");
    assert!(text.contains("unknown tool: pratique_nope"), "{text}");
    assert!(session.close().success());
}

#[test]
fn era_enforcement_payloads_cross_the_wire_unchanged() {
    let mut session = Session::start("era-payloads");
    // Enforce-mode denial: a Light Show name in Strobe prose.
    let response = session.modern(
        "tools/call",
        json!({
            "name": "pratique_check_text",
            "arguments": { "text": "Séraphine takes the stage first.", "lane": "ntranch", "kind": "strobe" }
        }),
    );
    assert_eq!(response["result"]["isError"], false);
    let structured = &response["result"]["structuredContent"];
    assert_eq!(structured["overall"], "deny");
    let text_payload: Value = serde_json::from_str(
        response["result"]["content"][0]["text"]
            .as_str()
            .expect("text block"),
    )
    .expect("text block is the same JSON payload");
    assert_eq!(text_payload, *structured);
    // Upload refusal: a blocked license family never fails open.
    let response = session.modern(
        "tools/call",
        json!({
            "name": "pratique_check_asset",
            "arguments": {
                "lane": "ntranch", "purpose": "upload",
                "stamp": "ntranch/atelier", "family": "pony-diffusion-v6-xl"
            }
        }),
    );
    assert_eq!(response["result"]["structuredContent"]["overall"], "deny");
    assert_eq!(
        response["result"]["structuredContent"]["subject_kind"],
        "upload"
    );
    assert!(session.close().success());
}
