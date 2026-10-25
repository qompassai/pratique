//! Append-only audit log. One JSONL record per check per decision.
//! Records carry the subject's SHA-256 and never the raw subject text.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::core::{GateDecision, Verdict};
use crate::rules::Mode;

/// One audit record (serialized as one JSONL line).
#[derive(Debug, Clone, Serialize)]
pub struct AuditRecord {
    /// UTC timestamp, `YYYY-MM-DDTHH:MM:SSZ`.
    pub ts: String,
    /// Pack that produced the decision.
    pub pack_id: String,
    /// Lane of that pack.
    pub pack_lane: String,
    /// Subject lane tag.
    pub subject_lane: String,
    /// Subject kind tag.
    pub subject_kind: String,
    /// Check identifier.
    pub check_id: String,
    /// Whether the check applied to the subject.
    pub applicable: bool,
    /// Mode the check ran under.
    pub mode: Mode,
    /// The check's verdict.
    pub verdict: Verdict,
    /// Whether the check found a match.
    pub would_deny: bool,
    /// Overall gate verdict for the decision this record belongs to.
    pub overall: Verdict,
    /// Machine-readable reason codes.
    pub reason_codes: Vec<String>,
    /// SHA-256 of the raw subject text, lowercase hex. Never the text.
    pub subject_sha256: String,
}

/// Current UTC time formatted as `YYYY-MM-DDTHH:MM:SSZ`.
#[must_use]
pub fn now_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    format_timestamp(secs)
}

/// Format seconds since the Unix epoch as a UTC timestamp.
/// Civil-date conversion per Howard Hinnant's public-domain algorithm.
#[must_use]
pub fn format_timestamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let day_secs = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        day_secs / 3_600,
        (day_secs % 3_600) / 60,
        day_secs % 60
    )
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = (z - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Build the audit records for one decision (one per check).
#[must_use]
pub fn records_for(decision: &GateDecision, subject_sha256: &str, ts: &str) -> Vec<AuditRecord> {
    decision
        .checks
        .iter()
        .map(|check| AuditRecord {
            ts: ts.to_string(),
            pack_id: decision.pack_id.clone(),
            pack_lane: decision.pack_lane.clone(),
            subject_lane: decision.subject_lane.clone(),
            subject_kind: decision.subject_kind.clone(),
            check_id: check.check_id.clone(),
            applicable: check.applicable,
            mode: check.mode,
            verdict: check.verdict,
            would_deny: check.would_deny,
            overall: decision.overall,
            reason_codes: check.reason_codes.clone(),
            subject_sha256: subject_sha256.to_string(),
        })
        .collect()
}

/// Append records to the log at `path`, creating parent directories.
/// The gate treats an unwritable audit log as a failed call: a gate that
/// cannot keep its record does not silently keep deciding.
///
/// # Errors
/// Returns the I/O error when the log cannot be opened or written.
pub fn append_records(path: &Path, records: &[AuditRecord]) -> std::io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    for record in records {
        let line = serde_json::to_string(record)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        file.write_all(line.as_bytes())?;
        file.write_all(b"\n")?;
    }
    Ok(())
}
