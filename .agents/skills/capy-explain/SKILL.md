---
name: capy-explain
description: Read-only high-level explanation of a task, business flow, module, or diff in capy, grounded in real code and supported by syntax-safe Mermaid diagrams.
argument-hint: "[task, flow, module, or branch/PR]"
---

# Explain with visual diagrams

Read-only skill. Never edit files or switch branches.

## Steps

1. **Load context:** run `capy-load-context` for the topic's areas and read the real code (`crates/`, `app/src/`, `app/src-tauri/`, `plugins/`). Never guess — the code is the sole empirical truth.
2. **Synthesize the high-level view:** focus on *why* it exists, which process/crate owns the state (`capyd` vs `capy` WebView vs Tauri backend), what data or frames move across IPC/socket, and which invariants (`AGENTS.md` MUST/NEVER, `D1..Dn`) govern it.
3. **Render 1–2 syntax-safe Mermaid diagrams:**
   - Choose the best fit: `flowchart LR`/`TD` (architecture/pipeline), `sequenceDiagram` (UI ↔ Tauri ↔ `capyd` interactions), `stateDiagram-v2` (agent or buffer lifecycle), or `erDiagram` (layout/note/data ownership).
   - **Syntax rules:** quote node labels containing parentheses or special characters (`id["capyd (PTY owner)"]`); never use HTML tags inside labels; keep diagrams readable (<= 12 nodes per diagram).

## Output

1. **Executive Summary** (3–5 bullets: purpose, ownership, end-to-end flow, or what changed).
2. **Visual Diagram(s)** (1–2 Mermaid blocks).
3. **Key Invariants & Entry Points** (clickable `file://` references where the user can inspect details).
