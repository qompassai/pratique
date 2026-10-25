//! The pure decision core. `decide` performs no I/O, reads no clock, and
//! holds no state: the same pack and subject always yield the same verdict.

use std::fmt;

use serde::Serialize;

use crate::matching::{joined_key, normalize, phrase_matches, tokenize};
use crate::rules::{CheckKind, LicenseStatus, LoadedCheck, LoadedPack, Mode, sha256_hex};

/// Hard bound on subject size. Larger subjects are an explicit error,
/// never a silent truncation.
pub const SUBJECT_BYTES_MAX: usize = 1_048_576;

/// Reason code emitted when a check applies and finds nothing.
pub const REASON_OK: &str = "OK";

/// Lane-stamp: the asset carries no stamp at all.
pub const REASON_LANE_STAMP_MISSING: &str = "LANE_STAMP_MISSING";
/// Lane-stamp: the stamp is not of the form `<lane>/<profile>`.
pub const REASON_LANE_STAMP_MALFORMED: &str = "LANE_STAMP_MALFORMED";
/// Lane-stamp: the stamp's lane segment is not the pack's lane.
pub const REASON_LANE_STAMP_LANE_MISMATCH: &str = "LANE_STAMP_LANE_MISMATCH";
/// Lane-stamp: the stamp's profile is not one the pack declares.
pub const REASON_LANE_STAMP_PROFILE_UNKNOWN: &str = "LANE_STAMP_PROFILE_UNKNOWN";
/// Two-model: the named character is not in the pack's character table.
pub const REASON_TWO_MODEL_UNKNOWN_CHARACTER: &str = "TWO_MODEL_UNKNOWN_CHARACTER";
/// Two-model: a referenced model is not in the character's canonical set.
pub const REASON_TWO_MODEL_UNKNOWN_MODEL: &str = "TWO_MODEL_UNKNOWN_MODEL";
/// Two-model: a canonical model is not referenced.
pub const REASON_TWO_MODEL_MISSING_MODEL: &str = "TWO_MODEL_MISSING_MODEL";
/// License: the upload names no model/dataset family.
pub const REASON_LICENSE_FAMILY_MISSING: &str = "LICENSE_FAMILY_MISSING";
/// License: no determination for the family is on record in the pack.
pub const REASON_LICENSE_RECORD_MISSING: &str = "LICENSE_RECORD_MISSING";
/// License: the recorded determination is not `clear`.
pub const REASON_LICENSE_NOT_CLEAR: &str = "LICENSE_NOT_CLEAR";

/// A text subject presented to the gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    /// Raw subject text (bounded by [`SUBJECT_BYTES_MAX`]).
    pub text: String,
    /// Subject lane tag (e.g. `ntranch`, `qompass`).
    pub lane: String,
    /// Subject kind tag (e.g. `strobe`, `generic`, `estate-docs`).
    pub kind: String,
}

impl Subject {
    /// Build a subject, enforcing the size bound.
    ///
    /// # Errors
    /// Returns [`DecideError::SubjectTooLarge`] over [`SUBJECT_BYTES_MAX`].
    pub fn new(text: String, lane: String, kind: String) -> Result<Self, DecideError> {
        if text.len() > SUBJECT_BYTES_MAX {
            return Err(DecideError::SubjectTooLarge {
                bytes: text.len(),
                max: SUBJECT_BYTES_MAX,
            });
        }
        Ok(Self { text, lane, kind })
    }
}

/// An asset subject presented to the gate (S2/S3): structured metadata
/// about one asset, not prose. The same fields serve registration
/// ([`decide_asset`]) and the upload gate ([`decide_upload`]); which
/// checks run is decided by the pack's `applies_to` scopes, exactly as
/// for text subjects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AssetSubject {
    /// Subject lane tag (e.g. `ntranch`, `qompass`).
    pub lane: String,
    /// The lane/profile stamp the asset carries, spelled as carried
    /// (expected form: `<lane>/<profile>`). `None` = unstamped.
    pub stamp: Option<String>,
    /// Character the asset names, if any. `None` = the two-model rule
    /// has nothing to bind to and does not apply.
    pub character: Option<String>,
    /// Model identifiers the asset references.
    pub models: Vec<String>,
    /// Model/dataset family the asset derives from (upload gate).
    /// `None` = no family claimed.
    pub family: Option<String>,
}

