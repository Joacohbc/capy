---
name: capy-task
description: Work a task in capy end to end in four phases — plan (read-only context, acceptance criteria, tests first, contracts, Dn decisions), approve (branch, implement, green tests via test-runner), review (isolated code-reviewer + domain subagents, fix blockers/majors, re-verify), and finish (doc-editor, systemic retrospective, atomic Conventional Commits). Also judge (independent PASS/FAIL verdict on a SPEC or branch), improve (analyze a SPEC, branch or existing area against .docs/ with one subagent per aspect and propose improvements), and iterate (run the whole cycle unattended with maximum testing, up to an open PR).
argument-hint: "plan|approve|review|finish|judge|improve|iterate [task description] [iterate: max rounds]"
---

# capy-task — `plan | approve | review | finish` + `judge | improve | iterate`

Run the phase named in `$ARGUMENTS`. Never skip a phase silently. Only run `iterate` when the user asks for it by name.

Work is ad-hoc: tasks come from the user's request, there is no backlog file to read or update.

## plan (read-only — no branch, no code edits)

1. **Clarify scope & blockers:** confirm the goal with the user; if the task depends on an unsettled product, UX, or architectural decision, stop and ask before planning further.
2. **Load context & real code:** run `capy-load-context` for all affected areas, read the action skill(s) it points to, and inspect the actual modules and callers that will change. Never plan from `.docs/` alone. If the task relies on an unfamiliar or version-sensitive external API, confirm it with `capy-research`.
3. **Reproduce bugs:** for a bug fix, identify how to reproduce it (a failing Vitest test next to the module, a Rust unit/integration test in the crate, or deterministic steps).
4. **Design against capy invariants:**
   - Put new logic in a pure JS module or a Tauri-free crate (`capy-core`, `capy-note`, `capy-term`, `capy-proto`) so it can be unit-tested; keep `.svelte` files and `#[tauri::command]`s thin.
   - **Tests first:** list the cases (happy path, caps/limits, the invariant being protected).
   - List contracts touched: `PROTOCOL_VERSION`, `WORKSPACE_RPC_VERSION`, frame format (`capy-term` + `frame.js`), `.carpi` v3/v4 format, plugin manifest/API/permissions, `settings.json` keys, shortcuts, `app/src/lib/locales/en.js` entries.
   - List docs to update (`capy-load-context` → "Docs a diff can make stale").
   - Note any new structural decision to record as the next `Dn` row in `.docs/architecture.md` §5.
5. **Present the Task Card (SPEC) + Plan in chat** (`Task`, `Areas`, `Acceptance`, `Steps`, `Tests`, `Contracts`, `Docs`, `Decisions`, `Explicit exceptions / workarounds` if any, `Risks`, `Out of scope`) and wait for `/capy-task approve`. Never commit plan files (if pausing across sessions, you may persist an ephemeral copy in `.docs/wayfinder/<slug>.md` and delete it on `finish`).
   - Any accepted workaround or temporary exception MUST be written into the SPEC now: reviewers only see the SPEC and `.docs/`, never the chat.

## approve (branch + implement + green tests)

1. **Check the working tree** (`git status`). Never stash, reset, or delete branches without asking.
2. **Branch:** create a branch from up-to-date `main` (`git fetch origin && git switch -c <type>/<short-slug> origin/main`), or stay on `main` only if the user explicitly asks to work directly on `main`.
3. **Implement the approved SPEC:** follow tests-first and the applicable project action skills (`capy-add-tauri-command`, `capy-change-daemon-protocol`, `capy-add-panel-kind`, `capy-add-command`, `capy-add-setting`, `capy-add-builtin-plugin`, `capy-change-note-format`).
4. **Verify:** delegate to `test-runner` (frontend + Rust; include `cargo test -p capyd --test daemon` when the daemon changed, and `cd app && pnpm build` before `cargo test -p capy` when Tauri changed; `cargo test -p capy-host` when `plugins/` changed) until everything is green.
5. **Docs:** delegate to `doc-editor` to sync the `.docs/` sections the SPEC lists, so `review` sees code and docs together.

