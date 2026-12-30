---
name: capy-ui
description: Show your work to the user inside capy, the terminal manager you may be running in - open files at a line, show diffs and branch comparisons, mark files with a note, report progress, send a notice, or leave a command ready in a new terminal. Use when the user asks to see, open or point out something in capy, or for a long task whose result they will review there.
---

# capy-ui

`capy ui <command>` controls the capy window that is open. If you have capy's MCP tools, use them instead: they are the same commands. The user can connect them with `capy mcp install <claude|codex|agy|opencode>`.

```bash
capy ui status                                  # is capy open, and where am I
capy ui open src/main.rs:42                     # a file, at a line
capy ui open src/main.rs:42-60 --focus          # take the user to those lines, highlighted
capy ui diff src/main.rs                        # its uncommitted changes
capy ui compare main                            # this branch against main
capy ui mark src/a.rs src/b.rs --color warning --note "Check the error path"
capy ui unmark                                  # remove your marks
capy ui progress 60 "running tests"             # then: capy ui progress done
capy ui notify "The migration needs your answer"
capy ui focus "server"                          # switch the window to a tab (title or id), or --space <name>
capy ui terminal --type "npm run dev"           # typed, not run: the user presses Enter
```

`capy ui --help` lists every command and `capy ui <command> --help` its options. Add `--json` to parse the answer.

## Rules

- Everything opens in the background with a small notice. Only `focus` and `--focus` move the user: use them when they asked to see something ("show me where the token is checked"), not to get attention. To walk them through several parts, wait for their answer between one and the next. Tell the user in your answer what you opened.
- Show only what helps them review: a few files, not every file you touched. Remove your marks when they no longer matter.
- Use `notify` only when they must act now. It is limited to one every 10 seconds.
- Exit code 1 means capy refused or is closed, and 2 a wrong command; the message says why. If capy is closed, continue your work without it.
- If it answers that it cannot tell which Space this is for, choose one from `capy ui spaces` and pass `--space <name>`.
- capy never returns file or terminal contents: read files with your own tools.
