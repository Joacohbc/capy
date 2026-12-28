---
name: capy-change-note-format
description: Change .carpi notes — blocks, runs, chips, limits, staging or git history — while keeping v3 output byte-stable (golden tests) and forward-compatibility with the multimedia editor (v4). Format/editor changes happen in the sibling carpinote checkout (../capynote); capy changes stay in crates/capy-note, app/src-tauri/src/notes.rs and app/src/notes CapyHost/CapyNotePanel.
---

# capy-change-note-format

**Entry rule (D23–D24, D51):** the file format is a contract with the multimedia editor and now lives in carpinote (`../capynote`). A v3 note must keep its golden `note.md` output and `doc.json` schema; a v4 note must survive a round trip through capy without losing fields the multimedia editor added. Do not reintroduce a JS note model in capy: carpinote's `packages/editor` and `packages/core-wasm` are reused through `CapyHost`.

## Rules

- **Format changes happen in carpinote:** blocks, runs, chips, `doc.json ↔ note.md`, DOM editing, thresholds and version rules live in `../capynote` (`crates/carpinote-core`, `crates/carpinote-history`, `packages/core-wasm`, `packages/editor`). In capy, keep `crates/capy-note` as the thin host (staging, disk/memory checks, atomic writes, remote cache), `app/src-tauri/src/notes.rs` to the unchanged command API and `app/src/notes/{CapyHost,CapyNotePanel}` as the `NoteHost` bridge. Never edit carpinote from a capy task; report carpinote bugs there.
- **Preserve unknown fields** of blocks, runs, chips and `meta.json` on save. Chip extras live in `image.extra` and are re-emitted by carpinote's `serializeNodes`; never rebuild objects from a whitelist of known keys.
- **Associated files** (`files` on a chip): stage on open, zip with the parent chip's `NN-` prefix, rewrite `archivePath` on save; never treat them as images, previews, attachments or prompt-export assets. Read `stagedName` only from the asset lookup, never from the JSON. Rules in `.docs/notes.md` §1.
- **Version:** stays v3 unless a chip has `media: "video" | "audio"`; then v4 (`MEDIA_DOC_VERSION`). Images never carry `media`. Above v4, notes open read-only (`isReadOnlyVersion`) and Rust `note_save`/`pack` refuse to write them.
- **Thresholds warn, safety blocks:** warning thresholds live only in `carpinote-core`; crossing one asks for confirmation and then continues without truncating content. Only unsafe paths, insufficient disk space, inodes or memory, lying zip headers and newer versions block, plus the 250 MiB transfer cap for notes on an SSH host. Margins and formulas: `.docs/notes.md` §1.
- **Binary data** crosses IPC as raw bytes (`note_asset_bytes`, `note_media_bytes`, `note_stage_bytes`), never base64/JSON.
- **Atomic writes** (`.tmp` + `rename`); a failed save never truncates the user's file.
- **Staging and drafts:** staging (`$XDG_STATE_HOME/capy/notes/<panelId>/`) lives as long as the panel; tokens are `[A-Za-z0-9_-]{1,128}` and never `drafts`. Drafts are keyed by document, not panel (`.docs/notes.md` §3).
- **History:** in memory through `crates/capy-note/src/history.rs`, ≤ 80 commits (`MAX_COMMITS`), `main` + `refs/capy/tip`; no git CLI or repo on disk. Every reachable tree must match the fixed shape, and a failed import keeps the original bundle intact.

## Steps

1. Format, model, DOM, threshold or version change: it is a separate task in the carpinote repository (`crates/carpinote-core`, `packages/editor`, `packages/core-wasm`, with its tests and docs). Stop the capy task and tell the user what carpinote needs. Once it lands there, move `.capynote-rev` with `capy-best-practices` and adapt capy in the same commit; never copy the JS editor back into capy.
2. Capy-side change: staging and safety-check logic in `crates/capy-note/src/archive.rs`; history in `history.rs`; Tauri commands in `app/src-tauri/src/notes.rs` (keep the existing `note_*` names and signatures unless the task changes them); host bridge in `app/src/notes/capyHost.js`.
3. New block or chip type: decide whether it fits v3 or needs v4 (like media chips). Never write a v4-only construct into a v3 file.

## Verification

- `../capynote`: `pnpm -r build && pnpm test` covers `doc.json ↔ DOM` round trip, golden markdown output for v3, unknown fields kept, v3/v4 selection and the editor components.
- `app/src/notes/capyHost.test.js` (in capy): `CapyHost` with mocked invoke (open, draft restore, save with expected version, staging, history status/checkpoint/jump, historyError, actions).
- `cargo test -p capy-note`: zip round trip, warning inspection, safety blocks (paths, free space, lying headers, newer versions), history bundle restore.
- `cd app && pnpm test && pnpm build`, then `cargo check --workspace` (build carpinote first so `packages/core-wasm/pkg/` exists).
- `perf-gate` with a 7-image note (UI ≤ +40 MB, no `idle` regression).

## Docs

`.docs/notes.md` (format tables, warning thresholds, safety blocks, versions), `.docs/security.md` (Notas), `.docs/context.md` (Bloque / Run / Chip / Formato), `.docs/manual.md` (Notas), `.docs/third-party.md` §5 for the carpinote packages, `.docs/dev-environment.md` (sibling checkout and build order).
