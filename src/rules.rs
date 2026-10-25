//! Rule packs: loading and validation.
//!
//! A pack is a directory holding `pack.json` plus the data files it names.
//! Loading is fail-closed: a missing or malformed pack, a missing data
//! file, or a rule entry that normalizes to nothing is a startup error.
//! A pack never loads partially and two packs never merge.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::matching::Phrase;

/// Kind of check a pack entry wires up. New kinds are new code; new packs
/// are new data. S1 ships exactly these three kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckKind {
    /// Deny when a denied-cast name appears in an applicable subject.
    CastLaw,
    /// Deny when an owner-name phrase appears in an applicable subject.
    NameRule,
    /// Deny when a listed term appears in an applicable subject.
    TermList,
}

impl CheckKind {
    /// Machine-readable reason code emitted when this kind finds a match.
    #[must_use]
    pub fn reason_code(self) -> &'static str {
        match self {
            CheckKind::CastLaw => "CAST_LAW_DENIED_NAME",
            CheckKind::NameRule => "NAME_RULE_OWNER_NAME",
            CheckKind::TermList => "TERM_LIST_DENIED_TERM",
        }
    }

    /// Whether this kind compares tokens under the plural fold.
    #[must_use]
    pub fn folds_plural(self) -> bool {
        matches!(self, CheckKind::TermList)
    }
}

/// Per-check gate mode. The flip mechanism is configuration only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Findings are reported with `would_deny`, overall verdict stays allow.
    #[default]
    Audit,
    /// Findings deny the subject.
    Enforce,
}

impl Mode {
    /// Parse the config spelling (`audit` / `enforce`).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "audit" => Some(Mode::Audit),
            "enforce" => Some(Mode::Enforce),
            _ => None,
        }
    }

    /// The config spelling of this mode.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Audit => "audit",
            Mode::Enforce => "enforce",
        }
    }
}

/// One check as loaded: wiring plus its rule phrases.
#[derive(Debug, Clone)]
pub struct LoadedCheck {
    /// Check identifier as reported in verdicts (e.g. `cast_law`).
    pub id: String,
    /// The implementation this check runs.
    pub kind: CheckKind,
    /// Disabled checks are listed in status but never evaluated.
    pub enabled: bool,
    /// Effective mode after config overrides.
    pub mode: Mode,
    /// Subject lanes this check applies to (`"*"` matches every lane).
    pub applies_lanes: Vec<String>,
    /// Subject kinds this check applies to (`"*"` matches every kind).
    pub applies_kinds: Vec<String>,
    /// Names that are legitimate in scope (cast law: the pack's own cast).
    /// Informational for the verdict contract; never denied by this check.
    pub allowed_phrases: Vec<Phrase>,
    /// Phrases whose presence is a finding.
    pub denied_phrases: Vec<Phrase>,
}

/// Provenance of one loaded rule data file.
#[derive(Debug, Clone)]
pub struct RuleSource {
    /// File name inside the pack directory.
    pub file: String,
    /// SHA-256 of the file bytes, lowercase hex.
    pub sha256: String,
    /// Number of rule entries the file carried.
    pub entries: usize,
}

/// A fully loaded, validated rule pack.
#[derive(Debug, Clone)]
pub struct LoadedPack {
    /// Pack identifier stamped into every verdict and audit record.
    pub pack_id: String,
    /// Lane this pack serves.
    pub lane: String,
    /// Pack format/data version string from `pack.json`.
    pub version: String,
    /// Provenance note from `pack.json` (may be empty).
    pub provenance: String,
    /// Directory the pack was loaded from.
    pub pack_dir: PathBuf,
    /// Audit log path as named in `pack.json` (resolved by config layer).
    pub audit_log_name: Option<String>,
    /// All checks, enabled and disabled, in pack order.
    pub checks: Vec<LoadedCheck>,
    /// Every rule data file loaded, with hashes.
    pub sources: Vec<RuleSource>,
}

/// Why a pack could not be loaded. Every variant is a startup error.
#[derive(Debug)]
pub enum LoadError {
    /// A file could not be read.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// A file's contents were malformed or failed validation.
    Invalid { path: PathBuf, message: String },
    /// A config override named a check the pack does not define.
    UnknownCheckOverride { check_id: String },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Io { path, source } => {
                write!(f, "cannot read {}: {source}", path.display())
            }
            LoadError::Invalid { path, message } => {
                write!(f, "invalid pack data in {}: {message}", path.display())
            }
            LoadError::UnknownCheckOverride { check_id } => {
                write!(f, "config overrides unknown check id: {check_id}")
            }
        }
    }
}

impl std::error::Error for LoadError {}

#[derive(Debug, Deserialize)]
struct PackFile {
    pack_id: String,
    lane: String,
    version: String,
    #[serde(default)]
    provenance: String,
    #[serde(default)]
    audit_log: Option<String>,
    checks: Vec<CheckFile>,
}

#[derive(Debug, Deserialize)]
struct CheckFile {
    id: String,
    #[serde(rename = "type")]
    check_type: String,
    #[serde(default = "default_enabled")]
    enabled: bool,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    applies_to: AppliesFile,
    #[serde(default)]
    allowed_names_file: Option<String>,
    #[serde(default)]
    denied_names_file: Option<String>,
    #[serde(default)]
    tokens_file: Option<String>,
    #[serde(default)]
    terms_file: Option<String>,
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Default, Deserialize)]
struct AppliesFile {
    #[serde(default)]
    lanes: Vec<String>,
    #[serde(default)]
    kinds: Vec<String>,
}