impl AssetSubject {
    /// Build an asset subject, enforcing the size bound over its
    /// canonical serialization (the same bytes the audit hash covers).
    ///
    /// # Errors
    /// Returns [`DecideError::SubjectTooLarge`] over [`SUBJECT_BYTES_MAX`].
    pub fn new(
        lane: String,
        stamp: Option<String>,
        character: Option<String>,
        models: Vec<String>,
        family: Option<String>,
    ) -> Result<Self, DecideError> {
        let subject = Self {
            lane,
            stamp,
            character,
            models,
            family,
        };
        let bytes = subject.canonical_bytes().len();
        if bytes > SUBJECT_BYTES_MAX {
            return Err(DecideError::SubjectTooLarge {
                bytes,
                max: SUBJECT_BYTES_MAX,
            });
        }
        Ok(subject)
    }

    /// The canonical byte form of this subject: its JSON serialization
    /// in field order. Deterministic for a given subject value.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        // Serialization of plain strings/options/vecs cannot fail.
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// SHA-256 of the canonical bytes — the only form of this subject
    /// the audit log ever stores.
    #[must_use]
    pub fn audit_hash(&self) -> String {
        sha256_hex(&self.canonical_bytes())
    }
}

/// Errors the pure core can return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecideError {
    /// Subject exceeded the size bound.
    SubjectTooLarge {
        /// Actual subject size in bytes.
        bytes: usize,
        /// Configured maximum in bytes.
        max: usize,
    },
}

impl fmt::Display for DecideError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecideError::SubjectTooLarge { bytes, max } => {
                write!(f, "subject is {bytes} bytes, over the {max}-byte bound")
            }
        }
    }
}

impl std::error::Error for DecideError {}

/// Overall or per-check verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// The subject (or check) passes.
    Allow,
    /// The subject (or check) is refused.
    Deny,
}

/// One check's outcome inside a [`GateDecision`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckVerdict {
    /// Check identifier from the pack.
    pub check_id: String,
    /// Whether the check applied to this subject's lane/kind.
    pub applicable: bool,
    /// Effective mode the check ran under.
    pub mode: Mode,
    /// This check's verdict.
    pub verdict: Verdict,
    /// True when the check found a match (it would deny under enforce).
    pub would_deny: bool,
    /// Machine-readable reason codes (`OK` when clean).
    pub reason_codes: Vec<String>,
    /// Rule entries that matched, spelled as written in the pack data.
    pub matched_terms: Vec<String>,
}

impl Serialize for Mode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// The gate's full answer for one subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GateDecision {
    /// Pack that produced this decision.
    pub pack_id: String,
    /// Lane of the pack that produced this decision.
    pub pack_lane: String,
    /// Lane tag of the subject.
    pub subject_lane: String,
    /// Kind tag of the subject.
    pub subject_kind: String,
    /// Deny only when an applicable enforce-mode check found a match.
    pub overall: Verdict,
    /// Per-check outcomes, enabled checks only, in pack order.
    pub checks: Vec<CheckVerdict>,
}

fn scope_matches(scope: &[String], value: &str) -> bool {
    scope.is_empty() || scope.iter().any(|entry| entry == "*" || entry == value)
}

/// The verdict for a check that does not apply to this subject.
fn not_applicable(check: &LoadedCheck) -> CheckVerdict {
    CheckVerdict {
        check_id: check.id.clone(),
        applicable: false,
        mode: check.mode,
        verdict: Verdict::Allow,
        would_deny: false,
        reason_codes: vec![REASON_OK.to_string()],
        matched_terms: Vec::new(),
    }
}

fn evaluate_check(check: &LoadedCheck, subject: &Subject, tokens: &[String]) -> CheckVerdict {
    let applicable = scope_matches(&check.applies_lanes, &subject.lane)
        && scope_matches(&check.applies_kinds, &subject.kind);
    if !applicable {
        return not_applicable(check);
    }
    let fold = check.kind.folds_plural();
    let mut matched_terms: Vec<String> = check
        .denied_phrases
        .iter()
        .filter(|phrase| phrase_matches(tokens, phrase, fold))
        .map(|phrase| phrase.display.clone())
        .collect();
    matched_terms.sort();
    matched_terms.dedup();
    let found = !matched_terms.is_empty();
    let verdict = if found && check.mode == Mode::Enforce {
        Verdict::Deny
    } else {
        Verdict::Allow
    };
    CheckVerdict {
        check_id: check.id.clone(),
        applicable: true,
        mode: check.mode,
        verdict,
        would_deny: found,
        reason_codes: if found {
            vec![check.kind.reason_code().to_string()]
        } else {
            vec![REASON_OK.to_string()]
        },
        matched_terms,
    }
}

