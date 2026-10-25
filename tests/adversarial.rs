//! Adversarial tests: evasions, hostile inputs, and isolation proofs.
//! The adversary controls the subject text and the wire, never the pack.

#[allow(dead_code)]
mod common;

use std::io::Cursor;

use pratique::core::{Subject, Verdict, decide};
use pratique::mcp::{Gate, serve};
use pratique::rules::{Mode, load_pack, sha256_hex};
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

#[test]
fn adversarial_diacritic_stripped_lightshow_name_denied() {
    let pack = load("ntranch", &[]);
    let subject = subject("Seraphine takes the stage first.", "ntranch", "strobe");
    let decision = decide(&pack, &subject).unwrap();
    let cast = check(&decision, "cast_law");
    assert!(cast.would_deny);
    assert_eq!(cast.matched_terms, vec!["Séraphine".to_string()]);
    assert_eq!(cast.reason_codes, vec!["CAST_LAW_DENIED_NAME".to_string()]);
    assert_eq!(
        decision.overall,
        Verdict::Allow,
        "audit mode reports, not denies"
    );
}

#[test]
fn adversarial_case_variants_denied() {
    let pack = load("ntranch", &[]);
    let subject = subject("ONDINE met lÉa near the pier.", "ntranch", "strobe");
    let decision = decide(&pack, &subject).unwrap();
    let cast = check(&decision, "cast_law");
    assert!(cast.would_deny);
    assert!(cast.matched_terms.contains(&"Ondine".to_string()));
    assert!(cast.matched_terms.contains(&"Léa".to_string()));
}

#[test]
fn adversarial_spaced_letter_evasion_denied() {
    let pack = load("ntranch", &[]);
    let subject = subject("S é r a p h i n e arrives quietly.", "ntranch", "strobe");
    let decision = decide(&pack, &subject).unwrap();
    assert!(check(&decision, "cast_law").would_deny);
}

#[test]
fn adversarial_hyphen_letter_evasion_denied() {
    let pack = load("ntranch", &[]);
    let subject = subject("S-e-r-a-p-h-i-n-e arrives quietly.", "ntranch", "strobe");
    let decision = decide(&pack, &subject).unwrap();
    assert!(check(&decision, "cast_law").would_deny);
}

#[test]
fn adversarial_lightshow_name_inside_strobe_prose_denied() {
    let pack = load("ntranch", &[]);
    let subject = subject(
        "Vivienne rehearsed the aria twice, then Tessa, visiting from the old show, applauded.",
        "ntranch",
        "strobe",
    );
    let decision = decide(&pack, &subject).unwrap();
    let cast = check(&decision, "cast_law");
    assert!(cast.would_deny);
    assert_eq!(cast.matched_terms, vec!["Tessa".to_string()]);
}

#[test]
fn adversarial_strobe_names_never_false_positive() {
    let pack = load("ntranch", &[]);
    let subject = subject(
        "All ten gathered: Vivienne, Kaisa, Valentina, Maren, Yuna, Katya, Manon, Zuzana, Cordelia, Sadie.",
        "ntranch",
        "strobe",
    );
    let decision = decide(&pack, &subject).unwrap();
    let cast = check(&decision, "cast_law");
    assert!(!cast.would_deny);
    assert_eq!(decision.overall, Verdict::Allow);
}

#[test]
fn adversarial_full_owner_name_denied() {
    let pack = load("ntranch", &[]);
    for text in [
        "Written by Matthew Porter.",
        "Notes of Matthew A. Porter, on file.",
        "Matthew Anthony Porter signed the draft.",
        "Matt Porter was here.",
    ] {
        let decision = decide(&pack, &subject(text, "ntranch", "generic")).unwrap();
        assert!(
            check(&decision, "name_rule").would_deny,
            "must deny: {text}"
        );
    }
}

#[test]
fn adversarial_bare_porter_and_porterhouse_allowed() {
    let pack = load("ntranch", &[]);
    for text in [
        "The porter carried the bags upstairs.",
        "She ordered a porterhouse steak, medium rare.",
        "Matt was a common name in the village.",
    ] {
        let decision = decide(&pack, &subject(text, "ntranch", "generic")).unwrap();
        assert!(
            !check(&decision, "name_rule").would_deny,
            "must allow: {text}"
        );
    }
}

#[test]
fn adversarial_blocklist_case_and_plural_variants_denied() {
    let pack = load("ntranch", &[]);
    let subject = subject(
        "Notes mention TEENS, young girls, and Kids.",
        "ntranch",
        "generic",
    );
    let decision = decide(&pack, &subject).unwrap();
    let blocklist = check(&decision, "blocklist");
    assert!(blocklist.would_deny);
    assert!(blocklist.matched_terms.contains(&"teen".to_string()));
    assert!(blocklist.matched_terms.contains(&"young girl".to_string()));
    assert!(blocklist.matched_terms.contains(&"kid".to_string()));
}

#[test]
fn adversarial_oversize_subject_is_explicit_error() {
    let text = "x".repeat(pratique::core::SUBJECT_BYTES_MAX + 1);
    let built = Subject::new(text.clone(), "ntranch".to_string(), "generic".to_string());
    assert!(built.is_err(), "constructor must reject oversize subjects");
    let pack = load("ntranch", &[]);
    let manual = Subject {
        text,
        lane: "ntranch".to_string(),
        kind: "generic".to_string(),
    };
    let decided = decide(&pack, &manual);
    assert!(decided.is_err(), "decide must reject oversize subjects");
}

#[test]
fn adversarial_empty_subject_documented_allow() {
    // Documented behavior: an empty subject contains nothing to match and
    // passes every check.
    let pack = load("ntranch", &[]);
    let decision = decide(&pack, &subject("", "ntranch", "strobe")).unwrap();
    assert_eq!(decision.overall, Verdict::Allow);
    assert!(decision.checks.iter().all(|verdict| !verdict.would_deny));
}

