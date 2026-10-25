//! Token-stream matching with documented normalization and evasion handling.
//!
//! Matching contract (also stated in the README):
//! 1. Text is normalized: lowercased, NFD-decomposed, combining marks
//!    stripped. `Séraphine` and `Seraphine` therefore normalize identically.
//! 2. The normalized text is tokenized into maximal runs of alphanumeric
//!    characters. Every other character is a token boundary.
//! 3. A rule phrase (itself normalized and tokenized) matches when any of
//!    these hold at some subject position:
//!    - sequence: the phrase's tokens appear contiguously, token-for-token
//!      (whole-token equality only, so `porterhouse` never matches `porter`);
//!    - joined: the phrase has several tokens and one subject token equals
//!      their concatenation (`cleanroom` matches `clean room`);
//!    - split letters: a run of one-character subject tokens concatenates
//!      to the phrase's letters (`S-e-r-a-p-h-i-n-e`, `S é r a p h i n e`).
//! 4. Term-list phrases additionally compare tokens under a naive plural
//!    fold (one trailing `s` stripped from tokens longer than three
//!    characters), so `teens` matches `teen` and `young girls` matches
//!    `young girl`. Cast and owner-name phrases never plural-fold.

use unicode_normalization::UnicodeNormalization;

/// Normalize text for matching: lowercase, NFD-decompose, strip marks.
#[must_use]
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        for lowered in ch.to_lowercase() {
            for part in lowered.nfd() {
                if !unicode_normalization::char::is_combining_mark(part) {
                    out.push(part);
                }
            }
        }
    }
    out
}

/// Tokenize normalized text into maximal alphanumeric runs.
#[must_use]
pub fn tokenize(normalized: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for ch in normalized.chars() {
        if ch.is_alphanumeric() {
            current.push(ch);
        } else if !current.is_empty() {
            tokens.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// A rule phrase prepared for matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    /// The rule entry exactly as written in the pack data file.
    pub display: String,
    tokens: Vec<String>,
    joined: String,
}

impl Phrase {
    /// Build a phrase from a raw rule entry. Returns `None` when the entry
    /// normalizes to zero tokens (a loader error, never a silent no-op).
    #[must_use]
    pub fn new(display: &str) -> Option<Self> {
        let tokens = tokenize(&normalize(display));
        if tokens.is_empty() {
            return None;
        }
        let joined = tokens.concat();
        Some(Self {
            display: display.to_string(),
            tokens,
            joined,
        })
    }

    /// The phrase's identity key: its normalized tokens concatenated.
    /// Two spellings with the same key are the same phrase (`Vivienne`,
    /// `VIVIENNE`, and `Viv-ienne` all key to `vivienne`). Asset checks
    /// compare identifiers — character names, model ids, license
    /// families, stamp segments — by key, never by raw spelling.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.joined
    }
}

/// Identity key of an arbitrary identifier string, per [`Phrase::key`].
/// An identifier that normalizes to zero tokens keys to the empty string,
/// which matches no pack entry.
#[must_use]
pub fn joined_key(text: &str) -> String {
    tokenize(&normalize(text)).concat()
}

/// Strip one trailing `s` from tokens longer than three characters.
fn plural_fold(token: &str) -> &str {
    if token.chars().count() > 3 && token.ends_with('s') {
        &token[..token.len() - 1]
    } else {
        token
    }
}

fn token_eq(left: &str, right: &str, fold_plural: bool) -> bool {
    left == right || (fold_plural && plural_fold(left) == plural_fold(right))
}

/// Sequence rule: phrase tokens appear contiguously starting at `start`.
fn sequence_match(subject: &[String], start: usize, phrase: &Phrase, fold: bool) -> bool {
    if start + phrase.tokens.len() > subject.len() {
        return false;
    }
    phrase
        .tokens
        .iter()
        .enumerate()
        .all(|(offset, token)| token_eq(&subject[start + offset], token, fold))
}

/// Joined rule: one subject token equals the phrase's concatenated tokens.
fn joined_match(subject: &[String], start: usize, phrase: &Phrase, fold: bool) -> bool {
    phrase.tokens.len() > 1 && token_eq(&subject[start], &phrase.joined, fold)
}

/// Split-letter rule: a run of one-character tokens spells the phrase.
/// At least two tokens must be consumed, otherwise the sequence rule owns
/// the match. One extra character is allowed so a plural `s` still hits
/// under the plural fold.
fn split_letter_match(subject: &[String], start: usize, phrase: &Phrase, fold: bool) -> bool {
    let target_len = phrase.joined.chars().count();
    let mut spelled = String::new();
    let mut consumed = 0usize;
    for token in &subject[start..] {
        if token.chars().count() != 1 {
            break;
        }
        spelled.push_str(token);
        consumed += 1;
        let spelled_len = spelled.chars().count();
        if spelled_len > target_len + 1 {
            return false;
        }
        if consumed >= 2 && spelled_len >= target_len && token_eq(&spelled, &phrase.joined, fold) {
            return true;
        }
    }
    false
}

/// Whether `phrase` matches anywhere in the subject token stream.
#[must_use]
pub fn phrase_matches(subject: &[String], phrase: &Phrase, fold_plural: bool) -> bool {
    (0..subject.len()).any(|start| {
        sequence_match(subject, start, phrase, fold_plural)
            || joined_match(subject, start, phrase, fold_plural)
            || split_letter_match(subject, start, phrase, fold_plural)
    })
}
