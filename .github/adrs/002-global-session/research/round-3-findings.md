# Round 3 of the global session's research: where it stands



| # | Question | State | Report |
|---|---|---|---|
| 10 | It runs your ph screen, and how it keeps track | Reported, tried in a sandbox | `q10-screen-and-state.md` |

## What was found

**How others do it (4).** All five tools hand out work the same way: the model writes a brief and calls one tool. None has a planner in the program. None knows that a worker is stuck: a worker that says "I am stuck" counts as "completed" in both tools that were run. The two that must survive a restart keep a small table and compare it with what really runs every 60 seconds.

**Acting for you (6).** No tool lets one agent session say yes in words for its owner; Claude Code treats a passed-on yes as untrusted. What exists is standing rules inside each agent, and ways to answer an agent's prompt from outside its screen. Recommended: standing rules first, then one list that only you answer, with the global session's advice on each row.

**What reaches you (7).** On a made-up night of 60 events, ph's rules of today gave 34 banners and missed 2 of 5 urgent things. A cheap model as sorter gave 3 or 4 banners and a list of 17 or 18, but in 3 of 3 replays it quietly "answered" the Mac's overload itself. So a few things must be fixed rules above the model, and the rest is its judgement.

**Knowledge and cost (8).** A 40-turn day is put at about 11 dollars at list prices with Opus for everything, about 6 with Haiku reading the screens. Both are worked out from 7 turns. Being woken by events saves more than any choice of model. After a compaction it knew 15 of 15 facts; a fresh session with only the notes knew 13. Three notes files are enough, not five.

**Your screen (10).** It can tidy your screen today with no change to ph: 12 tabs became 5 in a sandbox, by Sonnet from a 10-line rule. No database and no reconciliation loop are needed: ph already knows what is open. The one thing it does not know is which session is a project's main one, and that is one line per project in a file. The gap: nothing can run truly hidden, since closing a session ends its program.

## The pattern across the five

Every report came to the same shape without being told to, and it is your principle: **the judgement is in the agent's loop, and a small program holds only what a model forgets or may not decide.** Named by the reports, that small program is:

1. Who works on what, kept outside the model's memory and checked against what really runs.
2. A wake-up when a worker ends or asks, so nobody polls. ph has it: `ph wait --any`.
3. An end that says "done", "stuck" or "asks" by a call and not only in words. ph has half: `ph needs`.
4. A few things that are never held back from you, whatever the model thinks.
5. A list of what waits for you that a later event cannot cover up.

**A first reading on question 5, not yet a finding:** this points away from a framework and towards a well-instructed session with about five small tools, most of which ph already has in part. It is not settled until questions 1 and 2 are run.

## What is weak

- Question 4 ran 2 of 5 tools; Codex, agent teams and OpenClaw are from reading.
- Question 7's night is made up, and marked by the worker who also wrote the prompt.
- Question 8's daily cost is an extrapolation from 7 turns.
- Question 6 ran nothing.
- No candidate for the global session has yet been run on the same day's work as another. That is question 1, and it is the one that answers "which is winning".

## What it waits on

