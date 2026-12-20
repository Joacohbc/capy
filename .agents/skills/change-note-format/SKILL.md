---
name: change-note-format
description: Change .capynote notes — blocks, runs, chips, limits, staging or git history — while keeping v3 output byte-stable (golden tests) and forward-compatibility with the multimedia editor (v4). Use for edits in app/src/notes, crates/capy-note or app/src-tauri/src/notes.rs.
---

# change-note-format

**Entry rule (D23–D24):** the file format is a contract with the multimedia editor. A v3 note must keep its golden `note.md` output and `doc.json` schema; a v4 note must survive a round trip through capy without losing fields the multimedia editor added.

## Rules

- **Preserve unknown fields** of blocks, runs, chips and `meta.json` on save. Chip extras live in `image.extra` and are re-emitted by `serializeNodes`; never rebuild objects from a whitelist of known keys.
- **Associated files:** a chip may carry `files: [{ archivePath, assetName }]`. Stage them on open, include them in the zip with the parent chip's `NN-` prefix, rewrite `archivePath` on save, and never treat them as images, previews, attachments or prompt-export assets. Deduplicate repeated paths per chip and paths owned by chips; duplicate chips may share an associated file (the asset plan points both at the first export name), and read `stagedName` only from the asset lookup; dedup is not a limit.
- **Version:** stays v3 unless a chip has `media: "video" | "audio"`; then v4 (`MEDIA_DOC_JSON_VERSION`). Images never carry `media`. Above v4, notes open read-only (`isReadOnlyVersion`) and Rust `note_save`/`pack` refuse to write them.
- **Thresholds warn, safety blocks:** warning thresholds live in `capynote-core` (a single Rust owner) and, until part B, in `app/src/notes/doc.js` (editing via `thresholdWarnings`); `crates/capy-note/src/archive.rs` only keeps numeric compatibility aliases read by the Vitest alignment test. Crossing a threshold asks for confirmation and then continues without truncating content. Only unsafe paths (`is_plain_name`, no `..` or absolute paths), insufficient free disk space (including staging assets on a history jump), insufficient free memory (structural scanner over `doc.json`/`meta.json` and history import budget), lying zip headers, and newer versions block. `note_inspect` runs before `note_open`.
- **Binary data** crosses IPC as raw bytes (`file_bytes`, `note_stage_bytes`), never base64/JSON.
- **Atomic writes** (`.tmp` + `rename`); a failed save never truncates the user's file.
- **Staging** (`$XDG_STATE_HOME/capy/notes/<panelId>/`) lives as long as the panel; tokens `[A-Za-z0-9_-]{1,64}`.
- **History:** `capynote-history` in memory through `crates/capy-note/src/history.rs` (import bundle → status/checkpoint/jump/trim → export bundle), ≤ 80 commits (`MAX_COMMITS`), `main` + `refs/capy/tip`. No git CLI or repo on disk; history is always available and the original bundle is kept intact if import fails. The core validates the fixed tree shape of every reachable commit and the jump target, enforces a memory budget on import, and jump checks staging space/inodes/memory before writing assets `0644`; there is no checkout, attributes override or symlink handling anymore.

## Steps

1. Model change in `doc.js` (block/run shape, markdown export) and the DOM mapping in `dom.js`; editing behavior in `NotePanel.svelte` / `editing.js`.
2. Archive, threshold or safety-check change in `crates/capy-note/src/archive.rs`; history in `history.rs`; Tauri commands in `app/src-tauri/src/notes.rs`.
3. New block or chip type: decide whether it fits v3 or needs v4 (like media chips). Never write a v4-only construct into a v3 file.

## Verification

- `app/src/notes/notes.test.js`: `doc.json ↔ DOM` round trip, golden markdown output for v3, unknown fields kept, v3/v4 selection.
- `cargo test -p capy-note`: zip round trip, warning inspection, safety blocks (paths, free space, lying headers, newer versions), history bundle restore.
- `perf-gate` with a 7-image note (UI ≤ +40 MB, no `idle` regression).

## Docs

`.docs/notes.md` (format tables, warning thresholds, safety blocks, versions), `.docs/security.md` (Notas), `.docs/context.md` (Bloque / Run / Chip / Formato), `.docs/manual.md` (Notas), `.docs/third-party.md` §3 if more adapted code is added.
