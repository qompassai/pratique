# pratique S1 — build report

## What was built

Rust workspace (single crate `pratique`, lib + bin, edition 2024) at
`~/workspace/pratique-20261025/`: a pure `decide()` core over one loaded
rule pack, three check kinds (`cast_law`, `name_rule`, `term_list`), an
append-only pack-stamped audit log (subject SHA-256 only), a hand-rolled
MCP stdio server with exactly two tools, and a thin CLI.

The generalization amendment landed natively: the engine holds no lane
or rule content; packs are data. Two packs ship — `packs/ntranch/`
(complete, as briefed) and `packs/qompass/` (generality proof: the
estate-wide name-scrub rule plus the "clean room" terminology ban,
reusing the same two implementations as data — no new check types were
needed, so nothing was deferred). One process loads one pack; isolation
is proven by adversarial tests in both directions.

## Files

- `Cargo.toml`, `rust-toolchain.toml` (pins 1.99.0), `.gitignore`
- `src/lib.rs` — crate root, module map, `#![forbid(unsafe_code)]`
- `src/core.rs` — `Subject`, `decide()`, `GateDecision`, `CheckVerdict`;
  1 MiB subject bound as an explicit typed error
- `src/matching.rs` — normalization (NFD + mark strip + lowercase),
  tokenization, sequence / joined / split-letter matching, plural fold
  for term lists; the exact rule is documented in the module and README
- `src/rules.rs` — pack manifest types, fail-closed loader (missing,
  malformed, or empty rule data = startup error), mode overrides,
  per-file SHA-256 provenance
- `src/config.rs` — pack/audit resolution precedence, config-file modes
- `src/audit.rs` — JSONL audit records (one per check), UTC timestamps,
  hash-only subjects; an unwritable log fails the call
- `src/status.rs` — `pratique_gate_status` payload
- `src/mcp.rs` — newline JSON-RPC server (`initialize`, `ping`,
  `tools/list`, `tools/call`), 2 MiB bounded frames with discard-resync,
  JSON-RPC errors for protocol faults, `isError` results for execution
  failures, full schemas with explicit `properties` and annotations
  from birth
- `src/main.rs` — CLI: `serve` (default), `check-text`, `status`
- `packs/ntranch/` — `pack.json`, `strobe_cast.json`,
  `lightshow_cast.json`, `owner_name_tokens.json`,
  `blocklist_terms.json` (12 terms verbatim from `BLOCKLIST_TERMS`,
  `legal-nsfw-scraper/src/lib.rs`; provenance quoted in the manifest)
- `packs/qompass/` — `pack.json`, `owner_name_tokens.json`,
  `terminology_terms.json`
- `tests/common/mod.rs`, `tests/validation.rs`, `tests/adversarial.rs`
- `README.md` — contracts, matching semantics, pack format as the
  public authoring contract, S1 boundary, release record
- `BRIEF.md` — the commissioning brief (pre-existing, untouched)

## Tool surface

- `pratique_check_text` {text, lane: ntranch|qompass, kind:
  strobe|generic|estate-docs} → per-check verdicts (applicable, mode,
  verdict, would_deny, reason codes, matched rule terms) + overall.
- `pratique_gate_status` {} → pack_id, lane, pack version/dir, audit
  log path, check wiring with modes and scopes, rule provenance with
  per-file SHA-256 + entry counts.

## Gates (cargo +1.99.0, rustc 1.99.0 b940084d7)

- `cargo build` — ok (dev profile, 0 errors)
- `cargo fmt --check` — ok
- `cargo clippy --all-targets -- -D warnings` — ok, zero warnings
  (one collapsible-if finding during the build, fixed with a let-chain)
- `cargo test` — **34 passed, 0 failed**: 16 validation + 18
  adversarial, labeled by file and test-name prefix

Adversarial coverage includes every mandated case: diacritic evasion,
case evasion, spaced- and hyphen-letter evasion, a Light Show name
inside Strobe prose (deny-side) and all ten Strobe names (allow-side),
full owner name vs bare "Porter"/"porterhouse", blocklist case/plural
variants, >1 MiB explicit error (constructor and decide paths), empty
subject (documented allow), malformed JSON-RPC (error + server
survives), audit log contains the SHA-256 and never raw subject text,
enforce flip changes overall while audit does not, pack isolation in
both directions, and missing/empty pack data as startup errors.

