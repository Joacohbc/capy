<div align="center">

<p>
  <img src="assets/app-icons/peek.svg" width="88" alt="capy (Peek)">
  &nbsp;
  <img src="assets/app-icons/onsen.svg" width="88" alt="capy (Onsen)">
  &nbsp;
  <img src="assets/app-icons/yuzu.svg" width="88" alt="capy (Yuzu)">
</p>

# capy

[![Rust](https://img.shields.io/badge/Rust-000000?logo=rust&logoColor=white)](#)
[![Tauri](https://img.shields.io/badge/Tauri_v2-24C8D8?logo=tauri&logoColor=white)](#)
[![Svelte](https://img.shields.io/badge/Svelte_5-FF3E00?logo=svelte&logoColor=white)](#)
[![Linux](https://img.shields.io/badge/Linux-FCC624?logo=linux&logoColor=black)](#)

**English** | [Español](README.es.md)

**A lightweight Linux desktop terminal manager for AI coding agents with a built-in VS Code-style editor, Git client, and extensible plugins.**

</div>

---

## What is capy?

`capy` combines persistent terminals managed by a Rust daemon (`capyd`) with a fast workspace editor, so you can run multiple coding agents, edit files, and review diffs without the RAM overhead of a full IDE.

Use it to:
- **Keep terminals and agents alive**: `capyd` owns every PTY. Close, reload, or crash the UI and your shells and agents keep running; after a reboot, agents (`claude`, `codex`, `agy`, `opencode`) can be resumed and terminal scrollback restored.
- **Track agent state automatically**: see which agents are working, waiting for input, or finished, with desktop notifications and one shortcut (`Ctrl+Shift+W`) to jump to the next waiting agent.
- **Organize local and SSH projects**: group folders (local or remote over SSH) into **Spaces** with tabs, split trees, floating panes, and drag-and-drop layouts.
- **Edit, search, and review Git inline**: CodeMirror 6 editor with fuzzy open (`Ctrl+P`), ripgrep search (`Ctrl+Shift+F`), VS Code themes, git gutter, multi-repo and worktree support, hunk-level staging/diffs, commit history, stash, and GitHub PR checkout (`gh`).
- **Preview files and take rich notes**: built-in viewers for Markdown (local GFM with Mermaid, plus opt-in GitHub API preview with official GitHub styling), images/SVG, CSV/TSV, PDF, sandboxed HTML (no scripts or network), and a foldable JSON tree, plus single-file `.carpi` notes with media, embedded git history, and prompt export.
- **Browse in a panel**: open `https` pages, `localhost`, and saved sites such as Gemini or Google Translate next to your terminals, using an installed Chromium-based browser (desktop app only).
- **Extend the sidebar**: built-in plugins for System (CPU/RAM/PSS/disks), Ports, Docker, AI Usage, and optional desktop Pets, plus custom ES module plugins.

---

## Installation

Linux `x86_64`. Requires `libwebkit2gtk-4.1` (included in Ubuntu 24.04 / Linux Mint 22), `tar`, `sha256sum`, and `curl` (or `gh`).

```bash
curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh
```

The installer downloads the latest release, verifies `sha256`, installs `capy` and `capyd` into `~/.local/bin`, and creates a desktop menu entry. Re-run it to update. It never runs `sudo`; if dependencies are missing, it prints the exact `apt`, `dnf`, or `pacman` command (`... | sh -s -- --check` only checks dependencies and the links of the skills).

> Set `CAPY_VERSION=vX.Y.Z` for a specific release or `CAPY_BIN_DIR` for a custom directory. Release binaries check for updates automatically (configurable via `updates.mode` in `settings.json`).

### Skills for your AI agents

capy comes with skills that teach your agents to use it: `capy-ui` (show you files, diffs and boards), `capy-bus` (share memory, tasks and messages with the other agents), `capy-move-to-machine` (move work to another machine) and `pet-creator`. To link them for Claude Code, Codex, opencode and Antigravity:

```bash
curl -fsSL https://raw.githubusercontent.com/Joacohbc/capy/main/install.sh | sh -s -- --skills
```

- **What it does:** installs or updates capy and links each skill in `~/.agents/skills` and `~/.claude/skills`. A skill of yours with the same name stays as it is.
- **Up to date:** the links point to `~/.local/share/capy/skills`, which every install and automatic update replaces. Run `--skills` again only when a version adds or drops a skill: it links the new ones and removes the links of those that are gone.
- **Check:** `... | sh -s -- --check` says whether each one is linked, missing, broken or not capy's.
- **Remove:** uninstalling capy removes its links and nothing else there.

<details>
<summary><b>Dependencies and uninstall (local and SSH)</b></summary>

- **Recommended:** `git` (Git client and note history), `curl` (auto-updates), `xdg-open` (links/files), `fc-list` (font picker).
- **Optional:** `docker` (Docker plugin), `df` (System plugin disk meters), `node` (AI Usage plugin), `gh` (PRs tab), `code` ("Open in VS Code").

```bash
# Uninstall binaries and menu entry (keeps config and state)
sh ~/.local/share/capy/uninstall.sh

# Full removal (stops capyd and deletes config, state, and sockets; project files are untouched)
sh ~/.local/share/capy/uninstall.sh --stop --purge

# Clean up capyd on a remote SSH server (run before uninstalling locally)
sh ~/.local/share/capy/uninstall.sh --remote my-server --stop --purge
```

</details>

**From a browser:** each release also ships `capy-web-<version>-linux-<arch>.tar.gz` (`x86_64`, `aarch64`, static) with `capy-web`, `capyd` and the UI, to reach the terminals of a Linux machine such as a Raspberry Pi from any browser. See [`.docs/web.md`](.docs/web.md) (Spanish).

---

## Quick Start

```bash
capy            # open a new window
capy --focus    # focus the running window (ideal for a desktop keyboard shortcut)
capy --version
```

1. **Create a Space**: click `+` in the left sidebar to open a local folder, or the server icon to connect over SSH.
2. **Split terminals and run agents**: press `Alt+N` (or ``Ctrl+` ``) to open a terminal, or pick an agent from the tab bar's `+` menu (agents used on this machine come first); `capyd` detects running agents automatically and highlights them in the sidebar and tab bar.
3. **Open files, search, and commit**: use `Ctrl+P` for fuzzy file open, `Ctrl+Shift+F` for ripgrep search, and `Ctrl+Shift+G` for the Git panel.
4. **Use the Command Palette**: press `Ctrl+Shift+P` for commands, `@` (`Ctrl+Shift+O`) to switch spaces/tabs, and `>` (`Ctrl+Shift+R`) to run aliases or shell commands in a new terminal.

---

## Essential Shortcuts

Shortcuts match physical keys (work the same on US and ES layouts) and can be customized in `~/.config/capy/keys.json`.

| Shortcut | Action |
| --- | --- |
| `Ctrl+Shift+P` | Command palette (`@` spaces/tabs, `>` aliases/commands) |
| `Alt+N` / ``Ctrl+` `` / `Alt+Shift+Enter` | New terminal / duplicate in current folder |
| `Alt+Arrows` / `Alt+Shift+Arrows` | Focus / swap pane |
| `Alt+\` / `Alt+Shift+Backspace` | Maximize / close pane |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+1..9` | New / close / switch tab |
| `Ctrl+Shift+N` / `Ctrl+PgUp/PgDn` | New space / switch space |
| `Ctrl+Shift+A` / `Ctrl+Shift+W` | Agent list / jump to next waiting agent |
| `Ctrl+P` / `Ctrl+Shift+F` / `Ctrl+Shift+E` | Quick open / search / explorer |
| `Ctrl+Shift+G` | Git panel |
| `Ctrl+Shift+M` / `Ctrl+Shift+B` | Toggle Editor mode / toggle spaces sidebar |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / paste in terminal |
| `Ctrl+wheel` | Zoom terminal, editor, or viewer |

---

## Configuration and Plugins

All config files live in `~/.config/capy/` and reload automatically on save:

- **`settings.json`** (supports comments): theme (loads your installed VS Code themes), `ui.language` (`"es"`, `"en"`, or `null` for system locale), app icon, bundled Monaspace / FiraCode fonts, terminal/editor options, and pets.
- **`keys.json`**: override or disable (`"-"`) any shortcut.
- **`aliases.json`**: reusable commands launched from the palette (`>`).
- **`agents.json`**: add custom agent detectors, set the command the `+` menu runs, or hide or disable built-in ones.
- **`plugins/<id>/`**: custom ES module plugins (`plugin.json` + `index.js`) or custom pets (see [`skills/pet-creator`](skills/pet-creator/SKILL.md)).

---

## Development

Builds and tests run inside the devcontainer so no toolchains are installed on the host:

```bash
devcontainer-cli agent create --modules rust,nodejs,pnpm,c-cpp --script .devcontainer-scripts/tauri-deps.sh:build
devcontainer-cli agent exec -w -- bash -lc 'cd app && pnpm install && pnpm build'
devcontainer-cli agent exec -w -- cargo build --release
devcontainer-cli agent exec -w -- bench/bench.sh
```

The release binary is output to `target/release/capy`.

<details>
<summary><b>Repository layout</b></summary>

| Path | Contents |
| --- | --- |
| `app/src` | Svelte 5 frontend |
| `app/src-tauri` | Tauri v2 UI process (`capy` binary) |
| `crates/` | Core Rust crates (`capy-term`, `capy-proto`, `capy-rpc`, `capyd`, `capy-core`, `capy-note`, `capy-host`, `capy-web`) |
| `plugins/` | Built-in plugins (System, Ports, Docker, AI Usage, Pets) |
| `skills/` | User-facing AI skills (`pet-creator`, `capy-move-to-machine`, `capy-ui`, `capy-bus`) |
| `bench/` | Performance gates (`bench.sh`) and Xvfb screenshots (`drive.sh`) |
| `assets/` | App icons, logo, and bundled fonts |
| `.docs/` | User manual and technical documentation (Spanish) |
| `.agents/` | AI agent skills and subagents (symlinked from `.claude/`) |

</details>

---

## Documentation

- [**`.docs/manual.md`**](.docs/manual.md) — Full user manual (all shortcuts, `settings.json`, terminal persistence, Git, viewers, `.carpi`, pets, SSH, and CLI).
- [**`.docs/`**](.docs/) — Architecture, daemon protocol, domain model, notes format, plugins API, design tokens, security, and testing.
- [**`.docs/third-party.md`**](.docs/third-party.md) — Bundled fonts, icons, and third-party attributions.
- [**`AGENTS.md`**](AGENTS.md) — Guidelines and conventions for AI coding agents working on this repo.
