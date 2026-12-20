# Spike: finding, pruning and promoting agent sessions

**Summary.** All three hypotheses held, with two caveats worth designing around.

- **The harnesses already store most of what a record needs.** Claude Code writes its own title (`ai-title`, `custom-title`), the last prompt, PR links and the git branch into the transcript; Codex keeps a full `threads` table in `~/.codex/state_5.sqlite`; Copilot keeps a `workspace.yaml` per session. No LLM is needed for a good record.
- **Promoting (H3) held for both harnesses.** Claude Code has the primitive built in: `/cd <path>` in a live session moves its transcript to the new project's storage (measured). For a session that is not running, moving the `.jsonl` file into the new project's folder is enough. `claude --resume <id>` finds a session from any folder. Codex finds a session by id from anywhere, but resumes in the **old** folder unless given `-C <new folder>`, which also updates its stored folder.
- **Two traps for the multiplexer.** `/cd` typed while Claude is busy is queued as a chat message, not run as a command, so the tool must wait for idle. And moving a folder from under a live session breaks its shell until `/cd` runs (Claude falls back to an empty placeholder folder).

## What was run


```sh
python3 sx.py build                 # full or incremental build
python3 sx.py find tmux p:myproj since:30d
python3 sx.py stats
python3 sx.py prune throwaway 25    # dry run, prints a sample
python3 bench.py                    # FTS vs ripgrep on tmp/queries.txt
```





### Fields available for a session record, without an LLM

| Field | Claude Code | Codex | Copilot |
|---|---|---|---|
| id | file name | `threads.id` | folder name |
| folder | `cwd` on each record (last one, or the one matching the storage folder) | `threads.cwd` | `workspace.yaml cwd` |
| start, end | first and last `timestamp` | timestamps in the rollout | `created_at`, `updated_at` |
| prompts (turns) | user records that are not meta, tool results or command echoes | user `message` items, minus injected context | `user.message` events |
| first prompt | yes | yes, also `threads.first_user_message` | yes |
| last prompt | `last-prompt` record | last user message | last `user.message` |
| headless or child | `entrypoint` (`cli` vs `sdk-cli`), subagents in a side folder | `source` (`exec`, subagent JSON with parent id) | `client_name` (ambiguous) |
| resumed | not recorded directly; used "sittings" (gaps over 1 hour between messages) as a proxy | same proxy | same proxy |


## H1: finding












### Did it hold


## H2: pruning





|---|---|---|---|





### Did it hold


## H3: promoting a throwaway session

Five test sessions (four Claude, one Codex), created by this spike in the worktree's `./tmp/h3`, each told a codeword on its first prompt. Continuity was checked by asking for the codeword after each step. Claude used `--model haiku`; all cheap one-line prompts.

### Claude Code (2.1.353), measured

| Test | Result |
|---|---|
| (a) Move the folder, then `claude -p --resume <id>` from the new folder | Works; codeword recalled. Transcript stays in the old encoded folder; new records carry the new `cwd`. |
| (b) Delete the folder, resume from an unrelated folder | Works; codeword recalled, `pwd` reports the new folder. |
| (c1) `/cd <new folder>` in a live interactive session (own tmux server) | Works. "Moved to ..." is printed, the transcript file moves to the new folder's encoded storage, a `{"type":"relocated","relocatedCwd": ...}` record is appended, the old storage folder is left empty. Codeword recalled; `pwd` is the new folder. |
| (c2) Session not running: move its `.jsonl` into the new folder's encoded storage, no edits to its content | Works: `claude -c` (continue the latest session in this folder) in the new folder picked it up and recalled the codeword. |
| (c3) Move the folder from under a live session, then `/cd` | `/cd` typed while the agent was busy was queued as a chat message, not run as a command. While the folder was missing, the session's shell fell back to a placeholder folder under the home directory. Sent again when idle, `/cd` worked and relocated the transcript. |


**Recipe: promote a Claude session to project X.**
1. Live session: wait until it is idle (`status` in `~/.claude/sessions/<pid>.json`), move the throwaway folder's files to X if they matter, then type `/cd X`. One command, and Claude Code does the bookkeeping.
2. Not running: `mv ~/.claude/projects/<encoded old>/<id>.jsonl ~/.claude/projects/<encoded X>/` (and the `<id>/` side folder with subagents and tool results, if present; not tested). Then `claude --resume <id>` from X.
3. Or simply resume by id from X and run `/cd X`, which is recipe 1.

**What is lost.** Nothing in the conversation. Files the session wrote in the throwaway folder are lost unless moved too, since `/cd` moves the session, not the files. Absolute paths in the history still point at the old folder, so the agent may refer to files that are gone. The old folder's project settings, local MCP servers and `CLAUDE.md` stop applying and the new folder's take over (from the docs). If the throwaway folder was in `/private/tmp`, macOS may clear it, but the transcript lives in `~/.claude` and survives.

### Codex (0.177.3), measured

| Test | Result |
|---|---|
| `codex exec resume <id>` from a moved folder | Finds the session by id from anywhere (sessions are stored by date). But it resumes in the **old** folder: `workdir` in the output and the agent's own answer was the throwaway path, which no longer existed. |
| Same, with `-C <new folder>` | Works: `pwd` is the new folder, codeword recalled, and `threads.cwd` in `state_5.sqlite` is updated to the new folder, so the folder-filtered `codex resume` picker will list it there. |

**Recipe: promote a Codex session to project X.** Move the files, then `codex resume <id> -C X` (interactive) or `codex exec resume <id> -C X`. **What is lost:** the same file and path caveats as Claude. The trap is resuming without `-C`, which silently points the agent at a folder that may not exist.

### Did it hold

Yes. Both harnesses can promote a session with one command and no file surgery. The multiplexer's "keep this" action can be: name it (Claude `/rename` or a `custom-title`, Codex thread name), pick a project, move the files, then type `/cd X` into the idle Claude pane or relaunch Codex with `resume <id> -C X`.

## What this means for the design

- **Freshness by rescan.** Stat all session files when the finder opens and once a minute; re-parse what changed. No watcher, no hooks needed for the index. Live status comes from `~/.claude/sessions/*.json` at query time.
- **Hide noise, do not delete it.** Default search to interactive, top-level sessions; one toggle shows headless and child runs. Offer pruning as an explicit command that shows a dry run first, with the "throwaway" rule as the default, and never runs automatically.
- **The project is where the transcript is filed.** Use the folder Claude files the session under (which `/cd` changes) as the session's project, not the first `cwd` seen; a session resumed casually from another folder should not change projects.
- **Promotion is `/cd` plus waiting for idle.** The multiplexer owns the pane, so it can wait for the session to be idle and type `/cd X`. For Codex it relaunches with `-C X`. Never move a folder from under a busy session.

## Not done / could not verify

- Files edited by Codex and Copilot sessions are not extracted, so the pruning rules are weaker for them. Copilot's `github/cli` entry point does not distinguish headless from interactive.
- "Resumed" is a proxy (gaps of more than an hour), not a recorded fact.
- The interactive `claude --resume` picker and `codex resume` picker were not driven; their folder filtering is read from the docs and help text, and inferred from `claude -c` and `threads.cwd`.
- Moving a Claude session's side folder (`<id>/subagents`, tool results) with the transcript was not tested.
- Live detection for Codex and Copilot was not attempted.
- A file watcher and tantivy were not tried, for the reasons above.
