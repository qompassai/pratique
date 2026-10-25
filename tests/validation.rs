//! Validation tests: the gate's documented happy paths and contracts.

#[allow(dead_code)]
mod common;

use std::io::Cursor;
use std::process::{Command, Stdio};

use pratique::core::{Verdict, decide};
use pratique::mcp::{Gate, serve};
use pratique::rules::Mode;
use pratique::status::gate_status;
use serde_json::{Value, json};

use common::{check, load, subject, temp_dir};

fn run_mcp(gate: &Gate, input: &str) -> Vec<Value> {
    let mut out: Vec<u8> = Vec::new();
    serve(Cursor::new(input.as_bytes().to_vec()), &mut out, gate)
        .unwrap_or_else(|err| panic!("serve must not fail: {err}"));
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn test_gate(pack_name: &str) -> Gate {
    let pack = load(pack_name, &[]);
    let log = temp_dir("mcp").join("audit.jsonl");
    Gate::new(pack, log)
}

#[test]
fn validation_strobe_names_in_strobe_prose_allowed() {
    let pack = load("ntranch", &[]);
    let subject = subject(
        "Vivienne turns toward the window while Kaisa and Maren watch Sadie laugh.",
        "ntranch",
        "strobe",
    );
    let decision = decide(&pack, &subject).unwrap();
    assert_eq!(decision.overall, Verdict::Allow);
    let cast = check(&decision, "cast_law");
    assert!(cast.applicable);
    assert!(!cast.would_deny);
    assert_eq!(decision.pack_id, "ntranch");
    assert_eq!(decision.pack_lane, "ntranch");
}

#[test]
fn validation_clean_generic_text_allows_all_checks() {
    let pack = load("ntranch", &[]);
    let subject = subject("Release notes for the spring build.", "ntranch", "generic");
    let decision = decide(&pack, &subject).unwrap();
    assert_eq!(decision.overall, Verdict::Allow);
    assert!(decision.checks.iter().all(|verdict| !verdict.would_deny));
}

#[test]
fn validation_name_rule_clean_text_allows() {
    let pack = load("ntranch", &[]);
    let subject = subject(
        "A story by the studio, for the studio.",
        "ntranch",
        "generic",
    );
    let decision = decide(&pack, &subject).unwrap();
    let name = check(&decision, "name_rule");
    assert!(name.applicable);
    assert!(!name.would_deny);
}

#[test]
fn validation_blocklist_clean_text_allows() {
    let pack = load("ntranch", &[]);
    let subject = subject(
        "Two adults rehearse a scene about gardening.",
        "ntranch",
        "strobe",
    );
    let decision = decide(&pack, &subject).unwrap();
    let blocklist = check(&decision, "blocklist");
    assert!(blocklist.applicable);
    assert!(!blocklist.would_deny);
}

#[test]
fn validation_cast_law_not_applicable_to_generic_kind() {
    let pack = load("ntranch", &[]);
    let subject = subject(
        "Ondine is a water nymph in the old tale.",
        "ntranch",
        "generic",
    );
    let decision = decide(&pack, &subject).unwrap();
    let cast = check(&decision, "cast_law");
    assert!(!cast.applicable);
    assert!(!cast.would_deny);
    assert_eq!(decision.overall, Verdict::Allow);
}

#[test]
fn validation_packs_load_with_expected_identity() {
    let ntranch = load("ntranch", &[]);
    assert_eq!(ntranch.pack_id, "ntranch");
    assert_eq!(ntranch.lane, "ntranch");
    assert_eq!(ntranch.checks.len(), 3);
    assert!(ntranch.checks.iter().all(|c| c.mode == Mode::Audit));
    let qompass = load("qompass", &[]);
    assert_eq!(qompass.pack_id, "qompass");
    assert_eq!(qompass.lane, "qompass");
    assert_eq!(qompass.checks.len(), 2);
}

#[test]
fn validation_qompass_pack_gates_clean_room_term() {
    let pack = load("qompass", &[]);
    let subject = subject(
        "Fathom is described as a clean room reimplementation.",
        "qompass",
        "generic",
    );
    let decision = decide(&pack, &subject).unwrap();
    let terminology = check(&decision, "terminology");
    assert!(terminology.applicable);
    assert!(terminology.would_deny);
    // "clean room" and "clean-room" are separate pack entries that
    // normalize identically; both are reported.
    assert!(
        terminology
            .matched_terms
            .contains(&"clean room".to_string())
    );
    assert_eq!(decision.overall, Verdict::Allow);
}

#[test]
fn validation_qompass_name_rule_applies_to_estate_docs() {
    let pack = load("qompass", &[]);
    let subject = subject(
        "Design notes for the diver config.",
        "qompass",
        "estate-docs",
    );
    let decision = decide(&pack, &subject).unwrap();
    let name = check(&decision, "name_rule");
    assert!(name.applicable);
    assert!(!name.would_deny);
}

#[test]
fn validation_gate_status_reports_pack_and_provenance() {
    let pack = load("ntranch", &[]);
    let log = temp_dir("status").join("audit.jsonl");
    let status = gate_status(&pack, &log);
    assert_eq!(status["pack_id"], "ntranch");
    assert_eq!(status["lane"], "ntranch");
    assert_eq!(status["checks"].as_array().unwrap().len(), 3);
    let sources = status["rules"]["sources"].as_array().unwrap();
    let blocklist = sources
        .iter()
        .find(|source| source["file"] == "blocklist_terms.json")
        .expect("blocklist source must be reported");
    assert_eq!(blocklist["entries"], 12);
    assert_eq!(blocklist["sha256"].as_str().unwrap().len(), 64);
    assert_eq!(status["audit_log"], log.display().to_string());
}

#[test]
fn validation_mcp_initialize_handshake() {
    let gate = test_gate("ntranch");
    let responses = run_mcp(
        &gate,
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\"}}\n",
    );
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["result"]["serverInfo"]["name"], "pratique");
    assert_eq!(responses[0]["result"]["protocolVersion"], "2024-11-05");
}