/// SHA-256 of raw bytes as lowercase hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn read_file(path: &Path) -> Result<Vec<u8>, LoadError> {
    std::fs::read(path).map_err(|source| LoadError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn invalid(path: &Path, message: impl Into<String>) -> LoadError {
    LoadError::Invalid {
        path: path.to_path_buf(),
        message: message.into(),
    }
}

/// Load one rule data file: a JSON array of non-empty strings, each of
/// which must normalize to at least one token.
fn load_phrases(
    pack_dir: &Path,
    file_name: &str,
    sources: &mut Vec<RuleSource>,
) -> Result<Vec<Phrase>, LoadError> {
    let path = pack_dir.join(file_name);
    let bytes = read_file(&path)?;
    let sha256 = sha256_hex(&bytes);
    let entries: Vec<String> = serde_json::from_slice(&bytes)
        .map_err(|err| invalid(&path, format!("not a JSON string array: {err}")))?;
    if entries.is_empty() {
        return Err(invalid(&path, "rule file is empty; refusing empty ruleset"));
    }
    let mut phrases = Vec::with_capacity(entries.len());
    for entry in &entries {
        let phrase = Phrase::new(entry).ok_or_else(|| {
            invalid(
                &path,
                format!("rule entry normalizes to nothing: {entry:?}"),
            )
        })?;
        phrases.push(phrase);
    }
    sources.push(RuleSource {
        file: file_name.to_string(),
        sha256,
        entries: entries.len(),
    });
    Ok(phrases)
}

fn required_file(
    check: &CheckFile,
    field: Option<&String>,
    name: &str,
) -> Result<String, LoadError> {
    field.cloned().ok_or_else(|| LoadError::Invalid {
        path: PathBuf::from("pack.json"),
        message: format!("check {} is missing required field {name}", check.id),
    })
}

/// Load and validate the single pack in `pack_dir`, then apply per-check
/// mode overrides from configuration.
///
/// # Errors
/// Returns [`LoadError`] for any missing, malformed, or empty rule data,
/// and for overrides naming unknown check ids.
pub fn load_pack(
    pack_dir: &Path,
    mode_overrides: &BTreeMap<String, Mode>,
) -> Result<LoadedPack, LoadError> {
    let manifest_path = pack_dir.join("pack.json");
    let manifest_bytes = read_file(&manifest_path)?;
    let manifest: PackFile = serde_json::from_slice(&manifest_bytes)
        .map_err(|err| invalid(&manifest_path, format!("malformed pack.json: {err}")))?;
    if manifest.pack_id.is_empty() || manifest.lane.is_empty() {
        return Err(invalid(
            &manifest_path,
            "pack_id and lane must be non-empty",
        ));
    }
    if manifest.checks.is_empty() {
        return Err(invalid(&manifest_path, "pack defines no checks"));
    }

    let mut sources = Vec::new();
    let mut checks = Vec::with_capacity(manifest.checks.len());
    for check in &manifest.checks {
        if checks
            .iter()
            .any(|loaded: &LoadedCheck| loaded.id == check.id)
        {
            return Err(invalid(
                &manifest_path,
                format!("duplicate check id: {}", check.id),
            ));
        }
        let kind = match check.check_type.as_str() {
            "cast_law" => CheckKind::CastLaw,
            "name_rule" => CheckKind::NameRule,
            "term_list" => CheckKind::TermList,
            other => {
                return Err(invalid(
                    &manifest_path,
                    format!("check {} has unknown type {other}", check.id),
                ));
            }
        };
        let mode = match &check.mode {
            None => Mode::Audit,
            Some(raw) => Mode::parse(raw).ok_or_else(|| {
                invalid(
                    &manifest_path,
                    format!("check {} has bad mode {raw}", check.id),
                )
            })?,
        };
        let (allowed_phrases, denied_phrases) = match kind {
            CheckKind::CastLaw => {
                let allowed = required_file(
                    check,
                    check.allowed_names_file.as_ref(),
                    "allowed_names_file",
                )?;
                let denied =
                    required_file(check, check.denied_names_file.as_ref(), "denied_names_file")?;
                (
                    load_phrases(pack_dir, &allowed, &mut sources)?,
                    load_phrases(pack_dir, &denied, &mut sources)?,
                )
            }
            CheckKind::NameRule => {
                let tokens = required_file(check, check.tokens_file.as_ref(), "tokens_file")?;
                (Vec::new(), load_phrases(pack_dir, &tokens, &mut sources)?)
            }
            CheckKind::TermList => {
                let terms = required_file(check, check.terms_file.as_ref(), "terms_file")?;
                (Vec::new(), load_phrases(pack_dir, &terms, &mut sources)?)
            }
        };
        checks.push(LoadedCheck {
            id: check.id.clone(),
            kind,
            enabled: check.enabled,
            mode,
            applies_lanes: check.applies_to.lanes.clone(),
            applies_kinds: check.applies_to.kinds.clone(),
            allowed_phrases,
            denied_phrases,
        });
    }

    for (check_id, mode) in mode_overrides {
        let target = checks
            .iter_mut()
            .find(|loaded| &loaded.id == check_id)
            .ok_or_else(|| LoadError::UnknownCheckOverride {
                check_id: check_id.clone(),
            })?;
        target.mode = *mode;
    }

    Ok(LoadedPack {
        pack_id: manifest.pack_id,
        lane: manifest.lane,
        version: manifest.version,
        provenance: manifest.provenance,
        pack_dir: pack_dir.to_path_buf(),
        audit_log_name: manifest.audit_log,
        checks,
        sources,
    })
}