/// Decide one subject against a loaded pack. Pure: no I/O, no clock.
///
/// An empty subject is valid input and passes every check (documented
/// behavior: there is nothing to match).
///
/// # Errors
/// Returns [`DecideError::SubjectTooLarge`] when the subject exceeds
/// [`SUBJECT_BYTES_MAX`]. (Subjects built through [`Subject::new`] are
/// already bounded; this re-checks because the field is public.)
pub fn decide(pack: &LoadedPack, subject: &Subject) -> Result<GateDecision, DecideError> {
    if subject.text.len() > SUBJECT_BYTES_MAX {
        return Err(DecideError::SubjectTooLarge {
            bytes: subject.text.len(),
            max: SUBJECT_BYTES_MAX,
        });
    }
    let tokens = tokenize(&normalize(&subject.text));
    let checks: Vec<CheckVerdict> = pack
        .checks
        .iter()
        .filter(|check| check.enabled && !check.kind.is_asset())
        .map(|check| evaluate_check(check, subject, &tokens))
        .collect();
    let overall = if checks.iter().any(|check| check.verdict == Verdict::Deny) {
        Verdict::Deny
    } else {
        Verdict::Allow
    };
    Ok(GateDecision {
        pack_id: pack.pack_id.clone(),
        pack_lane: pack.lane.clone(),
        subject_lane: subject.lane.clone(),
        subject_kind: subject.kind.clone(),
        overall,
        checks,
    })
}

/// Build a verdict from an asset check's findings. `codes` holds one
/// reason code per violation class found (empty = clean); `terms` holds
/// the offending subject values (the claimed stamp, unknown model ids,
/// missing canonical ids, the family and its recorded status).
fn findings_verdict(
    check: &LoadedCheck,
    mut codes: Vec<String>,
    mut terms: Vec<String>,
) -> CheckVerdict {
    codes.dedup();
    terms.sort();
    terms.dedup();
    let found = !codes.is_empty();
    let verdict = if found && check.mode == Mode::Enforce {
        Verdict::Deny
    } else {
        Verdict::Allow
    };
    CheckVerdict {
        check_id: check.id.clone(),
        applicable: true,
        mode: check.mode,
        verdict,
        would_deny: found,
        reason_codes: if found {
            codes
        } else {
            vec![REASON_OK.to_string()]
        },
        matched_terms: terms,
    }
}

/// Lane-stamp evaluation. The stamp is consistent when its lane segment
/// keys to the pack's lane and its profile segment keys to a profile the
/// pack declares. Identifier comparison is by identity key, so case and
/// punctuation spelling cannot evade — or falsely fail — the check.
fn eval_lane_stamp(
    check: &LoadedCheck,
    pack: &LoadedPack,
    subject: &AssetSubject,
) -> (Vec<String>, Vec<String>) {
    let Some(stamp) = &subject.stamp else {
        return (vec![REASON_LANE_STAMP_MISSING.to_string()], Vec::new());
    };
    let claimed = vec![stamp.clone()];
    let parts: Vec<&str> = stamp.split('/').collect();
    if parts.len() != 2
        || parts
            .iter()
            .any(|part| part.is_empty() || part.chars().any(char::is_whitespace))
    {
        return (vec![REASON_LANE_STAMP_MALFORMED.to_string()], claimed);
    }
    if joined_key(parts[0]) != joined_key(&pack.lane) {
        return (vec![REASON_LANE_STAMP_LANE_MISMATCH.to_string()], claimed);
    }
    if !check
        .profiles
        .iter()
        .any(|key| key == &joined_key(parts[1]))
    {
        return (vec![REASON_LANE_STAMP_PROFILE_UNKNOWN.to_string()], claimed);
    }
    (Vec::new(), Vec::new())
}

/// Two-model evaluation: the referenced model set must equal the
/// canonical set the pack declares for the named character — no extra
/// models (a third canonical model is exactly what the rule denies),
/// no missing ones, and the character itself must resolve.
fn eval_two_model(check: &LoadedCheck, subject: &AssetSubject) -> (Vec<String>, Vec<String>) {
    let character = subject
        .character
        .as_ref()
        .expect("applicability is decided by the caller");
    let key = joined_key(character);
    let Some(entry) = check.characters.iter().find(|entry| entry.key == key) else {
        return (
            vec![REASON_TWO_MODEL_UNKNOWN_CHARACTER.to_string()],
            vec![character.clone()],
        );
    };
    let mut codes: Vec<String> = Vec::new();
    let mut terms: Vec<String> = Vec::new();
    let mut subject_keys: Vec<String> = Vec::new();
    for model in &subject.models {
        let model_key = joined_key(model);
        if subject_keys.contains(&model_key) {
            continue;
        }
        subject_keys.push(model_key.clone());
        if !entry.model_keys.contains(&model_key) {
            codes.push(REASON_TWO_MODEL_UNKNOWN_MODEL.to_string());
            terms.push(model.clone());
        }
    }
    for (display, model_key) in entry.models.iter().zip(&entry.model_keys) {
        if !subject_keys.contains(model_key) {
            codes.push(REASON_TWO_MODEL_MISSING_MODEL.to_string());
            terms.push(display.clone());
        }
    }
    (codes, terms)
}

