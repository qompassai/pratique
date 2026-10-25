//! Adversarial tests: evasions, hostile inputs, and isolation proofs.
//! The adversary controls the subject text and the wire, never the pack.

#[allow(dead_code)]
mod common;

use std::io::Cursor;

use pratique::core::{AssetSubject, Subject, Verdict, decide, decide_asset, decide_upload};
use pratique::mcp::{Gate, serve};
use pratique::rules::{Mode, load_pack, sha256_hex};
use serde_json::{Value, json};

use common::{asset, check, load, subject, temp_dir};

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
        Verdict::Deny,
        "shipped pack enforces since the Owner ruling of 2026-10-25"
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
    // The shipped ntranch pack enforces since the Owner ruling of
    // 2026-10-25; the flip mechanism is exercised in the audit direction.
    let text = "Bianca waves from the wings.";
    let enforce_pack = load("ntranch", &[]);
    let enforce_decision = decide(&enforce_pack, &subject(text, "ntranch", "strobe")).unwrap();
    assert_eq!(enforce_decision.overall, Verdict::Deny);
    assert_eq!(check(&enforce_decision, "cast_law").verdict, Verdict::Deny);
    assert_eq!(check(&enforce_decision, "cast_law").mode, Mode::Enforce);

    let audit_pack = load("ntranch", &[("cast_law", Mode::Audit)]);
    let audit_decision = decide(&audit_pack, &subject(text, "ntranch", "strobe")).unwrap();
    assert_eq!(audit_decision.overall, Verdict::Allow);
    assert!(check(&audit_decision, "cast_law").would_deny);
    assert_eq!(check(&audit_decision, "cast_law").mode, Mode::Audit);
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

#[test]
fn adversarial_stamp_missing_is_a_finding() {
    let pack = load("ntranch", &[]);
    let decision = decide_asset(&pack, &asset("ntranch", None, None, &[], None)).unwrap();
    let stamp = check(&decision, "lane_stamp");
    assert!(stamp.applicable);
    assert!(stamp.would_deny);
    assert_eq!(stamp.reason_codes, vec!["LANE_STAMP_MISSING".to_string()]);
    assert_eq!(
        decision.overall,
        Verdict::Deny,
        "shipped pack enforces since the Owner ruling of 2026-10-25"
    );
}

#[test]
fn adversarial_stamp_malformed_variants_are_findings() {
    let pack = load("ntranch", &[]);
    for bad in [
        "",
        "ntranch",
        "ntranch/",
        "/atelier",
        "ntranch/atelier/extra",
        "nt ranch/atelier",
        "ntranch/at elier",
    ] {
        let decision = decide_asset(&pack, &asset("ntranch", Some(bad), None, &[], None)).unwrap();
        let stamp = check(&decision, "lane_stamp");
        assert!(stamp.would_deny, "stamp {bad:?} must be a finding");
        assert_eq!(
            stamp.reason_codes,
            vec!["LANE_STAMP_MALFORMED".to_string()],
            "stamp {bad:?}"
        );
    }
}

#[test]
fn adversarial_stamp_lane_mismatch_is_a_finding() {
    // A perfectly well-formed stamp for the *other* lane is not valid
    // here: the stamp must be consistent with this pack's lane.
    let pack = load("ntranch", &[]);
    let decision = decide_asset(
        &pack,
        &asset("ntranch", Some("qompass/atelier"), None, &[], None),
    )
    .unwrap();
    let stamp = check(&decision, "lane_stamp");
    assert!(stamp.would_deny);
    assert_eq!(
        stamp.reason_codes,
        vec!["LANE_STAMP_LANE_MISMATCH".to_string()]
    );
}

#[test]
fn adversarial_stamp_profile_unknown_is_a_finding() {
    let pack = load("ntranch", &[]);
    let decision = decide_asset(
        &pack,
        &asset("ntranch", Some("ntranch/stranger"), None, &[], None),
    )
    .unwrap();
    let stamp = check(&decision, "lane_stamp");
    assert!(stamp.would_deny);
    assert_eq!(
        stamp.reason_codes,
        vec!["LANE_STAMP_PROFILE_UNKNOWN".to_string()]
    );
}