Live smoke beyond the test suite: stdio handshake + `tools/call`
against the debug binary produced an audit-mode `would_deny` on
`Bianca` with overall `allow`, three pack-stamped audit records, and a
config-only `cast_law: enforce` flip produced overall `deny` through
the CLI.

## Decisions and deviations

- **Rules home**: the original brief said `rules/`; the amendment's
  pack layout supersedes it, so rule data lives inside `packs/<name>/`.
- **Dependencies**: serde + serde_json (briefed), unicode-normalization
  (briefed as justifiable — used for NFD + combining-mark detection),
  sha2 (briefed as fine — audit hashes + provenance). No others.
- **Audit granularity**: one record per check per decision (the brief's
  record shape names a single check/mode/verdict), each also carrying
  the decision's overall verdict and the pack stamps.
- **Timestamps**: UTC formatted in-crate (civil-date conversion) to
  avoid a time dependency.
- **Mode in the core**: effective modes are resolved at pack load
  (pack defaults + config overrides) so `decide()` stays a pure
  function of (pack, subject).
- One test expectation was wrong during the build (the engine correctly
  reported both `clean room` and `clean-room` as matched — separate pack
  entries that normalize identically); the test was corrected, not the
  engine.

## Not done / blocked

- Nothing blocked. S2/S3 scope (lane stamp, two-model, upload gate)
  intentionally untouched. Client-matrix runs (Inspector / rose /
  phlow) not performed in S1; the README's release record names them
  as not run.

---

# pratique S2/S3 — build report

## What was built

S2 (asset checks) and S3 (upload gate) on the S1 engine, without
changing any S1 contract: two new subject-family entry points
(`decide_asset`, `decide_upload`) over the same `GateDecision` /
`CheckVerdict` types, three new check kinds, one new MCP tool, two new
CLI subcommands. The core stays pure and the engine stays content-free:
every S2/S3 rule is pack data, and the qompass pack — which declares
no asset checks — proves it (asset decisions there list zero checks).

- **Asset subjects** (`src/core.rs`): `AssetSubject { lane, stamp?,
  character?, models[], family? }`, separate from the text `Subject`
  because asset metadata is structured, not prose. Size bound is the
  same 1 MiB, measured over the canonical JSON form; the audit hash
  is the SHA-256 of that canonical form, so the log still stores a
  hash and never raw metadata (test-asserted with a secret marker in
  the model list). A decision lists only its own family's checks.
- **`lane_stamp`** — the claimed stamp must be present, of the form
  `<lane>/<profile>`, lane segment equal to the pack's lane, profile
  among the pack's declared `profiles_file` entries. Reason codes:
  `LANE_STAMP_MISSING`, `LANE_STAMP_MALFORMED`,
  `LANE_STAMP_LANE_MISMATCH`, `LANE_STAMP_PROFILE_UNKNOWN`.
- **`two_model`** — an asset naming a character must reference exactly
  the canonical set the pack declares for that character; an unnamed
  character makes the check not applicable; an unresolvable character
  is a finding, not a pass. Reason codes:
  `TWO_MODEL_UNKNOWN_CHARACTER`, `TWO_MODEL_UNKNOWN_MODEL`,
  `TWO_MODEL_MISSING_MODEL`. For asset checks, `matched_terms`
  carries the offending subject values, and a verdict may carry
  several reason codes (one per violation class).
- **`license_record`** (S3) — the Q-ATELIER-6 check as a check kind:
  the upload's `family` must have a determination on record in the
  pack's `licenses_file`, and it must be `clear`. Reason codes:
  `LICENSE_FAMILY_MISSING`, `LICENSE_RECORD_MISSING`,
  `LICENSE_NOT_CLEAR`. Uploads never fail-open: missing family,
  missing record, blocked and undetermined records are all findings.
- **Identifier comparison by identity key** (`Phrase::key`, new):
  normalized tokens concatenated. `Vivienne` ≡ `VIVIENNE`,
  `vivienne-mature` ≡ `VIVIENNE MATURE`, and a well-formed stamp for
  the *other* lane still fails — respellings neither evade nor
  false-fire.
- **Loaders stay fail-closed**: the three new data files validate at
  startup (empty file, entry normalizing to nothing, duplicates after
  normalization, unknown license status, character with no models —
  all startup errors, test-covered).

