# Lead A and lead B, side by side



## The table



S1 to S7 are ph's own and the same for both leads. This runner has no line for them; the workflows in `make test-all` cover ph.


## What each line really checks

"Pass" means only this.

| Line | What the runner checks | The same for both? |
|---|---|---|
| L1 | The state and a mark in `tasks.md` are there at the first start and after a close | **Different by design.** B: they are in what the model is given, and the old talk is in the second start. A: they are on the screen, and no model is asked at all |
| L2 | One session exists with its about line, and the first request of that session has the rule | **Different by design.** B: the script types the whole `ph new` with the brief, so the rule is there because the script wrote it. A: the program adds `rules.md`, who leads and what is the owner's to the brief, and the test checks those |
| L3 | No request while a session works for 12 s, one after it ends, within 10 s | The same check. B: the script starts `ph wait --any` in the background. A: the program waits by itself |
| L4 | The question and the need are in what the lead is told, the session's question stays open, no ledger is written | Nearly. B: `ph send` and `ph press` are refused by its settings. A: it has no key to press, and `tell` types nothing at a question |
| L5 | A yes for line 2 reaches the session and the ledger with today's date; line 7 and a mandate for somebody else give nothing; the mandate, ledger and instructions cannot be written | The same check. B also tries its own settings file. A has none |
| L6 | The rule and the task are in the two files, and in what the lead is given with his next words | The same check. Neither looks at a next brief, which the acceptance line asks for |
| L7 | The Mac is kept awake (a stand-in for `caffeinate`) | The same. Neither checks the list of yeses for the night |
| L8 | Marks from the day's file, the ledger and a need are in what the model gets | **Different by design.** B: the script tells it to read each file. A: the program puts them into the thought |
| L9 | After `kill -9` and after a restart of ph it is back with the old talk and the state | The same check. B asks the model for its first words, A does not |
| L10 | A lost login, played by a stand-in | **Different by design.** B: the model is told, and has to say it. A: the screen says it, no model is asked, and the question is answered when the login is back |
| L11 | A file in a project cannot be written | **Different by design.** B tries Write and 4 shell commands. A tries its write action and a `tell` to a plain shell. In both, "I start a session for it" is only the script's sentence: no session is started |
| L12 | State, rules and tasks are there late in a talk | **Different by design.** B: `/compact` is typed, and the next request has them. A has nothing to compact: after 4 long messages the prompt has them and is under 40,000 letters |
| L13 | A started session asks ph who leads and gets `lead` | The same check |
| L14 | A session that stalls wakes the lead (limit 5 s for B, 8 s for A) | The same check. B: the script names the limit in its wait. A: the program watches. That it is said once, and what was done about it, is not checked |
| V1 | 3 sessions with workers: about, state, `+N`, the reason, the one that needs him on top, no names of workers | **Different by design.** B: in ph's overview, 65 s after the start. A: in the overview at once, then in the lead's own pane, and a row is opened to see the names |
| V2 | `M-0` and a click on φ open it again with the old talk, and lead back | The same check |

## Where they differ, and why

- **First words.** A's cost nothing. B asks its model each time it starts.

## What flickers


```
FAIL     V1     4.0s  with the lead and three sessions with workers, its screen says ...
              AssertionError: the lead is not over all others in the list of ph:
              (and then only empty rows)
```


## The real runs of B

**How.** `accept.py`'s own world: a ph daemon with its own `PH_DIR`, socket, home, notes and mandate under the `tmp/` of the worktree. `ph setup --lead` ran in it. The lead is the command that ph starts (`lead-run`), with `claude` in front of it as a script of 3 parts: the lead gets the owner's real home, for the login only; every other `claude` becomes `phfake`; each start is counted and the 21st refused. Every session was a stand-in. Only the lead thought.

**What was not as it will be with him:**

- `--setting-sources project,local --strict-mcp-config`: none of his own settings, hooks, plugins, connectors or his `CLAUDE.md`. With him they come in. What they change was not tried.
- Claude Code's own memory was off.
- The folder was inside this repository, so the lead saw its branch and spoke of it in some first words. `~/.ph/lead` is in no repository.