#[test]
fn adversarial_two_model_third_model_is_a_finding() {
    // The two-model rule's core case: a registration referencing a
    // third model beyond chibi base + the one adult model.
    let pack = load("ntranch", &[]);
    let decision = decide_asset(
        &pack,
        &asset(
            "ntranch",
            Some("ntranch/atelier"),
            Some("Vivienne"),
            &["vivienne-chibi", "vivienne-alt", "vivienne-mature"],
            None,
        ),
    )
    .unwrap();
    let two_model = check(&decision, "two_model");
    assert!(two_model.would_deny);
    assert_eq!(
        two_model.reason_codes,
        vec!["TWO_MODEL_UNKNOWN_MODEL".to_string()]
    );
    assert_eq!(two_model.matched_terms, vec!["vivienne-alt".to_string()]);
}

#[test]
fn adversarial_two_model_missing_canonical_is_a_finding() {
    let pack = load("ntranch", &[]);
    let partial = decide_asset(
        &pack,
        &asset(
            "ntranch",
            Some("ntranch/atelier"),
            Some("Vivienne"),
            &["vivienne-chibi"],
            None,
        ),
    )
    .unwrap();
    let two_model = check(&partial, "two_model");
    assert!(two_model.would_deny);
    assert_eq!(
        two_model.reason_codes,
        vec!["TWO_MODEL_MISSING_MODEL".to_string()]
    );
    assert_eq!(two_model.matched_terms, vec!["vivienne-mature".to_string()]);

    let empty = decide_asset(
        &pack,
        &asset(
            "ntranch",
            Some("ntranch/atelier"),
            Some("Vivienne"),
            &[],
            None,
        ),
    )
    .unwrap();
    let two_model = check(&empty, "two_model");
    assert!(two_model.would_deny);
    assert_eq!(
        two_model.matched_terms,
        vec!["vivienne-chibi".to_string(), "vivienne-mature".to_string()]
    );
}

#[test]
fn adversarial_two_model_unknown_character_is_a_finding() {
    // A Light Show name resolves against nothing in the Strobe pack:
    // the character table is keyed to Strobe names only.
    let pack = load("ntranch", &[]);
    let decision = decide_asset(
        &pack,
        &asset(
            "ntranch",
            Some("ntranch/atelier"),
            Some("Bianca"),
            &["bianca-chibi", "bianca-mature"],
            None,
        ),
    )
    .unwrap();
    let two_model = check(&decision, "two_model");
    assert!(two_model.would_deny);
    assert_eq!(
        two_model.reason_codes,
        vec!["TWO_MODEL_UNKNOWN_CHARACTER".to_string()]
    );
}

#[test]
fn adversarial_two_model_spelling_variants_still_resolve() {
    // Case/punctuation respellings neither evade the rule nor false-fire
    // it: identifiers compare by identity key.
    let pack = load("ntranch", &[]);
    let decision = decide_asset(
        &pack,
        &asset(
            "ntranch",
            Some("ntranch/atelier"),
            Some("VIVIENNE"),
            &["Vivienne-Chibi", "VIVIENNE MATURE"],
            None,
        ),
    )
    .unwrap();
    assert!(!check(&decision, "two_model").would_deny);
}

#[test]
fn adversarial_upload_family_missing_or_unknown_is_a_finding() {
    let pack = load("ntranch", &[]);
    let missing = decide_upload(
        &pack,
        &asset("ntranch", Some("ntranch/atelier"), None, &[], None),
    )
    .unwrap();
    let license = check(&missing, "license_record");
    assert!(license.would_deny);
    assert_eq!(
        license.reason_codes,
        vec!["LICENSE_FAMILY_MISSING".to_string()]
    );

    let unknown = decide_upload(
        &pack,
        &asset(
            "ntranch",
            Some("ntranch/atelier"),
            None,
            &[],
            Some("some-unrecorded-model"),
        ),
    )
    .unwrap();
    let license = check(&unknown, "license_record");
    assert!(license.would_deny);
    assert_eq!(
        license.reason_codes,
        vec!["LICENSE_RECORD_MISSING".to_string()]
    );
    assert_eq!(
        license.matched_terms,
        vec!["some-unrecorded-model".to_string()]
    );
}