## review (isolated SPEC-driven audit + remediate)

1. **Audit in a clean context:** launch `code-reviewer` plus every applicable domain subagent, passing **only** the approved SPEC, `AGENTS.md`, the governing `.docs/*.md` files and the diff: `git diff $(git merge-base origin/main HEAD)` plus untracked files (`git ls-files -o --exclude-standard`). Nothing is committed until `finish`, so `main...HEAD` would be empty. **Never pass the conversation history**, and never launch them as a fork: a workaround agreed only in chat must surface as a finding.
   - UI / tokens / layout change → `design-reviewer`
   - Terminal, editor, layout, or plugin timers → `perf-gate`
   - Daemon socket, process spawning, untrusted content, plugin permissions, `capy-web` (token, `Host`/`Origin`), tunnels and exposed ports, keyring, updater, Tauri capabilities, navigation guard, or SSH → `security-auditor`
2. **Remediate:** fix every `blocker` and `major` finding (and any `minor` worth addressing). From the other reviewers, `critical` counts as `blocker`; `high` and a `FAIL` gate as `major`; `medium` and `low` as `minor`. If a finding reveals a deliberate workaround the user wants to keep, write it into the SPEC or `.docs/` before reviewing again.
3. **Re-verify:** re-run `test-runner` (and any flagging domain subagent if needed) so the change stays green.

## finish (docs + retrospective + commit)

1. **Docs:** delegate to `doc-editor` for a last check (changes made during `review`) of `.docs/*.md`, `.docs/context.md`, `.docs/manual.md`, `README.md` / `README.es.md`, `.docs/third-party.md`, `AGENTS.md`, and new `Dn` entries in `.docs/architecture.md` §5. Delete any ephemeral `.docs/wayfinder/<slug>.md` file if one was created.
2. **Retrospective:** classify any mistake, user correction, or misleading doc as **one-off** (do nothing) or **systemic** (likely to recur for another agent).
   - For systemic items only, propose the smallest effective fix in this order:
     1. Clarify the misleading sentence in the existing `.docs/` file.
     2. Add a mechanical test guarding the invariant.
     3. Add one line in the `.docs/` file that owns the topic.
     4. Last resort: add a rule to `AGENTS.md`.
3. **Commit:** prepare atomic Conventional Commits in English (`feat(scope): …`, `fix(scope): …`, `docs:`, `ci:`) explaining the *why*, with code + tests + docs together. Present a short summary (`Summary`, `Tests`, `Review`, `Docs`, `Retrospective`) and ask before committing or pushing (or opening a PR) unless the user already authorized it.

## judge (independent verdict — read-only)

`review` looks for defects; `judge` decides whether the work does what was asked. Launch `task-judge` in an isolated context with the SPEC, `AGENTS.md`, the governing `.docs/`, and, for a branch, the same diff as `review`. Never pass the conversation or your own opinion of the work.

- **A SPEC** (before `approve`): is every acceptance criterion verifiable? Does the plan cover them all, respect the `Dn` decisions, and avoid work nobody asked for?
- **A branch** (after `approve`): is there evidence for every acceptance criterion, from a test or a command the judge ran itself?

Report the verdict (`PASS` or `FAIL`) with its table unchanged. Do not fix anything in this mode.

## improve (documentation-based analysis, one subagent per aspect)

`review` checks that a change is correct; `improve` looks for how the work could be better, measured against what `.docs/` says capy should be.

1. **Pick the target** from the arguments: a SPEC, the current branch (default when it has changes), or an existing area or feature.
2. **Choose the aspects:** run `capy-load-context` for the target and take every row that applies. Say which ones you skip and why. `general` is a `general-purpose` subagent told to read only.

   | Aspect | Measured against | Subagent |
   | --- | --- | --- |
   | Product fit and flows | `.docs/product.md`, `.docs/domain-model.md` | general |
   | Architecture and boundaries | `.docs/architecture.md` (`Dn`), `.docs/daemon.md` | general |
   | Design, UX, and accessibility | `.docs/design.md` | `design-reviewer` |
   | Security | `.docs/security.md` | `security-auditor` |
   | RAM, CPU, and latency | `.docs/product.md` §4, `.docs/testing.md` §3 | `perf-gate` |
   | Browser and phone parity | `.docs/web.md` | general |
   | Code quality | `.docs/code-conventions.md` | general |
   | Tests | `.docs/testing.md` | general |
   | Stack usage | official docs, through `capy-research` | general |