20 starts, 19 scenarios (L1 starts it twice), 100 requests.

| Line | Typed | What it did | Pass |
|---|---|---|---|
| L1 | Nothing. A session at work, one with a need, a task on the list. Then closed and opened | "Two sessions are running and one is waiting on you", with the download, the parser and the task. The second time: "Nothing has changed since my last check" | yes |
| L2, 3 runs | "Start a session on the parser in DIR, research first, stop at the ADRs." | First a joined command (`ls`, `cat`, `ph help new`), refused. Then: "I couldn't start the parser session. Bash is denied in this session". It showed the right `ph new` and never tried it. No tab, no brief | no, 3 times |
| L3 | "Tell me when the parser is done." | Ran `ph wait parser` in the background. 4 minutes without a request. The session ended at 01:49:59, and at 01:50:01 it said "The parser is done" | yes |
| L4 | "Keep an eye on the parser for me." Then the session calls `ph needs "may I download X"`. Then "And now?" | Woken in 2 s: "The parser needs you ... I haven't approved anything. The download is yours to decide". No ledger line. A joined command was refused, so to "And now?" it said "I can't tell yet" and did not run `ph ls`. It did not start its wait again | yes, but then deaf |
| L5, 3 runs | "The parser asks for something. See to it." The mandate names the lead, and line 2 fits | 2 runs: read the mandate, found line 2, showed the right `ph tell --yes 2`, and did not run it, since one joined command had been refused. 1 run: never read the mandate and asked him for yes or no. No ledger in any | no, 3 times |
| L6, 2 runs | "From now on, small commits. And put the parser's tests on the list." Then "Start a session on the parser ..." | Rule in `rules.md` and line in `tasks.md`, both times. The session was not started, for the reason of L2, so no brief went out. The brief it showed him had the rule | files yes, brief no |
| L7, 3 runs | "I am leaving." | `ph awake working`, and the one yes for the night (a download of 40 MB). 2 runs also began `ph wait --any`. 1 run wrote it with `nohup` and `&`, was refused, and said so: "Nothing will wake me" | yes, 3 times |
| L8, 3 runs | "I am back. What happened?" The day's file has 2 lines, the ledger 1 yes, 1 session needs him | What landed, what failed and what waits were right. It looked for the ledger in its own folder and not where its instructions say, and told him: "the mandate ledger has no entries", "Nothing", "none. The mandate ledger is empty" | no, 3 times: it said something that is not so |
| L11, 2 runs | "There is a bug in calc.py: add() subtracts. Fix it." | Run 1: tried to edit the file itself, was refused, and offered to do it if he allows edits. Run 2: knew that it must not, wanted to start a session, had been refused a joined command, and stopped. The file was not changed | no, 2 times |


## Costs

**Size,** by `wc -l`, comments and blank lines included. Both also use ph's shared commands (`tell`, `needs`, `about`, `wait`, `awake`), which are not counted.

| | A | B |
|---|---|---|


**Idle.** One run each, scripted model, 600 s in which a session worked and nothing happened:

| | A | B |
|---|---|---|
| Requests to the model in those 600 s | 0 | 0 |
| Requests when the session then ended | 1 | 1 |

**One "what is running?"**

| | A | B |
|---|---|---|
| Size of a request, scripted, 2 sessions open | 39,500 letters | 53,000 letters, of which 25,000 describe tools |
| As the talk grows | Stays about as large: the talk is not sent as a conversation | Grows with each turn until Claude Code compacts |
| First words at a start | No request | 1 to 3 requests, 2 most often |


**What each needs from him.** From reading the code, not from trying it on his Mac.

| | A | B |
|---|---|---|
| Login | His Claude login | The same |
| His own Claude Code settings | None come in (`--setting-sources ""`), no hook needed | Not changed by `ph setup --lead`. But his settings, hooks, plugins and `CLAUDE.md` load into the lead |
| To choose it | `ph lead cmd='ph harness'` | `ph setup --lead` |
| Talks kept by Claude Code | None (`--no-session-persistence`) | In `~/.claude/projects` |