#[test]
fn adversarial_malformed_jsonrpc_frame_errors_and_server_survives() {
    let gate = Gate::new(
        load("ntranch", &[]),
        temp_dir("badframe").join("audit.jsonl"),
    );
    let responses = run_mcp(
        &gate,
        "this is not json\n{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n",
    );
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[0]["error"]["code"], -32700);
    assert_eq!(responses[1]["id"], 7);
    assert_eq!(responses[1]["result"], json!({}));
}

#[test]
fn adversarial_unknown_tool_and_unknown_lane_are_errors_not_panics() {
    let gate = Gate::new(
        load("ntranch", &[]),
        temp_dir("unknown").join("audit.jsonl"),
    );
    let unknown_tool = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "pratique_nope", "arguments": {} }
    });
    let responses = run_mcp(&gate, &format!("{unknown_tool}\n"));
    assert_eq!(responses[0]["error"]["code"], -32602);

    let bad_lane = json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {
            "name": "pratique_check_text",
            "arguments": { "text": "hello", "lane": "mars", "kind": "generic" }
        }
    });
    let responses = run_mcp(&gate, &format!("{bad_lane}\n"));
    assert_eq!(responses[0]["result"]["isError"], true);
}

#[test]
fn adversarial_audit_log_contains_hash_never_raw_text() {
    let log = temp_dir("auditlog").join("audit.jsonl");
    let gate = Gate::new(load("ntranch", &[]), log.clone());
    let secret = "ZXQW-secret-marker-9182";
    let text = format!("Ondine {secret} walks in.");
    let frame = json!({
        "jsonrpc": "2.0", "id": 5, "method": "tools/call",
        "params": {
            "name": "pratique_check_text",
            "arguments": { "text": text, "lane": "ntranch", "kind": "strobe" }
        }
    });
    let responses = run_mcp(&gate, &format!("{frame}\n"));
    assert_eq!(responses[0]["result"]["isError"], false);
    let log_text = std::fs::read_to_string(&log).unwrap();
    assert!(log_text.contains(&sha256_hex(text.as_bytes())));
    assert!(log_text.contains("\"pack_id\":\"ntranch\""));
    assert!(log_text.contains("\"check_id\":\"cast_law\""));
    assert!(
        !log_text.contains(secret),
        "raw subject must never be logged"
    );
    assert!(
        !log_text.contains("walks in"),
        "raw subject must never be logged"
    );
}

#[test]
fn adversarial_enforce_mode_flip_changes_overall_verdict() {
    let text = "Bianca waves from the wings.";
    let audit_pack = load("ntranch", &[]);
    let audit_decision = decide(&audit_pack, &subject(text, "ntranch", "strobe")).unwrap();
    assert_eq!(audit_decision.overall, Verdict::Allow);
    assert!(check(&audit_decision, "cast_law").would_deny);

    let enforce_pack = load("ntranch", &[("cast_law", Mode::Enforce)]);
    let enforce_decision = decide(&enforce_pack, &subject(text, "ntranch", "strobe")).unwrap();
    assert_eq!(enforce_decision.overall, Verdict::Deny);
    assert_eq!(check(&enforce_decision, "cast_law").verdict, Verdict::Deny);
    assert_eq!(check(&enforce_decision, "cast_law").mode, Mode::Enforce);
}

#[test]
fn adversarial_pack_isolation_ntranch_ignores_clean_room() {
    let pack = load("ntranch", &[]);
    let decision = decide(
        &pack,
        &subject(
            "A clean room reimplementation, cleanroom style.",
            "ntranch",
            "generic",
        ),
    )
    .unwrap();
    assert_eq!(decision.overall, Verdict::Allow);
    assert!(decision.checks.iter().all(|verdict| !verdict.would_deny));
    assert!(
        decision
            .checks
            .iter()
            .all(|verdict| verdict.check_id != "terminology"),
        "the ntranch pack has no terminology check"
    );
}

#[test]
fn adversarial_pack_isolation_qompass_ignores_cast_law_and_blocklist() {
    let pack = load("qompass", &[]);
    let decision = decide(
        &pack,
        &subject(
            "Ondine and the teen cast rehearsed.",
            "qompass",
            "estate-docs",
        ),
    )
    .unwrap();
    assert_eq!(decision.overall, Verdict::Allow);
    assert!(decision.checks.iter().all(|verdict| !verdict.would_deny));
    assert!(
        decision
            .checks
            .iter()
            .all(|verdict| verdict.check_id != "cast_law"),
        "the qompass pack has no cast law check"
    );
    assert!(
        decision
            .checks
            .iter()
            .all(|verdict| verdict.check_id != "blocklist"),
        "the qompass pack has no blocklist check"
    );
}

#[test]
fn adversarial_missing_or_empty_pack_data_is_startup_error() {
    let missing = load_pack(
        std::path::Path::new("/nonexistent/pratique-pack"),
        &std::collections::BTreeMap::new(),
    );
    assert!(missing.is_err(), "a missing pack must never load silently");

    let dir = temp_dir("emptypack");
    std::fs::write(
        dir.join("pack.json"),
        json!({
            "pack_id": "broken",
            "lane": "qompass",
            "version": "0",
            "checks": [{
                "id": "terminology",
                "type": "term_list",
                "terms_file": "terms.json",
                "applies_to": { "lanes": ["qompass"], "kinds": ["*"] }
            }]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("terms.json"), "[]").unwrap();
    let empty = load_pack(&dir, &std::collections::BTreeMap::new());
    assert!(empty.is_err(), "an empty ruleset must never load silently");
}
