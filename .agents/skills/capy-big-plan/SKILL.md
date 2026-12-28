---
name: capy-big-plan
description: Plan and orchestrate a multi-step initiative in capy as a DAG of vertical slices. Chains dependent steps as Stacked PRs (git + gh pr create --base) and isolates independent steps in sibling git worktrees so multiple agents or sessions can work in parallel safely. With iterate, delivers every step unattended with maximum testing and opens its PR.
argument-hint: "plan|iterate|status|restack|cleanup [initiative slug or description]"
---

# Big plan (DAG + Stacked PRs + Parallel Worktrees)

Use when an initiative spans multiple vertical slices that should ship as small, reviewable PRs — stacked when dependent, parallelized in `git worktree` folders when independent.

## Phase 1: Design the DAG & Ephemeral Tracker (`plan`)

1. **Load context:** run `capy-load-context` across all affected areas and clarify any blocking product or architectural decisions with the user first.
2. **Slice vertically:** break the initiative into small, compilable, testable vertical slices (`S1..Sn`). Never slice horizontally (e.g., "all Rust crates first, then all Tauri commands, then all Svelte UI").
3. **Classify dependencies:**
   - **Dependent edge (`S2` depends on `S1`)** → **Stacked PR** (max 3–4 PRs deep before merging the base).
   - **Independent steps (`S3` ∥ `S4`)** → **Parallel `git worktree`** (sibling folders `../wt-<slug>-s3`, `../wt-<slug>-s4`) so subagents or separate sessions can execute concurrently.
4. **Reserve shared resources upfront:**
   - Pre-assign `Dn` numbers in the tracker (from the last row of §5) if multiple parallel steps add rows to `.docs/architecture.md` §5.
   - Avoid parallel edits to `PROTOCOL_VERSION` or shared hot files (`app/src/lib/locales/en.js`, `.docs/architecture.md`) without explicit ordering or clear merge ownership.
   - Never touch the host's running `capyd`; daemon tests always run inside the devcontainer with an isolated `XDG_RUNTIME_DIR`.
5. **Write the ephemeral tracker** at `.docs/wayfinder/<slug>.md` (gitignored, never committed, deleted on `cleanup`):

```markdown
# Big Plan: <Initiative Title>

- **Slug**: `<slug>`
- **Reserved Dn**: `D<n>` (S1), `D<n+1>` (S3)

| Step | Title | Depends On | Mode | Branch | Base | Worktree | Status | PR |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| S1 | Core crate contract | — | main-wt | `feat/<slug>-s1` | `main` | `.` | `pending` | — |
| S2 | Tauri command + UI slice | S1 | stacked | `feat/<slug>-s2` | `feat/<slug>-s1` | `.` | `pending` | — |
| S3 | Independent plugin/viewer | — | worktree | `feat/<slug>-s3` | `main` | `../wt-<slug>-s3` | `pending` | — |
```

Present the DAG (with a Mermaid `flowchart LR`) and tracker to the user and wait for approval before creating branches or worktrees.

## Phase 2: Execute Steps (Stacked PRs & Parallel Worktrees)

### A. Dependent Step → Stacked PR

```bash
# Branch from the previous step's branch (not main)
git switch -c feat/<slug>-s2 feat/<slug>-s1
# Implement, run test-runner + code-reviewer + domain subagents, commit atomically, then open stacked PR:
git push -u origin feat/<slug>-s2
gh pr create --base feat/<slug>-s1 --title "feat(<scope>): <S2 title>" --body "Stacked on #<S1-PR>."
```

### B. Independent Step → Parallel Worktree

```bash
git fetch origin
git worktree add ../wt-<slug>-s3 -b feat/<slug>-s3 origin/main
```

