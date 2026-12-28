---
name: capy-compress
description: Audit and compress capy's .docs/ (especially architecture.md, domain-model.md and web.md), AGENTS.md, .docs/context.md, .agents/skills/ and .agents/agents/ to remove duplicates, accumulated notes, redundant clarifications and prose bloat, reducing token use while preserving every invariant, Dn decision and attribution. Use when docs grow, repeat themselves or cost too much context.
argument-hint: "[audit|apply] [optional path or scope, e.g. .docs/architecture.md]"
---

# Compress documentation (`audit | apply`)

Agent sessions accumulate one-off notes, incremental `Dn` caveats, and repeated clarifications; this skill distills them into a single source of truth per topic.

Default mode is **`audit`** (read-only). Only edit files when invoked as `/capy-compress apply` or after the user confirms the audit report.

## What to audit (7 axes)

1. **Accumulated `Dn` rows and notes** (`.docs/architecture.md` §5, `.docs/domain-model.md`): merge caveats about the same entity, state machine, or decision into one crisp rule. A `Dn` row holds the decision, its *why*, and the rejected alternative; behavior detail moves to the owning doc (`web.md`, `notes.md`, `daemon.md`, `plugins.md`…) and the row links to it. Mark superseded decisions, never renumber.
2. **Cross-doc duplication:** invariants, commands, limits, or tables repeated across `AGENTS.md`, `.docs/`, skills, and agents. Keep one owning section (per the `capy-load-context` table) and replace the copies with a short link. `.docs/manual.md` is written for users: it may restate visible behavior, but not internals.
3. **Repeated clarifications and prose bloat:** turn multi-paragraph explanations and giant table cells into single-line bullets or `MUST`/`NEVER` rules. `AGENTS.md` stays under ~150 lines.
4. **`.docs/context.md` and `capy-load-context` bloat:** glossary entries are `Término | Código | Definición breve + link`, not full specs; routing rows are `Area → sections/skills`, not summaries.
5. **Framework boilerplate and facts visible in the code:** remove explanations of Tauri, Svelte, or Rust basics, folder listings, and signatures. Keep reasons, traps, external constraints, and exact commands.
6. **Stale drift:** orphaned `.docs/wayfinder/*.md` trackers of finished work, and statements that contradict the code (**the code wins**; verify first).
7. **Third-party inventory excess** (`.docs/third-party.md` §5): compare it with `app/package.json`, `Cargo.toml`, and the lockfiles, and flag framework, build/test tools, and generic plumbing; dependencies of dependencies without a written reason; versions that differ from the lockfile; comparisons that belong in a `Dn`.

## Guardrails (never compress away)

- **Zero invariant loss:** domain invariants, forbidden transitions, security rules, `Dn` IDs, named limits, exact commands, and file/symbol references stay.
- **Attribution is never lost:** never delete the origin or license of anything capy distributes (fonts, icons, adapted code, bundled packages). Move it first, confirm it is in its new place, then remove the old copy. If you cannot tell whether something is distributed, keep it and ask.
- **Links and anchors:** never break the section numbers that `capy-load-context`, skills, and agents cite (`web.md` §3, `security.md` §8…) or relative links.
- **Languages:** `.docs/*.md` and `README.es.md` in standard neutral Spanish; `README.md`, `AGENTS.md`, skills, and agents in English.

## Steps

1. **Baseline:** `wc -l -c AGENTS.md .docs/*.md .agents/skills/*/SKILL.md .agents/agents/*.md` for the target scope.
2. **Scan and cross-check** the target files on the 7 axes, verifying each contradiction against the code before proposing a merge or deletion.
3. **`audit`:** present the Compression Report (findings by owning file, proposed consolidations, estimated savings) and ask whether to apply it.
4. **`apply`:** edit `AGENTS.md`, skills, and agents directly, and `.docs/` under the rules of `doc-editor`. Then check that every relative link and cited section resolves, run `grep -rnE "\b(tenés|podés|hacé|fijate|borrá|agregá|acá|vos)\b" .docs/ README.es.md --exclude-dir=wayfinder`, and measure again.

## Output

- **Size delta:** `File | Before (lines / ~tokens) | After (lines / ~tokens) | Saved`.
- **Consolidations:** `Owning section ← removed or linked duplicates`.
- **Verification:** links, neutral Spanish, and confirmation that no invariant, `Dn` ID, or attribution was dropped.