3. **Analyze in parallel:** launch one read-only subagent per aspect, in an isolated context, with only the target (SPEC, diff, or paths), `AGENTS.md`, and that aspect's documents. `perf-gate` and `design-reviewer` share the release build and Xvfb: run them one after the other. Ask each one for improvements, not only defects, in this format:
   `<path:line or SPEC section> — <current state> → <improvement> — <benefit> — <basis: .docs/ section, Dn, or official URL> — <effort: S|M|L>`
4. **Consolidate:** check each proposal against the real code, merge duplicates, and resolve conflicts between aspects (e.g., UX vs. RAM) by stating the trade-off. Drop matters of taste and anything without a concrete benefit. Label an idea that no document supports as `no documented basis`. Finding nothing worth changing is a valid result for an aspect.
5. **Present** the proposals ordered by impact, with their aspect, benefit, basis, and effort. Separate those that fit the current SPEC from those that need a new task. List apart the **documentation gaps**: rules that are missing, outdated, or contradicted by the code.
6. **Apply what the user chooses:**
   - *In a SPEC:* update it and show it again for approval.
   - *In a branch, within its SPEC:* apply one at a time, run `test-runner` after each, and revert any that breaks behavior.
   - *Outside the SPEC, or in an existing area:* start `/capy-task plan`. Never mix it into the current branch.
   - *Changes to a `Dn` decision or a documented rule:* need the user's explicit agreement, and the document changes together with the code.

## iterate (full cycle, unattended)

Runs `plan → approve → review → publish` without pauses after one confirmation at the start. Nobody corrects the course along the way, so its planning and review are **stricter** than in the manual phases. Confirming the contract authorizes the branch, the commits, the push, and the PR for this task. It never authorizes a merge, a release tag, restarting the user's `capyd`, or a destructive operation.

### 1. Strict plan

Run `plan`, and also:

- **Objectives:** write each problem to solve as `O1..On`, with the current behavior (reproduced or located at `path:line`), the expected result, and the criteria that prove it. An objective that two people could read differently is not ready.
- **No assumptions:** read every file to be changed and its callers, and confirm external APIs with `capy-research`. What cannot be confirmed becomes a question.
- **Traceability:** each objective maps to criteria, steps, and tests. A step that serves no objective is removed.
- **Risks:** list what could go wrong, how it would be detected, and how to revert it.
- **Baseline:** check that `git -C ../capynote rev-parse HEAD` equals `.capynote-rev` (CI builds that revision; if it differs, ask before moving that checkout), then run the full suite before changing anything and record the failures that already exist.

Then `judge` the SPEC and correct it until it returns `PASS` (at most 3 attempts; after that, ask the user). If the task needs several independent PRs, continue with `/capy-big-plan iterate`.

### 2. Contract (the only planned pause)

Show the contract with every open question in one message, and wait for confirmation. Take the limits from the arguments when given; otherwise propose the defaults, adjusted to the size and risk of the task (3 clean rounds when `capyd`, `capy-proto`, note saving, or the security boundaries change).

```markdown
# Iterate: <title>
Objectives:
- O1 — <problem> → <expected result> — proven by <criteria and tests>
Out of scope: <what will not be touched>
Limits:
- Maximum review rounds: 5
- Consecutive clean rounds to finish: 2
- Attempts at the same finding: 2
- Files or areas that may change: <list>
Decisions I will make alone: <list>
Confirming authorizes: the branch, commits, push, and PR in this public repository; never a merge, a release tag, restarting `capyd`, or a destructive operation
I will stop if: <conditions specific to this task>
```

