---
name: capy-best-practices
description: capy's stack standards, external-tool conventions and dependency update protocol (Rust workspace, Svelte 5 + Vite frontend, carpinote pin, CI toolchain). Use when upgrading or adding dependencies, resolving CVEs or deprecations, moving the carpinote revision, or changing the toolchain, CI versions or how capy calls external tools.
argument-hint: "[audit|update|check] [optional package or scope]"
---

# capy stack practices & dependency updates

Code rules live in `.docs/code-conventions.md` and process rules in `.docs/security.md` §2; this skill covers the toolchain and dependencies. `X` is the devcontainer wrapper defined in `capy-run-local`.

## 1. Toolchain and gates

- **Where versions live:** crates in `Cargo.toml` (`[workspace.dependencies]` when shared) + `Cargo.lock`; frontend in `app/package.json` + `app/pnpm-lock.yaml`; Node and pnpm for CI in `.github/workflows/build.yml` (pinned twice: jobs `build` and `capyd-static`); Rust is `stable`; carpinote in `.capynote-rev`.
- **The gate is what CI runs:** `pnpm test`, `pnpm build`, `cargo test --workspace --release`, `cargo build --release`. There is no linter or formatter gate, and the workspace is **not** `cargo fmt`-clean: never reformat a file as a side effect of a change; match the surrounding style.
- **New compiler or Svelte warnings** from your change get fixed, not silenced.
- `capyd` and `capy-web` also ship as static `musl` builds for x86_64 and aarch64: a dependency of those crates (or of `capy-core`, `capy-rpc`, `capy-host`, `capy-proto`, `capy-term`) must not need a system library.

## 2. External tools and services

- Prefer a CLI the user already has (`git`, `gh`, `curl`, `ssh`, `tailscale`, `cloudflared`) over a new HTTP or protocol crate (D11, D38, D47). Spawn it with `argv`, bound its time (`--max-time` for `curl`) and its output, and handle the tool being missing with a Spanish error.
- Secrets go through `stdin` or the keyring (`app/src-tauri/src/secrets.rs`), never `argv`, logs, or files.
- Heavy frontend libraries (`mermaid`, `pdfjs-dist`, `github-markdown-css`) load with `import()` on demand.

## 3. Dependency update protocol

1. **Audit:** `X 'cd app && pnpm outdated; pnpm audit --prod'` and `X 'cargo update --dry-run --verbose'`. `cargo audit` is not installed in the devcontainer: say that Rust advisories were not checked, or ask before installing it there.
2. **Scope the bump:** patch and minor updates together; each major in its own commit with its migration notes. Never "update everything". Commit the lockfile with its manifest. Crates: `cargo update -p <crate>`, not a bare `cargo update`.
3. **Read the changelog** with `capy-research` before a major or any of these, which have extra contracts:

   | Dependency | Extra check |
   | --- | --- |
   | `alacritty_terminal` | Frame output: golden tests in `capy-term` and `app/src/terminal/`; `perf-gate` (`flood`, `latency`) |
   | `postcard`, `serde` | The wire encoding must not change; if it does, follow `capy-change-daemon-protocol` and bump `WORKSPACE_RPC_VERSION` |
   | `svelte`, `vite`, `@sveltejs/vite-plugin-svelte` | carpinote's editor is linked and compiled with its own versions: compare with `../capynote/packages/editor/package.json` |
   | `pdfjs-dist` | `isEvalSupported: false` and the `legacy` build path still exist |
   | `marked`, `mermaid` | Output still passes through the sanitizer (`app/src/viewers/markdown.js`); run `security-auditor` |
   | `material-icon-theme` | `.docs/third-party.md` §1 |
   | `tauri` and its plugins | Rust crate and `@tauri-apps/*` package on matching versions; `app/src-tauri/capabilities/default.json` unchanged |
   | `dbus` | Same major that `tao` brings, so it is not linked twice (`cargo tree -i dbus`) |
   | carpinote (`.capynote-rev`) | Ask before moving the `../capynote` checkout (never with local changes in it); then check out that commit, `pnpm install && pnpm -r build` there, then adapt capy in the same commit as the pin (`capy-change-note-format`) |

4. **Adding a dependency:** first check that the standard library or something already in the tree does not solve it, and measure it (`perf-gate` `idle`/`startup`, binary size). Update `.docs/third-party.md` §5 only when the library does a specific job for capy; check the license before anything else.
5. **Verify:** delegate the full suite to `test-runner`, then `X 'cd app && pnpm build && cd .. && cargo build --release'`, then open an isolated instance (`capy-run-local`, Mode 1).
