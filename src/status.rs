//! Gate status: the pack identity, check wiring, and rule provenance a
//! consumer (or the Owner) needs to know which gate they are talking to.

use std::path::Path;

use serde_json::{Value, json};

use crate::rules::LoadedPack;

/// Build the `pratique_gate_status` payload for a loaded pack.
#[must_use]
pub fn gate_status(pack: &LoadedPack, audit_log: &Path) -> Value {
    let checks: Vec<Value> = pack
        .checks
        .iter()
        .map(|check| {
            json!({
                "id": check.id,
                "type": match check.kind {
                    crate::rules::CheckKind::CastLaw => "cast_law",
                    crate::rules::CheckKind::NameRule => "name_rule",
                    crate::rules::CheckKind::TermList => "term_list",
                },
                "enabled": check.enabled,
                "mode": check.mode.as_str(),
                "applies_to": {
                    "lanes": check.applies_lanes,
                    "kinds": check.applies_kinds,
                },
                "denied_terms": check.denied_phrases.len(),
                "allowed_terms": check.allowed_phrases.len(),
            })
        })
        .collect();
    let sources: Vec<Value> = pack
        .sources
        .iter()
        .map(|source| {
            json!({
                "file": source.file,
                "sha256": source.sha256,
                "entries": source.entries,
            })
        })
        .collect();
    json!({
        "pack_id": pack.pack_id,
        "lane": pack.lane,
        "pack_version": pack.version,
        "pack_dir": pack.pack_dir.display().to_string(),
        "audit_log": audit_log.display().to_string(),
        "checks": checks,
        "rules": {
            "provenance": pack.provenance,
            "sources": sources,
        },
    })
}
