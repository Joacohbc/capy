---
name: change-note-format
description: Change .capynote notes — blocks, runs, chips, limits, staging or git history — while keeping v3 output byte-stable (golden tests) and forward-compatibility with the multimedia editor (v4). Use for edits in app/src/notes, crates/capy-note or app/src-tauri/src/notes.rs.
---

# change-note-format

**Entry rule (D23–D24):** the file format is a contract with the multimedia editor. A v3 note must keep its golden `note.md` output and `doc.json` schema; a v4 note must survive a round trip through capy without losing fields the multimedia editor added.

## Rules

- **Preserve unknown fields** of blocks, runs, chips and `meta.json` on save. Never rebuild objects from a whitelist of known keys.
- **Version:** stays v3 unless a chip has `media: "video" | "audio"`; then v4 (`MEDIA_DOC_JSON_VERSION`). Images never carry `media`.
- **Limits live twice** — `app/src/notes/doc.js` (editing) and `crates/capy-note/src/archive.rs` (read/write). Change both in the same commit.
- **Zip safety:** reject absolute or `..` paths, oversize archives and asset counts above the cap; asset names through `is_plain_name`.
- **Binary data** crosses IPC as raw bytes (`file_bytes`, `note_stage_bytes`), never base64/JSON.
- **Atomic writes** (`.tmp` + `rename`); a failed save never truncates the user's file.
- **Staging** (`$XDG_STATE_HOME/capy/notes/<panelId>/`) lives as long as the panel; tokens `[A-Za-z0-9_-]{1,64}`.
- **History:** git CLI, ≤ 80 commits (`MAX_COMMITS`), `main` + `refs/capy/tip`. Without `git`, history turns off and the bundle is kept intact.

## Steps

1. Model change in `doc.js` (block/run shape, markdown export) and the DOM mapping in `dom.js`; editing behavior in `NotePanel.svelte` / `editing.js`.
2. Archive or limit change in `crates/capy-note/src/archive.rs`; history in `history.rs`; Tauri commands in `app/src-tauri/src/notes.rs`.
3. New block or chip type: decide whether it fits v3 or needs v4 (like media chips). Never write a v4-only construct into a v3 file.

## Verification

- `app/src/notes/notes.test.js`: `doc.json ↔ DOM` round trip, golden markdown output for v3, unknown fields kept, v3/v4 selection.
- `cargo test -p capy-note`: zip round trip, limits, path rejection, history bundle restore.
- `perf-gate` with a 7-image note (UI ≤ +40 MB, no `idle` regression).

## Docs

`.docs/notes.md` (format tables, limits, versions), `.docs/context.md` (Bloque / Run / Chip / Formato), `.docs/manual.md` (Notas), `.docs/third-party.md` §3 if more adapted code is added.