/// License evaluation: the upload's family must have a determination
/// on record in the pack, and that determination must be `clear`.
/// Anything else — no family claimed, no record, a blocked or
/// undetermined record — is a finding. Uploads never fail-open.
fn eval_license(check: &LoadedCheck, subject: &AssetSubject) -> (Vec<String>, Vec<String>) {
    let Some(family) = &subject.family else {
        return (vec![REASON_LICENSE_FAMILY_MISSING.to_string()], Vec::new());
    };
    let key = joined_key(family);
    match check.licenses.iter().find(|entry| entry.key == key) {
        None => (
            vec![REASON_LICENSE_RECORD_MISSING.to_string()],
            vec![family.clone()],
        ),
        Some(entry) if entry.status != LicenseStatus::Clear => (
            vec![REASON_LICENSE_NOT_CLEAR.to_string()],
            vec![entry.family.clone(), entry.status.as_str().to_string()],
        ),
        Some(_) => (Vec::new(), Vec::new()),
    }
}

fn evaluate_asset_check(
    check: &LoadedCheck,
    pack: &LoadedPack,
    subject: &AssetSubject,
    kind_tag: &str,
) -> CheckVerdict {
    let applicable = scope_matches(&check.applies_lanes, &subject.lane)
        && scope_matches(&check.applies_kinds, kind_tag);
    if !applicable {
        return not_applicable(check);
    }
    let (codes, terms) = match check.kind {
        CheckKind::LaneStamp => eval_lane_stamp(check, pack, subject),
        CheckKind::TwoModel => {
            if subject.character.is_none() {
                // The asset names no character: the rule has nothing to
                // bind to and does not apply.
                return not_applicable(check);
            }
            eval_two_model(check, subject)
        }
        CheckKind::LicenseRecord => eval_license(check, subject),
        // Text kinds are filtered out before this point.
        _ => return not_applicable(check),
    };
    findings_verdict(check, codes, terms)
}

fn decide_asset_kind(
    pack: &LoadedPack,
    subject: &AssetSubject,
    kind_tag: &str,
) -> Result<GateDecision, DecideError> {
    let bytes = subject.canonical_bytes().len();
    if bytes > SUBJECT_BYTES_MAX {
        return Err(DecideError::SubjectTooLarge {
            bytes,
            max: SUBJECT_BYTES_MAX,
        });
    }
    let checks: Vec<CheckVerdict> = pack
        .checks
        .iter()
        .filter(|check| check.enabled && check.kind.is_asset())
        .map(|check| evaluate_asset_check(check, pack, subject, kind_tag))
        .collect();
    let overall = if checks.iter().any(|check| check.verdict == Verdict::Deny) {
        Verdict::Deny
    } else {
        Verdict::Allow
    };
    Ok(GateDecision {
        pack_id: pack.pack_id.clone(),
        pack_lane: pack.lane.clone(),
        subject_lane: subject.lane.clone(),
        subject_kind: kind_tag.to_string(),
        overall,
        checks,
    })
}

/// Decide an asset registration subject (kind `asset`): the pack's
/// asset checks whose scope covers registrations — lane stamp and
/// two-model in the shipped pack. Pure: no I/O, no clock.
///
/// # Errors
/// Returns [`DecideError::SubjectTooLarge`] when the subject's
/// canonical form exceeds [`SUBJECT_BYTES_MAX`].
pub fn decide_asset(
    pack: &LoadedPack,
    subject: &AssetSubject,
) -> Result<GateDecision, DecideError> {
    decide_asset_kind(pack, subject, "asset")
}

/// Decide an upload subject (kind `upload`): every asset check whose
/// scope covers uploads — in the shipped pack, the lane stamp and
/// two-model checks plus the license record check. This is the gate
/// entry point the upload path invokes before an upload. Pure.
///
/// # Errors
/// Returns [`DecideError::SubjectTooLarge`] when the subject's
/// canonical form exceeds [`SUBJECT_BYTES_MAX`].
pub fn decide_upload(
    pack: &LoadedPack,
    subject: &AssetSubject,
) -> Result<GateDecision, DecideError> {
    decide_asset_kind(pack, subject, "upload")
}

/// The check kinds the engine implements (for status reporting).
#[must_use]
pub fn implemented_check_kinds() -> Vec<CheckKind> {
    vec![
        CheckKind::CastLaw,
        CheckKind::NameRule,
        CheckKind::TermList,
        CheckKind::LaneStamp,
        CheckKind::TwoModel,
        CheckKind::LicenseRecord,
    ]
}
