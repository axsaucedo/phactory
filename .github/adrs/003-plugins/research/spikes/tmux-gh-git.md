# Spike 2: tmux with tpm and tpack, gh, git-NAME

**The hypothesis holds, and hangs belong on the list.** A plain program and a naming rule carry a command, a key, a live popup, a hook and a count in the status line, in 7 to 21 lines. What hurts is what we expected (hidden errors, name clashes, updates that show nothing beforehand), plus one thing we did not: in tmux one bad plugin can freeze the whole server or stop it from starting.

Run on 2026-12-25 with tmux 3.4 and 3.8a, tpm `e261deb1`, tpack 2.0.7, gh 2.86.0 and git 2.54.0 on macOS, in a sandbox home, in a headless tmux. "GitHub" was a bare repository on disk. Read, not run, is marked as such.

**Telemetry.** I found none in the strings of gh, tmux 3.8a and tpack. gh looks for new versions of itself and of extensions once a day; two variables turn that off. tpack as a single binary updates nothing by default. Cloned in tpm's place, as its page also offers, it downloads its binary without checking a checksum and then replaces itself daily, unless `@tpack-version` is set (read).

## 1. What the author writes

- **tmux** (`tmux-gh-git/tmux-todo/`): `todo.tmux`, 10 lines that call `tmux bind-key`, `set-hook` and `set-option`, and `todo.sh`, 11 lines. No manifest: the plugin is whatever its script does to the server.
- **gh and git** (`tmux-gh-git/gh-todo`): one file of 7 lines, called `gh-todo` or `git-todo`. It works in both unchanged.

## 2. Install, update, pin, turn off, remove

| | tpm | tpack |
|---|---|---|
| Install | a line in `.tmux.conf`, then prefix I. No preview, no question | the same, or from its list |
| Update | `git pull`, shows the changed files afterwards | the same |
| Pin | branch or tag; a commit fails with `download fail` and no reason | tag or commit; `pinned to 3ef4247` |
| Pin something installed | ignored: `Already installed` | not tried |
| Same repository name, other owner | the second is never installed: `Already installed` | both, in folders with a hash |

- Neither has "off"; you comment out the line.
- **Removing deletes the folder only.** The key, the hook and the status text stayed in the running server: the status line said " todo" without a number, and the key opened nothing and said nothing.
- tpm's `clean` compares by substring: it kept a leftover folder `tmux` because `tmux-todo` was listed.
- **gh** refuses `install`, `list`, `exec` and `remove` without a login, even for a local folder. I put a clone where gh would (read in its source); `gh todo` then ran without a login.
- The update notice of gh appears only when the extension runs longer than the check. My quick `gh todo` never showed it and did not record a check; with a `sleep 2` it came, as two full commit hashes.
- **git** has nothing here: a file on the PATH.

## 3. Drawing

tmux gives a popup or pane with any program in it, and text in the status line through `#(command)`. The live list and the count worked, and the focus hook changed "3 todo" to "1 todo" when I changed pane. There is no sidebar. gh and git only have the terminal.

## 4. Talking to the host

A tmux plugin gets `TMUX` and the `tmux` command, and can ask and change everything. Values such as `#{pane_current_path}` are filled in when the key is pressed. Hooks are the events. gh and git pass on the arguments, the folder and the exit code.

git goes furthest by name alone: `git help -a` lists `todo` under "External commands", `git tdo` suggests it, and tab completes it. `git todo --help` wants a man page (`No manual entry for git-todo`); with one on the `MANPATH` it worked. A shell function `_git_todo` completes its options. gh lists it as "Extension todo" and completes the name.

## 5. Another version of the host

- The plugin ran unchanged on 3.4 and 3.8a: key, popup, hook, status.
- A 3.8a client works with a running 3.4 server, plugin included. **A 3.4 client against a 3.8a server only says `server exited unexpectedly`**, which is false: the server was fine.
- A plugin that uses a newer flag (`display-popup -k`, from 3.6) loses its key on 3.4, with nothing on the screen. The reason is only in `tmux show-messages`: `command display-popup: unknown flag -k`, without the plugin's name.

