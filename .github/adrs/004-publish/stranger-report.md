# A stranger tries φactory (ph) 0.1.0

Tested on 2026-12-25 from the tree of `release/0.1` (commit `c035322d`), on macOS on Apple silicon, by an agent (Opus 5.6) that knew only the README. Every command of the product ran in a throwaway home. Nothing was fixed.

## Index

1. [The first ten minutes](#the-first-ten-minutes)
2. [Findings](#findings)
3. [What held](#what-held)
4. [What could not be tried](#what-could-not-be-tried)

## The first ten minutes

**What it is, as I understood it:** a terminal multiplexer like tmux, for one person who runs many coding agents, that shows which agent works, waits or is done, and that the agents can drive themselves with the same commands.

| Time | What |
|---|---|
| 23:30:33 | `make install`, as written, after `mkdir -p ~/.local/bin`. |
| 23:32:11 | Installed, no warnings, 1 min 38 s. The crates were probably in the shared cargo cache already, so a real newcomer waits longer. |
| 23:34 | `ph` in a project. All 7 steps of the first session worked as written: split, `C-h` and `C-l`, new tab, `C-a 1`, the list with `C-a w`, `C-a d`, `ph` again. Step 3 was done with a stand-in for `claude`, so states were not seen. |
| 23:35 | `ph new`, `ph send`, `ph read`, `ph ls --json` from the README worked. |
| 23:35 | `ph setup`, with questions. Everything taken but notifications and trust. |
| 23:36 | Setup again, `ph setup --undo`, undo again. |

**What the install fetched:** libghostty-vt 1.1.0, checksum OK, from `release.files.ghostty.org` as the README says, and the crates in the lock files. It wrote only `~/.local/bin/ph` and `~/.local/share/ph/` in the home.

**What setup changed**, file by file, against a copy of the home from before: 1 line and a comment in the Ghostty config, 2 lines and 2 comments in `.zshrc`, a marked paragraph in `~/.claude/CLAUDE.md`, a new `~/.codex/AGENTS.md`, a new `after/plugin/ph.lua` for Neovim, 3 copies named `.before-ph`, and files in `~/.ph`. That is what it had shown before each question. Enter alone means yes only for files in `~/.ph`, as promised.

**Undo:** every file outside `~/.ph` and `~/.local` had the same bytes and the same mode as before, and the copies and new folders were gone. A second undo says "nothing to take out". What is left is `~/.ph` (layout, logs, index, settings) and the program, and undo says so.

**Uninstall:** seen as a dry run only (`make -n uninstall`). It names every file that the install put there. An empty `~/.local/share` stays.

**Links:** 419 links in the Markdown files. No dead file and no dead anchor. The links to the web were not opened, since the task allowed no other network.

**Troubleshooting page:** `ph ls` without a daemon, `ph setup --check`, `ph look`, `ph notify`, `ph notify log`, `ph notify test` and `ph keys prefix=C-b` were run. All matched the page.

## Findings


| # | Severity | What I did | What the docs led me to expect | What happened |
|---|---|---|---|---|

## What held

All FINE, and most of it better than I expected.

- **Setup and undo** over 21 homes: no newline at the end, Windows line ends, links, a link that leads nowhere, missing, empty, read-only and 0600 files, a folder in place of `.zshrc`, not UTF-8, a `.zshrc` that zsh cannot parse, one that returns early, tmux started in 2 ways, a `cdp` of my own, Ghostty's config in `~/Library`, `ZDOTDIR` and `XDG_CONFIG_HOME`. After undo 20 had the same bytes and modes. The 21st was one that I had edited in between: my edit stayed, and the copy too, as the README says. What ph could not change it left alone and said why.
- **kill -9 of the daemon:** tabs, splits, names and folders came back, also a pane opened just before the kill. Lost: running programs and scrollback, as the docs say. A program that ignores SIGHUP lives on without a pane.
- **5 windows started at once** with no daemon: 1 daemon, all 5 attached.
- **6 broken layout files:** never a crash, each old file kept.
- **Programs:** `true`, `false`, `exit 3`, `yes` for 10 s (the daemon at about 135% of a processor and 62 MB, other panes answered in 20 ms), 50 MB of random bytes in about 3 s, and a program that ignores HUP, INT, TERM and QUIT (gone about 1 to 2 s after `ph close`, and also after `ph kill-server`).
- **60 panes in 60 tabs** in 1.8 s, 19 MB. Splits stop with "pane too small to split".
- **Sizes** 1x1, 2x2, 0x0, 20x5 and 500x200, with popups open: no crash.
- **Wrong arguments:** nearly every command says in one line what is wrong and what is allowed.
- **`ph keep`** with `../../evil`, `/tmp/x`, `.` and a name that is taken: it never left `~/.ph/kept` and never wrote over anything.
- **Read-only home:** each step says "Permission denied" and nothing is half done.

## What could not be tried

- Anything that needs a real Ghostty window: the shader, the light, ctrl+tab, `ph view` as a page, clicks, copying to the clipboard, reloading the config, `ph --dev`. The screens were seen in a private tmux.
- `ph setup --notify`, `--hook` and signing: they put an app and a question on the real screen and may ask the keychain. `--trust` was not tried either.
- Real agents: their states, `ph wait` until done, resuming a conversation after a crash.
- `make test-all`: 265 of 265 workflows failed at the start, all that I looked at because my throwaway home is too deep for a socket path. That says nothing about ph. The unit tests and the pictures of `ph-view` passed. `make battery`, `make bench` and `make lint` were not run.
- Two daemons on one socket by hand: `ph daemon` is not a documented command. The start of 5 windows at once covers the same lock.
- "About lines": no command of this version has them.
- The links to the web.


