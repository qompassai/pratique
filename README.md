# pratique

An enforcement gate for rule packs. One process loads exactly **one**
rule pack; a pure `decide()` core evaluates text subjects against the
pack's checks; every decision is written to the pack's own append-only
audit log. The engine contains no lane- or content-specific logic —
everything rule-like is pack data.

Domains: text gate checks (`cast_law`, `name_rule`, `term_list`) and
asset gate checks (`lane_stamp`, `two_model`, `license_record`).
Tool surface: 3 MCP tools. Stage boundary below.

## Contracts

- `decide(pack, subject) -> GateDecision` is pure: no I/O, no clock, no
  hidden state. Same pack + same subject = same verdict. Asset subjects
  have their own entry points (`decide_asset`, `decide_upload`) over
  the same verdict types; a decision lists only the checks of its own
  subject family.
- Subjects over **1,048,576 bytes** are an explicit error, never a
  silent truncation. (Asset subjects are measured over their canonical
  JSON form — the same bytes the audit hash covers.) Empty text
  subjects are valid and pass every check.
- A pack that is missing, malformed, or carries an empty rule file
  fails at startup. Nothing ever runs on a silent empty ruleset.
- Per-check modes: `audit` (findings report `would_deny: true`, overall
  stays allow) and `enforce` (findings deny). Modes come from pack data
  plus config overrides — the flip mechanism is configuration only.
- The audit log records the subject's SHA-256. Raw subject text is
  never written to the log.

## Matching semantics

1. Normalize: lowercase, NFD-decompose, strip combining marks
   (`Séraphine` ≡ `Seraphine`).
2. Tokenize into maximal alphanumeric runs; anything else is a boundary.
3. A rule phrase matches when any of these hold:
   - **sequence** — its tokens appear contiguously, whole-token equality
     only (`porterhouse` never matches `porter`; `Porter` alone never
     matches `Matthew Porter`);
   - **joined** — one subject token equals the phrase's concatenated
     tokens (`cleanroom` matches `clean room`);
   - **split letters** — a run of one-character tokens spells the phrase
     (`S-e-r-a-p-h-i-n-e`, `S é r a p h i n e`).
4. `term_list` phrases additionally compare under a naive plural fold
   (one trailing `s` stripped from tokens longer than three characters),
   so `teens` matches `teen`. Cast and owner-name phrases never fold.

## Rule packs — the public contract

A pack is a directory. One process loads one pack and never merges two.

```
packs/<name>/
  pack.json            manifest (below)
  <data files>.json    JSON arrays of rule strings, named by the manifest
  audit.jsonl          the pack's own audit log (created at runtime)
```

`pack.json` fields:

| field | meaning |
|---|---|
| `pack_id` | identity stamped into every verdict and audit record |
| `lane` | the lane this pack serves |
| `version` | pack data version string |
| `provenance` | where the rules came from (quoted in gate status) |
| `audit_log` | log file name inside the pack directory |
| `checks[]` | check wiring, below |

Each `checks[]` entry:

| field | meaning |
|---|---|
| `id` | check identifier in verdicts (e.g. `cast_law`) |
| `type` | implementation: `cast_law`, `name_rule`, `term_list`, `lane_stamp`, `two_model`, or `license_record` |
| `enabled` | disabled checks are listed in status, never evaluated |
| `mode` | `audit` (default) or `enforce` |
| `applies_to.lanes` / `applies_to.kinds` | subject tags the check applies to; `"*"` or an absent list matches everything. Text checks scope to text kinds (`strobe`, `generic`, `estate-docs`); asset checks scope to `asset` (registration) and/or `upload` |
| data fields | `cast_law`: `allowed_names_file` + `denied_names_file`; `name_rule`: `tokens_file`; `term_list`: `terms_file`; `lane_stamp`: `profiles_file`; `two_model`: `models_file`; `license_record`: `licenses_file` |

