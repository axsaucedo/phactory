# The phantom as it is built

Written on 26 December 2026 by a worker on Claude Opus 5.6, on the branch `feat/the-global-session-looks`. The phantom is the session behind the φ. It was called the global session, and before that the lead.

## Where its state lives

All of it is in `~/.ph/phantom/`, unless the table says otherwise.

| What | Where | Who writes it | Kept |
|---|---|---|---|
| Your rules and its lessons | `rules.md` | it, and you | always |
| The main session of each project, now, next, waits for you | `tasks.md` | it, and you | always |
| Your words, each with the time, and what happened | `log.md` | ph writes your words, it adds the rest | always |
| The brief of each session it starts | `briefs/NAME.md` | it | always |
| **All that it saw and did, a line of JSON each** | `log.jsonl`, read with `ph phantom log` | ph, at the start and end of each turn | always, it is never cut |
| What it is told to be | `CLAUDE.md` | ph, anew at each start, from `src/lead.md` | |
| What it may do, and its hooks | `.claude/settings.json` | ph, anew at each start | |
| Which conversation it goes on with | `.session` | ph | delete it for a fresh talk |
| Where Claude Code records that talk | `.transcript` holds the path, under `~/.claude/projects/` | ph | |
| How far the log has read it | `.logged` | ph | delete it and the talk is logged twice |
| The state it was told last, so that nothing is said twice | `.said` | ph | |
| It was woken and does not wait again yet | `.woken` | ph | one turn |
| Which form it has: claude, wrapper or off | `~/.ph/settings.json`, key `phantom` | ph | always |
| Why it did not open | `~/.ph/phantom.log` | ph | the last try |
| What you let it approve | `~/.ph/mandate.md` | only you | always |
| Each yes | `~/.ph/mandate-ledger.md` | `ph tell --yes` | always |
| The state of all sessions | the daemon, `ph ls --json`. Each change and each `ph done` is a line in `~/.ph/log.jsonl` | ph | |
| Only the wrapper | `learned.md` and `days/` | the wrapper | always |

**Something went wrong: where to look first**

1. `ph phantom log --since 1d`: what woke it, what it ran, what was refused, what it told whom, what it told you. `ph phantom log refused` or `ph phantom log yes shop` picks.
2. `~/.ph/phantom.log`, if it did not open.
3. The file that `.transcript` names, for every result in full.
4. `~/.ph/log.jsonl` and `~/.ph/daemon.log`, for what ph itself did.

The kinds in `log.jsonl`: `started`, `he` (you typed), `woke`, `message` (from a session), `ran`, `read`, `wrote`, `told`, `yes` (with `mandate`, the line), `refused`, `failed`, `said`. Each has `t` in UTC and `talk`, the id of the conversation.

