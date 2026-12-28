# The ph daemon protocol

This is everything the `ph` daemon does that a client, an agent or a test can see: how it starts, where it keeps things, the wire format, the requests, the state snapshot, keys, panes, streams and layout. The workflows in `tests/workflows` and the battery check it from outside, through the socket. When the code and this page differ, one of them has a bug: fix it or change the page on purpose.

It began as the contract of the language experiment (kept in the design record as it was), where both daemons were built and judged against it. Section 9 still names the five features that experiment added.

## 0. Where things live

For real use there is one daemon per user, with everything in one folder, `~/.ph/` (mode 0700):

| What | Path | Why there |
|---|---|---|
| Socket | `~/.ph/ph.sock` | Short and fixed, so every client and agent finds it without asking. macOS caps socket paths at 104 bytes; with a home of `/Users/<name>` this stays far under it. |
| Lock | `~/.ph/ph.sock.lock` | Held by the daemon that owns the socket. |
| Layout | `~/.ph/layout.json` | The `{state}` file below: tabs, splits, names, the window size, a copy of the settings, each pane's argv, the folder its program was last seen in and the agent session last seen in it, saved after every change and read back on restore. Not saved once a stop has begun, nor for 10 s after a default pane's program ended by a signal, unless `restart` asks: what ends many of them may be ending the daemon too. |
| Layout that is whole | `~/.ph/layout.json.good` | The last `{state}` file that ph has forced to the disk, about a second old. Read only when that file cannot be. |
| Kept layouts | `~/.ph/layout.json.1` to `.5` | The `{state}` file from before a save with fewer panes, the newest first, at most one a minute. Never read by the daemon. |
| Resume commands | `~/.ph/resume.conf` | Optional, written by the owner: what to type to resume an agent session (section 1, Restore). Read from the folder the `{state}` file is in. |
| Notification decisions | `~/.ph/notify.jsonl` | One JSON line for each time ph decided whether to interrupt the owner (section 11). Written next to the `{state}` file. |
| Notification app | `~/.ph/φactory.app` | The app that shows notifications, put there by `ph setup --notify`. |
| Their data | `~/.ph/plugins-data/NAME/` | What a plugin keeps, which is its own. ph writes only `feed.log` there, the errors of the feed that it started: at most about 1 MB, then it begins anew; and `changed-SECONDS/`, the files of one that was added and changed here, when it was updated or removed. |
| What opens the phantom | `~/.ph/phantom.log` | What that command printed the last time, with why it did not open. |
| What waits | `~/.ph/waiting.jsonl` | One JSON line each time a row of what waits for the owner comes, changes or is read (section 7), written at once. The last line with a number `n` is how that row is: `group` (`holds`, `broke`, `read`), `kind`, `says`, `own` (what its session said, if the phantom put it in other words), `pane` (empty once it is gone), `who`, `agent`, `since`, `left` (when it was marked read, 0 while it is unread) and `how`, `until` (snoozed until then, or 0), `away` (a question that he marked read and nobody has answered: its session may say it again), `held` (the phantom has it, and until then it is no row), `kept` (he made it unread again), `session`, `folder`, `run`. When it holds more than 10,000 rows, the start of ph leaves the last 5,000, all that wait and all that are `away`. |
| Command log | `~/.ph/log.jsonl` | The `{log}` file below: one JSON line per request and per state change, never pane output, so a bug can be exported as a workflow. |
| Daemon's stderr | `~/.ph/daemon.log` | What went wrong in the daemon itself. |
| Index of sessions | `~/.ph/index/` (mode 0700) | `sessions.jsonl` (0600), what `ph find` searches, and a lock. Made from the agents' own files; it can be deleted at any time and is then made again. Not the daemon's: `ph find`, `ph show`, `ph open` and the finder read and update it, and the daemon only starts `ph index`, a process of its own with a lower priority, when it starts itself and when it sees an agent session it did not know. |
| Notes on sessions | `~/.ph/sessions.json` (0600) | What no transcript says, by session id: `temporary` (its key), `discarded`, `name` and `folder` (when it was kept), `parent` (the session it was started from), `level` and `under` (those of the pane it ran in, as for the op `level`). Written by the daemon and by `ph keep` and `ph tmp restore`, under `sessions.lock`. One that cannot be read is left alone. |
| Temporary work | `~/.ph/tmp/` (0700) | `<key>/`, the folder of a temporary session, where key is the day and the first words of its prompt; `<key>.prompt`, the prompt; or a link to where a kept folder went. |
| Discarded work | `~/.ph/held/` (0700) | `<key>/`, for 24 hours: `held.json` (its sessions, when, and where each record was), `files` (its folder) and `0`, `1`, ... (what the agents kept of its sessions). |
| Mandate | `~/.ph/mandate.md` | What the owner lets the one who leads say yes to, in numbered lines (`2. Short runs ...`), and in a line that begins with `**Who:**` who may: the word `phantom` anywhere on it means the phantom. If there is none, `ph setup` with a profile or with its questions, and the first start of the phantom, write a short one (`src/mandate.md`) and an empty ledger, and say so. ph never changes one that exists; `ph setup --undo` takes it out only if he never touched it and the ledger is empty. The daemon reads it at each `tell` with `yes`. |
| Ledger of yeses | `~/.ph/mandate-ledger.md` | One line for each such yes, added by the daemon before it types anything: the time in UTC, who asked and what it needed the owner for (`ph needs`), who said yes, what, and the line of the mandate: `A asked for "4 downloads", phantom said yes: go on (line 2: Downloads, up to 5.)`. So one yes is one line. A second one follows only if it did not arrive, with the reason. An answer that the owner typed beside the phantom has a line too (`floor` in section 3): `the host user answered on the Phactory Floor, by keys from a terminal window: "..."`. |
| Automations | `~/.ph/auto/` (0700) | Section 12. Only the daemon writes there, and the runs their own folders. |
| Kept work | `~/.ph/kept/` (0700) | `<name>/`, folders of temporary sessions that were kept. |

`ph setup` writes its own files there too, and the daemon reads the owner's logos from `~/.ph/logos/` (`adrs/README.md` has the list).

The daemon takes all three as arguments (`ph daemon SOCK STATE [LOG] [restore]`), so tests and development point it elsewhere: the runner puts its sockets in `~/.ph-run-<pid>/`, a folder of its own that it removes when it ends, with the rest in a fresh folder under `tmp/runner`. The runner's `PH_RUNNER_TMP` changes the second.

`ph` and its commands find the daemon at `PH_SOCK`, else `~/.ph/ph.sock`, and keep state in `PH_DIR`, else `~/.ph`. When nothing answers, `ph` or `ph attach` with no pane starts `ph daemon ~/.ph/ph.sock ~/.ph/layout.json ~/.ph/log.jsonl restore` in its own session with no terminal, stdout and stderr to `~/.ph/daemon.log`, so closing the terminal leaves it running.

**The log.** One JSON line per request (except `state`, `frames` and `panes`), per key binding, per client leaving, per pane exit and per status change, each with `t` in milliseconds. A request line has `op`, `from` (the asking pane, as the daemon finds it, section 3; empty for the owner), `pane`, `len` (bytes of `data`: what was typed is never written, only its length), `argv0` and `argc` (not the arguments), `cwd`, `ok` and `layout` (pane names per tab and the focus after it). A key line has `op` = `key`, `prefix` (`C-a` or empty), `key`, `mods` and `from` (which client). A status line has `pane`, `state`, `kind`. A session that says it is done (`ph done`) has a line with `pane` and `done`, its words. Pane output is never written. There is no export yet.

## 1. Starting and stopping

The runner starts the daemon with a command it is given, for example:

```
runner run --daemon-cmd '/path/to/ph daemon {sock} {state} {log} {restore}' --workflows tests/workflows
```

The runner fills in the placeholders:

| Placeholder | Meaning |
|---|---|
| `{sock}` | Unix socket path to listen on. Always under `$HOME`, short (macOS caps socket paths at 104 bytes). |
| `{state}` | File where the layout is saved after every change. |
| `{log}` | Optional log file. The runner reads it only for a workflow's `readlog` step. |
| `{dir}` | A fresh empty folder for this run, also the daemon's working directory. |
| `{restore}` | The word `restore` when the runner restarts the daemon after killing it, else empty. |

The daemon runs in the foreground until it gets SIGTERM or SIGKILL. It must have its socket accepting connections within 5 s. Anything printed to stdout or stderr goes to `{dir}/daemon.stderr`, which the runner attaches to failure reports, so print panics and stack traces there.

Environment the runner sets for the daemon:

| Variable | Meaning |
|---|---|
| `PH_DEFAULT_CMD` | The program for a pane opened without argv (by `newtab`/`split` with empty argv, or by `C-a c`, `C-a s`, `C-a i`). Split on spaces. Falls back to `$SHELL`. The runner sets it to `<phfake> sh`. |
| `PH_SCROLLBACK_BYTES` | Feature 3: per-pane scrollback memory budget in bytes (default 48 MiB, about 50,000 rows of a 118-column pane). Runner sets 4194304. |
| `PH_TERMINAL` | For tests: the path of a program that counts as a terminal app, so what it types is the owner's (section 3, "Whose keys"). Runner sets its own. |
| `PH_POWER_FILE` | For tests: a file that says `mains` or `battery`, read instead of asking macOS what powers the machine; no such file is a machine that cannot tell: the lights rest as on battery, and there is no mark. Runner sets `power` in the test's folder. |
| `PH_NOW_FILE` | For tests: a file with the local time for automations, `2026-12-26 09:00`. While it is there the daemon looks what is due every 200 ms, not every minute. The minute after which the lights rest goes by it too. Runner sets `now` in the test's folder. |
| `PH_CAFFEINATE` | For tests: the program that is started in place of `/usr/bin/caffeinate`, with the same arguments. Runner sets the fake one, which adds a line with its arguments to `awake` in the test's folder. |
| `PH_LOGINWINDOW` | For tests: the path of the program whose SIGTERM counts as the end of the app that ph was started from (section 1), in place of macOS's `loginwindow`. |
| `PH_LOGOUT` | For tests: what stands before `logoutInitiated`, `restartinitiated`, `shutdownInitiated` and `logoutcancelled` in the names of the notifications that say that the Mac logs out, in place of `com.apple.system.loginwindow.`. |
| `PH_LOGIN_FILE` | For tests: a file that says `gone` when macOS no longer knows who the daemon is, read instead of asking. Runner sets `login` in the test's folder. |
| `PH_STORES` | For tests: the folder that holds `claude` and `codex`, where `ph` looks for sessions to index in place of `~/.claude` and `~/.codex`, so that a test never reads the owner's. |
| `PH_NO_PHANTOM` | For tests: the daemon does not start the phantom by itself (section 5). Runner sets it unless the test's folder has the file `phantom-starts`. |

The daemon contains no fake programs and never special-cases the test ones: pane programs are always started from argv exactly as given.

**Socket file.** On start the daemon takes a lock (`flock`) on `{sock}.lock`, a file it makes with mode 0600, holds until it ends and leaves behind. If another daemon holds it and answers on the socket, it exits at once; if that one does not answer, it waits up to 2 s for it to stop, and up to 30 s if the lock file has a word in it. A daemon that stops first writes `stopping` there and removes its socket, and answers what still comes on an open connection with an error, "ph is stopping, and did nothing". A client that starts a daemon waits 5 s for its answer, and up to 35 s while that word is there. The next daemon empties the file. Then it exits with a non-zero code and touches nothing: not the socket, not the state, not the programs. With the lock, if `{sock}` exists and nothing answers on it, it removes it and listens. If another daemon answers on it, it exits with a non-zero code and leaves it alone. The battery checks this.


- A pane whose argv contains `--session-id X` (an agent started with an id we chose) is started with that pair replaced by `--resume X`; its saved argv stays the original. Claude Code and Codex get only the options that are given again (below), and not their first prompt. If it is Claude Code and has no transcript for X, because nothing was said in it, it is started as it was, with `--session-id X`.
- A row of a feed that he has opened (section 13) runs the command that opens it again, and its state is `unknown` until a feed of that name says it.
- The phantom, and the page beside it, run their own command again (section 5), and a plugin's view the command that its `plugin.conf` says now.
- Every other pane comes back as a shell: its own argv if that was a shell (`sh`, `bash`, `zsh`, `fish` and the like) or the default program, else the default program. It starts in the folder its program was last seen in; if that folder no longer exists, in the home folder, with a line in the pane that says so.
- If an agent session was running in the pane, its resume command is typed into that shell, followed by Enter. If the session has no transcript, there is nothing to resume, and the same command is typed with `--session-id` in place of `--resume`, or for Codex and Copilot without the id at all: the agent begins again in that folder. In a pane with a level, or of a run of `ph auto`, the command asks for the text of it too: `--append-system-prompt "$(ph told)"`, for Codex `-c "$(ph told codex)"`. A line of `resume.conf` that has such an option itself stays as it is.
- If `{state}` exists but cannot be read, the daemon takes `{state}.good`, or starts empty if that cannot be read either, and first renames the file to `{state}.unreadable-<seconds since 1970>`, saying so on stderr (`~/.ph/daemon.log`) and, for 10 s, on the status line of the first window that attaches, so the next save does not write over it. `settings.json` beside it is treated the same, and the daemon goes on without it.
- Nothing else is run again: a command that was running in a shell, an editor, any other program, is gone.


The resume command is the first line of `resume.conf` for that agent whose match is `*` or appears in the agent's command line, else `claude --resume {id}`, `codex resume {id}` or `copilot --resume={id}`. The options that a Claude Code or a Codex was started with are added to it, those of a list in `src/agents.rs` (permissions, tools, model, settings, folders): before `--resume` where the line has that, else at its end. One that the line names itself stays as it is there. An option that is not in the list, and a value longer than 500 bytes or with a control character, is left out and named in the log. Each line is `<agent> <match> <command>`, `{id}` is the session id, and `#` starts a comment:

```
claude  some-proxy.example  MY_PROFILE=work claude --resume {id}
claude  *                   MY_PROFILE=home claude --resume {id}
```

The command is worked out when the session is found and saved in the layout, so the agent's command line itself is never saved.

The snapshot (section 4) gives each pane's `session`: the id of the agent session last seen in it.

**Save.** Write `{state}` after every request that changes anything, including focus and tab switches, atomically (write a temporary file, then rename). The file format is the daemon's own; only the restore behaviour is tested.

**Notes** (`ph view`, `src/notes.rs`). A pane opened with `notes` = `~/.ph/notes/plan-1.txt` gets that file when it closes or its program ends. Until then its program keeps a draft, `~/.ph/notes/open/plan-1.txt`, which `ph view` has made. The daemon ends the draft and renames it before any `wait` hears that the pane is closed or in `error`. An empty draft becomes the line `no notes`. A last line `closed early: ` and why is added after a `kill` or `kill-tab` request (`by ph close`), when the program ended badly (`the reader ended with sig9`) and when the daemon stopped (`ph stopped`). A daemon that starts ends the drafts it finds that way, before it answers anybody. The session that ran `ph view` is told of the end as by `tell`, with the number of comments and the path, unless a `wait` of its own names that pane; `click` in the request says that he opened the page by a link in that pane, and then it is told only of comments. Until it has them, `~/.ph/notes/owed/plan-1.json` says whose they are, so a daemon that starts goes on with it. A message that is refused is held for 30 minutes, as one behind his line is. If it cannot be delivered it is a row in his list with the path. The status line says what became of them. What a page of `ph view --diff` shows is in `~/.ph/notes/diff/`, and the earlier comments that a page shows again are in `~/.ph/notes/sent/`; both go with the page. `~/.ph/notes/of/plan-1.txt` has the folder in which the names in `plan-1.txt` are, and goes with that. Files in `~/.ph/notes` older than 30 days are deleted when the daemon starts and every hour.


