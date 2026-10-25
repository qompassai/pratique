# pratique

An enforcement gate for rule packs. One process loads exactly **one**
rule pack; a pure `decide()` core evaluates text subjects against the
pack's checks; every decision is written to the pack's own append-only
audit log. The engine contains no lane- or content-specific logic —
everything rule-like is pack data.

Domain: text gate checks (`cast_law`, `name_rule`, `term_list`).
Tool surface: 2 MCP tools. S1 boundary below.

## Contracts

- `decide(pack, subject) -> GateDecision` is pure: no I/O, no clock, no
  hidden state. Same pack + same subject = same verdict.
- Subjects over **1,048,576 bytes** are an explicit error, never a
  silent truncation. Empty subjects are valid and pass every check.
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
| `type` | implementation: `cast_law`, `name_rule`, or `term_list` |
| `enabled` | disabled checks are listed in status, never evaluated |
| `mode` | `audit` (default) or `enforce` |
| `applies_to.lanes` / `applies_to.kinds` | subject tags the check applies to; `"*"` or an absent list matches everything |
| data fields | `cast_law`: `allowed_names_file` + `denied_names_file`; `name_rule`: `tokens_file`; `term_list`: `terms_file` |

Data files are JSON arrays of strings. Every entry must normalize to at
least one token, and no data file may be empty. New packs are new data;
new check *types* are new code.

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
  `BLOCKLIST_TERMS` in `legal-nsfw-scraper/src/lib.rs`).
- **qompass**: the same implementations as data — `name_rule` over
  `estate-docs` subjects (the estate-wide name-scrub rule) and a
  `terminology` term list carrying the `clean room` variants the Owner
  bans from fathom descriptions.

## Running

```
pratique [--pack DIR] [--config FILE] serve        # MCP stdio (default)
pratique [--pack DIR] [--config FILE] status       # gate status JSON
pratique [--pack DIR] [--config FILE] check-text --lane ntranch --kind strobe < file
```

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

Newline-delimited JSON-RPC 2.0 over stdio: `initialize`, `ping`,
`tools/list`, `tools/call`. Malformed frames get JSON-RPC errors and
the server keeps serving; frames are bounded at 2 MiB and oversize
frames are consumed in sync and answered with an error. Execution
failures of well-formed calls return tool results with `isError: true`.

| tool | annotations | contract |
|---|---|---|
| `pratique_check_text` | readOnly false (writes audit), destructive false, idempotent true (the decision is pure; the audit append is bookkeeping) | `{text, lane: ntranch\|qompass, kind: strobe\|generic\|estate-docs}` → per-check verdicts with modes, `would_deny`, reason codes, matched rule terms |
| `pratique_gate_status` | readOnly true, destructive false, idempotent true | pack identity, check wiring and modes, rule provenance with per-file SHA-256 |

Role-shaped grouping (trigger-scoped loading): one group, *gate* —
both tools; the surface is the domain.

Release record (S1): client matrix — MCP Inspector **not run**, rose
**not run**, phlow **not run**; the surface is verified by the crate's
own protocol tests only. Named here rather than upgraded after the fact.

## S1 boundary

In: pure `decide()` core, pack loader, the three check kinds, audit
log, MCP server, CLI. Out (later stages): lane-stamp verification,
two-model rule, upload gate (S2/S3), commit-message subjects, any
network transport.
