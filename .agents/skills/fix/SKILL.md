---
name: fix
description: Apply a small, localized surgical change in capy (bugfix, copy tweak, config fix, small polish) with minimal blast radius and zero ceremony. Automatically escalates to /task plan if the change exceeds surgical boundaries.
argument-hint: "[short description or bug report]"
---

# Surgical fix

Fast-track workflow for tightly scoped, localized changes. No Task Card, no formal plan, no heavy retrospective.

## Escalation Guardrail (Check First)

Stop immediately and escalate to `/task plan` if **any** of these conditions hold:
- The change touches **more than 3 code files** or crosses multiple architectural layers (e.g., `capyd`/`capy-proto` + UI).
- It alters **`PROTOCOL_VERSION` / `capy-proto` messages**, **`capy-term` frame format**, **`.capynote` v3/v4 format**, **plugin manifest/permissions**, or **security / process-spawning boundaries**.
- It depends on an **unsettled product, UX, or architectural decision**.

## Steps

1. **Minimal context:** run `load-context` strictly for the exact area and read only the target file and its direct callers.
2. **Reproduce (for bugs):** write a targeted failing test (Vitest next to the module or Rust test in the crate) or run deterministic reproduction steps first.
3. **Surgical patch:** apply the smallest change that fixes the root cause while preserving `AGENTS.md` invariants (including `t("...")` + `app/src/lib/locales/en.js` for any visible string, and alias imports inside `app/src`). **Strictly forbid drive-by refactors, unrelated renames, or opportunistic cleanup** outside the exact seam.
4. **Targeted verification:** delegate to `test-runner` on the affected frontend or crate suite only.
5. **Docs (only if needed):** delegate to `doc-editor` *only* if documented behavior, shortcuts, or `.docs/context.md` changed.
6. **Commit:** prepare one atomic Conventional Commit (`fix(<scope>): …` or `chore(<scope>): …`) in English explaining the *why*. Ask before committing or pushing unless already authorized.