**Exit codes.** 0 on SIGTERM. One that `loginwindow` sends is no end, unless the Mac logs out, restarts or shuts down: an app was quit, and with it all that was started from inside it. The daemon then closes its panes, removes its socket, and once every program of them is gone executes itself again with `restore`, as the same process. For about 2 s nobody answers. Non-zero if it cannot listen. Nothing else is tested.

## 2. Transport and framing

A Unix stream socket. Every message in both directions is a frame:

```
1 byte type | 4 bytes payload length, big-endian | payload
```

| Type | Direction | Payload |
|---|---|---|
| `J` | both | One JSON object: a request or a reply. |
| `O` | daemon to stream client | Raw pane output bytes. |
| `E` | daemon to stream client | JSON status event `{"pane":"A","state":"blocked","kind":"permission"}`. |
| `R` | daemon to stream client | Feature 4: bytes that redraw one pane on a blank terminal. |
| `X` | daemon to `ui` client | The daemon stops to be started again (`restart`): the client gives its terminal back and becomes (exec) the `ph` on disk at its own path, with its own arguments. The payload is the daemon's `PATH`, which the client passes on, since it may be the one that starts the next daemon and a window without a shell has none of the owner's folders. A client that does not know the frame ignores it and is detached. |
| `I` | client to daemon | Bytes typed in an attached client's terminal (on a `ui` connection). |

**One request per connection.** The client connects, sends one `J` frame, reads one `J` reply, and the daemon closes the connection. The exceptions are `subscribe` and `ui`, after whose reply the connection becomes a stream (section 7). On a `ui` connection the client keeps sending: `I` frames of typed bytes and `J` frames of `ui-size` when its window changes, with no replies.

**Bad input.** A frame that is not type `J`, a payload that is not a JSON object, an unknown op, or a frame larger than 16 MiB: reply `{"ok":false,"err":"..."}` if you can, otherwise close the connection. Never crash, never hang, and never allocate the length a frame header claims before the bytes arrive. The whole first frame has to be there within 5 s, or the connection is closed. There are at most 512 connections at a time, and one more gets an error reply. The battery measures all of this.

## 3. Requests and replies

Request fields (all optional except `op`):

| Field | Type | Used by |
|---|---|---|
| `op` | string | every request |
| `pane` | string | target pane by name; empty means the focused pane. The `ph` commands send that only where a pane may be left out: one that is given an empty name is an error |
| `name` | string | name for a new pane; empty means `p<id>`. An error if it is only digits (`7` means `p7`), has a control character or more than 100 characters. For `rename-tab`, the tab's name |
| `argv` | string array | program for a new pane; empty means `PH_DEFAULT_CMD` |
| `cwd` | string | working folder for a new pane; empty means the folder of the pane it splits |
| `data` | bytes, **base64** in JSON | input bytes, split direction, resize direction |
| `cols`, `rows` | int | `ui-size` |
| `cell_w`, `cell_h` | int | `ui-size` on a `ui` connection: a cell in pixels, 0 if not known |
| `a`, `b` | int | `tab`, `state`, `hook` |
| `history` | bool | `read` (feature 3) |
| `tab`, `to` | int | `move-pane`, `move-tab` (feature 2), `rename-tab`, `layout` |
| `dir` | string | `move-pane` (feature 2), `swap-pane` (`back`, else the next) |
| `ascii` | bool | `ui`: draw the chrome with ASCII only |
| `kitty` | bool | `ui`: the client's terminal has kitty keys, so Escape is `ESC[27u` and a lone ESC is always the start of a sequence |
| `shader` | bool | `ui`: the client's terminal is Ghostty and runs our shader, so it gets the numbers of section 10 |
| `other_shader` | bool | `ui`: it is Ghostty, but runs the shader of another `ph` (section 10) |
| `pictures` | bool | `ui`: the client's terminal calls itself Ghostty, so it shows pictures at placeholder characters (kitty graphics, U+10EEEE) and gets the logos of the agents' tools as such |
| `tty` | string | `ui`: the client's terminal device (`/dev/ttys016`) if that terminal calls itself Ghostty, else empty |
| `hint` | [string, string] or null | `ui`: something outside `ph` that is not set up, as a word and a sentence; the status line shows it for 10 s |
| `facts` | object | `ui`: what the client's terminal said about itself: `fg`, `bg`, `cursor` (`rrggbb`), `palette` (colours 0 to 15), `cell_w`, `cell_h` (pixels) |
| `panes`, `all` | string array, bool | `wait`: the panes, and whether to wait for all of them or for the first |
| `state`, `timeout_ms` | string, int | `wait`: states joined by commas; with 0 a wait ends after 24 hours. `zoom`: `on`, `off` or empty |
| `about` | string | `newtab`, `split`: what the session in the pane is about, as for `about` below |
| `yes`, `no` | string | `tell`: `yes` is the number of a line of the mandate, and makes the message a yes under it. `needs`: what each answer would change |
| `kind`, `children` | string, array | `row` of a feed (section 13): the kind of its question, and what runs behind it. |
| `click` | bool | `popup`, `page`, `newtab`, `split`: the owner opened that page himself, by a click on a link in the pane that asks |
| `until` | int | `wait` with `any`: the second since 1970 at which it ends in any case |
| `any`, `since`, `stall_ms` | bool, int, int | `wait`: for whatever happens to any other pane, after the event of that number (0: what stands already, else from now on), and after how long an agent that works has stalled |
| `size`, `at` | string | `popup`: its size, and where the room it leaves goes, in percent of the window: `80x60` |
| `title` | string | `popup`, `page`: what its top edge says |
| `temporary` | string | `newtab`, `split`: the pane is temporary, with this key |
| `notes` | string | `popup`, `page`, `newtab`, `split`: a path. The file is there once the pane is closed (below) |
| `parent` | string | `newtab`, `split`, `quick`: the pane it was started from, if that is not `from` (the box of the quick prompt says the pane under it) |
| `level` | string | `newtab`, `split`: `coordinator` or `worker`, what the agent in the new pane is told in its system prompt. Empty: `coordinator` if the phantom asks and gives a `name`, `worker` if another agent asks, none otherwise. Any other word is an error. `level` (the op): that of the `panes`, or `none` |
| `under` | string | `level`: the pane that the `panes` work under. Empty: `phantom` for `coordinator`, an error for `worker` |
| `session` | string | `newtab`, `split`: the agent session that is resumed there. The pane then has the level that was noted of it, or none, in place of `level` |
| `says` | string | the asking program's `PH_PANE`. It counts only if the daemon finds no pane itself (below) |
| `no_focus` | bool | `newtab`, `split`, `move-pane`: leave what the owner looks at as it is, as for a request with `from`. For a program that works for him outside of any pane (`ph new --no-focus`, `ph quick --no-focus`, `ph apply`) |
| `env` | object | `newtab`, `split`, `popup`, `page`: variables for the program, by name. Saved with a pane in a tab, in plain text, and given again after a restart. Names that begin with `PH_` are refused, but for `PH_PLUGIN` and `PH_BIN`, which `ph` sends for a plugin's view |
| `plugin` | string | the asking program's `PH_PLUGIN` (the `ph` commands send it), empty for all others. `popup`, `page`, `quick`, `focus`, `tab`, `move-focus`, `next-needy`, `press`, `zoom`, `phantom`, `move-pane`, `move-tab`, `layout` and `hide` with it are refused unless the owner has typed in the pane `from` since the last of them that was done, and it has the focus. So are `newtab` and `split` with `notes`, since `ph view` asks for the focus after them. `newtab` and `split` with it leave the focus where it is |
| `v` | int | the client's protocol version (5 now); a daemon refuses any other but 0 (not said), except for `kill-server` and `restart` |

`data` is base64 because the first daemon's JSON encoder wrote byte arrays that way. It is binary-safe and every language has base64, so it stays the rule. `a` and `b` are overloaded integers from round 3, also an accident; new ops use named fields instead.

Reply: `{"ok":true|false, "v":5, "err":"...", "id":N, "text":"...", "data":"base64"}`. `ok` and `v`, the daemon's protocol version, are always present.

**Who asks.** The daemon finds the pane itself (`proc::line`, `src/core/asks.rs`), and what follows calls it `from`. A field `from` in a request is ignored. It takes the pid at the other end of the connection and goes up its parents until one is the program of a pane. If a parent on the way has ended, the first process of the session (`getsid`) counts too, so a background job of a shell is still of its pane. A popup of ph's own is the owner, who alone types there, and the `ph view` that a click on a link starts is of the pane with the link.


**Who may what.** The owner may do everything, and so may a plain shell of a pane, if no session opened the pane (a known agent, or the phantom), it has no `PH_STARTED_BY`, and no known agent is in front in it or among the processes above the one that asks. For any other pane:

| Requests | Who |
|---|---|
| `send`, `key`, `level` | what opened the pane, one above that, the phantom. In `level` `under` may name only the asker or one below it |
| `about`, `kill`, `kill-tab` (all its panes), `keep`, `hide`, `show` | the same, and the pane itself |
| `needs`, `done`, `hook` | the pane itself |
| `tell` with `yes`, `row`, `phantom` with `check=` | the phantom |
| `kill-server`, `attach`, `ui`, `input`, `press`, `phantom` with any other text | nobody: the owner's alone |
| all others, `restart` among them | anyone |

"Above" goes by `parent` in the snapshot: what opened the pane, or what `level` put it under. What opened it since the daemon started counts too, for a session that is resumed under the one it had before. A pane whose parent is closed has nobody above it but the phantom, until `level` says who.

`from` is also for the log, for `parent` in section 4, for the first line of a `tell`, and so that a pane that asks does not move what the owner looks at. A request with `plugin` is refused if it is not from that plugin's pane (`plugin`, above).


**Versions.** The `ph` commands and the client say theirs with each request (`v`), and a daemon that speaks another refuses it with a message that says what to do. `kill-server` and `restart` always go through, so an old daemon can be stopped or replaced. A request without `v` is not checked. Raise the version whenever a request, reply or frame changes meaning.

