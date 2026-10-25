//! The pure decision core. `decide` performs no I/O, reads no clock, and
//! holds no state: the same pack and subject always yield the same verdict.

use std::fmt;

use serde::Serialize;

use crate::matching::{normalize, phrase_matches, tokenize};
use crate::rules::{CheckKind, LoadedCheck, LoadedPack, Mode};

/// Hard bound on subject size. Larger subjects are an explicit error,
/// never a silent truncation.
pub const SUBJECT_BYTES_MAX: usize = 1_048_576;

/// Reason code emitted when a check applies and finds nothing.
pub const REASON_OK: &str = "OK";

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

fn evaluate_check(check: &LoadedCheck, subject: &Subject, tokens: &[String]) -> CheckVerdict {
    let applicable = scope_matches(&check.applies_lanes, &subject.lane)
        && scope_matches(&check.applies_kinds, &subject.kind);
    if !applicable {
        return CheckVerdict {
            check_id: check.id.clone(),
            applicable: false,
            mode: check.mode,
            verdict: Verdict::Allow,
            would_deny: false,
            reason_codes: vec![REASON_OK.to_string()],
            matched_terms: Vec::new(),
        };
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
        .filter(|check| check.enabled)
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

/// The check kinds the engine implements (for status reporting).
#[must_use]
pub fn implemented_check_kinds() -> Vec<CheckKind> {
    vec![CheckKind::CastLaw, CheckKind::NameRule, CheckKind::TermList]
}
