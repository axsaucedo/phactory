# Agents and control



## Status comes from the agent's own OSC 7501 report


Why: the agent's own report is the only source that is exact and needs nothing installed; a prompt mark is the cheap proof that it has exited.

## A turn that has ended is his turn, whatever runs behind it





Not covered: a turn he breaks off with Escape while something runs behind it shows `working`, since `Stop` does not run then; he is at the pane.

## One state per pane, and what the owner sees of it


Why: "nothing to report" and "idle" mean different things to someone deciding where to look, and a shell is not a problem to flag.

## Next-needs-me picks the pane waiting longest








## Notifications begin as a log



## One notification per event, also with a hook of his own



## An app of our own shows the notifications, once per notification

macOS takes notifications only from an app bundle with an identifier. `helper/` is a small Rust program, a crate of its own with its own lock file, that `make helper` wraps into φactory.app (`dev.phiactory.notify`). It decides nothing. The daemon runs it once for each notification to show or take away, from one thread, so that they stay in order and the core never waits. When a notification is clicked macOS starts the app again; it sends `focus` to the socket whose path the notification carries, then has Ghostty raise the window (below). A notification is named after its pane, so the next one of that pane takes its place.


It uses `objc2`, `block2`, `objc2-foundation` and `objc2-user-notifications`: one family of bindings made from Apple's headers, with only the needed features built.



**No answering from a notification.** A button "Allow" or a text field could send keys to the pane. It is not built: a notification shows a part of the question, the pane may show another by the time he clicks, and nothing types into an agent's permission prompt unless he does it there.

Why once per notification and not one process with a pipe: nothing has to be kept alive, and a click works whether or not the daemon was restarted in between. Showing one takes 30 ms. Why not `terminal-notifier`: he wants notifications with our own name, icon and entry in the settings.

**Not built: reaching him away from the desk.** The one place for it is in `Notify::send`, marked by a comment, where a decision has become a title and a text: another program would be run with the same words. It would need a rule for "away" (his keyboard idle, or the screen locked), which focus events do not tell, a service with its secret in a file of his, and a setting. For Claude Code its own push to the phone exists already.

## A known agent is a process name in the pane's foreground job

`Core::fg_agent` lists the whole foreground process group on the pane's pty (`pty::foreground`, `proc::group`) and looks for a process named `claude`, `claude.exe`, `codex` or `copilot` (`agents::kind`). The program shown for the pane is that agent's name if one is found, else the job leader's.

Why: the owner starts agents through shell functions and wrappers, so the leader of the job is often not the agent; macOS names a process after the binary, not the command typed.

## The daemon finds each agent's session from the agent's own files


Why: the owner starts agents by hand, with his own profiles, and the session must be found without changing how he starts them; a polling timer would keep an idle daemon awake.

## Agents come back by typing their resume command into a shell



Why: typing the command into the owner's own shell resumes the agent through his functions and profiles, exactly as if he had typed it.

## Past sessions are indexed in one plain file




Why: the spike's SQLite with full-text search answers in 5 ms, but at this size nobody can feel the difference, and it costs a dependency, a schema and a binary file. A file of lines can be read by anyone, written whole and renamed, and deleted without harm. If there are ever 50,000 sessions or answers are to be searched too, SQLite is the next step, and only `index.rs` changes.

## Sessions that agents ran by themselves are hidden



## A project is derived, never listed

A folder's project is the repository it is in; a worktree belongs to the repository it was made from, also after the worktree is gone. Without a repository it is the folder itself. `ph find --projects` lists the repositories that sessions and panes were in, and other folders where the owner talked to an agent himself. Folders that are gone and the system's temporary folders are not on it.

Why: his own picker already derived its list, and a list to maintain is one more thing to forget.

## Opening a session goes to it, or resumes it once

`ph open` focuses the pane the session runs in. If it runs nowhere, it opens a shell in the session's folder and types the resume command, as a restore does. That is the command recorded when ph saw it run. For a session ph never saw there is no command line to match, so it is the first `*` rule of `resume.conf`, or the rule that names the agent folder the session is in, or the default with that folder set (`agents::resume_unseen`). A session that Claude Code says is open in another terminal is refused. An `id` with anything but letters, digits, `-` and `_` is refused, because it is typed into a shell. A request from a pane never takes the owner's focus, as for `ph new`.

Why: two agents on one transcript lose messages, and there is one set of rules for how he resumes agents.

## The palette is fzf over the `ph` commands

`ph finder` runs fzf with `ph find` as its list, `ph show` as its preview, and `ph open`'s code for what is picked. `C-a f` gives it a popup (`Core::toggle_popup`, `client.md`), so that no program is resized. The first character typed says what it lists (`find::palette`):

| First | Lists | Enter |
|---|---|---|
| nothing | the panes, those that wait first and the one in front last, then past sessions | goes there, or resumes in a new tab |
| `@` | the same, agents only | the same |
| `/` | the files under the folder of the pane in front: what git would take, or without a repository all but hidden ones | opens it in `$VISUAL` or `$EDITOR` in a new tab; `C-o` types its name into the pane in front |
| `>` | commands on the pane in front | does it |
| `?` | every key; `C-a ?` opens the palette on it | does it, if a key alone does something |