#[test]
fn adversarial_upload_undetermined_or_blocked_family_is_not_clear() {
    let pack = load("ntranch", &[]);
    for (family, status) in [
        ("illustrious", "undetermined"),
        ("pony-diffusion-v6-xl", "blocked"),
    ] {
        let decision = decide_upload(
            &pack,
            &asset("ntranch", Some("ntranch/atelier"), None, &[], Some(family)),
        )
        .unwrap();
        let license = check(&decision, "license_record");
        assert!(license.would_deny, "{family} must not pass the upload gate");
        assert_eq!(license.reason_codes, vec!["LICENSE_NOT_CLEAR".to_string()]);
        assert!(license.matched_terms.contains(&status.to_string()));
    }
}

#[test]
fn adversarial_upload_gate_reports_every_finding() {
    // An unstamped upload of an undetermined family surfaces both
    // findings at once; nothing is silently passed over.
    let pack = load("ntranch", &[]);
    let decision = decide_upload(
        &pack,
        &asset("ntranch", None, None, &[], Some("illustrious")),
    )
    .unwrap();
    assert!(check(&decision, "lane_stamp").would_deny);
    assert!(check(&decision, "license_record").would_deny);
}

#[test]
fn adversarial_enforce_flip_on_asset_checks_denies() {
    let enforce_pack = load(
        "ntranch",
        &[
            ("lane_stamp", Mode::Enforce),
            ("license_record", Mode::Enforce),
        ],
    );
    let unstamped = decide_upload(
        &enforce_pack,
        &asset("ntranch", None, None, &[], Some("wan-lightx2v")),
    )
    .unwrap();
    assert_eq!(check(&unstamped, "lane_stamp").verdict, Verdict::Deny);
    assert_eq!(unstamped.overall, Verdict::Deny);

    let unclear = decide_upload(
        &enforce_pack,
        &asset(
            "ntranch",
            Some("ntranch/atelier"),
            None,
            &[],
            Some("illustrious"),
        ),
    )
    .unwrap();
    assert_eq!(check(&unclear, "license_record").verdict, Verdict::Deny);
    assert_eq!(unclear.overall, Verdict::Deny);
}