## 6. A bad plugin (`tmux-gh-git/tmux-bad/`)

| What it does | What happened |
|---|---|
| Fails while loading, tpm | **Nothing at start.** After a reload: `'~/.tmux/plugins/tpm/tpm' returned 3`, no plugin name, no error text. |
| The same, tpack | Nothing at start either. After a reload, and in its window: name, exit code and the plugin's own output. |
| Hangs while loading, both | **tmux stays blank, with no message.** Under tpm, ctrl+c did nothing, and `kill-server` left the server half dead: every new tmux said `server exited unexpectedly` until I killed the plugin's process. |
| Hangs in a key | That terminal ignores all typing until the command ends. `run-shell -b` avoids it. |
| Prints a lot in a key | **The whole server freezes.** 100 KB of short lines: about 10 s on 3.4. 1 MB: no answer within 45 s, on 3.4 and 3.8a. |
| Fails in a key | `'...' returned 3`, without its error text. In a popup: nothing at all. |
| Fails, hangs or floods in the status line | Harmless: empty, `<'sleep 993' not ready>`, or cut to the last line. |
| Popup that ignores ctrl+c | Locked in, as in herdr. `display-popup -C` from another terminal closes it, but the program lived on, even after `kill-server`. |
| Leaves a child | It outlives the server. The same with gh and git after ctrl+c. |
| Files change after install | Not noticed. tpack says `update success` over my edit, and fails only when upstream changes the same file. gh ran my edit. |

**Clashes.** My first version bound prefix T, the key tpm's own guide suggests. It silently replaced tpack's window, the one place that lists load errors.

| | Built-in | Alias | Two with one name |
|---|---|---|---|
| git | built-in wins, silently | **the plugin wins over the user's alias, silently** | first on the PATH |
| gh | built-in wins, silently; `install` refuses (read) | gh refuses to create the alias | `install` refuses (read) |

## 7. What the author sees

- **Missing execute bit.** git: `'todo' is not a git command`, with "notes" as the nearest guess, which misleads. gh: `failed to run extension: fork/exec <path>: permission denied`, good. tpack: the same quality, with the plugin's name. tpm: `returned 126`.
- **Bad interpreter in git:** `'worse' appears to be a git command, but we were not able to execute it. Maybe git-worse is broken?` Good.
- **No first line `#!`:** git runs it, gh says `exec format error`.
- A popup taller than the terminal does nothing by key; the same command in a shell says `height too large`.

An agent can repair a plugin alone from tpack, gh and mostly git. Not from tpm.

## What ph should take

- `ph-NAME` on the PATH as the smallest plugin: listed in help, completed, suggested on a typing error, exit code passed on.
- A folder name with a hash of the full repository, and a pin to a commit that the update respects.
- tpack's window: every plugin with its state, and the plugin's own output one key away.
- A slot in the status line that shows "not ready" instead of waiting.

## What ph should avoid

- Running plugin code before the first screen. Start first, load beside it, with a time limit.
- A plugin that changes the host by commands. Nobody then knows what belongs to it, so removal leaves it behind. Declared keys and texts can be taken back, and a clash can be named.
- Waiting for a plugin's output on the main loop, or without a limit on size.
- Silent winners. Say who has the name or key, and never let a plugin take a built-in key or the way to the error list.
- "Not a command" when the file is there but cannot run.
- A client and server that disagree on version without saying so.

## Not run

`gh extension install`, `upgrade`, `remove`, `list`, `exec` and pins (they need a login), binary extensions, tpack's list of plugins, automatic updates, self-update and clone setup, Linux. One helper stood in for reality: `git remote get-url` answers with the path on disk under `insteadOf`, so tpack took installed plugins for strangers until a small wrapper gave it the GitHub address.