- When running Rust/Cargo builds or tests across parallel worktrees inside the devcontainer, serialize heavy runs with `flock /tmp/capy-test.lock <command>` so Cargo target locks and RAM stay bounded.
- Each parallel step runs the same quality bar (`test-runner` → `code-reviewer` + applicable domain subagents `design-reviewer`/`perf-gate`/`security-auditor` → `doc-editor` for its own `.docs/` section) and opens its PR against `main`.
- The tracker is gitignored, so it exists only in the main checkout: the orchestrating session updates `Status` and `PR` there. For each step's `/capy-task iterate`, copy its SPEC and the contract to `.docs/wayfinder/<slug>-s<n>.md` (what reviewers get) and keep its log in `<slug>-s<n>-log.md` (never given to reviewers); `finish` deletes those two, not the tracker.
- The container mounts the repo at `/workspaces/capy`, and the `../capynote` links are relative: before relying on a sibling worktree, check that it is visible inside the container next to `capynote`. If it is, give every subagent that path (`/workspaces/wt-<slug>-s<n>`) in place of `/workspaces/capy`, or it would test the main checkout. If it is not, run the steps one after another in the main checkout.

## Unattended execution (`iterate`)

Runs Phases 1 and 2 without pauses after one confirmation at the start, using the `iterate` mode of `/capy-task` for each step. Its strict planning and review, authorization limits, maximum testing, and stop conditions apply here too. Only run it when the user asks for it by name.

1. **Plan:** build the DAG and ask every open question for **all** the steps in one message. Write the SPEC of each step in the tracker, plus the acceptance criteria of the whole initiative. `task-judge` must return `PASS` on the DAG and the SPECs. Then show **one contract** for the initiative: the overall objectives, which step solves each one, the round limits per step, and the maximum number of steps that may end `blocked` before everything stops (default 1). The contract includes the `Confirming authorizes` line of `/capy-task`, naming every branch and PR it covers. Wait for confirmation; after it, the contract is frozen.
2. **Execute in topological order:** run `/capy-task iterate` for each step with its approved SPEC (skip its planning and contract, already confirmed). Its `Base` from the tracker replaces `main` when creating the branch, computing the review diff, and opening the PR. Independent steps can run in parallel worktrees.
3. **Test the combination:** before opening a stacked PR, run the full suite on its branch, which already contains the steps below. When the independent steps are done, merge all the branches into a temporary local branch, and run the full suite and the end-to-end flow.
4. **Judge the initiative:** run `task-judge` on the combined result against the overall acceptance criteria. Send each failure back to the step that owns it, and rebuild the temporary branch before judging again. Delete it once the verdict is `PASS` or the initiative stops.
5. **If a step stops,** mark it `blocked` in the tracker, pause everything that depends on it, and continue with the independent steps.
6. **Report** the tracker, the PRs in merge order, the evidence, and the decisions made without the user. The user merges; `restack` and `cleanup` come after.

## Phase 3: Restack (`restack`)

Before anything else, run `git fetch origin` and check that `git rev-list feat/<slug>-s<n>..origin/feat/<slug>-s<n>` is empty for every branch you will push. If it is not, another session pushed commits you do not have: stop and ask, because after a fetch `--force-with-lease` no longer protects them.

Before touching a base branch, record the tip of every branch in the stack (`git rev-parse feat/<slug>-s1`): once the base is rewritten, that old tip is the only way to tell its commits from those of the step above.

**`S1` merged into `main`:** move `S2` onto `main` and retarget its PR.

```bash
git rebase --onto origin/main <old-tip-of-s1> feat/<slug>-s2
git push --force-with-lease origin feat/<slug>-s2
gh pr edit feat/<slug>-s2 --base main
```

**`S1` edited but not merged, and every step above a branch that moved:** rebase onto the parent branch and leave the PR base unchanged.

```bash
git rebase --onto feat/<slug>-s2 <old-tip-of-s2> feat/<slug>-s3   # parent, old parent tip, step
git push --force-with-lease origin feat/<slug>-s3
```

Go up the stack in topological order, one step at a time.

## Phase 4: Close & Cleanup (`cleanup`)

Once all steps are merged:
1. Remove sibling worktrees: `git worktree remove ../wt-<slug>-<step>` and `git worktree prune`.
2. Delegate to `doc-editor` for a final consistency pass across `.docs/*.md`, `.docs/context.md`, `.docs/manual.md`, `README.md` / `README.es.md`, and `AGENTS.md`.
3. Delete `.docs/wayfinder/<slug>.md`.