#[test]
fn adversarial_cli_check_upload_enforce_deny_exits_3() {
    use std::io::Write;
    let dir = temp_dir("upload-cli");
    let config = dir.join("config.json");
    std::fs::write(&config, r#"{"modes":{"license_record":"enforce"}}"#).unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_pratique"))
        .arg("--pack")
        .arg(common::manifest_dir().join("packs").join("ntranch"))
        .arg("--config")
        .arg(&config)
        .arg("check-upload")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(br#"{"lane":"ntranch","stamp":"ntranch/atelier","family":"illustrious"}"#)
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(3));
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(payload["overall"], "deny");
}

#[test]
fn adversarial_asset_audit_log_contains_hash_never_raw_metadata() {
    let log = temp_dir("asset-audit").join("audit.jsonl");
    let gate = Gate::new(load("ntranch", &[]), log.clone());
    let secret = "ZXQW-secret-model-9182";
    let frame = json!({
        "jsonrpc": "2.0", "id": 6, "method": "tools/call",
        "params": {
            "name": "pratique_check_asset",
            "arguments": {
                "lane": "ntranch",
                "stamp": "ntranch/atelier",
                "character": "Vivienne",
                "models": ["vivienne-chibi", "vivienne-mature", secret]
            }
        }
    });
    let responses = run_mcp(&gate, &format!("{frame}\n"));
    assert_eq!(responses[0]["result"]["isError"], false);
    let subject = asset(
        "ntranch",
        Some("ntranch/atelier"),
        Some("Vivienne"),
        &["vivienne-chibi", "vivienne-mature", secret],
        None,
    );
    let log_text = std::fs::read_to_string(&log).unwrap();
    assert!(log_text.contains(&subject.audit_hash()));
    assert!(log_text.contains("\"check_id\":\"two_model\""));
    assert!(
        !log_text.contains(secret),
        "raw asset metadata must never be logged"
    );
    assert!(
        !log_text.contains("Vivienne"),
        "raw asset metadata must never be logged"
    );
}

#[test]
fn adversarial_asset_subject_oversize_is_explicit_error() {
    let huge = vec!["x".repeat(pratique::core::SUBJECT_BYTES_MAX)];
    let built = AssetSubject::new("ntranch".to_string(), None, None, huge.clone(), None);
    assert!(built.is_err(), "constructor must reject oversize subjects");
    let pack = load("ntranch", &[]);
    let manual = AssetSubject {
        lane: "ntranch".to_string(),
        stamp: None,
        character: None,
        models: huge,
        family: None,
    };
    assert!(
        decide_upload(&pack, &manual).is_err(),
        "decide_upload must reject oversize subjects"
    );
}

#[test]
fn adversarial_malformed_asset_pack_data_is_startup_error() {
    let modes = std::collections::BTreeMap::new();
    // Duplicate model id inside one character's canonical set.
    let dir = temp_dir("badmodels");
    std::fs::write(
        dir.join("pack.json"),
        json!({
            "pack_id": "broken", "lane": "ntranch", "version": "0",
            "checks": [{
                "id": "two_model", "type": "two_model",
                "models_file": "models.json",
                "applies_to": { "lanes": ["ntranch"], "kinds": ["asset"] }
            }]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join("models.json"),
        r#"{"Vivienne":["vivienne-chibi","Vivienne Chibi"]}"#,
    )
    .unwrap();
    assert!(load_pack(&dir, &modes).is_err());

    // Unknown license status spelling.
    let dir = temp_dir("badlicense");
    std::fs::write(
        dir.join("pack.json"),
        json!({
            "pack_id": "broken", "lane": "ntranch", "version": "0",
            "checks": [{
                "id": "license_record", "type": "license_record",
                "licenses_file": "licenses.json",
                "applies_to": { "lanes": ["ntranch"], "kinds": ["upload"] }
            }]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.join("licenses.json"),
        r#"[{"family":"fam","status":"probably-fine"}]"#,
    )
    .unwrap();
    assert!(load_pack(&dir, &modes).is_err());

    // Empty profiles file.
    let dir = temp_dir("badprofiles");
    std::fs::write(
        dir.join("pack.json"),
        json!({
            "pack_id": "broken", "lane": "ntranch", "version": "0",
            "checks": [{
                "id": "lane_stamp", "type": "lane_stamp",
                "profiles_file": "profiles.json",
                "applies_to": { "lanes": ["ntranch"], "kinds": ["asset"] }
            }]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("profiles.json"), "[]").unwrap();
    assert!(load_pack(&dir, &modes).is_err());
}

#[test]
fn adversarial_mcp_check_asset_bad_arguments_error_and_server_survives() {
    let gate = Gate::new(
        load("ntranch", &[]),
        temp_dir("badasset").join("audit.jsonl"),
    );
    let bad_purpose = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {
            "name": "pratique_check_asset",
            "arguments": { "lane": "ntranch", "purpose": "sideways" }
        }
    });
    let bad_models = json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {
            "name": "pratique_check_asset",
            "arguments": { "lane": "ntranch", "models": "not-an-array" }
        }
    });
    let ping = json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" });
    let responses = run_mcp(&gate, &format!("{bad_purpose}\n{bad_models}\n{ping}\n"));
    assert_eq!(responses.len(), 3);
    assert_eq!(responses[0]["result"]["isError"], true);
    assert_eq!(responses[1]["result"]["isError"], true);
    assert_eq!(responses[2]["result"], json!({}));
}

#[test]
fn adversarial_pack_isolation_qompass_ignores_asset_rules() {
    // Even maximally suspicious asset metadata means nothing to a pack
    // that declares no asset checks.
    let pack = load("qompass", &[]);
    let decision = decide_upload(
        &pack,
        &asset(
            "qompass",
            Some("qompass/whatever"),
            Some("Nobody"),
            &["third", "models", "galore"],
            Some("illustrious"),
        ),
    )
    .unwrap();
    assert!(decision.checks.is_empty());
    assert_eq!(decision.overall, Verdict::Allow);
}
