# Capability doc — pratique

- **Server:** pratique 0.3.0 (`io.github.qompassai/pratique`)
- **Implementation:** rmcp
- **Protocol era:** 2026-07-28
- **Transport:** stdio
- **Surface of record:**
  - The installed server at `/opt/pratique/bin/pratique` (gunsmith specs generated from source commit `3780c33`), launched as the agent card directs: `--pack /opt/pratique/specs/packs/qompass serve`
  - This repo's source
- **Evidence rule:** every claim below traces to a live probe of the installed server (2026-12-11) or to source in this tree — file and line named where it matters.
- **Scope:** this doc is descriptive and prescriptive only; it changes no code.
- **Domain, from the card and source (not memory):**
  - Pratique is an enforcement gate for rule packs (`server.json` description; `src/mcp.rs`, `src/core.rs`).
  - One process loads exactly one rule pack; a pure `decide()` core evaluates text and asset subjects against the pack's checks; every decision is written to the pack's own append-only audit log.

---

## Format spec — the fixed section set for every fleet capability doc

- Every fleet MCP server carries one capability doc in its repo's docs, following this exact section set, in this order:
  - **0. Header**
    - Server name, version, registry name, implementation, protocol era, transport
    - The surface of record (installed binary / card / specs) and the date of the probe the doc rests on
    - Example:
    ```markdown
    # Capability doc — pratique

    - **Server:** pratique 0.3.0 (`io.github.qompassai/pratique`)
    - **Implementation:** rmcp
    - **Protocol era:** 2026-07-28
    - **Transport:** stdio
    - **Surface of record:** the installed server at `/opt/pratique/bin/pratique` (probe date 2026-12-11)
    ```
  - **1. Instructions**
    - The server's `instructions` string, drafted to the surveyed pattern (see the fleet instructions survey)
    - First line ≤ 250 chars carrying the key rule (some clients show only the first 250 chars of a deferred server's first line)
    - Call rules paired with skip rules
    - Failure behaviour stated
    - Total ≤ 2,048 chars (the known client truncation ceiling)
    - The doc prints the string verbatim and its two counts
    - Example (excerpt — the string as entered, first and last lines shown):
    ```json
    "instructions": "Call pratique before publishing, uploading, or registering anything the loaded pack governs: pratique_check_text for text, pratique_check_asset for assets — the verdict is the gate, never a guess from the rules' wording alone.\n…\nRead every refusal by its message — unknown lane, unknown purpose, missing argument, audit log write failed — and stop: a failed audit write fails the call, and no verdict exists until it succeeds."
    ```
  - **2. Capability declarations**
    - Field by field, alphabetical (completions, experimental, extensions, logging, prompts, resources, tools)
    - Current declaration (from a live discover/probe or the code)
    - Recommended declaration
    - The behaviour that backs it — or why it stays undeclared
    - No recommended declaration without the behaviour that backs it
    - Example (one field, entered as pratique enters it):
    ```json
    "resources": {}
    ```
    - Example (the field's doc entry):
    ```markdown
    - **Current:** declared `{}`
    - **Recommended:** keep `{}`
    - **Why:** `list_resources` returns exactly one resource and `read_resource` renders it from live state; no `subscribe` (no update notifications exist) and no `listChanged` (the list is static per build).
    ```
  - **3. Per-tool annotations**
    - A table over *every* tool from a live `tools/list`
    - The four hints (readOnly, destructive, idempotent, openWorld)
    - Current value (or "unset → spec default") and recommended value
    - Each justified by what the tool does in code
    - The meaning of each hint, with its spec citation
    - Example (one tool's row, and the profile it comes from):
    ```markdown
    | pratique_gate_status | T | F | T | F (rec.) | Pure read of the loaded pack; renders status, runs no checks. |
    ```
    ```json
    "annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
    ```
  - **4. Completions candidates**
    - Which prompt arguments / resource-template variables should complete, and from which server-held set
    - If no surface exists where completions apply, the doc says so plainly, with the evidence
    - Example (the exchange a candidate would serve):
    ```json
    → { "method": "completion/complete",
        "params": {
          "ref": { "type": "ref/prompt", "name": "gate" },
          "argument": { "name": "pack", "value": "qo" } } }

    ← { "result": { "completion": {
          "values": ["qompass"],
          "total": 1, "hasMore": false } } }
    ```
    - Example (the no-surface verdict, as pratique's doc states it):
    ```markdown
    - **Verdict: none.** Live probes return `prompts: []` and `resourceTemplates: []`, and the single resource is a fixed URI with no template variables — there is no argument surface a `completion/complete` handler could serve.
    ```
  - **5. Structured-output candidates**
    - Which tools should declare `outputSchema` and return `structuredContent` (schema shape sketched for the top candidates)
    - Which stay text, and why
    - Example (one candidate's declaration):
    ```json
    "outputSchema": { "type": "object", "properties": { "pack_id": { "type": "string" }, "overall": { "enum": ["allow", "deny"] } }, "required": ["pack_id", "overall"] }
    ```
  - **6. Gaps summary**
    - The delta between current and recommended, ordered by value
    - The implementation backlog this doc creates
    - Example (one gap entry):
    ```markdown
    - **1. No `instructions`.**
      - The highest-leverage gap: every client session currently meets pratique as a bare tool list.
      - Fix: set the §1 string in `get_info`. One string, no surface change.
    ```

---

## 1. Instructions

- **Current state: none.**
  - A live `server/discover` against the installed server returns `supportedVersions`, `capabilities`, and `serverInfo` (in `_meta`) — no `instructions`.
  - In source, `get_info` (`src/mcp.rs`, `impl ServerHandler for PratiqueHandler`) builds the config with server info, tools, resources, and the UI extension only; no instructions are set anywhere in the tree.
- **Counts:** 1,511 chars total; first line 226 chars.
- **Cite:** [MCP schema — `instructions` on the discover/initialize result](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter:**

```json
"instructions": "Call pratique before publishing, uploading, or registering anything the loaded pack governs: pratique_check_text for text, pratique_check_asset for assets — the verdict is the gate, never a guess from the rules' wording alone.\nPratique is an enforcement gate for rule packs. One process loads exactly one pack; call pratique_gate_status first to learn which pack, lane, checks, modes, and rule hashes are loaded before trusting any verdict.\nUse pratique_check_text for text subjects (required text, lane, kind; text at most 1048576 bytes) and pratique_check_asset for structured asset metadata (lane required; purpose \"upload\" adds the licence-record check the upload path invokes).\nRead the mode: in audit mode a finding reports would_deny and the overall verdict stays allow; only an applicable enforce-mode finding denies. Never present an audit-mode would_deny as a denial, or an allow as proof no rule matched.\nIf the subject is not text or asset metadata governed by the loaded pack, do not call pratique at all; there is no pack-switching tool — a different pack is a different process, launched with a different --pack.\nEvery check call appends to the pack's audit log (subject SHA-256 only, never raw text), so do not re-run a check to retry, poll, or confirm: repeat the call only for a changed subject.\nRead every refusal by its message — unknown lane, unknown purpose, missing argument, audit log write failed — and stop: a failed audit write fails the call, and no verdict exists until it succeeds."
```

- **Drafting notes** — each rule forced by the live surface or the source:
  - The one-pack-per-process rule is the server's own contract (`server.json` description; `Gate::new` in `src/mcp.rs` holds exactly one `LoadedPack` and one audit path).
  - The audit-vs-enforce distinction is in both check tools' live descriptions and in `src/core.rs` (`would_deny` is set on a match; `overall` denies only when an applicable enforce-mode check denies).
  - The audit-append warning is literal: `check_text` and `check_asset` in `src/mcp.rs` call `audit::append_records` on every call, and a failed append fails the call (`audit log write failed: …`).
  - The string is **DRAFT ONLY** — this doc sets nothing in `get_info`.

## 2. Capability declarations

- **Source:** the live `server/discover` result (installed server, 2026-12-11).
- **Current declarations, as returned:**

```json
"capabilities": {
  "extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } },
  "resources": {},
  "tools": {}
}
```

- **Net:**
  - The declared set is already honest.
  - The only capability-class gap is not in this object at all — it is the missing `instructions` (§1), which the era carries on the discover result, not inside `capabilities`.

### completions

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - No surface exists for completions to attach to: live `prompts/list` returns `[]` and `resources/templates/list` returns `[]` (see §4).
  - Declaring it would promise a handler with nothing to complete.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (only if a surface existed — pratique enters nothing):

```json
"completions": {}
```

### experimental

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server offers no experimental, non-standard capability.
  - Everything it does is in the era's core surface or the one declared extension.
- **Cite:** [MCP schema — `experimental` capability map](https://modelcontextprotocol.io/specification/2026-07-28/schema)
- **What you enter** (pratique enters nothing):

```json
"experimental": {}
```

### extensions

- **Current:** `io.modelcontextprotocol/ui` with `mimeTypes: ["text/html;profile=mcp-app"]`
- **Recommended:** keep, unchanged
- **Why:**
  - Backed in code: `src/app.rs` serves the gate-status view as the `ui://pratique/gate-status` resource, and `pratique_gate_status`'s tool definition carries the `_meta.ui.resourceUri` link.
  - Verified live: the extension is in discover, the resource is in `resources/list`, and the link is on the tool in `tools/list`.
  - Caveat (see §6): the backing `src/app.rs` exists on the installed commit `3780c33` but not on `main` — a rebuild from `main` silently drops this declaration.
- **Cite:** [MCP — Extensions overview](https://modelcontextprotocol.io/extensions/overview)
- **What you enter:**

```json
"extensions": { "io.modelcontextprotocol/ui": { "mimeTypes": ["text/html;profile=mcp-app"] } }
```

### logging

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server emits no `notifications/message`; diagnostics go to stderr only (`serve_stdio` doc comment in `src/mcp.rs`).
  - Logging is also deprecated in the 2026-07-28 era.
  - Nothing to declare.
- **Cite:** [MCP — Logging](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/logging)
- **What you enter** (pratique enters nothing):

```json
"logging": {}
```

### prompts

- **Current:** undeclared
- **Recommended:** stay undeclared
- **Why:**
  - The server defines no prompts (live `prompts/list` → `[]`).
  - Its guidance to callers belongs in `instructions` (§1), not in prompt templates it does not have.
- **Cite:** [MCP — Prompts](https://modelcontextprotocol.io/specification/2026-07-28/server/prompts)
- **What you enter** (pratique enters nothing):

```json
"prompts": { "listChanged": false }
```

### resources

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: `list_resources` returns exactly one resource (the Apps gate-status view, `src/app.rs::status_resource`) and `read_resource` renders it at read time from a fresh in-memory `gate_status` snapshot; any other URI is a typed refusal (`unknown resource: …`).
  - No `subscribe` — no resource-update notifications exist; a read runs no checks, reads no audit log, and touches no files.
  - No `listChanged` — the list is one static entry per build; both flags correctly absent.
- **Cite:** [MCP — Resources](https://modelcontextprotocol.io/specification/2026-07-28/server/resources)
- **What you enter:**

```json
"resources": {}
```

### tools

- **Current:** declared `{}`
- **Recommended:** keep `{}`
- **Why:**
  - Backed: 3 tools served from compiled-in definitions (`Gate::tool_definitions()` in `src/mcp.rs`).
  - No `listChanged` — the tool list cannot change within a build (it can differ between processes only because a different `--pack` is loaded, which is a different server instance), so the flag's absence is accurate.
- **Cite:** [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter:**

```json
"tools": {}
```

## 3. Per-tool annotations

- **Source:** live `tools/list` against the installed server — **3 tools**, and every one carries `readOnlyHint`, `destructiveHint`, and `idempotentHint` explicitly; `openWorldHint` is unset on all three, so the spec default applies there.
- **In source:** annotations are written per tool inside `Gate::tool_definitions()` (`src/mcp.rs`) — no blanket helper.
- **Cite:** [MCP — Tools (annotations)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)
- **What you enter — the read profile (recommended form, with `openWorldHint` made explicit):**

```json
"annotations": { "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false }
```

- **What you enter — the check profile (recommended form; see the idempotent correction in the table):**

```json
"annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }
```

- **What each hint means** (spec wording, [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)):
  - **`readOnlyHint`** — if true, the tool does not modify its environment.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`destructiveHint`** — if true, the tool may perform destructive updates to its environment; if false, the tool performs only additive updates.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`idempotentHint`** — if true, calling the tool repeatedly with the same arguments will have no additional effect on its environment.
    - Meaningful only when `readOnlyHint` is false.
    - Default when omitted: **false**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **`openWorldHint`** — if true, the tool may interact with an "open world" of external entities; if false, the tool's domain of interaction is closed.
    - The schema's own example: the world of a web search tool is open, whereas that of a memory tool is not.
    - Default when omitted: **true**.
    - Cite: [MCP schema — `ToolAnnotations`](https://modelcontextprotocol.io/specification/2026-07-28/schema)
  - **Standing caveat (the schema's own note):** all annotation properties are *hints* — they are not guaranteed to faithfully describe tool behaviour, and clients should never make tool-use decisions based on annotations received from untrusted servers.
    - Cite: [MCP — Tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

### All tools

- **Reading the table:**
  - `openWorld` shows `unset → T (spec default)` as the current value on every row, because no tool sets `openWorldHint`.
  - The recommended `openWorld` is **F** on every row: pratique interacts only with its one loaded pack and its own audit log — a closed domain by the schema's own example.
  - The bolded cells are this section's real findings.

| Tool | readOnly | destructive | idempotent | openWorld | Justification (from source) |
|---|---|---|---|---|---|
| pratique_check_text | F | F | **T → F** | unset → T, **rec. F** | Not read-only: every call appends audit records (`audit::append_records` in `check_text`, `src/mcp.rs`) — correctly F. Destructive F is exact: the audit log is append-only (`src/audit.rs`) and the decision itself changes nothing else. Idempotent T is wrong under the spec wording: the *verdict* is pure (`decide()` in `src/core.rs` holds no state), but a repeat call appends a second set of audit records with a new timestamp — an additional effect on the environment. A client that retries idempotent calls freely would double-write the audit trail of an enforcement gate. |
| pratique_check_asset | F | F | **T → F** | unset → T, **rec. F** | Same shape as `pratique_check_text`: `check_asset` appends audit records on every call (subject hash from the structured metadata, never the raw metadata), the write is additive only, and the verdict (`decide_asset` / `decide_upload` in `src/core.rs`) is pure — so readOnly F and destructive F stand, and idempotent falls for the same audit-append reason. |
| pratique_gate_status | T | F | T | unset → T, **rec. F** | Pure read: `gate_status` (`src/status.rs`) builds the payload from the in-memory pack; the handler runs no checks, writes no audit record, and touches no files (also the backing call for the Apps resource). Current T/F/T is exact; only the unset `openWorldHint` misdescribes it. Verified live: the call returns the pack identity, checks, modes, and per-file SHA-256 provenance. |

- **Structural note:** because annotations are literal per-tool JSON in `tool_definitions()`, both corrections (idempotent on the two checks, explicit `openWorldHint` on all three) are per-tool edits — no new profile machinery is needed. That is part of gaps 2 and 3 in §6.

## 4. Completions candidates

- **Verdict: none — plainly, with the evidence.**
- **Why:**
  - Completions attach to prompt arguments and resource-template variables.
  - Live probes of the installed server return `prompts: []` and `resourceTemplates: []`.
  - The single resource is a fixed URI (`ui://pratique/gate-status`) with no template variables.
  - There is no argument surface a `completion/complete` handler could serve, so the `completions` capability stays undeclared (§2).
- **The near-miss worth recording:**
  - `pratique_check_text`'s `lane` and `kind` arguments and `pratique_check_asset`'s `purpose` argument are chosen from small server-held sets — but those sets are already closed `enum`s in the tools' `inputSchema`s, and completions do not apply to tool arguments in any case — only to prompt arguments and resource-template variables.
  - The loaded pack's identity *looks* completable too, but there is no pack argument anywhere on the surface: the pack is chosen at launch (`--pack`), not per call.
  - If pratique ever grows prompts (e.g. a "gate" prompt taking a pack argument), that argument becomes the first real candidate, completing from the packs the operator has installed.
  - Until then: nothing to build.
- **Cite:** [MCP — Completion](https://modelcontextprotocol.io/specification/2026-07-28/server/utilities/completion)
- **What you enter** (the exchange shape, for when a surface exists — pratique serves none today):

```json
→ { "method": "completion/complete",
    "params": {
      "ref": { "type": "ref/prompt", "name": "gate" },
      "argument": { "name": "pack", "value": "qo" } } }

← { "result": { "completion": {
      "values": ["qompass"],
      "total": 1, "hasMore": false } } }
```

## 5. Structured-output candidates

- **The finding inverts the usual gap:**
  - Every one of the 3 tools already returns `structuredContent` on success.
  - None declares an `outputSchema`.
- **In source:** the `call_tool` handler (`src/mcp.rs`) sets `structured_content = Some(value)` on every success, alongside the compact-JSON text block.
  - Failures stay `isError` results carrying the typed refusal message as text, with no structured content — by design, and correctly so.
- **Verified live:** the `pratique_gate_status` call returns a `structuredContent` key mirroring its text payload; no tool in `tools/list` carries `outputSchema`.
- **Recommendation:** declare `outputSchema` — the emission already exists; the declaration is what lets clients validate and consume the verdict as data, which matters most for a gate whose whole output is a decision.
- **Cite:** [MCP — Tools (`outputSchema` / `structuredContent`)](https://modelcontextprotocol.io/specification/2026-07-28/server/tools)

- **Candidate 1 — pratique_check_text / pratique_check_asset** (the decision payload; both return the same `GateDecision` shape from `src/core.rs`)
  - Field set pinned from `GateDecision` and `CheckVerdict` in `src/core.rs`; the asset form's `subject_kind` is the asset subject's kind tag.
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "pack_id": { "type": "string" }, "pack_lane": { "type": "string" }, "subject_lane": { "type": "string" }, "subject_kind": { "type": "string" }, "overall": { "enum": ["allow", "deny"] }, "checks": { "type": "array", "items": { "type": "object", "properties": { "check_id": { "type": "string" }, "applicable": { "type": "boolean" }, "mode": { "type": "string" }, "verdict": { "enum": ["allow", "deny"] }, "would_deny": { "type": "boolean" }, "reason_codes": { "type": "array", "items": { "type": "string" } }, "matched_terms": { "type": "array", "items": { "type": "string" } } } } } }, "required": ["pack_id", "overall", "checks"] }
```

- **Candidate 2 — pratique_gate_status** (the pack provenance payload)
  - Field set pinned from `gate_status` in `src/status.rs`, and observed live in full.
  - **What you enter:**

```json
"outputSchema": { "type": "object", "properties": { "pack_id": { "type": "string" }, "lane": { "type": "string" }, "pack_version": { "type": "string" }, "pack_dir": { "type": "string" }, "audit_log": { "type": "string" }, "checks": { "type": "array", "items": { "type": "object", "properties": { "id": { "type": "string" }, "type": { "type": "string" }, "enabled": { "type": "boolean" }, "mode": { "type": "string" } } } }, "rules": { "type": "object", "properties": { "provenance": { "type": "string" }, "sources": { "type": "array", "items": { "type": "object", "properties": { "file": { "type": "string" }, "sha256": { "type": "string" }, "entries": { "type": "integer" } } } } } } }, "required": ["pack_id", "lane", "checks", "rules"] }
```

- **What stays text: error results, deliberately.**
  - A refusal is a sentence with a typed message (`unknown lane: …`, `unknown purpose: …`, `missing or non-string argument: text`, `audit log write failed: …`).
  - Forcing it into a schema would spend the schema budget where no client needs machine shape.
  - The `isError` flag already carries the machine-readable part.

## 6. Gaps summary — the backlog this doc creates, ordered by value

- **1. No `instructions`.**
  - The highest-leverage gap: every client session currently meets pratique as a bare tool list, on the one fleet server whose verdicts are routinely misread without the mode rule (audit-mode `would_deny` is not a denial) and whose pack identity is invisible until `pratique_gate_status` is called.
  - Fix: set the §1 string in `get_info`. One string, no surface change.
- **2. Both check tools are annotated idempotent while every call appends to the audit log.**
  - `pratique_check_text` and `pratique_check_asset` carry `idempotentHint: true`; the verdict is pure, but a repeat call appends a second set of timestamped audit records — an additional effect on the environment, against the spec's wording for the hint.
  - On an enforcement gate, the audit trail is the evidence; a client that freely retries "idempotent" calls pollutes it.
  - Fix: `idempotentHint: false` on both check tools in `tool_definitions()` (§3).
- **3. `openWorldHint` is unset on all 3 tools, so the spec default (true) misdescribes a closed gate.**
  - Pratique interacts only with its one loaded pack and its own append-only audit log; nothing on the surface reaches an open world.
  - Fix: set `openWorldHint: false` explicitly on all three tools (§3).
- **4. `outputSchema` declared on 0 of 3 tools while all 3 already return `structuredContent`.**
  - The payload discipline exists; the declaration doesn't — and this server's payloads are decisions and provenance records, the fleet's clearest case for machine-validated output.
  - Fix: pin the two shapes in §5 (the `GateDecision` shape is already a named struct in `src/core.rs`) and declare them. Pure declaration work against an existing behaviour.
- **5. DIVERGENCE — the installed surface is not reproducible from `main`.**
  - The installed binary and the `/opt` specs stamp source commit `3780c33`, the tip of `pax/pratique-apps-20261209`; `main` (`ce10ba8`) is its ancestor and its tree has no `src/app.rs`.
  - A rebuild from `main` silently drops the extensions declaration, the `ui://pratique/gate-status` resource, and `pratique_gate_status`'s `_meta.ui` link, while the card keeps advertising them.
  - Fix (an Owner act, not this doc): land the Apps lineage on `main`.
- **6. `ping` answers `-32601` instead of an empty result.**
  - Observed live; the era guard / SDK framing admits discover and the list/call surface but not `ping`.
  - Low value on its own — clients that health-check with `ping` read the server as broken — but named so it is not rediscovered per client.
- **Everything else probed needs no work:**
  - The capability declarations, including the extensions declaration (subject to gap 5's landing)
  - The remaining annotation values (`readOnlyHint` and `destructiveHint` on all three tools)
  - The absence of completions and prompts