Text data files are JSON arrays of strings. Asset data files:
`profiles_file` is a JSON array of profile names; `models_file` is a
JSON object mapping each character name to its canonical model
identifiers; `licenses_file` is a JSON array of
`{family, status, basis?}` objects with `status` one of `clear`,
`blocked`, `undetermined`. Every entry must normalize to at least one
token, no data file may be empty, and duplicates after normalization
are load errors. New packs are new data; new check *types* are new code.

### Asset subjects and the asset checks

An asset subject is structured metadata, not prose: `lane`, plus
optional `stamp`, `character`, `models[]`, and `family`. Identifiers
(character names, model ids, families, stamp segments) compare by
**identity key** — normalized tokens concatenated — so capitalization
and punctuation respellings neither evade a check nor falsely fail one
(`Vivienne` ≡ `VIVIENNE`; `vivienne-mature` ≡ `VIVIENNE MATURE`).

- **`lane_stamp`** — the claimed stamp must be present, of the form
  `<lane>/<profile>`, with the lane segment equal to the pack's lane
  and the profile among the pack's declared profiles. Reason codes:
  `LANE_STAMP_MISSING`, `LANE_STAMP_MALFORMED`,
  `LANE_STAMP_LANE_MISMATCH`, `LANE_STAMP_PROFILE_UNKNOWN`.
- **`two_model`** — an asset naming a character must reference exactly
  the canonical model set the pack declares for that character (in the
  ntranch pack: the chibi base + the one adult model, per the
  two-model rule). Applies only when a character is named. Reason
  codes: `TWO_MODEL_UNKNOWN_CHARACTER`, `TWO_MODEL_UNKNOWN_MODEL`,
  `TWO_MODEL_MISSING_MODEL`.
- **`license_record`** — the upload gate's Q-ATELIER-6 check: the
  asset's model/dataset `family` must have a determination on record
  in the pack, and that determination must be `clear`. Reason codes:
  `LICENSE_FAMILY_MISSING`, `LICENSE_RECORD_MISSING`,
  `LICENSE_NOT_CLEAR`.

For asset checks, `matched_terms` carries the offending subject values
(the claimed stamp, unknown/missing model ids, the family and its
recorded status), and a verdict may carry several reason codes — one
per violation class found.

### Authoring a new pack

1. Create `packs/<name>/pack.json` with a fresh `pack_id` and `lane`.
2. Write the data files it references.
3. Point a process at it (`--pack`, `PRATIQUE_PACK`, or config
   `pack_dir`). It loads alone, logs to its own `audit.jsonl`, and can
   never see another pack's rules.

### Shipped packs

- **ntranch** (primary): `cast_law` (Strobe cast allowed, Light Show
  cast denied in `strobe`-kind ntranch subjects), `name_rule` (full
  owner-name forms denied in ntranch subjects; bare `Matt`/`Porter`
  never match), `blocklist` (the 12-term list, lifted verbatim from
  `BLOCKLIST_TERMS` in `legal-nsfw-scraper/src/lib.rs`), `lane_stamp`
  (stamp form `<lane>/<profile>`; profiles = the brief's named ntranch
  producers), `two_model` (canonical sets for the ten Strobe heroines
  from CHARACTERS.md, names only), `license_record` (determinations
  from the estate HF review and the Q-ATELIER-6 state).
- **qompass**: the same implementations as data — `name_rule` over
  `estate-docs` subjects (the estate-wide name-scrub rule) and a
  `terminology` term list carrying the `clean room` variants the Owner
  bans from fathom descriptions.

## Running

```
pratique [--pack DIR] [--config FILE] serve        # MCP stdio (default)
pratique [--pack DIR] [--config FILE] status       # gate status JSON
pratique [--pack DIR] [--config FILE] check-text --lane ntranch --kind strobe < file
pratique [--pack DIR] [--config FILE] check-asset  < asset.json   # registration gate
pratique [--pack DIR] [--config FILE] check-upload < asset.json   # upload gate; exit 3 on deny
```

