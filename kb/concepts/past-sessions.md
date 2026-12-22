# Past sessions

What agents keep of a session, and what it takes to find and resume one. Last read: 2026-12-22, transcripts written by Claude Code up to 2.1.355 and Codex up to 0.177.

## Where they are

- **Claude Code:** `<CLAUDE_CONFIG_DIR or ~/.claude>/projects/<folder>/<id>.jsonl`. `<folder>` is the working folder with everything but letters and digits replaced by `-`. Subagents are in `<id>/subagents/` beside it. `sessions/<pid>.json` names the session of each running process; one that was killed leaves its file behind. `[run]`
- **Codex:** `<CODEX_HOME or ~/.codex>/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl`. Names the owner gave are in `session_index.jsonl`. A table of threads is in a SQLite file whose name and columns change between versions. `[run]`

Neither format is documented for others to read, so skip every line that does not parse. `[study]`

## What is in a transcript

- **Files only grow,** so an index can go on reading where it stopped. The last line may be half written. `[run]`
- **Not every user message was typed.** Claude Code: leave out those with `isMeta`, `isSidechain`, `isCompactSummary` or `toolUseResult`, and texts wrapped in a tag, such as `<task-notification>`. A slash command is `<command-name>` and `<command-args>`. What was typed while the agent worked is not a user message but an `attachment` of type `queued_command` with `commandMode` `prompt`. Codex puts `# AGENTS.md`, `<environment_context>` and similar in user messages. `[run]`
- **Who started it:** `entrypoint` is `cli` for a person and `sdk-cli` or `sdk-ts` for a script; Codex has `source`, `cli` or `vscode` against `exec` or an object for a subagent. `[run]`
- **A profile is not recorded.** Nothing in a transcript says with which settings the agent was started, unless each profile has a folder of its own. `[run]`
- **One id can have several files,** left by a move or a copy. Key by path, and show the one that went on last. `[run]`

## Resuming

- `claude --resume <id>` works from any folder. `codex resume <id>` too, but it goes on in the old folder, even if that is gone, unless told `-C <folder>`. `[study]`
- Two processes on one transcript lose messages. `[study]`

## What phactory does

`src/index.rs` and [adrs/agents.md](../../adrs/agents.md): one plain file of lines, updated from where each transcript was last read, searched whole.
