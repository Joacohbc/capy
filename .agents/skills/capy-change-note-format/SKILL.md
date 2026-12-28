---
name: capy-change-note-format
description: Change .carpi notes — blocks, runs, chips, limits, staging or git history — while keeping v3 output byte-stable (golden tests) and forward-compatibility with the multimedia editor (v4). Format/editor changes happen in the sibling carpinote checkout (../capynote); capy changes stay in crates/capy-note, app/src-tauri/src/notes.rs and app/src/notes CapyHost/CapyNotePanel.
---

# capy-change-note-format

**Entry rule (D23–D24, D51):** the file format is a contract with the multimedia editor and now lives in carpinote (`../capynote`). A v3 note must keep its golden `note.md` output and `doc.json` schema; a v4 note must survive a round trip through capy without losing fields the multimedia editor added. Do not reintroduce a JS note model in capy: carpinote's `packages/editor` and `packages/core-wasm` are reused through `CapyHost`.

## Rules

- **Format changes happen in carpinote:** blocks, runs, chips, `doc.json ↔ note.md`, DOM editing, thresholds and version rules live in `../capynote` (`crates/carpinote-core`, `crates/carpinote-history`, `packages/core-wasm`, `packages/editor`). In capy, keep `crates/capy-note` as the thin host (staging, disk/memory checks, atomic writes, remote cache), `app/src-tauri/src/notes.rs` to the unchanged command API and `app/src/notes/{CapyHost,CapyNotePanel}` as the `NoteHost` bridge. Never edit carpinote from a capy task; report carpinote bugs there.
- **Preserve unknown fields** of blocks, runs, chips and `meta.json` on save. Chip extras live in `image.extra` and are re-emitted by carpinote's `serializeNodes`; never rebuild objects from a whitelist of known keys.
- **Associated files:** a chip may carry `files: [{ archivePath, assetName }]`. Stage them on open, include them in the zip with the parent chip's `NN-` prefix, rewrite `archivePath` on save, and never treat them as images, previews, attachments or prompt-export assets. Deduplicate repeated paths per chip and paths owned by chips; duplicate chips may share an associated file (the asset plan points both at the first export name), and read `stagedName` only from the asset lookup; dedup is not a limit.
- **Version:** stays v3 unless a chip has `media: "video" | "audio"`; then v4 (`MEDIA_DOC_JSON_VERSION`). Images never carry `media`. Above v4, notes open read-only (`isReadOnlyVersion`) and Rust `note_save`/`pack` refuse to write them.
- **Thresholds warn, safety blocks:** warning thresholds live only in `carpinote-core` (a single Rust owner, re-exported by `crates/capy-note/src/archive.rs`); the editor asks `core.thresholdWarnings` from `packages/core-wasm`. Crossing a threshold asks for confirmation and then continues without truncating content. Only unsafe paths (`is_plain_name`, no `..` or absolute paths), insufficient free disk space (including staging assets on a history jump), insufficient free memory (structural scanner over `doc.json`/`meta.json` and history import budget), lying zip headers, and newer versions block. The editor inspects the archive bytes with `core.inspect` before opening; `note_inspect` remains available for path-level checks and remote caching.
- **Binary data** crosses IPC as raw bytes (`file_bytes`, `note_stage_bytes`), never base64/JSON. `CapyHost` uses `file_bytes`/`note_stage_bytes`/`note_open`/`note_save` and the history commands; `saveFile` decodes the packed archive through `packages/core-wasm` and hands the payload to `note_save`.
- **Atomic writes** (`.tmp` + `rename`); a failed save never truncates the user's file.
- **Staging** (`$XDG_STATE_HOME/capy/notes/<panelId>/`) lives as long as the panel; tokens `[A-Za-z0-9_-]{1,64}`.
- **History:** `carpinote-history` in memory through `crates/capy-note/src/history.rs` (import bundle → status/checkpoint/jump/trim → export bundle), ≤ 80 commits (`MAX_COMMITS`), `main` + `refs/capy/tip`. No git CLI or repo on disk; history is always available and the original bundle is kept intact if import fails. The core validates the fixed tree shape of every reachable commit and the jump target, enforces a memory budget on import, and jump checks staging space/inodes/memory before writing assets `0644`; there is no checkout, attributes override or symlink handling anymore.

## Steps

1. Format, model, DOM, threshold or version change: make it in `../capynote` (`crates/carpinote-core`, `packages/editor`, `packages/core-wasm`, with its tests and docs). Bump the relative `link:` dependency only if needed; never copy the JS editor back into capy.
2. Capy-side change: archive/threshold/safety-check logic in `crates/capy-note/src/archive.rs`; history in `history.rs`; Tauri commands in `app/src-tauri/src/notes.rs` (keep the part A API unchanged unless the task explicitly changes it); host bridge in `app/src/notes/capyHost.js`.
3. New block or chip type: decide whether it fits v3 or needs v4 (like media chips). Never write a v4-only construct into a v3 file.

## Verification

- `../capynote`: `pnpm -r build && pnpm test` covers `doc.json ↔ DOM` round trip, golden markdown output for v3, unknown fields kept, v3/v4 selection and the editor components.
- `app/src/notes/capyHost.test.js` (in capy): `CapyHost` with mocked invoke (open, draft restore, save with expected version, staging, history status/checkpoint/jump, historyError, actions).
- `cargo test -p capy-note`: zip round trip, warning inspection, safety blocks (paths, free space, lying headers, newer versions), history bundle restore.
- `cd app && pnpm test && pnpm build`, then `cargo check --workspace` (build carpinote first so `packages/core-wasm/pkg/` exists).
- `perf-gate` with a 7-image note (UI ≤ +40 MB, no `idle` regression).

## Docs

`.docs/notes.md` (format tables, warning thresholds, safety blocks, versions), `.docs/security.md` (Notas), `.docs/context.md` (Bloque / Run / Chip / Formato), `.docs/manual.md` (Notas), `.docs/third-party.md` §5 for the carpinote packages, `.docs/dev-environment.md` (sibling checkout and build order).