`check-asset` / `check-upload` read one asset subject as JSON
(`{"lane": "...", "stamp": "...", "character": "...", "models": [...],
"family": "..."}` — only `lane` is required) and print the verdict
JSON. `check-upload` exits **3** when the overall verdict is deny, so
an upload path can branch on the exit code; malformed input exits 2.
Uploads never fail-open.

Pack resolution: `--pack` > `PRATIQUE_PACK` > config `pack_dir` >
`packs/ntranch`. Audit log: config `audit_log` > `PRATIQUE_AUDIT_LOG` >
the pack's own `audit_log` name in its directory >
`~/.local/share/pratique/<pack_id>.jsonl`.

Config file (JSON, via `--config` or `PRATIQUE_CONFIG`):

```json
{ "pack_dir": "packs/ntranch", "audit_log": "/path/log.jsonl",
  "modes": { "cast_law": "enforce" } }
```

## MCP surface

Modern era only (protocol 2026-07-28), framed by an era guard in
front of the rmcp SDK: `server/discover`, `tools/list`, `tools/call`
over newline-delimited stdio. `initialize` is refused with error
-32022 naming the supported version, whatever version is offered;
requests without the modern `_meta` are refused; notifications are
dropped unexecuted (a notification-shaped `tools/call` never runs —
the pre-0.2 hand-rolled transport executed it and answered with id
null; retired deliberately at the migration). Malformed frames get
JSON-RPC errors and the server keeps serving; frames are bounded
at 2 MiB and oversize frames are consumed in sync and answered with
an error. Execution failures of well-formed calls return tool
results with `isError: true`. See COMPLIANCE.md for the conformance
record.

| tool | annotations | contract |
|---|---|---|
| `pratique_check_text` | readOnly false (writes audit), destructive false, idempotent true (the decision is pure; the audit append is bookkeeping) | `{text, lane: ntranch\|qompass, kind: strobe\|generic\|estate-docs}` → per-check verdicts with modes, `would_deny`, reason codes, matched rule terms |
| `pratique_check_asset` | readOnly false (writes audit), destructive false, idempotent true | `{lane, purpose?: asset\|upload, stamp?, character?, models?, family?}` → per-check verdicts for the asset family; `purpose: upload` is the upload gate |
| `pratique_gate_status` | readOnly true, destructive false, idempotent true | pack identity, check wiring and modes, rule provenance with per-file SHA-256 |

`pratique_check_asset` is a separate tool rather than an extension of
`pratique_check_text` for a stated reason: asset subjects are
structured metadata, and the text tool's contract (required `text`,
text kind tags, `additionalProperties: false`) cannot express them
without going optional-everything and blurring both contracts. One
asset tool covers both S2 registration and S3 upload purposes.

Role-shaped grouping (trigger-scoped loading): one group, *gate* —
all three tools; the surface is the domain.

Release record: client matrix — MCP Inspector **run** at the 0.2.0
migration (strict-modern `tools/list` exit 0 with no warnings; the
listed surface is byte-identical to the pre-migration surface),
rose **not run**, phlow **not run**; the wire contract is verified
by the crate's own era battery (tests/era.rs) against the real
binary. Named here rather than upgraded after the fact.

## Stage boundary

In (S1): pure `decide()` core, pack loader, the three text check
kinds, audit log, MCP server, CLI. In (S2): asset subjects, the
`lane_stamp` and `two_model` check kinds, the `check-asset` CLI.
In (S3): the `license_record` check kind, the upload gate
(`decide_upload`, `check-upload`, `pratique_check_asset` with
`purpose: upload`). Out (later stages): commit-message subjects, any
network transport, any consumer-side wiring (atelier / corpus factory
/ HF upload path call the gate; the gate does not call them).

## License

This repository is licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for the full text. Vendored third-party components in this repository remain under their own licences, as noted in their respective directories.