| op | What it does | Reply |
|---|---|---|
| `newtab` | New tab at the end holding one new pane running `argv`; the new tab becomes active and the pane focused, unless the request came from a pane (`from` set, an agent) or has `no_focus`: then the owner's focus stays where it was, and what is zoomed stays zoomed. | `id`, `text` = pane name |
| `split` | Split `pane` (or the focused one); `data` = `"v"` puts the new pane below, anything else to the right. The new pane is focused, unless the request came from a pane or has `no_focus`, as for `newtab`. | `id`, `text` |
| `popup` | Open a popup running `argv` in `cwd` (empty: the folder of the pane in front) over the tab in front (section 8). It takes the keys, whoever asks. An error if one is open, or there is no tab. | `id`, `text` = pane name |
| `page` | Open a page of `ph view` running `argv` in `cwd` over `pane` (empty: the one in front), which must be in a tab (section 8). It has the focus if that pane has it. If he does not have that pane before him with the focus, nothing in front of him changes, and the pane needs him (as with `needs`, below) with `read ` and the title as `msg`, until the page is closed or taken out. An error if a page stands over that pane already, or if the pane is the popup. | `id`, `text` = pane name |
| `quick` | A quick prompt's agent, or a quick shell, in the popup: opens the default program in `cwd` as `popup` does, in place of the box that asked, and types `data` into it (empty: nothing, only the shell). `text` = the agent it starts, empty for a shell: Escape is that agent's, and closes a shell. `temporary` and `parent` as for `newtab`. An error if another popup is open. | `id`, `text` = pane name |
| `kill` | Close `pane`: end its program (section 6) and remove it from the layout. A temporary one is discarded (below). The phantom and its page are started anew in their place (section 5). | ok |
| `about` | What the session in `pane` is about and where it ends, for the lists: `text`, made one line. Empty takes it away. Saved with the layout. | ok |
| `level` | Set the level of the `panes` to `level` and the session they work under to `under` (`parent` in section 4), or with `none` take both away. All of them or, on an error, none. They are `PH_LEVEL` and `PH_STARTED_BY` in the panes' environment from the next start on, saved with the layout and noted of the session. Nothing that runs is stopped. An error for the phantom. | `text` = a line for each pane: its level, and from when |
| `keep` | The temporary `pane` is kept as `name` (empty: the words of its key). Its own folder moves to `~/.ph/kept/<name>`, or with `cwd` into that folder, or to that place if there is none. An error if it is not temporary. | `text` = the new folder |
| `focus` | Focus `pane` and make its tab active. With `from` empty (the owner, or his click on a notification) he gets to see it too: the overview closes, the keys leave the sidebar, and a popup of ph's own closes. A popup he runs something in stays, and the status line says that the pane is under it. | ok, `text` = the terminal device of the Ghostty window that shows the pane, where he was last; empty if none does |
| `tab` | `a` > 0: make tab `a` (1-based) active. Else `b` = +1 or -1: next or previous, wrapping. An error if there is no such tab. | `text` = the pane now in front |
| `kill-tab` | Close every pane of tab `tab`, each as `kill` does. An error if there is no such tab. | ok |
| `zoom` | `pane` floats over nearly all of its tab (`state` = `on`), has the whole window, over the sidebar too (`full`), goes back (`off`), or the other of `on` and `off` (empty). It becomes the one in front in its tab, and the tab in front stays. With a page over it (section 8) the box is all beside the sidebar. An error if it is alone in its tab with no page over it and not `full`, or is the popup, unless that is a page of `ph view`: then the popup has that place, or its own size again. | ok |
| `ui-size` | The attached client's window is `cols` x `rows`, and it is the one in use (section 7). Ignored unless cols > 2 and rows > 4, and from a client on one pane. Every pane is re-laid out and its program told its new size. Sizes above 1000 x 1000 may be refused with an error. | ok |
| `rename-tab` | Name tab `tab` (1-based) `name`, without its control characters. Empty: the folder the tab's first pane is in now. An error if there is no such tab. | ok |
| `resize-pane` | Move the nearest divider of `pane`; `data` = one byte `L`, `R`, `U` or `D`; `a` = cells. An error if there is no divider that way. | ok |
| `input` | Raw bytes from the client's outer terminal: keys, pastes, replies to the client's queries (section 5). A pane that asks something does not get them ("Whose keys", above). | ok |
| `key` | `data` = a key name such as `C-c`, `S-Enter`, `Up`, `a`; encoded for `pane` with its current modes. An error for an unknown name, or as for `send`. | ok |
| `press` | A key of ph's by name (`data`: `C-a s`, `C-k`; `C-a` is the prefix whichever that is, and its real name does too), as if the owner had pressed it in the window he typed in last, or else used last. The palette closes first. An error if ph has no such key. | ok |
| `attach`, `detach` | A UI client came or went. Counted in `clients`. Attaching marks the focused pane seen. | ok |
| `next-needy` | Same as the `C-a n` key (section 5). | `text` = the pane it went to, empty if no other waits |
| `advance` | For the tests, and refused unless `PH_NOW_FILE` is set: the daemon's own clock goes `a` ms ahead. What is due in that time happens in its order, each at its time, and what panes print meanwhile is handled first. `data` is then sent to every window, so that a test knows when it has all that came before. An error while another one is still under way. | ok, once the clock is there |
| `state` | The snapshot (section 4). `a` = 1 also fills each pane's `redraw` field. | `text` = JSON |
| `frames` | For the tests: a change that waits for its frame is drawn first, then what each client that draws the window should show by now, a list of rows of cells for each. A cell is its text, empty for a blank one and for the second half of a wide one. With them the links, and the numbers of the programs' pictures in each row. Not logged. | `text` = JSON |
| `panes` | Every pane but a popup of ph's own (the finder), without the screens, so that the finder can ask at every letter: `pane`, `tab`, `focused` (in front in its tab, whatever floats over it), `state` (as `shown` in section 4), `program`, `folder`, `shell` (its own shell is in front, so something can be typed into it), `session`, and `resume`, the command that resumes that session, `temporary` (its key, or null), and `row`, what a list shows of it (`rows::Row`: tab, name, icon's agent, state, what it is about, what it says, how long). Not logged. | `text` = JSON list |
| `subscribe` | Turns the connection into a stream (section 7). | ok, then frames |
| `feed` | A program that stays connected (section 13): `name`, or none for one that only listens. | ok, then frames |
| `plugins` | How the feeds of plugins are (section 13), for `ph plugins`; with `name`, that plugin's is started, again or for the first time. With `text` = `stop` it ends for good, with its entry and the rows that nobody opened. With `text` = `yes` the page that asks about a plugin (`ph plugins add`) asks whether the person pressed a key there: an error unless `from` is that page, it is in the popup, and a client typed in it. `send` and `key` to that page are refused. | `text` = JSON: `{"path":"/usr/bin:/bin","feeds":{"shop":{"feed":"running","entry":"3 open","status":"","refused":"","rows":[{"pane":"cart","name":"fix the cart","state":"blocked","message":"which shop?","open":false}]}}}`, where `path` is the daemon's `PATH` and `refused` the last wrong line of the feed that is connected, with why; with `name`, words |
| `ui` | An attached client (section 7): `cols`, `rows`, `cwd`, `ascii`. With `pane`, "attach to one pane". With no tabs yet, opens one in `cwd`. | ok, then `O` frames |
| `wait` | Reply once the state as drawn (`shown` in section 4, what `ph ls` shows) of one of `panes` (or of `pane`) is one of `state`, or once `text` is on its visible screen; with `all` once that was so for every one. After a `send` or a `key` the state from before does not count until the agent has reported another, for at most 3 seconds. A pane is over too when nothing more can come of it: `closed`; `error`, when its program ended badly; and `quit`, when the agent that ran in it is gone and nothing was typed since. `closed` and `quit` can be asked for in `state`. An error if `timeout_ms` passes, with the state of each pane still waited for, and for a pane or a state that does not exist. Checked when a pane's output or state changes, never polled. A wait goes with its connection: a client that closes it, or only its writing half, waits for nothing any more, as one whose command was killed. A finished agent is `idle` once the owner has seen it, as in `ph ls`, but still ends a wait for `done`, which would otherwise never end when he was watching. | `text` = JSON, one for each pane that is over: `[{"pane":"A","state":"done","text":false,"ok":true}]`. `text`: the text ended it. `ok`: it is what was asked for |
| `hide`, `show` | Take the sessions in `panes` out of the tab row, or give them a tab there again (section 8). | ok |
| `awake` | Keep the Mac awake (section 6): `text` = `on`, `off` or `working`, kept in `settings.json`; empty changes nothing. | `text` = `on`, `off`, or `working: ` and whether an agent works now |
| `kill-server` | Remove the layout file and stop as on SIGTERM. What he has set (`settings.json`) stays. | ok The command `ph kill-server` refuses while an agent is open, unless it is given `--force`; the staging copy is not guarded, and the request itself neither. The reply comes before the end: `ph kill-server` waits until the process is gone, 10 s at most, so that what is typed next meets no daemon on its way out. |
| `restart` | Save the layout, stop as on SIGTERM, and as the last thing send every `ui` client an `X` frame (section 7). Clients keep their last picture until then. With `text` (`ph restart --then TEXT`) the session in `from` is told that afterwards: its line in `working.jsonl` has it as `then`. If that cannot be written it is an error, and nothing stops. | ok |
| `hook` | Sent by `ph hook`, which Claude Code runs for its `UserPromptSubmit`, `Stop`, `PermissionRequest` and `Notification` hooks (section 6): `text` = `began`, `ended` or `asks` (a permission goes by `permit`); for `ended`, `a` = how many things still run behind the turn; for `asks`, `name` = the id of the subagent and `data` = its question, or without a `name` the words of a prompt that waits. | ok |
| `permit` | Sent by `ph hook --hold`, which Claude Code runs for its `PermissionRequest` hook and waits for (section 6): `pane` asks for a permission (an error if the process that sends it does not run in that pane), `name` = the id of the subagent if one asks, `data` = the question as the agent's record says it, `title` = what the agent says of its command, `text` = the whole of it, or empty if it is not to be held. | Once it is answered: `text` = `yes`, `no`, `no` with the reason on the next line, or empty for "ask in your own pane" |
| `answer` | The Phactory Floor, from its own process (`panel=COMMAND`): `text` = `yes` or `no` to the question with the code `name`, `data` = the text of that question, or of a dialog on a screen (section 6), as it stood on the card, `title` = the words of a no; or `text` = `ready`: it can answer, so questions may be held from now on, until that program ends. There is no command for it. | `text` = who has it. An error, and nothing is answered, unless the process that asks is the one that its pane runs, the owner's keyboard (section 3) sent a key or a click there in the last 5 s, the question is held, and `data` is its text letter by letter |
| `run` | `ph run-block`, which the editor of a page of `ph view` runs for `r` on a block for a shell: `text` = the block. The ledger has a line for it then, and what asks opens the shell. | `text` = JSON, `at`, the pane that the page stands over, and `cwd`. An error unless the process that asks runs in such a page, and the owner's keyboard (section 3) sent a key there in the last 5 s |
| `row` | `ph waiting --add`, `--look`, `--change`, `--drop`: the phantom (`from`) changes the list of section 7. `state` = that word, `pane` = whose row, or `a` = the number of a row (`n` in `waiting`), `text` = its words, or for `drop` why. With `pane`, `drop` takes out what that session said, and names what the phantom has put up for it, which goes by its number. `add` takes the newest question that is held of that pane and says it in these words, or makes one of `kind` `phantom`; `look` makes one of the group `read`; `change` needs `a`; `drop` marks read all that there is of the pane or that one row, never a prompt, a page or the Mac. | `text` = the number of the row, empty for `drop`. An error from any other pane |
| `needs` | `ph needs`: the session in `pane` needs the owner for `text`, one line; with an empty `text` it does not any more (section 6). `yes` and `no` = what each answer would change, both optional | ok |
| `done` | `ph done`: the session in `pane` says that its work is done, and `text`, one line, shows it. It is the message of the pane once the turn has ended (`done` or `idle`), and so of the event that a `wait` with `any` gets, until its next turn begins. What it needed the owner for is over. The pane that started it (`parent` in section 4) gets it as a message, typed as `tell` types: not if an agent does not run there, if it is the phantom, which has the event, or if it waits for this pane now (`wait`). If it cannot be typed, it is tried again every 15 s; that is not kept over a restart. A trial since 26 December 2026. | ok |
| `clicked` | Sent by the app after a click with such a window: `text` = empty if Ghostty brought it to the front, `refused` if macOS does not let the app control Ghostty, else what Ghostty said. Kept with the layout, for `ph notify`. | ok |
| `auto` | Automations (section 12). `text` = JSON: `{"do":"list"}`; `{"do":"add","name":N,"set":{KEY:VALUE}}`, with the keys of the file; `{"do":"add","file":PATH}`; `{"do":"edit","name":N,"set":{...}}`, where an empty value takes a key out; `{"do":"continue","name":N,"answer":TEXT}`, where `answer` may be empty; and `run`, `dismiss`, `pause`, `resume` or `rm` with a `name`. An error changes nothing. | `text` = JSON: the automation as `list` has it, for `run` and `continue` with `run_id`, for `rm` only its `name`; for `list` all of them |
| `move-focus` | Focus the pane next to `pane` (the asking pane: `ph move` sends its `PH_PANE`) in direction `dir` (`L`, `R`, `U`, `D`), wrapping like the keys, through the sidebar if it is open. An error if there is none. | `text` = the pane now focused, or `overview` for the sidebar |

A request naming a pane that does not exist gets `{"ok":false,"err":"no such pane X"}`. A request that needs a pane when there is none gets an error, never a crash.

## 4. The state snapshot

`state` returns this JSON in `text`. Pane order within a tab is the split tree's leaves left to right, top to bottom. Tab order is the order the owner sees.

```json
{"cols":120,"rows":40,"focus":"A","clients":1,"looking":true,"subs":0,"drops":0,"unhandled":0,
 "tabs":[{"active":true,"mark":"blocked","shown":"blocked","name":"shop","zoom":"","panes":[
   {"name":"A","x":1,"y":2,"w":118,"h":36,"term_w":118,"term_h":36,"title":"size=118x36",
    "argv":["claude"],"pid":1234,"exit":"","prog":"claude","cwd":"/Users/me/shop","session":"...",
    "state":"blocked","kind":"permission","msg":"edit main.go","shown":"blocked","unseen":false,
    "text":"...","cursor":"3,2","mode":"","scroll":""}]}]}
```

The window:

| Key | Meaning |
|---|---|
| `cols`, `rows` | Client window size. Row 0 is the tab bar, the last row the status line. |
| `area` | `[first, end]`: the first row of the panes' boxes, and the row after their last (section 8). |
| `pictures` | A client shows pictures (section 6). |
| `side` | The columns the sidebar takes at the left of the panes, 0 without it. |
| `side_at`, `list_at` | While the sidebar, or the popup of the overview or a view, has the keys: what is selected in it: a pane, an entry (`new`, `automations`, `projects`, `sessions`, `settings`, `keys`; in the sidebar else the pane of a row that waits, or who it is of if that pane is gone), a heading (`heading shop`, `heading 2 docs`), an automation, the id of a run or a setting. Else null. |
| `view` | Which list that popup has: `overview`, `automations`, `automations - NAME` (its runs) or `settings`. Null while none is open. |
| `focus` | The name of the pane that gets the keys: the popup, or else the active pane of the active tab. |
| `popup` | Only while one is open: its pane, with the keys of a pane below. It is in none of `tabs`. |
| `clients` | Attached UI clients (attach minus detach, plus `ui` connections). |
| `looking` | A client is attached and its terminal window has focus (focus events): the owner can see the focused pane. |
| `awake` | ph keeps the Mac awake now (section 6). `ph ls` says it in its first line. `ph ls --json`, a list of panes only, does not have it: ask `ph awake`. |
| `mac` | Only while the Mac is in trouble (section 6): `needs`, the words, and `since`, in seconds since 1970. |
| `since` | The number of the last event: `ph wait --any --since` it waits from here. |
| `subs` | Open stream connections. |
| `drops` | Feature 4: stream clients dropped for going over budget, since start. |
| `unhandled` | Input sequences or prefix keys that did nothing. |
| `forced` | How many times since its start ph has forced what it keeps to the disk: once a second at most, and only after a change. |
| `save_error` | Only while the layout cannot be saved: why. |
| `unopened` | The rows of feeds that he has not opened (section 13), each with the keys of a pane below. They are in none of `tabs` either. |
| `stuck` | Only while a program of a closed pane does not end, also by SIGKILL (section 6): the pids. `ph ls --json`, a list of panes only, has it in each of them. |

Each of `tabs`:

| Key | Meaning |
|---|---|
| `active` | Whether the tab is in front. |
| `name` | The last part of the folder it was opened in (`~` for home), until it is renamed. |
| `shown` | Its most urgent drawn state (blocked, error, done, working, unknown, idle, none in that order). |
| `mark` | Its attention mark: the worst of its panes, ranked `blocked` > `error` > `done` > `working` > empty. A pane's mark is `blocked` if blocked, its state if it is done or error and unseen, `working` if working, else empty. |
| `zoom` | The name of the zoomed pane (`C-a z`), else empty. |
| `full` | It has the whole window, over the sidebar too (`C-a Z`). |
| `phantom` | Whether it is the phantom's (section 5), which is then the last. |
| `hidden` | Whether it is hidden (section 8). Those come after all that have a number. |
| `panes` | Its panes. A page that stands over one of them (section 8) follows it here, and counts for none of the keys above. |

Each of `panes`:

| Key | Meaning |
|---|---|
| `name` | `p<id>`, or the name it was given. |
| `x`,`y`,`w`,`h` | The pane's terminal in the window: its box less the border and the padding (section 8). |
| `over` | The name of the pane that this page of `ph view` stands over, else empty. |
| `box` | The pane's box, `[x, y, w, h]`: its terminal with the border and the padding (section 8). |
| `term_w`,`term_h` | The size the pane's terminal emulator has. Must equal `w`,`h`. |
| `title` | The pane's window title (OSC 0/2). The fake programs set it to `size=WxH` of what they were told. |
| `argv` | The argv the pane was started with (the original one after a restore). `command` in `ph ls --json`: an array, since an argument can have blanks in it. For a pane opened without one, the default program. |
| `pid` | Feature 1: the pane program's process id; 0 once it has ended. |
| `exit` | Feature 1: empty while running; `N` for exit code N; `sigN` for killed by signal N. `ph ls --json` has it under the same name. |
| `prog`, `cwd` | The program in front on the pane's pty (a known agent's name if one is anywhere in the foreground job, else for the row of a feed what that calls it, else the job leader's name; a trailing `.exe` is dropped) and the folder it is in now. |
| `session` | The id of the agent session last seen running in the pane (section 1, Restore), else empty. |
| `temporary` | The key of a temporary pane, else empty. |
| `project` | The project the pane is in: that it was started in, or while an agent runs in it, that the agent was started in. The folder of the repository, for a worktree the one it was made from, or of a pinned folder without one; empty if that is none, as for temporary work. Both are saved with the layout, and neither follows the program's folder. A layout from before it was kept has that of the pane's folder. `ph ls --json` has it too. |
| `parent` | The pane whose command opened this one, or under which `level` has set it, while that is open, else empty. `phantom` stays also while the phantom is closed. |
| `level` | `coordinator` or `worker`, what its agent is told in its system prompt at each start in this pane, else empty. `ph ls --json` has it too. |
| `auto` | The automation whose run it is or was, else empty. |
| `shell` | Whether its own shell is in front, so that what is typed is a command. |
| `state`, `kind` | From OSC 7501 (section 6): `none`, `idle`, `working`, `blocked`, `done`, `error`; kind `permission`, `question`, `auth`, `needs` (section 6) or empty. |
| `msg` | The agent's own message from its last OSC 7501 report, or `2 things still running` for one that has ended its turn with that many behind it. When a child asks, the child's name comes first: `docs: approve Bash: make`. |
| `about` | What its session is about and where it ends, whole, else empty (`about` in section 3). The lists show one line of it. `ph ls --json` has it too. |
| `children` | What its agent reports with an id of its own (section 6), in the order it came: `[{"id", "name", "state", "question", "since"}]`. `state` is `working`, `blocked` or `idle`, `question` is empty unless it is `blocked`, `since` is when it came into that state, in seconds since 1970. No results and no parent. `ph ls --json` has it too. |
| `shown` | The state as drawn: `done` only while unseen (then `idle`); with no report, `unknown` if a known agent is in the pane's foreground job (a process named `claude`, `codex` or `copilot`, also with `.exe`), else `none`, which is drawn with no face and no mark. Never `idle` without a report. |
| `needs` | What its session needs the owner for (section 6), else empty. It stays while another question is `msg`. `ph ls --json` has it too. |
| `yes`, `no` | What a yes and a no to that would change, if the session said so. Not kept over a restart. `ph ls --json` has both. |
| `why_done` | What it said with `ph done`, else empty. Not kept over a restart, but the row of what is to read has the same words and is. `ph ls --json` has it. |
| `waiting_since` | Since when the pane waits for the owner, in seconds since 1970, if it is one that `C-a n` visits, else null: the oldest of what waits in it, also after a restart. `ph ls --json` has it too. |
| `waiting` | All that waits for the owner, the newest first: the unread rows of the sidebar, the counts of the status line and of `ph waiting`. `held` beside it is a line for each that the phantom has. Each has `group`, `n`, `who`, `pane` (empty if it is gone, and then `state` is `gone`), `tab`, `tab_name`, `state` as the pane is now, `kind`, `message`, `needs`, `waiting_since`, and `run_id` for a run. |
| `unseen` | A `done` or `error` nobody has looked at: true when it arrives while the pane is not focused with a client attached, false once it is. |
| `text` | The visible screen as plain text, trailing spaces and trailing empty lines trimmed, rows joined with `\n`. |
| `cursor` | `x,y` of the cursor in the visible screen, 0-based. |
| `mode` | Feature 5: `copy` in copy mode, else empty. |
| `scroll` | Empty while the pane shows its live screen. Scrolled back or in copy mode, `N/M`: the view starts N rows above the live screen, of M rows of history. |
| `redraw` | Only with `a`=1: `same` if replaying the bytes that redraw the pane into a fresh emulator gives the same cells and cursor, else a short description. |