**A command is a key, pressed.** `rows::KEYS` is the one list of ph's keys. `>` shows those of its rows that are about a pane, `?` all, and a pick sends the key to the daemon (`press`, `Core::press`), which does what the key does. So a label and what it runs cannot drift, and there is no second set of commands. Several keys in one row, and keys of a place that must be open first, are only to read.

**Over a quick prompt's agent** the palette is about that agent, and closing it leads back (`Popup::under`).

**The line under the cursor may be old.** Sessions are searched by us at every letter, so the list follows what he types by some 50 ms, and an Enter in that time would run a line he did not ask for. fzf says what was typed (`--print-query`), and if the line is not among what that finds, the first that is counts.

Sessions are searched in all the prompts, the few projects by fzf, which forgives a letter left out, and files by `fzf --filter`.



**Where the name is,** seen with the real agents on 2026-12-23. All three write it at once, so `Core::learn` has it a second after the agent said so, and the lists are drawn again:

| Agent | Where |
|---|---|
| Claude Code 2.1.357 | `sessions/<pid>.json`: `name`, his if `nameSource` is `user`; it is there again after `--resume`. Also a `custom-title` line in the transcript |
| Codex 0.180.0 | a line in `session_index.jsonl` with the session's id |
| Copilot 1.0.130 | `session-state/<id>/workspace.yaml`: `name`, his if `user_named` is `true` |

The terminal's title has the name too, but each adds something else to it, and any program can set it.

**One small parser** for what is typed (`Filter::new`): words, all of which must be there, an `@` before them for agents only, and after that also `project=<part of a path>` and `harness=<agent>`, or `tool=`.

## A quick prompt runs in the popup, and he takes it out






## Temporary is a property of the pane, and a note on its session


A temporary pane marks the first session seen in it and those that the same process goes on with. One he resumes himself in its shell is not marked.

Why a file of its own: the index can be deleted and is made again from the transcripts, and these things are in no transcript.

## Closing a temporary pane discards it, and a day later it is deleted

However it goes, by a key, a click outside the popup, `ph close` or its program ending, `Core::discard` notes its sessions as discarded and, when its programs have ended, `temp::hold` renames its folder and what the agents kept of its sessions (`agents::Session::records`) into `~/.ph/held/<key>/`. So no finder shows it, ours or the agent's own. `ph tmp restore` puts all of it back where it was and resumes the session. After `temp::HELD`, 24 hours, it is deleted. The daemon looks when it starts and every hour (`Core::drop_held`), on a thread of its own.




## Moving one to a folder leaves a link


| | Claude Code 2.1.356 | Codex 0.177.3 |
|---|---|---|
| Closed, then resumed by id in the new folder | works; asks once whether the folder is trusted. The transcript stays under the old folder's name | works, and goes on in the new folder |
| Running while its folder moves | goes on through the link. Before it writes it asks once, because the link leads outside the folder it was started in; `/cd <new folder>` moves it along | goes on |
| How ph still knows the session | by process id, nothing changes | its rollout names the old folder, so `codex_id` follows the link; without that ph lost the session |

Nothing in an agent's store is written. The new folder is in our note, and the finder and `ph open` use that.

Why a link and not only a move: a running agent and the conversation itself are full of the old path.

## One link between sessions

A session started from a pane where an agent runs remembers that agent's session as its parent: the quick prompt from the pane in front, `ph new`, `ph quick` and `ph open <folder>` from the pane they are typed in. `ph show` says it on both sides. A session that is only opened again gets none.

Why: "where did this come from" is the one question he had; a tree of kinds of relations would have to be kept up.

## A pane remembers the pane whose command opened it


Why: with agents that start agents, "who started this" is the first question about a pane he does not know, and the first an agent has when it cleans up after itself. This link is between panes. The one above is between sessions, and outlives them.

## The commands are everything the keys and the mouse do, for the owner and for agents alike




`src/main.rs` turns most commands into one request each. Those of the palette (`find`, `show`, `open`, `finder`, `project`) and of temporary work (`quick`, `tmp`, and `keep` for a session that is closed) work on the index and on files too. `ls` without `--json` is for a person and may change; `ls --json` is a stable flat list, and what agents and workflows read. `ph do SOCK JSON`, `daemon`, `screen-text` and a few more are hidden (`rows::HIDDEN`), for ph itself and the tests.

Why: one small command set that an agent and the owner share is easier to teach and to test than a tool server, which is not planned.

## Waiting is an event, and says when it is hopeless


- **It ends when nothing more can come,** with exit 1: the pane is `closed`, its agent has `quit`, or its program failed (`Core::met`). A timeout says what each pane is doing.
- **The state from before is no answer.** After `ph send` or a key from a command, an agent's state does not count until it has reported another, for at most 3 seconds (`REACTS`). An agent that was done would otherwise end the wait for its next answer at once.

Why: an agent that waits for ever, or that reads an old answer as the new one, is the most expensive mistake there is here, and a model cannot see either.

## The skill is generated, and a setup step tells every agent where it is



Not a skill folder: Codex since 0.176 lists only the name and place of a skill, not its description, and in other people's measurements a skill alone was often not opened. Not the whole text: it would be in every session, also outside ph, and out of date after an upgrade. Not a hook at the start of a session: each tool has another format, and it is one more thing to run. Not an MCP server: every one of these agents has a shell. What other tools do is in [kb/concepts/telling-agents.md](../kb/concepts/telling-agents.md).

