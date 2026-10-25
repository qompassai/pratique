# Pratique — brief (IDEA-0091)

Name ruled by Owner 2026-10-25 (pratique: the clearance a ship is granted to
enter port once inspection passes; crates.io name verified free the same day).
Owner exception to the skill-first rule, on the Lovense MCP precedent:
NTRanch already has one bespoke server justified by enforcement; pratique is
the second instance of that shape. NTRanch-internal only — never in the
ai.qompass registry, never on qompass.ai.

## Purpose

The adult lane's standing rules currently live in prose and memory, and they
get broken by hand — the cast-law violation of 2026-10-25 (Light Show names
keyed into Strobe content, caught and fixed the same turn) is the evidence.
Pratique makes those rules a machine gate: one decide()-class server every
adult-lane producer calls before content registers, ships, or uploads.

## Generalization (Owner amendment, 2026-10-25)

The engine is generic; the rule packs are lane-separated. The decide() core,
matching, audit log, and MCP surface contain no lane-specific logic — all
rule content lives in a **pack**: a named data bundle {pack_id, lane, rules,
per-check config}. A process loads exactly one pack; packs never merge;
pack_id + lane are stamped in every audit record and status response; audit
logs are per-pack. Two packs ship: `ntranch` (the six-check set below, S1 =
its three text checks) and `qompass` (estate rules reused as data: the
name-scrub rule and the "clean room" terminology ban). This follows the
atelier precedent — one engine, config-selected lane profiles, disjoint
data — and corrects the original brief's framing: the name rule was always
estate-wide (2026-10-20), never NTRanch-only. "Pratique" names the engine
(clearance is lane-neutral); deployments are pratique + one pack.

## Contract

- Pure `decide(check, subject) -> allow | deny(reason_code, detail)` core,
  Lovense-style: no hidden state in the decision, every input explicit.
- Append-only audit log of every decision (subject hash, check, verdict,
  reason) — the gate's own memory, reviewable.
- Per-check mode: `audit` (report only) or `enforce` (deny). Adoption path:
  every check starts in audit; the Owner flips checks to enforce one at a
  time. Fail-closed on denied content; uploads never fail-open.

## Checks (v1)

1. **Cast law** — Strobe-bound text/metadata may not contain Light Show cast
   names; Strobe names must resolve against CHARACTERS.md (the authority).
2. **Name rule** — NTRanch artifacts may not contain the Owner's personal
   name (studio attribution only).
3. **Lane stamp** — assets entering the catalog must carry a valid lane
   profile stamp (atelier already stamps; pratique verifies).
4. **Two-model rule** — a character asset registration that would create a
   third canonical model (beyond chibi base + one adult model) is denied.
5. **Blocklist screening** — the 12-term blocklist as one shared service, so
   no producer re-implements (or forgets) it.
6. **Upload gate** — Hugging Face uploads denied without a Q-ATELIER-6
   license determination on record for the model family.

## Consumers

Atelier (ntranch lane), the corpus factory, the HF upload path, the rose
drafting lane. Future consumers (storefront skill, play analytics) call the
same gate rather than restating rules.

## Non-goals

Not a generator, not a catalog (catq owns queries), not a policy author —
the rules it enforces are the Owner's recorded rulings; pratique carries
them, it does not invent them. No SFW-lane service: NTRanch-only by design.

## Stages (each gated, tests half validation / half adversarial)

- S1: decide() core + audit log + text checks (cast law, name rule,
  blocklist) in audit mode.
- S2: asset checks (lane stamp, two-model via catalog) + mode flips.
- S3: upload-gate wiring on the HF path.

## Open questions for the Owner

1. Mode-flip authority: Pax flips a check audit→enforce after a clean audit
   window, or every flip is an Owner word? (Recommendation: Owner word —
   it's a consequential class.)
2. Scan scope for the name rule: file contents only, or commit messages and
   branch names too? (Recommendation: contents + commit messages.)
3. Build timing: after the fathom schema freeze, or in parallel now?
   (Recommendation: parallel — pratique shares no seam with fathom.)