After confirmation, the contract is **frozen**. Only the user can raise a limit or change an objective. Keep the SPEC and the contract in `.docs/wayfinder/<slug>.md`, and the round log in `.docs/wayfinder/<slug>-log.md` (both gitignored), so another session can resume without resetting the count. Reviewers get the first file and never the log: it says what earlier rounds found.

### 3. Implement with maximum testing

Run `approve`, and also:

- Every acceptance criterion has at least one automated test, seen failing before the implementation.
- Cover the edges: empty and limit values (`MAX_*` caps), invalid input, denied permissions, missing external tools, concurrency (two clients, stale file version), and repeated calls.
- Run the **full** suite, not only the affected tests (`X` is the devcontainer wrapper of `capy-run-local`):

  | Check | Command |
  | --- | --- |
  | Frontend tests and build | `X 'cd app && pnpm test && pnpm build'` |
  | Rust, all crates, daemon and `capy-web` integration | `X 'cargo build -p capyd && cargo test --workspace'` |
  | Release build | `X 'cargo build --release'` (after `pnpm build`) |
  | Performance gates (rendering path, terminals, daemon, plugins) | `X 'bench/bench.sh <scenarios>'` |

- Check that the tests detect errors: break the new logic on purpose, confirm that a test fails, and restore it.
- Use the real application for the changed flow: `X 'bench/drive.sh …'` (only in the devcontainer: on the host it would drive the user's real session), or an isolated instance (`capy-run-local`, Mode 1). Phone behavior has no automated check (`.docs/testing.md` §2): list it in the PR as pending manual verification.

### 4. Strict review rounds

Each round, in this order:

1. **Review** the full diff, not only the last fix, with **new** subagents in isolated contexts: `code-reviewer` and every applicable domain subagent. Do not tell them what earlier rounds found.
2. **Judge** the branch with a new `task-judge`, objective by objective.
3. **Verify** each finding against the code. Discard a false one only with written evidence in the log.
4. **Log** the round: `Round <n>/<max> — <blockers>/<majors>/<minors> — <judge verdict> — <clean streak>`.

A round is **clean** when it has no confirmed `blocker`, `major`, or `minor`, the judge returns `PASS`, and the full suite is green. In the manual phases a `minor` can wait; here it is fixed or listed in the PR with the reason, and only then stops counting.

- **Not clean:** fix the cause, add a test that would have caught it, run the full suite, and start the next round. The clean streak returns to 0.
- **First clean round:** run the analysis of `improve` once. Apply only the proposals that fit the SPEC, have a documented basis, and cost little (`S`); list the rest in the PR. If anything changed, the streak returns to 0.
- **Streak reached:** publish. Any later change to the code or to what the docs say needs another clean round.

### 5. Publish

Run `finish` without its confirmation questions: docs, commits, push, and PR (`gh pr create`). Keep both `.docs/wayfinder/` files until CI is green (the round limit still applies), then delete them. Include the objectives with their evidence, the round log, the decisions made without the user, and what was left out. The repo is public: no personal data, machine paths, or private references in the PR. Then watch CI (`gh pr checks --watch`; right after creating the PR it can fail with `no checks reported`: retry until they appear) and fix the failures this branch caused; each fix uses a round from the limit. Leave the merge to the user.

### Limits and stops

**Never obtain a clean round by** weakening, skipping, or deleting a test, lowering a threshold, downgrading the severity of a finding, or editing the contract.

**Stop and ask the user when:**

- The maximum number of rounds is reached without the clean streak, or a finding survives its allowed attempts.
- Two rounds in a row do not reduce the findings: the approach is probably wrong.
- The solution requires changing an objective, an acceptance criterion, a `Dn` decision, or files outside the contract (including anything in `../capynote`).
- It needs an unplanned `PROTOCOL_VERSION` bump, new credentials, or closing the user's `capyd`.
- The environment prevents running the required tests. Never publish with verification missing.

When stopping, keep the work on the local branch and do not push anything more. Report the state of each objective, the round log, the remaining findings, and the decision needed.