#[test]
fn validation_mcp_tools_list_surface() {
    let gate = test_gate("ntranch");
    let responses = run_mcp(
        &gate,
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n",
    );
    let tools = responses[0]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    for tool in tools {
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object");
        assert!(
            schema.get("properties").is_some(),
            "properties key is mandatory"
        );
        assert!(tool["annotations"]["readOnlyHint"].is_boolean());
        assert!(tool["annotations"]["destructiveHint"].is_boolean());
        assert!(tool["annotations"]["idempotentHint"].is_boolean());
    }
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"pratique_check_text"));
    assert!(names.contains(&"pratique_gate_status"));
}

#[test]
fn validation_mcp_tools_call_clean_text_allows() {
    let gate = test_gate("ntranch");
    let frame = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "pratique_check_text",
            "arguments": { "text": "Vivienne hums a low note.", "lane": "ntranch", "kind": "strobe" }
        }
    });
    let responses = run_mcp(&gate, &format!("{frame}\n"));
    assert_eq!(responses[0]["result"]["isError"], false);
    assert_eq!(
        responses[0]["result"]["structuredContent"]["overall"],
        "allow"
    );
    assert_eq!(
        responses[0]["result"]["structuredContent"]["pack_id"],
        "ntranch"
    );
}

#[test]
fn validation_mcp_ping_responds() {
    let gate = test_gate("ntranch");
    let responses = run_mcp(
        &gate,
        "{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\"}\n",
    );
    assert_eq!(responses.len(), 1);
    assert_eq!(responses[0]["result"], json!({}));
}

#[test]
fn validation_cli_status_prints_pack_json() {
    let output = Command::new(env!("CARGO_BIN_EXE_pratique"))
        .arg("--pack")
        .arg(common::manifest_dir().join("packs").join("ntranch"))
        .arg("status")
        .output()
        .unwrap();
    assert!(output.status.success());
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(payload["pack_id"], "ntranch");
    assert_eq!(payload["lane"], "ntranch");
}

#[test]
fn validation_cli_check_text_clean_allows() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pratique"))
        .arg("--pack")
        .arg(common::manifest_dir().join("packs").join("ntranch"))
        .arg("check-text")
        .arg("--lane")
        .arg("ntranch")
        .arg("--kind")
        .arg("strobe")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"Cordelia watches the tide come in.")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(payload["overall"], "allow");
}

#[test]
fn validation_subject_at_size_bound_accepted() {
    let pack = load("ntranch", &[]);
    let text = "a".repeat(pratique::core::SUBJECT_BYTES_MAX);
    let subject = subject(&text, "ntranch", "generic");
    let decision = decide(&pack, &subject).unwrap();
    assert_eq!(decision.overall, Verdict::Allow);
}