The runner flattens this into `key=value` pairs, the names the workflows use. For a pane named A: `A.size` (`60x38`), `A.pos` (`0,1`), `A.term`, `A.prog` (the title without `size=`: what size its program was told, not the snapshot's `prog`), `A.over`, `A.tab` (counted from 1), and as they are `A.state`, `A.kind`, `A.unseen`, `A.shown`, `A.msg`, `A.text`, `A.cursor`, `A.pid`, `A.exit`, `A.mode`, `A.scroll`, `A.cwd`, `A.session`, `A.temporary` and, when asked for, `A.redraw`. For tab N: `tab.N.mark`, `tab.N.shown`, `tab.N.name`, `tab.N.zoom` and `tab.N.panes` (names joined with commas). For the window: `tabs` (how many), `active` (1-based), `focus`, `clients`, `looking`, `subs`, `drops`, `unhandled`, `cols` and `rows`. The steps that drive a real client or read the log add keys of their own (the comments at the top of `wf.rs` and `term.rs`).

## 5. Keys, pastes and the outer terminal

The client puts the owner's terminal (Ghostty) in kitty keyboard mode with flag 1 and bracketed paste, and sends the daemon exactly the bytes the terminal produces, in `input`. The daemon decodes them into key, paste, mouse and focus events, runs the prefix bindings, and re-encodes everything else for the focused pane according to the modes that pane's program asked for (legacy, kitty flags, bracketed paste).

How the runner writes keys: plain printable keys and Enter (`\r`) as themselves; any key with modifiers as kitty CSI u, `ESC [ codepoint ; 1+mods u` with shift 1, alt 2, ctrl 4 (so `C-a` is `ESC[97;5u`, `S-Enter` is `ESC[13;2u`, `N` with shift is plain `N`); Escape as `ESC[27u`; arrows as `ESC[A` to `ESC[D`. A paste is `ESC[200~` text `ESC[201~`.

Prefix `C-a`, unless `keys` has set another (below and in every other place here `C-a` stands for it), then:

| Key | Action |
|---|---|
| `s` / `i` | split right / below, default program, in the folder the focused pane's program is in now |
| `c` | new tab, default program, in that folder |
| `x` | close the focused pane; in the sidebar it closes none and is `x` there; in the overview it only closes that. A temporary one is discarded, which the status line says |
| `d` | detach the client that typed it; everything keeps running |
| arrows, `h` `j` `k` `l` | resize the focused pane by 5 cells; more of these keys within 600 ms repeat without the prefix |
| `n` | go round the panes waiting for the owner: blocked, `error`, and `done` while unseen, the ones the status line counts. Only what is unread counts. The order is: what holds up work, what broke off, what is to read, and in each the one that has waited longest first. After the last it starts again. A hidden one is visited. The place in the round is what the pane jumped to last waits for and since when, so looking at a finished pane, which takes it off the round, neither skips nor repeats another; a pane that asks again goes to the end of its group. If he has moved the focus himself since, it starts from the first again. With no other pane waiting the focus stays and the status line says so for 2 s. |
| `f` | the palette (`ph finder`) in a popup of 90 by 86 percent, or away with it. It is told the pane in front, and what he picks opens as seen from that. In place of another popup if one is open, but over a quick prompt's agent, which it is then about. |
| `?` | the palette on its list of keys (`ph keys`), or away with it |
| Space | the quick prompt (`ph quick`) in the popup, or away with it, or with its agent or shell if that runs there. The box takes about 84 by 18 cells, whatever the size of the window, and what it starts 80 by 80 percent of it. In the box Tab goes from an agent to a shell and back, `C-t` to the next agent and `C-o` to the folders |
| `K` | move the temporary session to a folder he picks (`ph move-to`, in the popup), as `keep` with `cwd`. If the pane is not temporary the status line says so |
| `w` | the overview in a popup, or away with it (section 7) |
| `/` | a search begins in the overview, which opens |
| `m` | the keys go to the sidebar, which comes if it is not there; if it has them, away with it. A popup that is open closes. |
| `a` | the automations in a popup, or away with it (section 12) |
| `g` | the phantom, or from it back (below) |
| `p` | the projects (`ph project`, where Enter is a new tab) in a popup, or away with it |
| `1`..`9` | tab by number |
| the prefix again | that key for the focused program |
| `=` | `layout` with `next` for the tab in front (section 9). The status line names it for 2 s |
| `!` | feature 2: move the focused pane to a new tab. Alone in its tab it has one, and the status line says so |
| `}` / `{` | `swap-pane`: the focused pane changes places with the next pane of its tab, or the one before (section 9) |
| `e` | the overview opens if it is not there; if a heading of its list is open, but for that of the pane in front (or of what is selected), all those close and that one opens; else all open. In the overview `e` alone does it |
| `b` | hide the tab in front (section 8): he is then in the tab he was in before, and with the phantom only if no tab is left. A hidden one that he visits gets its tab again and stays in front |
| `z` | zoom: the focused pane floats over its tab in a box of 94 by 92 percent of the panes' place, in the middle, drawn as a popup is. Its program is told the size. Again, the layout as it was. The tab shows a `Z` after its name. The other panes keep their sizes. Zoom ends when the focus moves to another pane of the tab (a movement key, `C-a n`, a split, a close), as tmux's `select-pane` unzooms, and with a click beside it, which does nothing else. Escape goes to the program. It is saved with the layout and comes back after a restart. The sidebar stays. |
| `Z` | full screen: the focused pane, or the page over it, has the whole window, over the sidebar too, also when it is alone in its tab. Again, or on the way to the sidebar, the layout as it was. All else as for `z` |
| `,` | rename the tab, on the status line. The name it has is shown dimmed with the cursor before it. Typing or a paste starts a new name in its place, Tab takes the old one to be edited with the cursor after it, Enter accepts (with nothing typed the name stays), Escape cancels. `C-u` empties, and an empty name takes the folder the tab's first pane is in now. No key reaches a pane meanwhile. |
| `[` | feature 5: copy mode where the view is |
| `PageUp` | copy mode, a page up |

**With a popup open** the keys go to its program, `C-h/j/k/l` and `C-\` too, since nothing is beside it. Escape closes it, unless its program is on the alternate screen or asked for kitty keys, and so has a use for Escape; scrolled back or in copy mode, Escape first ends that. `C-a x`, `C-a d`, `C-a C-a`, `C-a [` and `C-a PageUp` mean the popup, and `C-a f` and `C-a ?` put the palette in its place or close it. Every other key of ph's that goes somewhere (`s i c , z ! { } = n g 1..9`, `M-1..9`, `M-0`, `C-Tab`, `C-S-Tab`) first closes it and then acts as if it had not been there.

**With a quick prompt's agent or a quick shell in the popup** `s`, `i`, `c` and `!` take that pane out instead: beside the pane in front, below it, or into a tab of its own. It is the same pane and its program only gets a new size. If there is no room it stays and the status line says so. `C-o` without the prefix is `C-a K` if the pane is temporary, else it goes to the program. Escape goes to an agent, and closes a quick shell as it closes any popup, under the same conditions. Another popup of ph's own opens over it and leads back to it. **With a page of `ph view` in the popup** (a pane opened with `notes`) the same four keys take it out in the same way, and `z` gives it the whole window between tab bar and status line, and again its size from before. Its notes file only comes when it is closed, wherever it is then.

**With a page over a pane** (section 8) the page is what has the keys and the mouse in that pane's place, and all keys of ph's are as for a pane, so the movement keys leave it and come back to it. `s`, `i`, `c` and `!` take the page out: beside or below the pane that it stood over, or into a tab of its own. `z` is the zoom of the pane under it, but in the whole window between tab bar and status line, over the sidebar, and also if that pane is alone in its tab; it ends with the page, unless the pane was zoomed before, and when the keys go to the sidebar. `x` closes the page, and so does Escape under the same conditions as in a popup.

Without the prefix: `C-h` `C-j` `C-k` `C-l` move to the pane left, below, above or right, wrapping to the far side at the window's edge as tmux does, and `C-\` goes back to the pane the focus last moved away from, if that is in the same tab (else it does nothing; opening a split is not a move). When Vim or Neovim (a process named `vi`, `vim`, `nvim`, `view`, `vimdiff`, `nvimdiff` or `gvim`) is anywhere in the focused pane's foreground job, these five keys go to the pane instead, so the editor moves between its own splits and calls `ph move` at its edge. Otherwise they never reach programs. `M-1`..`M-9` pick a tab, `C-Tab` and `C-S-Tab` the next and previous tab, round at the ends (`ESC[9;5u` and `ESC[9;6u`; a terminal without kitty keys sends a plain Tab, which is the program's). They never reach a program but by `key`. Tabs are renumbered when one closes.



**The page of its tasks.** Beside a phantom that runs `ph phantom-run` there is a pane that runs `ph phantom-panel`, on the right half, unless `panel=off`. The daemon opens it after any change of the window or the tabs if there is none, the tab has 80 columns for the phantom and 40 for the page, and a window that is there shows pictures. The reply to `panel=on` says what is missing, as the status line does when he goes to the phantom. When the width of the window changes and the phantom's box has no room for both, the page leaves the tab: it is in no tab of `state` while its program runs on, and it is back in the tab once there is room. The phantom has half of the tab, at least 80 columns. It takes no focus, comes back with the layout, and is closed with the phantom's pane.


**Both stay open** while the phantom is the one of the setting, which is `ph phantom-run`. `C-a x` and `move-pane` leave them as they are and say why, and `kill` starts the program again in the pane, which keeps its name, its place and the focus. So does the end of the program, with any status. Ends within 60 s of each other are counted for each of the two, but not one with status 0 of a program that he has typed to: at the third the pane is left in `error`, with a line that says how to go on, and `C-a x` or `kill` starts it with the count at none. If the page ends with 0 after he typed there and it is in front, the phantom has the focus. The phantom keeps its `.session`, so it goes on in the same conversation.

The phantom's tab is the last of `tabs`, always, and has no number: no request takes one for it, it is not in the tab bar, and `n`, `C-Tab` and `C-S-Tab` go past it. In `ph ls` it is tab 0, and of its panes the one called `phantom` has `phantom` true, and no other. `move-pane` puts neither the phantom nor its page into another tab.


**The owner's terminal's facts.** On attach the client asks its terminal once for its foreground, background and cursor colours, the first 16 palette colours and its cell size in pixels (DA1 last, as the end marker, within 500 ms), and sends them in the `ui` request as `facts`. The daemon sets them on every pane's emulator, and on every pane opened later, so a program asking for the background colour gets the owner's, not the library's default. They are kept in the layout file, so they survive a detach and a restart. They are those of the client in use (section 7), as the size of the layout is, and a `ui-size` with `cell_w` and `cell_h` changes the size of the cell in them. That size times the columns and rows is in the pixel fields of each pane's pty (`TIOCGWINSZ`), so its program gets SIGWINCH also when only the cell changes.

**Input in pieces.** A paste or an escape sequence that has started is held until it completes, and none of it is typed into the pane. After 5 s without any input its end is taken as lost: a paste is pasted as far as it came, a sequence is dropped. A paste over 1 MiB is passed on as it comes, in several blocks. A lone ESC is the Escape key after 50 ms on a `ui` connection without `kitty` and in the `input` request; with `kitty` it is held like any other sequence.

**The mouse in pixels.** While a pane on screen has mode 1016, a client with `pictures` is sent `ESC [ ? 1016 h`, and its mouse reports are read as pixels of the window. The program gets pixels from the corner of its pane, or the middle of the cell from any other client.

A pasted block goes to a program with bracketed paste on as one bracketed block; to a program without it as the plain text with line ends as `\r`.

## 6. Panes, programs and status

A pane's program is started on a new pty with the pane's size, as a session leader with the pty as its controlling terminal, with no signal blocked or ignored, however the daemon was started, so Ctrl-C and a hangup reach it. Environment: see below. When a pane's box changes, the pty is resized (the program gets SIGWINCH) and the emulator resized to the same size.

**Environment.** A daemon that `ph` starts gets only these from the shell it is started from: `HOME`, `USER`, `LOGNAME`, `SHELL`, `PATH`, `TMPDIR`, `LANG`, `LC_*`, `SSH_AUTH_SOCK`, `TERM_PROGRAM`, `TERM_PROGRAM_VERSION`, and `PH_*` except `PH_PANE`, `PH_SHADER` and `PH_PLUGIN`. Its panes inherit that and nothing else. A daemon started with `ph daemon` keeps what it is given. The daemon raises its own limit of open files to 10,240 and gives programs in panes the one it was started with. Every pane gets `PH_PANE` (its name), `PH_SOCK` (the daemon's socket), `PH_DIR` (the folder of its `{state}` file), `TERM=xterm-256color` and `COLORTERM=truecolor`, and what `env` asked for; one that a session opened also has `PH_STARTED_BY`, the pane of that session, and `PH_LEVEL`, `coordinator` or `worker`. It counts characters in clusters from the start (mode 2027) as Ghostty does, and never `TMUX` or `TMUX_PANE`, however the daemon was started. Without `PH_DEFAULT_CMD` a new pane runs `$SHELL -l -i`.

**Status.** A program reports status with OSC 7501: `ESC ] 7501 ; state=<s>[:kind=<k>][:msg=<base64>] ESC \`, `s` in `idle working blocked done error clear` (`clear` sets `none`). With `app=<name>` an agent that ph does not know is listed by that name (`prog`) until its state is `none`. A shell prompt mark `ESC ] 133 ; A` in a pane's output sets its state to `none`: the agent that was running there is gone even if it never said so. Without such a mark it is noticed when the pane's processes are looked up, a second after it printed, that whoever reported is gone. That is the job that was in front when the report came, and if a known agent was in that job, the agent; a job that had reported before the agent came into it stays the reporter. So a program that reports for itself keeps its state when an agent it had started in its own job leaves. If nobody reported, a known agent that was in front and is not any more counts as gone.

The decoded `msg` may have 2,048 bytes of UTF-8 and no newline: with more, or with one, the whole report is dropped, state and all. A program that is not sure folds its blanks and cuts.

**Children.** A record with `id=<id>` is not the agent's own state but that of a child: `ESC ] 7501 ; state=<s> : id=<id> [: title=<base64>] ... ESC \`. Claude Code sends one for each subagent, at every depth, and for its background shells: `working` with the name as `title` when it starts, and `clear` when it ends. A subagent that waits for one of its own is cleared and comes back. None says who its parent is, so a nested one looks like any other. ph keeps them per pane (`children`, section 4), at most 256. One goes with a record of its own that says `clear`, `done` or `error`. All go when the agent itself reports `done` or `idle`, since Claude Code stays `working` for as long as anything runs behind it, and when the agent or the pane's program is gone. They are not saved: after a restart the list is empty until the agent reports again.

**A child that waits.** Claude Code's record of a subagent goes on saying `working` while that waits for a permission. The agent's own record says `blocked` and the question, one question at a time, and not whose it is. The hook `PermissionRequest` has the subagent's id, so `ph hook --hold` sends `permit` with it and with the question in the words of the agent's record, `approve <tool>: <command or file>`. That child is then `blocked`. One that ph does not have is ignored: it has ended since. While any child is `blocked` the pane is, whatever the agent says of itself: `kind` and `msg` are the agent's if it is `blocked` too, with the name of the child whose question begins with the same words (a cut one ends in `…`), else those of the child that asked first. A question from the hook is over when the agent's record goes from `blocked` to anything else, or for that child when it goes on to another question, and with any record of the child itself. If a hook of the owner's answers in the agent's place, the agent was never `blocked`, and only the child's next record, usually its end, says so. A child `blocked` by its own record stays so until its next one.

Codex 0.180 asks about hooks it does not know with `state=blocked:kind=permission:id=startup/hooks` before any record of its own. It has no title, so the row does not count it, and the pane is `blocked` with `startup/hooks` as its message until the record is cleared.

**A turn that ends with work behind it.** Claude Code reports `working` for as long as a background command, a monitor or a subagent of its own runs, also when it has ended its turn and waits for the owner. So `ph setup --notify` puts the command `[ -z "$PH_PANE" ] || ph hook || true` on two of its hooks, and for a prompt without a record on `Notification`. On `PermissionRequest` it puts `ph hook --hold`, which Claude Code waits for, a day at most. `ph hook` reads the event on stdin and sends the request `hook`, unless `CLAUDE_CODE_ENTRYPOINT` says that this is a `claude -p` of an agent. After `ended` with `a` > 0 the pane is `done`, and `working` reports are ignored until `began`; any other report counts as always, and a `working` after a `blocked` makes it `idle`. A `done` or `idle` without a turn before it says that nothing runs any more: the pane is `done` anew, and unseen. `ended` with 0 changes nothing, since Claude Code then reports `done` itself. `ph hook` prints nothing, always exits with 0, and gives up after 2 s.

**A permission that ph holds.** `ph hook --hold` waits for the reply to `permit` and prints the decision for this one call, or nothing, by which Claude Code asks in its own pane. The daemon holds a question if the program beside the phantom has said `ready`, the owner is not in the pane, it is a command that does one of the five acts of `permit::ACTS`, and at most 6000 bytes. It lets go, with an empty reply, when the owner comes to the pane, a key goes there, the agent reports that it goes on or ends its turn, that program ends, or ph stops. Claude Code shows its own dialog all the while, and the first answer counts; it does not end the hook when its dialog is answered. Each answer is a line in the ledger, written before the reply, which says that the keys came from a terminal window, and not who pressed them.


**A session that needs him.** `needs` sets the reason of a pane. While one is set the pane's `kind` is `needs` and its `msg` the reason, and its `state` is `blocked`, or `working` for as long as its agent works. A question of the agent's own or of a child goes before it, and it is there again after that. In both states the pane waits for him: `C-a n` visits it, the status line counts it as `blocked`, or as `needs you` while its agent works, and the notification is that of a blocked agent, once for a reason. To look at the pane ends nothing, nor does a turn that ends. It is over when he types Enter in the pane (from a window, or `send` or `key` without a `from`) while no other question is open there, with an empty `needs`, with a yes under the mandate that the agent has (`tell` with `yes`), or when the agent is gone. An end of a turn from before is then `idle`. It is saved with the layout, and set again for a pane whose agent is resumed.

`wait` ends with it as with `blocked`, in both states, and its answer has `needs`, the reason. One that waits for `done` and not for `blocked` ends with `ok` false once the pane is `blocked` by it.

**A prompt without a record.** For some prompts, as `Allow HOST in the sandbox?` of Claude Code 2.1.358, the agent sends no record, and says `done`. Its hook `Notification` with `notification_type` = `permission_prompt` runs six seconds after any prompt, so `ph hook` sends `asks` with its message and no `name`. If the pane is not `blocked` already it is then, with kind `permission`, until anything is typed in it or the agent sends its next record.

**A program ends.** A pane opened without an `argv` is removed on any exit, and one opened with an `argv` on a clean exit: its sibling takes the space, and if it was focused its tab's first remaining pane is focused. A non-zero exit or a signal keeps a pane opened with an `argv`, see section 9, feature 1.

**The Mac stays awake** with `awake` = `on`, or with `working` while a pane is in the state `working` or has a turn behind it with things that still run. The daemon then holds `caffeinate -dimsu -w <its own pid>`, starts it again within a minute if somebody ends it, and starts `caffeinate -u -t 10` every 60 s, which says that somebody is there: without that the screen saver came and locked the screen. It ends with `off`, when the last agent stops, and with the daemon, also when that is killed (`-w`). ` awake` stands in the status line before the mark of the power, if there is room.


**The Mac in trouble.** When it starts and then every 60 s the daemon looks, on a thread of its own, at the load of the last minute and at whether `getpwuid` still knows its user, which after a sign-out it does not. A load above 200 or a login that is gone is a need of no pane; of the two only the login is said. It is in `mac` of the snapshot; in the status line, in place of what a key says; on the φ if the phantom is open; in `ph ls`; a row of `ph waiting`, with an empty `pane` and `the Mac` as its tab; an event of `wait` with `any`, `why` = `needs` and an empty `pane`, told to every such wait; and a notification of a blocked agent, whose click only brings the window. `C-a n` and the count of who waits do not have it, since there is no pane to go to. It is said once, with the load it had then. It ends by itself: the load after two looks at 200 or less, the login after one that finds it. `ph needs --done` does not end it.

**A document of tabs and panes** (`ph apply`, `src/apply.rs`) does not come to the daemon as such. The command reads `state` once, plans on a copy of the tabs, and sends `newtab`, `split`, `send`, `move-pane`, `rename-tab` and `move-tab`, one after the other. `from` is the asking pane, or `no pane`, so nobody's focus moves. If a request fails it stops there and says what was done. The document is one object of JSON, and a key that is not named here is an error:

| Key | Meaning |
|---|---|
| `tabs` | The tabs in their order: each has `name` and `panes`, neither empty. |
| `name` | Of a pane: what it is called, and no number. Each only once in the document. |
| `folder` | Where it opens: a whole path, `~/...`, or as seen from where the command runs. Without it that folder, or that of its session. |
| `about` | As `ph about`, for a pane that is opened. One that is open keeps what it says of itself. |
| `session` | The id of a session to resume, as `ph open` does it, typed into the shell. It has to be in the index. |
| `command` | Or a line to type into the shell. |
| `place` | `right` (the default) of the pane before it in its tab, or `below` it. For a pane that is moved: of the one in front there. |
| `hidden` | `true`: the pane is hidden, in a tab of its own that has the name of the one it is written under. One that is open is hidden where it is not, and one that is hidden and is written without this gets a tab in the row again. |

A pane is known by its session, else by its name. A tab is the one with that name that has a pane of it, else one with that name, else one that has nothing but its panes, which then gets the name; else it is a new one. The tabs of the document share out the places that they have in its order; the others keep theirs. The keys are those of `ph ls --json`. `layout.json` has the same `tabs`, `name` and `about`, but its panes stand beside the tabs under numbers, with pids, start times, the sizes of the splits and his settings, which nobody should write by hand: so it is not read here.


**Closing a pane** (`kill`, `C-a x`): send SIGHUP to the program's process group, close the pty. If it is still alive after 1 s, SIGKILL the group; always reap it. If it has not ended 10 s after that, it is stuck in macOS, which may then open no new terminal until a restart: the status line and `ph ls` say so with its pid until it has ended, it is in `stuck` (section 4), and the log has one line for it, `{"pane":NAME,"stuck":PID}`, and one with `exit` as well when it ends. Nobody asks for that again and again: SIGCHLD tells. A daemon that starts later does not know of it.


**Links.** A link that a program prints (`ESC ] 8 ; PARAMS ; URI ESC \`) goes to every whole-screen client over the cells that show it, with an `id` of ph's own, the same for one address in one pane. It is dropped, and its text stays, if the URI has a control character (below 0x20, 0x7f to 0x9f), is not UTF-8, or is over 2000 bytes once what is not ASCII is written as `%XX`.

A left press without a modifier on a link to a regular file (`file:` with no host or `localhost`, or a path from the folder of the pane's program) is held. If the next report is the release on that cell, the daemon runs `ph view --split --line N FILE` with the pane's `PH_PANE`, and takes it for that pane, and the program is sent neither; if the press gave the pane the focus, nothing is run. Before any other report the press is dealt with as one that is on no link.

## 7. Streams

**The client.** A `ui` connection is how `ph` attaches. For a whole-screen client the daemon composes the window itself, the way tmux does: row 0 the tab bar, the last row the status line, each pane of the active tab in its box with its cells, colours and wide characters, and the cursor where and as the focused program asked. It sends only the rows that changed since that client's last frame, each frame inside synchronised output (`CSI ? 2026 h/l`), at most one every 8 ms with the first after a pause at once. It sets the palette only of a client with the shader (section 10). Each client gets the part of the frame that its own window shows, blank past it, since the layout has one size for all: that of the client in use, which is the one that attached, changed its window, or got a key, a click or the focus last. When that one leaves or its connection ends, it is the one used last of those that are left, at once. While a pane's program holds its screen (synchronised output, `CSI ? 2026 h` until `l`), the client keeps that pane's last whole frame and its cursor, and the other panes go on; a hold ends by itself after 1 s, on a resize and on a full reset. `text`, `read` and `wait` see the terminal as it is, held or not. The program and folder on a border and a tab are looked up when the pane prints and again a second later, so a program that starts silently shows within about a second; the snapshot always looks them up afresh. A tab's name is set when the tab is made: the last part of the folder it opens in (for a pane moved out with `C-a !`, the folder its program is in then). It stays when the focus or a program's folder changes, and is saved and restored. A saved layout from before tabs had names gets, once, the folder of the pane that was in front. The status line names the pane that has waited longest (blocked, `error`, or `done` while unseen, the same as the `N` key, but for the pane the owner is looking at): tab, the pane's name or its program if it has none of its own, the agent's message, and since when in `now`, `m`, `h` or `d`. It sets the window title to `ph · <name of the tab in front>` (ended by ST) when that changes, and a bell (BEL) from any pane's program rings the client's terminal once. A client with more than 256 KiB unread gets no new frames until it catches up, then one fresh frame. Typed bytes are decoded as in section 5; the mouse is routed: a click focuses the pane under it (or picks the tab on row 0), the wheel goes to the pane under the pointer: as mouse reports if its program asked for them, as one arrow key a report if it is on the alternate screen with alternate scroll on, and otherwise it scrolls that pane's history one row a report. The terminal has already turned a swipe or a notch into rows (Ghostty sends one report for each row the fingers moved, and by default three or so for a wheel notch). Sideways wheel reports (buttons 66 and 67) go only to a program that asked for the mouse.

**The mouse.** A left press on a border between two panes grabs the divider and a drag moves it, whatever the programs asked for, as tmux does with the mouse on. In a pane whose program did not ask for the mouse, a left drag selects inside that pane only: the pointer past the pane's sides stays at its edge, and past its top or bottom the view scrolls a row a move. Releasing copies the selection (buffer and clipboard). This is not a mode: `mode` stays empty and no key goes to the selection. While the button is down, output does not move the view. At the release a pane that was live is live again; one that was scrolled back, before or by the drag, stays where it is. Selected text has its letters in the turning colours on a dim wash of the theme's leading colour. The clipboard is written at the release; after it, for 300 ms, a light runs through what was copied from where the drag ended and takes the wash along (with `motion=off` the wash only stays that long). What copy mode copies does the same where the live screen shows it. A double click selects and copies a word, a triple click a row, in the same way. In copy mode the mouse copies too, and the mode goes on. A pane whose program asked for the mouse gets presses, drags and releases as before. Holding Shift makes Ghostty (and most terminals) keep the mouse for its own selection, which runs across pane borders.

**The mouse and a popup.** Inside the popup everything is as in any pane, but there is no divider to grab. A press outside closes it and does nothing else, except on a tab, where it goes to that tab. The wheel and the pointer outside do nothing.

**The overview.** One list of rows, made from the daemon's state: every tab, and under it each of its panes with its mark, program, folder (if that is not the tab's name), how long it has been in the state it reports (from one minute on, for one that waits from the start) and under that what it is about (`about`), up to two lines of it, since its start says what it is and its end where it stops, and its message, up to 3 lines of it if it waits and one if not. Panes that wait (as for the `n` key) come first in their tab or project, the longest waiting first, the others in the order of the layout. The panes in the phantom's tab stand over all others, without a heading, and the phantom's row has the name `phantom`. Then come the pinned projects, then the tabs or projects in which a pane waits, the longest wait first, and then the others in their order. So they change places only when a wait begins or ends, and what is selected stays selected. While a pane is being moved (`m`) they stand in the order of the tabs. `+3` at the right of a pane's row says how many subagents work behind its agent. Space on the row, or a click on that number, opens them under it by name, each with the mark of its state and since when from one minute on, 8 at most and then how many more, and closes them again. They are lines of the row and not selected by themselves. This is not kept over a restart. It shows changes as they happen; its times are at most 20 s old.

`C-a w` shows it in a popup of 90 by 86 percent, with the selected pane beside it when there are 70 columns inside: its program and folder, state, message in up to 8 lines, and the end of its visible screen. Selected at first is the pane that is first in the round of `C-a n`, but for the one in front, or else the one in front. The cursor is in the search, where whatever he types picks; an arrow, `C-j` or `C-k` leads from there into the list, where letters are keys. In the list `/`, `C-a /`, a click on its first row or a digit begins a search, and so does Enter or any letter while that row is selected (`search` in `side_at` and `list_at`), which is over the first of the others, by the words in a tab's name and number, a project's name and a pane's name, program, folder, state and message, and with an `@` first by agents only, and then by `project=` (a part of the folder's path) and `harness=` or `tool=` as well; `C-u` empties it. If all of it is a number, the tab with that number comes first, and in it the pane in front. Arrows, `j`, `k`, `C-j`, `C-k` and the wheel move, Enter or a click goes to the pane or closes and opens a heading, Escape ends a search with something typed, and else closes the overview, as does a click outside. `M-1..9`, `C-Tab`, `C-S-Tab` and the keys after `C-a` that go somewhere close it and do so; other keys do nothing; the other keys after `C-a` only close it. It counts as the one popup there can be. While it is open the pane under it is not seen.

With `group=projects`, the default, the rows are under their project (`project` in section 4; those with none are under `misc`, the last heading, which cannot be pinned) and say which tab they are in; with `group=tabs` under their tab. Tab changes it, from the search too, and what is selected stays. `← NAME` after a pane's name says which pane opened it. Pinned projects are first, below the phantom, with or without a pane, in the order they were pinned. Enter or a click on a heading closes it to that line, with the number of its panes and the mark of the one that has waited longest, and opens it again; on a pinned one without a pane it opens the default program there in a new tab. While something is typed all groups are open and no heading is selected but one without a pane. `p` or `*` pins or unpins the project of what is selected. Pins are kept in `settings.json`; what is closed is not kept over a restart. `l` or the right arrow goes in: to the pane, into an open heading to its first pane, and a closed one as with Enter. `h` or the left arrow goes out: from a pane to its heading, and an open heading closes. If the list goes on out of view, its last row says how many panes and headings are below, `↓ 4 more below`, and its first how many above; a click there selects the first that was out of view.

Hidden panes (section 8) are under one heading more, `hidden`, in both groupings: the last, or among the first while one of them waits, as any heading. Under it is a line for each project, by name, those with none under `misc`, and in it each pane before the panes that it opened, which stand two columns further in and have no `←`. A pane whose opener is hidden too stands in that one's project. They keep that order when one waits. The word `hidden` finds them.

**What waits for the owner** is a list of rows that is kept apart from the state of the panes, so that nothing a pane shows later covers what it asked before. They all stand under one heading, and a row has one of three reasons (`group` in the snapshot), which is its colour:

- `holds`, amber: an agent asks something (state `blocked`), a session said that it needs him (`needs`), a page of `ph view` waits, a run of an automation is unfinished (section 12), or the Mac is in trouble. Two different needs of one pane are two rows. A question leaves when the agent goes on, when he types Enter in that pane at no prompt, or with `needs` without a text; a need for which the lead has said yes leaves by itself, and an earlier one of that pane stands again. A question whose agent or pane has ended was not answered, so it stays. A page leaves when it is closed, a run and the Mac when their own cause is over.
- `broke`, red: the pane's state is `error`, its agent or its program ended while the state was `working`, another pane closed it then, or ph itself stopped then and nobody has seen to it (section 6, what a stop cut off). It is read when the pane works again.
- `read`, green: the agent was `done` while he was not looking. It keeps its age while the session works on, and has the later words. It is read when he has the pane in front, but not one that he made unread himself. An automation has such a row of no pane too, at once and also while the phantom runs: that it missed its time and runs now, and that its command has ended well, whose pane is gone by then.

**A row that is dealt with does not leave, it is read:** all that is said above of leaving. It goes dim, stays in its place, and is in no count, not in `C-a n` and not in `ph waiting`. He does it himself with Enter or a click, which opens the session, or with Backspace. A question that he marked read stays read when its session says it again in the same words, also after a restart and in a resumed session, until it is answered or its cause is over; the same words after that are a new row. It never leaves the list, which has all unread and snoozed rows and the 500 newest of the read ones, and scrolls. `ph waiting --history` has the read ones too, also those that are older, and what the phantom held back. A snoozed row is dim too and has the time at which it comes back, 60 minutes later; then it is unread again.


The rows of a pane that is closed are read, whoever closed it. If its program was killed or failed they stay unread and without a pane, those of the last two reasons only if the session is known, so that it can be resumed.


**The tabs** in the sidebar: the phantom, then every tab by its number, then the hidden panes under `hidden` with how many, a pane that another hidden one opened two columns further in. A pane has one line, whatever happens in it: the logo in the colour of its state, its name, and since when; a tab with several panes has a line with its number and name over them. The order is that of the tabs and the splits, so nothing moves when one begins to wait. Enter goes to the pane, and `x` does nothing.

**What a session is called** in these lists, in the overview and in `who`: the name he gave it in its agent (`/rename`), the automation it runs, the name somebody gave its tab if it is alone there, the `name` it was opened with, its tab's, its folder's. The program only for a shell that nobody named.

Over the list are the search, New, Automations and Projects, and under it a line with how many sessions there are, how many work and how many are idle, then Settings and Keys, each side with a thin line; they stay while the list scrolls. Under 28 columns the sessions have one line. Enter or a click opens one: the search in the overview, `C-a Space`, `C-a a`, the project picker (`C-a p`: `ph project`, where Enter is a new tab), the overview (`C-a w`), `C-a S`, `C-a ?`. While ph waits for the key after `C-a`, the sign of each entry that has such a key is that key, `␣` for Space, and the numbers of the first 9 tabs are bright. What an entry opened leads back to it when it is closed, by Escape, by its program ending, or in a view by `q`: the sidebar has the keys again with that entry selected. Not if it led somewhere (another pane is in front, a quick prompt started, a project went to the pane in front), nor after a click beside it or a key after `C-a`. Automations has at its right how many are `overdue` with nothing running and not paused (`1 late`, amber) and how many run (`1 now`, blue), and in a list of under 28 columns the sum. With fewer than 15 rows inside, the entries scroll with the list.

It gets the keys with `C-a m`, with `C-h` or `ph move left` from the leftmost pane, and with `C-l` or `ph move right` from the rightmost. Selected is the row of the pane in front, else the first that is unread, else the search. Arrows, `j` and `k` move, and `C-j` and `C-k` go from zone to zone: the first entry at the top, the first row that waits, the first entry at the bottom. Enter, `l`, the right arrow or a click brings the session of a row in front of him: its pane, or if that is gone its session, resumed in a new tab. For a run that is as `o` in its view (section 12), and the Mac has nothing to open. That row is read then. Backspace, `x` and `C-a x` mark a row read, a question too, and the next unread one is selected; `X` marks all that are unread, and leaves the snoozed ones. `D` makes one unread, and if the selected one is, then the one that he marked read, opened or snoozed last (this one is not kept over a restart), which is selected. `C-d` and `C-u` select what is half a page further down or up. `s` snoozes one for 60 minutes. `/` and a digit begin a search in the overview, `m` moves a pane there. Other letters do nothing. A letter counts the same if the terminal sends it as the small one with Shift. The wheel moves the list; where it goes on out of view its edge says so, and a click there turns a page. Escape leads back to the pane in front, `C-l` to the leftmost pane and `C-h` to the rightmost (of several above each other the one level with the pane in front). The pane in front stays in front and `focus` stays its name.

**What has left the list** is in the same file. `ph waiting --history [TEXT]` reads it without asking the daemon and prints it, the last first: when it left, how (`answered`, `settled`, `settled by a yes`, `opened`, `went on`, `read`, `dismissed`, `closed`), after how long, who and the words; with TEXT only rows that have all of its words. `--json` prints the lines of the file. The palette has the same after `!`, where Enter goes to the pane that has the session now, or resumes it.

**Moving a pane.** `m` on a pane's row in the overview takes that pane up. In the sidebar `m` opens the overview for it, with the pane of the row selected or else the one in front, so for that it is `C-a m`, `m`. The list is by tab until this is over, whatever `group` says; the pane's row says `moving`. `j` `k` and the arrows go from tab to tab (`list_at`), without its own and with `new tab` at the end if it is not alone; so do a number, the row under the pointer (meanwhile the window reports the mouse with no button down, mode 1003) and a click. Enter is `move-pane` there, right of the pane in front, and that pane is in front then; Escape lets go of it, and its row is selected again.

**Scrolled back.** A pane whose view is not live shows `N/M back · esc returns` on the right of its top border (`COPY · q leaves` in copy mode) and hides the program's cursor. The view is held on the rows it shows: new output, a trimmed scrollback and a resize do not move it. It is not a mode. Scrolling down to the bottom is live again. Outside copy mode Escape goes back to live and does not reach the program; any other key, `q` too, or a paste goes to the program and brings the view back to live. A switch to or from the alternate screen ends it. `C-a PageUp` enters copy mode a page up, as tmux's default; plain `PageUp` goes to the program. Focus in and out events from the outer terminal set `looking` and are passed to the focused pane if it asked for them. With `pane` set, the client gets that pane's redraw and raw output, as a `subscribe` with `pane`, and its typing goes to that pane; only `C-a d` and `C-a C-a` are bound; when that pane closes, the daemon closes the connection and the client ends.

`subscribe` replies ok and then sends frames until the client or the daemon closes. With `pane` set it streams that one pane, with a redraw first and a byte budget (section 9, feature 4); that is the stream a client should use. When the pane closes, the daemon sends what is still queued and closes the connection. Without `pane` it is the old all-panes stream: every pane's output as `O` frames that do not say which pane they belong to, and every status change as `E`, through a queue of 16 frames (`a` can raise it); a client over that queue is dropped.

## 8. Layout

Row 0 is the tab bar and the last row is the status line. With the sidebar, its columns at the left are not the panes' (`side` in the snapshot): what `width` says, and at most half of the window. The rows between are cut into one box per pane, and every box has a border on all four sides, so a pane's terminal is its box less one cell on each side.

The look setting `pad` adds blank cells inside the boxes, which are the same at every level. At 0, the default, there are none. From 1 a pane's terminal starts one row lower if its box has at least 8 rows, and has one column less on each side if its box has at least 20 columns. At 2 it also ends one row earlier (at least 8 rows). The snapshot says where the boxes are: `area` is the first row of the boxes and the row after their last, and every pane has its `box`. The numbers in this section and in the examples are those of `pad=0`.

A pane alone in its tab gets the whole area: a box of `cols` x `rows-2` at `0,1`, so a terminal of `cols-2` x `rows-4` at `1,2`. In a tab with several panes each split divides its box: side by side, the left box gets `round(W * ratio)` columns (at least 3, at most W-3), the right box the rest; stacked, the top box gets `round(H * ratio)` rows (same limits). Boxes touch, so two panes side by side show two border columns between them. A window too small for its panes can leave some with no rows or columns (`w` or `h` 0, while the program is told 1): they are drawn without cells, and the mouse over them does nothing. A new split has ratio 0.5 and the new pane goes right or below; a pane whose terminal is under 4 columns (or rows) cannot be split that way. When a pane is removed, its sibling takes the parent's place. The snapshot's `x`, `y`, `w`, `h` are the terminal's, not the box's. In a zoomed tab the zoomed pane has a box of its own that floats over the others (section 5, `z`), and its place among them is a gap. The runner checks after every step that every box stays inside `area`, none overlap but the zoomed one and a page, which has the box of its pane, every cell of it is in a box if none is zoomed, every terminal sits inside its box, the focus is in the active tab, exactly one tab is active, every terminal and program has its pane's size, and the focused pane with a client attached is never `unseen`.

**Hidden tabs.** `hide` with `panes` takes sessions out of the tab row. A tab of which all panes are named goes as it is, with its splits; else each named pane goes to a hidden tab of its own and the others stay. All of it is done or nothing: an error if a pane does not exist, is in the popup or is the phantom, or if no tab would be left in front of him, which the phantom's is too. A hidden tab has no number, so no request takes one for it, `n`, `C-Tab` and the digits go past it, and in `ph ls` it is tab 0 with `hidden` true. Its programs run on at the size that they would have in front, also when the window changes, and it is in `layout.json` (`hidden` of a tab), so it is hidden again after any start. If it was in front, he is then in the pane that he was in before, among the tabs with a number and the phantom's.

Whatever brings a hidden pane to the front (`focus`, `next-needy`, `C-a o`, Enter on its row) is a visit. It stands in the tab row after all others, with `·` (`.` without Unicode) for a number and the name that its row in the lists has, for as long as it is in front, and nothing else changes: a split opens in it, and is hidden with it. Once something else is in front the row no longer has it, and the status line says `NAME is hidden again · C-a o goes back to it` for 3 s (`C-a O` if he left with `C-a o`). A visit is kept over a restart. If it closes while he visits it he is back where he was, and after `C-a x` the status line says that it has ended and, if its agent worked, that its work was cut. `show` with `panes` gives their tabs a number, the last ones, and moves nobody; `move-pane` with `tab` 0 does it for one that is alone in its tab. `C-a b` hides the tab in front, all of it, after closing what floats.

**The popup.** At most one pane floats over the tab in front, whichever that is. It is in no tab, and nothing under it is resized or told: no size, no focus event. Its box is `size` percent of the window between tab bar and status line (80 by 80 if not said, at least 20 columns by 5 rows if the window has them, never more than the area). `at` says where the room that is left goes: `50x50`, the default, centres it, `0x0` is the top left, `100x100` the bottom right. Its terminal is the box less border and padding, like any pane's, and follows the window's size. It is drawn last, with what is under it dimmed, but for a sidebar that it does not touch. It ends like any pane: with its program (one started by name that fails stays, section 9), with `kill`, and when the last tab goes. Requests from elsewhere change the tabs under it and leave it open. When a window attaches with the shader of another ph (`other_shader`), ph opens one of its own that says what to do, if nothing floats there yet; the first key closes it and goes nowhere, except that `C-a` begins what it always does. An agent under it that finishes is not seen until it is gone. It is not saved: after a restart it is gone, and what a daemon that died left running in it is ended.

tmux shares one border line between neighbours and draws none at the window's edge. We draw a whole box per pane, so the focused pane's border can be one unbroken line in the active colour on all four sides, which tmux cannot do. It costs two columns per split.

## 9. The five features the language experiment added

**Feature 1: how a program ends.** Snapshot gains `pid` and `exit`. A pane opened without an `argv` (it runs the default command) is removed on any exit, code or signal; the log keeps the status. A pane opened with an `argv` is removed on exit code 0. On a non-zero code, or killed by a signal, it stays where it is, with `exit` = `N` or `sigN`, `state=error`, `unseen` true unless it is focused with a client attached (so its tab shows `error`), its last screen kept, its box unchanged, until it is closed with `kill` or `C-a x`. A whole-screen client sees one line under its last text (over the last row when the screen is full, and not while scrolled back): `ended with status N, C-a x closes`, or `ended by a signal (Killed: 9), C-a x closes`. The line is drawn, not written to the pane, so `text`, `read` and a client on that one pane do not have it. Closing a pane ends its program within 3 s even if it ignores SIGHUP (SIGKILL the group after 1 s). No pane program is ever left as a zombie. `send` and `input` to an ended pane are ignored. Which of the two a pane is survives a restore, except that a program that comes back as the default shell (section 1, Restore) is a default pane from then on; a pane that had ended comes back running.

**A page over a pane** (`page`) is in no tree: its box is that of the pane under it, also when that is zoomed, and so both programs are told the same size. When the keys come to a page whose own place has under 60 columns, its pane is zoomed, unless a `zoom` or `C-a z` has put this page back once. When the page closes the pane is there again, and when the pane closes the page has its place in the tree and stays. Every request that names the page and is about places means the pane under it (`zoom`, `resize-pane`, `swap-pane`, `focus`), but for `move-pane`, which takes the page out first. `kill-tab` closes both. It is not saved, and neither is a zoom that ends with it.

**Feature 2: moving panes and tabs.** `move-pane` with `pane`, `tab` (1-based target; 0 = a new tab at the end) and `dir` (`v` below, else right): the pane leaves its tree as if closed (its sibling takes the space; an emptied tab disappears and later tab numbers shift down) and is split next to the target tab's active pane. Its program, screen and process stay the same; it is told its new size; it is focused and its tab becomes active, unless the request came from a pane, as for `newtab`. A quick prompt's agent and a page of `ph view` leave the popup, or the pane under it, this way. The reply's `text` is the number of its tab. `move-tab` with `tab` and `to` (both 1-based): moves the tab to position `to`; the active tab stays the same tab. `C-a !` moves the focused pane to a new tab at the end. All of it is saved and restored. In the `ph` commands a tab is also its name, or `last`; the command asks `state` for the number, and the daemon takes only that.

**Arranging a tab.** `layout` with `tab` and in `text` one of: `columns`; `rows`; `main-left` and `main-top`, where the pane in front has 60 percent and the others share the rest; `tiled`, as many columns as rows or one more, and the last row shares its width; `own`, as they were before the first of these; or `next`, the default, the one after the present that changes something, round. The answer's `text` is which one it is. An error if a box would be under 12 by 4 cells (`next` leaves that one out), and with one pane. A zoom ends. What `own` goes back to is saved with the layout; it is what is there now as soon as he has changed a size or a split himself.

**Swapping panes.** `swap-pane` with `pane` and `dir`: the pane changes places with the next leaf of its tab's tree, or with the one before when `dir` is `back`, going round at the ends. The tree and its ratios stay, so each takes the other's box and is told its new size; programs, screens and the active pane are unchanged. The only pane of a tab is an error.

**Feature 3: scrollback.** Each pane keeps scrollback within `PH_SCROLLBACK_BYTES` of emulator memory (default 48 MiB when unset); the oldest lines go first. `read` with `pane` and `history: true` returns in `text` the whole scrollback plus the visible screen as plain text (same trimming as the snapshot `text`), oldest first. With `history` false it returns the visible screen. Measured for orientation: libghostty-vt with a 4 MiB cap keeps 3,650 rows of a 120-column pane.

**Feature 4: streams with a budget.** `subscribe` with `pane` = P streams only P: first one `R` frame (bytes that redraw P on a blank terminal of its size), then P's output as `O` frames, in order, nothing lost or repeated. (`subscribe` without `pane` keeps today's behaviour.) The daemon holds up to 8 MiB of output a client has not read yet. Under that, the client is never dropped and the pane's program is never slowed by it. Over that, the daemon closes the client's connection and adds one to `drops`. A slow or stalled client never delays other clients or requests: a `state` request answers within 250 ms while a pane floods. A client that reconnects gets a fresh `R` frame first.

**Feature 5: copy mode.** `C-a [` puts the focused pane in copy mode (`mode=copy`) with a copy cursor at the pane's cursor (at the bottom left of the view if it was scrolled back); `C-a PageUp` does the same a page up. The border says `COPY`, how far back and that `q` leaves, the cursor drawn is copy mode's own as a steady block, the selection is painted as it grows and search matches are painted too. Keys in copy mode go to copy mode, never to the program, and are tmux 3.4's vi copy mode keys: `h j k l` and the arrows (a wide character is one step; up and down remember the column and stay at the end of rows as tmux does), `0` `^` `$`, `w b e` and `W B E` (a word is a run of letters or a run of tmux's default word separators), `g` `G`, `H M L`, `C-u C-d` half a page, `C-b C-f` and PageUp PageDown a page less two rows; `v` or Space starts a selection, `V` selects whole rows; `/` and `?` type a search on the status line (Enter runs it, all lower case matches any case, it wraps round), `n` and `N` repeat it; `y` or Enter copies the selection into the daemon's copy buffer and leaves; `q`, `C-c` or Escape leave without copying (Escape first clears a selection). The copied text has trailing spaces trimmed on each line, rows the emulator soft-wrapped are joined with no newline, other rows with `\n`, empty rows kept, wide characters once, and a trailing newline only when the selection reached past the end of its last row's text and then one trailing newline dropped (his binding's `chomp`). Only these two keys enter copy mode, never the mouse. The program keeps running; its output, a trimmed scrollback or a resize do not move the view, the cursor or the selection. `get-buffer` returns the copy buffer in `text`. The same text goes to the owner's clipboard: every whole-screen client gets it in its next frame as an OSC 52 clipboard write (`ESC ] 52 ; c ; <base64> ESC \`), which the outer terminal puts on the clipboard of the machine the owner sits at, also over ssh. Ghostty allows these writes without asking by default (`clipboard-write = allow`). What a program in a pane writes to the clipboard (OSC 52, up to 1 MiB) goes to the owner's in the same way and leaves the copy buffer alone; a program that asks what is on the clipboard gets no answer. The `c02` workflow checks these keys against tmux 3.4 itself, same file, same keys, same text copied.

## 10. The numbers for the shader

A client whose terminal is Ghostty with our shader gets, besides the cells, numbers that say where everything is and when it changed. They go into the palette entries 16 to 255 of that terminal (`OSC 4`), which Ghostty hands to a shader as `iPalette`. No cell carries any of it.


**What is touched, and when it is given back.** Only entries 16 to 255, and only while the client is attached. The client sends `OSC 104`, which gives the terminal its own palette back, when it leaves: on a detach, when the daemon goes, on SIGTERM, SIGHUP, SIGINT and SIGQUIT, and when it panics. The daemon sends the same on `shader=off`. Nothing can do it at `kill -9` of the client, so every client and `ph look` send it first when they start in a terminal with `PH_SHADER` set (to any version) and not inside tmux; `printf '\e]104\e\\'` does it by hand. A program in a pane that uses a colour from 16 on is drawn for such a client in the true colour xterm gives that number.

**When they are sent.** All 240 with a client's first frame, then only those that changed, in the same synchronised update as the cells they belong to, at most 100 in one `OSC 4` (Ghostty drops one over 2 KiB whole). Each light asks for the pace it needs and the fastest is sent: every 8 ms while something goes from one place to another and for the fast part of news (0.7 s of a blocked agent, 1.3 s of a done one, 0.6 s of an error); every 16 ms (33 on battery) for the light of the cursor and while an agent works; every 33 ms while the colours turn and for the rest of a blocked agent's 6 s; every 125 ms while an agent works with `colours=off`; what goes on by itself no more often than `lights` says (33 or 50 ms; 50 is the default); and not at all while the window has no focus, nor when the owner has been idle (a minute, or 5 s on battery, `colours`), but for the flash of news: then entry 1 stands with it. Only the window he is in gets ticks: of those attached the one he did something in last, and none while the focus is in no window of ours. To the others all is where it goes from the first frame on, their clocks and colours stand, and they get a frame, with its numbers, every 250 ms at most and only when something else changed. A tick is not a frame: it never makes the next frame wait. A client with more than 4 KiB unread gets no ticks, and one frame when all is at rest. At rest nothing is sent.


| Entry less 16 | What |
|---|---|
| 0 | `0x5048` and the version. Anything else: the shader shows the plain picture |
| 1 | the daemon's clock in ms, 24 bits |
| 2 | a cell's width and height in pixels (8 bits each); then bit 0 nothing may move, 1 the window has the focus, 2 ph waits for the key after its prefix (light round the icons that are keys), 3 a pane moves, 4 the cursor flares because he typed, 5 it has just moved, 6 the marks on the tabs and in the titles are logos, which are pictures, 7 there are more tabs than the 16 of entries 24 to 87, which cells draw |
| 3 | columns, rows of the layout |
| 4 | how many panes, how many tabs, which pane has the focus (8 bits each, 255 for none, as while a popup has it) |
| 5, 6, 7 | the box the line in front comes from (a box, below), since when |
| 8, 9, 10 | the tab in front (`from,width`), where its light comes from, since when and in the low 8 bits which tab (255 for none) |
| 11, 12, 13 | the three colours of the theme, the leading one first |
| 14 | the name in the title of the focused pane, or of the open popup, `from,to` |
| 16 | since when tabs make room, bit 7 if there is a blank between the marks of a tab (a logo then has both cells), bit 6 if he scrolls the row, which then glides as one, and in the low 6 bits the cells of the logo |
| 17 | since when another tab comes in, and in the low 8 bits from which side (2 bits): 1 left, 2 right, and above them how many columns a list with lit rows has |
| 18 | where the colours are in their turn (16 bits), and how bright the light in front is (8 bits) |
| 19 | the cell the cursor is in, `0xffffff` while it is hidden |
| 20 | a tab that has just closed, `from,width`; with bit 6 of entry 16 how far the row was from its place at that time, in 1/256 of a column, a signed number of 24 bits: positive if it comes from the right |
| 22 | columns, rows of this client's own window |
| 23 | the rows that a list has lit, the overview's popup or the sidebar: the first (12 bits) and how many (7 bits), in 1/16 of a row of the window, on their way from the last ones; bit 1 if they are selected and not only in front, bit 0 for the popup; bit 2, whatever the list, if the agent in the popup or in a floating zoomed pane is at work; bit 3 if a program has something selected somewhere in the window, and bit 4 if something is in neon |
| 24 to 87 | 16 tabs of 4: `from,width` now, and for a tab that is scrolled out of the row those of the mark that counts it, which is less than 5 wide, as no tab is; the same before; since when its state, in bit 7 whether it is a hidden one that he visits, which has no number to draw, the state (3 bits) and the one before it (4 bits); the states of its last 8 marks from the right, 3 bits each, 0 for the cells of `+3` after 6 logos |
| 88 to 207 | 20 panes of 6: a box, in its low 4 bits 1 for one that has closed, 2 for the sidebar, which is then the first, and 4 for one with something in neon in it; the box it comes from, its low 4 bits the state before; since when it moves, its state (4 bits) and half the cells of the note on its right (4 bits); since when its state, and the cells of its title from the third one on (8 bits) |
| 202 to 207 | with fewer than 20 panes: the rows of the window that have something in neon or a program's selection in them, 24 in each entry, the first row in the lowest bit. The shader looks for either only there and as far as its light goes; past the 144th row, and with 20 panes, it always looks |
| 208 to 217 | the segments of the status line: from (10 bits), width (10 bits), kind (4 bits): 1 a key, 3 to 5 a state, 6 the prefix, 7 the mark of the power, 0 none. A segment keeps its entry while it is there: keys from the first on, what needs him while it works (kind 3 too), the prefix, the power, error, done and blocked in the last six; a warning that stays (`stuck`) is one of kind 5 in the first |
| 218 to 227 | where each of those comes from, the same way |
| 228, 229 | since when the segments move, and in the low 8 bits what the mark of the power shows, 0 battery to 255 mains, on its way from one to the other; the second is about the phantom (section 5), whose tab is the logo: bit 5 it is open, bit 4 it is in front (the low 8 bits of entry 10 are 255 then), and its state in the low 4 bits; 0 without one |
| 230, 231 | since when a note opens or closes, and in the low 8 bits on which pane; half the cells it had before (4 bits), and above them how many agents work and how many are blocked, in steps of 1/64 (10 bits each), on their way from what they were |
| 232 to 235 | the selection: its first cell, its last cell, the first and last column of its pane; since when, bit 4 if the drag ended at its start, and what it does in the low 2 bits: 0 nothing, 1 selecting, 2 copied, 3 let go. While there is none, and bit 5 of the last is set, he has just pressed an icon: the first of them is its first cell, and the last since when. That is sent once and is 0 again after 0.45 s |
| 236, 237 | the box of what floats, the popup or else a zoomed pane that floats (which is then not among the panes), its low 4 bits half the cells of the note on its right; both 0 when there is none |
| 238 | since when it opens or closes; bit 7 it is open; and in the low 7 bits the cells of its title from the third one on |
| 239 | entries 0, 2, 3, 4, 15 and 22 combined with exclusive or. If it does not fit, some of a change is missing, and the shader shows the plain picture |

A box takes two entries: `x,y`, and then its width (10 bits), its height (10 bits) and 4 bits of something else. Entries not listed are 0.

**A program's selection.** Cells of a program with the ground `rgb(50,34,77)` (`#32224d`) are selected text. Such a client gets them on that ground with white letters, and the shader draws its look for a selection there: it finds the ground by its exact colour, also in a picture whose cells have it behind them. Every other client gets the program's cells as they are. Any other colour of a selection stays what it is.

**Neon.** The other thing the shader looks for in the picture. What a program draws in exactly `rgb(184,44,255)`, or its deep form `rgb(55,13,77)`, goes to such a client as it is, and the shader gives it the theme's turning colours. Every other client gets the theme's leading colour for it, and that colour at 0.3 for the deep one. A program's colour that the shader could take for neon (within about 3% of its hue, at any brightness) gets more green, for every client.

A tab past the 16th is drawn in cells, and so is a pane past the 20th in one tab, where nothing slides either. The version goes up with every change of this table, and the shader checks it. A changed shader is also told apart by `PH_SHADER`, above.

## 11. Notifications

Every row that enters the list of what waits for the owner (section 7) has one macOS notification, and nothing else has one. In `mode=log`, the default, ph only writes down that there would have been.


**What enters.** A row is new when it comes, when the phantom held it and it becomes a row (it puts it there, 10 minutes are over, or the phantom has gone), and when its snooze ends. It has one notification then, wherever the owner is, also of the tab in front. None: a row that is there already and is said again, or in other words (`ph waiting --change`); one that he made unread himself (`D`); what the phantom holds or holds back; the end of a turn that he sees in the pane he is in, which is no row. The row of an automation's run and that of its pane are one, so they have one. After a restart a row that was there before has none again, also if its session says it once more (`its row was there before ph was restarted` in the log).

**When it is sent.** `holds`: `wait` seconds after it entered. `read`: 2 s after. `broke`: at once. If the row is read or snoozed before that there is none. The end of a turn with work behind it has none yet: the row has it when that work is over. Time worked is the time in `working` since the run began, with that of what runs behind a turn that has ended; a question in the middle does not end the run, and the time it waited does not count.

**The one exception** is `hook=skip`: what the owner's own Claude Code hook announces, a turn of Claude Code that is done and a prompt of it that is no login, is left to that hook. It is there so that he does not get two for one event. What a session says that it needs, and the phantom's rows, are sent in any case.

**The notifications.** One per pane at a time; that of the next row of the pane takes its place. When 3 went up within the last minute and are still up, the next share one, which counts once in `sent` and leads to the pane that has waited longest. A notification is taken away when its row is read or snoozed, when the owner comes to the pane from another pane, tab or window, when he types in it, and, if it says that a session has finished, when something is entered there; but not before it has been up for 5 s (`notify::SHOWN`): macOS can take 4 s before it shows one, and never shows one that is taken away meanwhile. That the pane is in front already takes nothing away. At once it goes when the pane closes, the mode changes, or with `kill-server`. It stays up over a restart of the daemon. Its title is the tab and the agent, and the agent's folder if another pane of the tab has the same agent; its text what the row says, on one line of at most 120 characters. A row whose pane is gone has one too, and a click on it only brings the window.

**The log.** `notify.jsonl` has one line for each decision: `t` (ms), `time` (local), `pane`, `tab`, `agent`, `state`, `kind`, `worked` (seconds), `decision` (`sent`, `log` for one that would have been sent, `nothing`) and `why`; `title` and `body` only for the first two. Nothing is written in `mode=off`.

**The app.** The daemon runs `φactory.app/Contents/MacOS/phactory-notify`, next to the `{state}` file (for the staging copy in `~/.ph-dev`, the one in `~/.ph`), once for each thing to show or take away: `post ID PANE SOCK sound|none TITLE BODY`, `clear ID...`, `clear all`. With `post` the environment has `PH_BANNER_SUBTITLE` (the face, mark and word of the state) and `PH_BANNER_BUTTON` (the words of a button that does what a click does; empty for none). A click makes macOS start the app, which sends `focus` with the pane to the socket. If the answer names a terminal device, the app runs one line of AppleScript, `tell application id "com.mitchellh.ghostty" to focus (first terminal whose tty is "/dev/ttys016")`, and says with `clicked` how that went. macOS asks the owner once, at the first such click, whether the app may control Ghostty. Without a device, or if the script fails, the app opens Ghostty (`open -b com.mitchellh.ghostty`), which leaves its windows in their order. `PH_NOTIFY_HELPER` names another program, and with `PH_NOTIFY_DRY=FILE` the app writes its arguments to `FILE`, one line each, separated by tabs, the script in the same way, and asks nothing of macOS or Ghostty (`PH_NOTIFY_REFUSED=1` is then a refusal). The runner sets the first two.

## 12. Automations

`ph auto` declares agents and commands that the daemon starts by itself. In `auto/`, next to the `{state}` file:

| File | What it is |
|---|---|
| `<name>.conf` | One automation, or a link to its file somewhere else. A name has small letters, digits, `-` and `_`, a letter first, 40 at most, and does not look like `p7`. |
| `state.json` | By name: `paused`, `seen` (seconds since 1970: every time up to it is dealt with) and `when` (the schedule that `seen` is about). |
| `runs.jsonl` | One line for each run, missed time and skipped time, in the order they began. |
| `runs/<run_id>/` | `prompt`, `log` (the pane's text with its history), `outcome` if the run wrote one, and `run.json`: its line, with `asked` (the prompt or command) and `resume` (its agent session). `run_id` is `<name>-<YYYYMMDD>-<HHMM>`, with `-2` and so on for more in one minute. |

**The view** (`C-a a`) is a list in the overview's popup. It shows what `ph auto --json` and `ph auto log NAME --json` say and the end of a run's log, and its keys do what the commands do: `r` run, `p` pause or resume, `d` or `x` and then `y` rm, `n` and `e` the box of `ph auto add` and `ph auto edit NAME` in a popup. `j`, `k`, the arrows and the wheel move, `/` begins a filter that Enter keeps and Escape takes away, Enter lists the runs of the selected one (the last 200) and then goes to the pane of a run or opens its log in a popup, `o` resumes the session of a run, a click selects and a second one is Enter, Escape leads back and closes. An `auto` request with `"show": true` opens it on the automation that was added or changed.

**The file.** Lines of `key = value`. A line that begins with a blank goes on with the value above, `#` begins a comment, and a key that is not in this list is an error.

| Key | Value |
|---|---|
| `when` | `hourly`, `daily HH:MM`, `weekly DAY HH:MM`, or `minute hour day month weekday` as in cron, with `*`, lists, ranges, steps and the names of days. Local time. One that never comes is an error. |
| `prompt` or `cmd` | What the agent is asked, or a line for the owner's shell, at most 900 bytes. One of the two. |
| `agent` | `claude` (without it), `codex` or `copilot`. |
| `model` | Given to the agent as `--model`. A name without a digit in it is an error. |
| `folder` | Where it runs, seen from the file; without it the folder of the file. `ph auto add` always writes it. |
| `skip-if` | Run first by `/bin/sh -c` in the folder. Exit 0: the run is over, with `nothing-to-do`. Anything else, or 60 s: the run goes on. |
| `timeout` | `90s`, `30m`, `2h`. The run is ended and its pane closed. The time that the Mac sleeps does not count. |
| `resume` | `yes` (without it) or `no`: whether a run that was cut off is started again. |

**When it runs.** The daemon looks when it starts, after each `auto` request that changes something, and at each full minute, if there is an automation. For each that is not paused it takes the times after `seen` up to now (the last 1,000), writes `seen`, and then: each time more than 120 s ago is a line `missed`; if a run of it goes on, a time that is not is a line `skipped`; else one run begins, with the last of the times as `scheduled_at`. If `seen` cannot be written nothing starts. A `when` that is not the one in `state.json` sets `seen` to now. One whose file cannot be read is due by the `when` it had, and that is a line `failed`.

**The pane** of a run is opened as `split` in a tab called `auto`, or in a new one, without moving the focus. It runs the default program, with the agent's command line or `cmd` typed into it, and `; exit`. Its name is that of the automation, with `_` if there is such a pane. Its environment has `PH_RUN_ID`, `PH_AUTO_NAME` and `PH_RUN_DIR`, as that of `skip-if`. A pane of an earlier run that is over is closed for it, unless it has the focus, its agent works or asks, or it is in another tab.

**A run is over** when its agent is `done` or in `error` for 2 s with nothing behind it; when its program ended (a pane that ended with 0 is closed, any other stays in `error`); for an agent that reports no state, when `outcome` is there; at its `timeout`; when its pane is closed; and with `kill-server`. A run that is in the ledger without an outcome when a daemon starts was cut off: it becomes `interrupted`, and unless it was itself such a second try that nobody has continued since, is paused, or has `resume = no`, a new run with `resumed_from` begins, by the agent's resume command with a prompt to go on if its session has a transcript.

**A line of `runs.jsonl`**, and each of `ph auto log NAME --json`. Times are seconds since 1970.

| Key | Meaning |
|---|---|
| `run_id` | Empty for a time that was missed or skipped, and so are the keys that need a run. |
| `name`, `agent`, `model`, `folder` | As declared when it ran. `agent` is empty for a command. |
| `trigger` | `clock` or `manual`. There may be more. |
| `scheduled_at` | The time it was due, null for `manual`. |
| `start`, `end` | `end` is null while it goes on. |
| `exit` | The exit code, null if an agent's turn ended it or a signal. |
| `outcome` | Empty while it goes on. `ok`, `nothing-to-do`, `failed`, `blocked-on-owner`, `interrupted`, `missed`, `skipped`. |
| `reason` | Why, in words, or what the run said. |
| `session` | The agent's session, as soon as ph has found it. |
| `log`, `report` | Paths. `report` is a file that `outcome` named. |
| `counters` | The JSON that `outcome` had, else null. |
| `resumed_from` | The `run_id` of the run that was cut off, else empty. |
| `trail` | Only if it was continued or dismissed: what happened before the end above, as `at`, `what` and `why`. Each time that is the end it had come to (`what` is an outcome, `why` its reason), then `continued` (`why` is the answer, or `in its pane`) or `dismissed`. |

**Unfinished** is a run with the outcome `failed`, `interrupted` or `blocked-on-owner`, that no other names in `resumed_from` and that is not dismissed. Neither a later run nor a restart changes that. The runs of an automation that is removed are not looked at. `runs` in the snapshot has one entry for each automation with such runs: `name`, `run_id`, `needs` (the words), `since` (when it ended) of the latest, how many `runs` there are, and the `pane` its agent is still in with that pane's `state`, both empty if there is none. Each is one in the count of who needs him in the status line (not while its pane shows `error`, which is counted as that), a row of `ph waiting` in place of the one of its pane, and an event that stands for a `wait` with `any` and no `since`. The sidebar counts such an automation as late, unless it is paused or runs. `C-a n` goes to panes only. One that was cut off and is not started again is also told with a notification.

**`continue`** takes the latest of them. `prompt` and `log` in its folder become `prompt-1` and `log-1` (then `-2`), its line has no `end` and no `outcome` again, and a pane is opened as for any run, in place of the one it was in, with the agent's resume command and as prompt the answer, or without one a line to go on, and a line about `outcome`. That file is left as it is: what a run said of itself holds until it says something else, so a turn that only talks does not settle it. The time limit begins anew. It is an error, and changes nothing, while a run of it goes on, for a command, for a session without a transcript, and while the conversation is open in a pane that works, asks, or is not one of this automation. When the agent of such a run begins to work because somebody wrote in its pane, that is the run continued too, without a time limit. **`dismiss`** ends the matter for all of them and starts nothing. A pane of theirs whose program has ended is closed.


**Each of `ph auto --json`** has `name`, `when`, `says` and `preview` (in words, the second with the next time), `next` (null while paused), `paused`, `error` (why it cannot run, else empty), `agent`, `model`, `folder`, `prompt`, `cmd`, `skip_if`, `timeout` (seconds or null), `resume`, `file` and `registered` (whether that is somewhere else), `last` and `running` (a line of `runs.jsonl`, or null), `overdue` (`last` is `failed`, `interrupted`, `missed` or `skipped`, and not dismissed), `unfinished` (those runs, the latest last), and `pane` with its `state` (of the run that goes on, or that was the last).

## 13. Feeds

A program that stays connected and shows something in ph: `{"op":"feed","name":"shop"}` replies ok, or an error if one of that name is connected; but the one that ph started last (below) takes its place. Then every `J` frame from it is one of the requests below, read one after another, so one that floods waits like a pane's program. A `J` frame comes back only for one that is wrong. What it shows is not saved and goes with the connection. One without a `name` only listens, and there may be any number of them. All of them hear what happens (below). One that has not read 8 MB is dropped. `ph feed [NAME]` does this with a line of its input and output for each frame, and ends when its input does, but for one without a name that has said nothing; `docs/plugins.md` is the page for authors.

| op | Does |
|---|---|
| `entry` | An entry in the sidebar, after ph's own at the top, with the feed's name and at its right `text`, at most 12 characters. Enter opens the view of the plugin of that name. In `side_at` it is `entry NAME`. |
| `status` | `text`, at most 60 characters, at the left of the status line after the feed's name, whenever ph has nothing to say there. Empty takes it away. Several stand in the order of their names, and what does not fit in the window is left out whole. |
| `row` | Something that runs without a pane, listed as an agent's pane is. `pane` = its key and the pane's name, at most 60 characters, and not `phantom`, `p` and a number, or one that begins with `-` or `+`, which mean something to ph; `state` = `working`, `blocked`, `done`, `idle`, `error`, `unknown`, or `closed`, which takes away one that is not open. `argv` = the command that opens it, with `cwd` and `env` as for `newtab`: these count when it is new. Said anew each time: `name` (what it is called, else its key), `kind` and `text` (its question or what it does), `parent` (the pane or row that started it; a row may also come later, or again), `children` (`[{"id":"a","name":"reader","state":"working","question":""}]`: with one `blocked` the row is too, as in section 6). An error, which begins with the key, if that is another pane's, if `cwd` is no folder, and past 100 rows that are not open. |

**A row is a pane** in no tab, in which a small shell waits. So whatever holds for an agent's pane holds for it: `next-needy`, `wait`, notifications, the counts of the status line, the sidebar (`not open`). `send`, `key` and `tell` to it are refused, since a question can only be answered where it is seen, and so is what is about places (`split`, `zoom`, `resize-pane`, `swap-pane`, `move-pane`), and a window of its own (`ui`). To `focus` it, however he does that, opens it: it gets a tab of its own with its name, and its command begins. It stays the feed's row then, but `closed` does not close it, and once its program reports a state itself (section 6) that counts and not the feed's. When the feed is gone, its rows are `unknown`, with `shop is gone` as the message, and have no children. When a feed of that name connects, those that are not open go away, since it says again what there is, and it has an open one back by its key.

**What happens** comes as `E` frames of JSON, never output: `{"event":"state","pane":"p4","parent":"","state":"blocked","kind":"permission","message":"run make?","tab":2,"program":"claude","folder":"/path","since":1798247540}`. The names mean what they mean in `ph ls --json`; `since` is when it came into that state, in seconds since 1970.

| `event` | When |
|---|---|
| `opened` | A pane or a row is there. At the start one for each that there is. |
| `state` | Its state, kind, message, tab, parent or the name that it gives itself is another one now. States that follow each other at once are told as the last of them. The program of a pane that is no agent can change without an event. |
| `focus` | Another pane is in front, or has another folder. |
| `closed` | It is gone. Only `pane`. |
| `run` | A run of `ph auto` is over: `name`, `pane`, `run_id`, `outcome`. |
| `waiting` | Who waits for him is another list now, also in its order or its words. `rows` = the whole of it, as `waiting` in the reply to `state`, the newest first. At the start once, also when it is empty. |

**ph starts a feed** for each plugin whose `plugin.conf` has `feed = COMMAND`, when the daemon starts: in the plugin's folder, in a process group of its own, with `PH_PLUGIN`, `PH_BIN`, `PH_DIR` and `PH_SOCK`, no input, and its output for errors in the log. The command connects by `ph feed NAME`. If it ends, the rest of its group is ended too, and its entry says `ended`. 60 seconds later it is started once more, unless a feed of that name is connected by then; `again` is true in the reply to `plugins` until that. After a second end it stays ended until `ph plugins restart NAME`, which gives it that one more start again. The log then has what both said. A small shell waits beside each with an input that only the daemon holds. When that closes, however the daemon ended, the group gets SIGHUP and a second later SIGKILL.

