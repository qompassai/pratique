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
