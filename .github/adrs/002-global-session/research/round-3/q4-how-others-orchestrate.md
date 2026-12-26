# Question 4: how do other tools orchestrate a lead and its workers?



## What the documentation says


### 1. Claude Code's subagents

[Documentation](https://code.claude.com/docs/en/sub-agents).

- **Handing out.** The model calls one tool, Agent, with a written brief. The worker starts with an empty context and sees only that brief, except a "fork", which starts with a copy of the conversation. A role (tools, model, instructions) can be a Markdown file.
- **Reporting.** From a normal session a worker runs in the background by default. Its last message comes back as a notice in a later turn, marked as an automated event and not as the person's words. In `claude -p` the model may choose to wait.
- **Stuck or waiting.** A permission question of a worker appears in the main session with the worker's name. A worker that dies on an API error is reported as failed with its last output. A turn limit (`maxTurns`) marks the answer as partial. The page describes no watch for a worker that is merely slow or going in circles.
- **Idle.** A finished worker costs nothing. It can be woken with a message and keeps its context.
- **Restart.** Each worker's record is a file beside the session's own. Resume the session and a worker can be continued by name or by id. A worker does not run on by itself without its parent's process.
- **Limits in the program.** 3 levels deep, 64 at once (32 on small machines), fewer tools in the background. All are settings.
- **Looking in.** A row under the prompt; Enter opens the record, typing there steers the worker.
- **State.** The main model's context plus one record file per worker. The program sends an event at the end. Nobody polls.

### 2. Claude Code's agent teams

[Documentation](https://code.claude.com/docs/en/agent-teams). Experimental. The switch is `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`.

- **Handing out.** The same Agent tool with a name, plus a shared list of tasks with dependencies. A member may take the next free task by itself.
- **Reporting.** Members write to each other and to the lead by name. When a member stops, the lead gets an "idle" notice by itself, now with the member's final answer in it. That is newer than the 13% finding we hold ([#47930](https://github.com/anthropics/claude-code/issues/47930)).
- **Stuck or waiting.** Permission questions of members appear in the lead's screen. The page itself lists the weak points: members forget to mark a task as done, which blocks others, and the lead sometimes declares the work finished too early.
- **Idle.** An idle member stays running and can be addressed. It asks the model nothing, but each idle notice wakes the lead. Its cache holds for 5 minutes by default, so waking it later is a full read again.
- **Restart.** Members inside the lead's process stop when it exits and are not brought back by a resume. Members in tmux panes may be left behind and must be ended by hand. The lead cannot be changed. No teams inside teams.
- **State.** Plain files: one mailbox file per member and one team file under `~/.claude/teams/`, tasks under `~/.claude/tasks/`. A message counts as sent when the file was written. The team folder is deleted on a normal exit.
- **Checks.** Hooks can refuse that a member goes idle or that a task is marked done, and send it back with a reason.
- **Panes.** Members open in their own panes in tmux or iTerm2 only.

### 3. Codex

[Documentation](https://learn.chatgpt.com/docs/agent-configuration/subagents) and our run of yesterday with a scripted model (topic 72 of the inventory).

- **Handing out.** The model starts "agent threads", only when the person, an `AGENTS.md` or a skill asks for it. 3 built-in roles (default, worker, explorer); own roles are TOML files.
- **Reporting.** "Codex waits until all requested results are available, then returns a consolidated response." The final message of each child goes to the parent.
- **Stuck or waiting.** In the terminal, a child's approval question comes up over the main thread with the child's name; `o` opens that thread. In a run without a screen, an action that needs a yes fails and the error goes to the parent. Yesterday's run showed that a program that asks only about the parent sees "idle" while its child waits.
- **Idle.** A finished thread asks the model nothing. Open threads count against a limit, and the parent is expected to close them.
- **Restart.** Threads live in a server process and are all still listed after it was killed, but a running child did not go on (seen yesterday).
- **State.** One record file per thread, with the id of its parent.
- **Looking in.** `/subagents` switches between threads. Steering is by asking the parent, or directly in the thread.

### 4. Hermes

[Delegation](https://hermesagent.com/docs/user-guide/features/delegation), [kanban](https://hermesagent.com/docs/user-guide/features/kanban). It has 2 systems: helpers of one conversation, and a board for work that outlives it.

- **Handing out.** `delegate_task` with a goal and context, up to 10 at once, 1 level deep by default. Or a card on the board, given to a named agent.
- **Reporting.** The parent gets a handle at once and ends its turn; results come back as a new message, by default one message when the whole batch is done. "Finish what does not depend on the children, then end your turn rather than polling."
- **A receipt beside the report.** The program itself notes which test commands the worker ran, with exit code, whether files changed after that, and which files. The parent is told to trust the receipt and not the prose. A command such as `pytest | tail` counts as unverified, because the exit code is not that of the tests.
- **Stuck or waiting.** The program watches progress and not the clock: no progress for 450 seconds, or 1,200 inside a tool, and the worker is interrupted; if it does not return, the parent is told `stalled`. A helper cannot ask a question at all. On the board a worker can: it calls "block" with a reason, and a person or the parent unblocks it with a comment.
- **Loops are cut.** After 3 failed results in a row with nobody watching, a further failure is written down but no longer wakes the parent. A card blocked twice for the same cause goes to triage and not back to work.
- **Restart.** Finished results are stored in SQLite before they are delivered, so they survive. A helper that was running is marked `unknown`, "because Hermes cannot prove whether its side effects happened". It can be continued by hand for 48 hours; doing that by itself is a setting, off by default.
- **The board is a reconciler.** Every 60 seconds a loop compares the table with the processes: it takes back the cards of dead workers, ends workers that outlived their card, and starts the next.
- **Looking in.** A list of helpers with their live record, a text file that `tail -f` can follow; steer or stop one.

### 5. OpenClaw

[Subagents](https://github.com/openclaw/openclaw/blob/main/docs/tools/subagents.md), [recovery](https://github.com/openclaw/openclaw/blob/main/docs/tools/subagents/operations.md), [announce](https://github.com/openclaw/openclaw/blob/main/docs/tools/subagents/announce.md), [session tools](https://github.com/openclaw/openclaw/blob/main/docs/concepts/session-tool.md).

- **Handing out.** `sessions_spawn` returns at once with an id. Hidden helpers by default; with `visible: true` it makes an ordinary session that the person can open and steer. That is the same choice the owner has between a subagent and a pane.
- **Reporting.** The parent calls `sessions_yield`, which ends its turn. Each finished child wakes it, and the wake names the siblings that still work. The result says how the run ended (`ok`, `error`, `timeout`), taken from the program "and not inferred from the model's text".
- **Stuck or waiting.** A paused child is reported as `waiting for instructions`. A run that never reports an end stops counting as active after 2 hours. The page names no watch on progress.
- **Idle.** A helper is a record and not a process. It is archived after a time.
- **Stopping the parent** stops its hidden helpers and not its visible children.
- **Late truth.** If a child finishes after the parent was told that it failed, the parent gets one correction.
- **Limits in the program.** 5 children per session, 8 at once, 5 levels.

### 6. `claude --bg` and `claude attach`


- `claude --bg "task"` starts a session under a supervisor and prints a short id. `claude attach`, `logs`, `stop` and `respawn` take the id.
- **A supported way to ask for state exists now:** `claude agents --json --all` gives each session's `state` (`working`, `blocked`, `done`, `failed`, `stopped`) and, for a waiting one, `waitingFor`, such as `permission prompt` or `input needed`. The page names "another Claude session that supervises background work" as a user of it, and says to poll.
- **Idle:** after an hour with nobody attached the supervisor may end the process. The conversation stays, and attach or a reply brings it back.
- **Restart of the Mac:** a running session is shown as failed, and attach restarts it from its record within 48 hours. If only the supervisor dies, sessions stop unless a new one connects within about a minute.
- A background session moves itself into a git worktree of its own under `.claude/worktrees/` before it edits, unless it already stands in one. A setting turns this off.

### 7. Messages between ordinary Claude sessions

[Documentation](https://code.claude.com/docs/en/cross-session-messaging). Read only. Not one of the five, but it matters most for a session that leads other sessions, since every ordinary session has it.

- One session can write to another by name. An idle receiver starts a turn, a busy one reads it between two tool calls.
- **"Tell me when it is idle"** is one request. It costs the watched session nothing, sends one notice when its turn ends, with a one-line status, and lapses after 12 hours.
- A message can never stand in for the person's yes, and the receiver's own permission questions still appear.
- Two sessions that answer each other slowly can go on for thousands of messages. Only fast loops are cut.