## Surfaces

- MCP: **one new tool**, `pratique_check_asset` — with the stated
  reason the brief asked for: asset subjects are structured metadata,
  and the text tool's contract (required `text`, text kind tags,
  `additionalProperties: false`) cannot express them without going
  optional-everything and blurring both contracts. `purpose: "asset"`
  runs the registration checks; `purpose: "upload"` runs the upload
  gate including the license check. Tool count 2 → 3; schemas and
  annotations from birth, same as S1.
- CLI: `check-asset` and `check-upload` read one asset subject as
  JSON from stdin (only `lane` required; unknown fields rejected).
  `check-upload` exits **3** on an overall deny so an upload path can
  branch on the exit code; malformed input exits 2.
- Status: new check types report with an `asset_entries` count
  (profiles / characters / licenses per check); all three new data
  files appear in rule provenance with SHA-256 + entry counts.

## Pack data added (ntranch, version 1.0.0 → 1.1.0)

- `lane_profiles.json` — `atelier`, `corpus-factory`, `rose` (the
  brief's named ntranch producers).
- `character_models.json` — the ten Strobe heroines from
  `~/.GH/NTRanch/Strobe/CHARACTERS.md` (read via primo; names only —
  nothing keyed to Light Show names; an adversarial test asserts a
  Light Show character name resolves to `TWO_MODEL_UNKNOWN_CHARACTER`),
  each with `<name>-chibi` + `<name>-mature`.
- `license_records.json` — `wan-lightx2v`: clear (Apache-2.0,
  byte-identical to upstream; estate HF review 2026-10-25);
  `illustrious`: undetermined (Q-ATELIER-6 read outstanding);
  `pony-diffusion-v6-xl`: blocked (third-party checkpoint; estate
  never-uploadable rule). One of each status, deliberately: the gate's
  three license paths are all exercised against shipped data.

## Gates (cargo +1.99.0, rustc 1.99.0 b940084d7)

- `cargo build` — ok (dev profile, 0 errors)
- `cargo fmt --check` — ok (after one `cargo fmt` pass)
- `cargo clippy --all-targets -- -D warnings` — ok, zero warnings
- `cargo test` — **65 passed, 0 failed**: 29 validation + 36
  adversarial (S1 was 16 + 18; S2/S3 adds 13 validation + 18
  adversarial and updates 3 S1 tests for the grown surface: pack
  check count 3 → 6, status check count, tools/list 2 → 3)

Live smoke beyond the test suite: `check-upload` against the shipped
ntranch pack on an asset with a third Vivienne model and family
`illustrious` reported both findings in audit mode
(`TWO_MODEL_UNKNOWN_MODEL` on `vivienne-alt`; `LICENSE_NOT_CLEAR`
with `illustrious`/`undetermined`) with overall `allow`; the clean
counterpart passed with exit 0. The enforce path and the exit-3
contract are covered by tests (config-flipped `license_record`).

## Decisions and deviations

- **Asset subjects are a second subject type**, not extra fields on
  the text `Subject`: text checks keep their exact S1 semantics, and
  each `decide*` entry point lists only its family's checks (pinned
  by a validation test on both sides).
- **Stamp format is builder-authored pack data.** The brief states
  atelier already stamps assets, but no stamp format or profile list
  exists anywhere on record (searched the workspace). The
  `<lane>/<profile>` form and the profile list are therefore pack
  data — trivially editable when atelier's real stamp is known — and
  the pack manifest's provenance says so in plain words.
- **Model id spellings are builder-authored pack data.** CHARACTERS.md
  names the cast but declares no model ids; the ids follow the
  two-model rule's own vocabulary (chibi base + one adult "mature"
  model, Owner 2026-10-06). If the catalog settles on different ids,
  only `character_models.json` changes.
- **The engine never hardcodes "two".** The two-model check demands
  exact equality with the pack-declared set; the count lives in data.
- **Modes unchanged in posture**: all three new checks ship `audit`;
  flips remain config-only (pack data, config file, env), per the
  standing Owner-word rule. The exit-3 CLI contract is not a mode —
  it reports the overall verdict, whatever the modes produced.
- Client-matrix runs (Inspector / rose / phlow) still not performed;
  the README's release record continues to name them as not run.
