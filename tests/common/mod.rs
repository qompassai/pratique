//! Shared helpers for the pratique integration tests.

use std::collections::BTreeMap;
use std::path::PathBuf;

use pratique::core::{AssetSubject, CheckVerdict, GateDecision, Subject};
use pratique::rules::{LoadedPack, Mode, load_pack};

/// The crate root (packs live under it).
pub fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Load one shipped pack by directory name, optionally with mode overrides.
pub fn load(pack: &str, overrides: &[(&str, Mode)]) -> LoadedPack {
    let modes: BTreeMap<String, Mode> = overrides
        .iter()
        .map(|(id, mode)| ((*id).to_string(), *mode))
        .collect();
    load_pack(&manifest_dir().join("packs").join(pack), &modes)
        .unwrap_or_else(|err| panic!("pack {pack} must load: {err}"))
}

/// Build a bounded subject.
pub fn subject(text: &str, lane: &str, kind: &str) -> Subject {
    Subject::new(text.to_string(), lane.to_string(), kind.to_string())
        .unwrap_or_else(|err| panic!("subject must build: {err}"))
}

/// Build a bounded asset subject from string slices.
pub fn asset(
    lane: &str,
    stamp: Option<&str>,
    character: Option<&str>,
    models: &[&str],
    family: Option<&str>,
) -> AssetSubject {
    AssetSubject::new(
        lane.to_string(),
        stamp.map(str::to_string),
        character.map(str::to_string),
        models.iter().map(|model| (*model).to_string()).collect(),
        family.map(str::to_string),
    )
    .unwrap_or_else(|err| panic!("asset subject must build: {err}"))
}

/// Find one check's verdict by id.
pub fn check<'a>(decision: &'a GateDecision, check_id: &str) -> &'a CheckVerdict {
    decision
        .checks
        .iter()
        .find(|verdict| verdict.check_id == check_id)
        .unwrap_or_else(|| panic!("decision must contain check {check_id}"))
}

/// A unique writable temp directory for audit-log tests.
pub fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pratique-test-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap_or_else(|err| panic!("temp dir: {err}"));
    dir
}
