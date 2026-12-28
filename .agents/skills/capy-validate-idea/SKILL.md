---
name: capy-validate-idea
description: Critically validate a raw product or technical idea for capy against .docs/ (product, design, architecture D1–Dn, domain-model, security, daemon, notes, plugins) to evaluate fit, surface contradictions or performance/complexity risks, and propose concrete improvements before writing code. Read-only by default.
argument-hint: "[raw idea description]"
---

# Validate raw idea

Read-only by default. Be constructively critical (anti-sycophancy): surface real tensions, RAM/CPU costs, hidden edge cases, and simpler alternatives before any code is written.

## Steps

1. **Read governing docs:** inspect the `.docs/` files relevant to the idea:
   - `.docs/product.md` (single-actor scope, v1 goals, performance budgets)
   - `.docs/design.md` (design tokens, VS Code theme boundary, visual restraint)
   - `.docs/architecture.md` (process split `capy` vs `capyd`, Tauri-free crates, decisions `D1..Dn`)
   - `.docs/domain-model.md` and `.docs/security.md` (layout/buffer/git/agent invariants, threat model)
   - Area-specific docs when touched (`.docs/daemon.md`, `.docs/notes.md`, `.docs/plugins.md`, `.docs/i18n.md`, `.docs/releases.md`)
2. **Evaluate across 5 axes:**
   - **Product & Domain Fit:** does it solve a real problem for the local developer running coding agents, or add bloat outside capy's scope?
   - **Design & UX Impact:** does it fit `.docs/design.md` (token-driven chrome, keyboard-first, no visual noise) or add friction?
   - **Architectural & Invariant Cost:** does it violate any `Dn` decision, the `capyd`/UI split, Tauri-free crate boundaries, `.carpi` v3 compatibility, security hardening, or RAM/CPU/latency budgets (`.docs/testing.md` §3)?
   - **Operational & Maintenance Tension:** does it require a `PROTOCOL_VERSION` bump, new IPC/binary channel, plugin permission, or cross-platform/packaging work?
   - **Refinement & MVP:** how can the idea be simplified, reframed, or sliced for maximum value with minimum complexity?

## Output

- **Verdict:** `Proceed` | `Pivot / Adjust` | `Defer` | `Discard`
- **Alignment & Strengths** (with `.docs/` references)
- **Tensions, Risks & Contradictions** (citing specific `Dn` decisions, invariants, or budgets)
- **Concrete Improvements / Suggested MVP**
- **Next Step (ask, do not auto-write):** offer the matching workflow — `/capy-fix` for a tiny localized tweak, `/capy-task plan` for a single feature, or `/capy-big-plan plan` for a multi-slice initiative.
