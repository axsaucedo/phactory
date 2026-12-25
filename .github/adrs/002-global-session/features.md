# The global session: what we build



**Size.** Small is up to about 60 lines of Rust, medium up to about 150. They are guesses, to be replaced by the real count. Nothing here is large. **Slice** 1 is first, 2 is next, 3 is later. "Being built" names the branch.

**Lead** is the word for the session behind φ. **Fleet** is all the others.


## A day with it

You come to the desk. φ is amber: something waits. You press `M-0`. The lead says: 2 landed, 1 waits for you, 4 work. You press Enter on the one that waits, its page opens, you leave 3 notes and close it, and that session goes on. You say "start a session on the parser, research first, stop at the ADRs". A tab appears, and you go back with `M-0`. In the evening you say "I am leaving". The lead lists every yes it needs for the night in one go, turns on keep awake, and sleeps until something happens. In the morning it tells you what did.

## The first slice


| | Part | What is better the next day |
|---|---|---|
| A1 | The way in | One key to the lead, one key back |
| B1 | The lead starts ready | You do not brief a master session again |
| B2 | Everyone knows which one leads | No message to the wrong session |
| C1 | One line for what each session is about | "What is running?" is answered by looking |


## A. The way in

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|

## B. The lead

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|


## C. The fleet

This is the list you have, `C-a w` and `C-a m`, with more to say on each row. No new screen in ph.

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|
| C2 | Open a session to see its workers. Closed, they stay a number. | Their names and how each one is. | Enter on the `+3`, from `children`, which ph has. | Small: 25 to 40 lines. Slice 2 | "I don't see any subagents, what is still running?" |

**What is in the background:** the workers' names, commits, screens, tokens. The lead reads them when you ask. The row does not show them.

## D. What reaches you

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|

## E. Acting for you

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|



## F. What it knows

Plain Markdown in `~/.ph/lead`, read with `ph view`, changed with any editor. No search index and no vector memory. The whole of it is read at each start, so each file stays under a page or two; the lead cuts what is old.

| File | Holds | Who writes it |
|---|---|---|
| `rules.md` | What you decided for good: small commits, absolute paths, research first and stop at the ADRs, the look. Goes into every brief | The lead, when you say it, and it tells you. You can edit it |
| `learned.md` | What went wrong and what to do instead: "two slots starve seven sessions" | The lead |
| `days/2026-12-25.md` | What happened, a line each, with the time from the clock | The lead |

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|

What a project knows stays in the project: `STATUS.md`, `DECISIONS.md`, its ADRs. The lead reads them and keeps no copy. The state of a session is ph's and is never written into these files, or it would be wrong an hour later.

## G. The Mac

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|

## What we do not build

- **A second dashboard in ph.** The lists you have, with one more line. The picture is the 2D engine's.
- **A filter by a model on what reaches you.** Sessions that were told to say "needs you" said it in 8 of 8 cases.
- **A lead that writes code, or that steers other sessions' workers.**
- **An answer button for a worker's question.** It stays in the pane.
- **Workers that a program checks and merges,** the 366 lines of the first lead. Your sessions do that with their own workers. It stays in its repository as a tool the lead can call for a small job with a test.
- **Any of it in 0.1.** It lands in main after the release branch.

## Are we overcomplicating

| | Rust in ph | New commands | Text |
|---|---|---|---|
| Slice 1, being built | A1 and D1, counted when they land | `ph lead`, `ph needs`, `ph waiting` | The skill |
| Slice 3 | About 100 | None | - |


What was merged on the way here: the picture of who waits is `ph ls` and `ph waiting`, not a command of its own. Watching for stalls and for load is the same wait as watching for stops. Approvals in one place, opening a page and handing your notes on are one feature, E4. The knowledge base is files and no code.

If it has to be less, take slice 1 without C1: the lead can write the lines into its answer. Do not leave out B3 and E1. They are what the master did by hand all day.

## Tests for the first slice

Each fails before and passes after. `phfake` stands in for the agents.

| Part | The workflow |
|---|---|
| B1 | `ph setup --lead` in an empty home writes the folder and the hook. A second run changes no file but the instructions. The hook prints the waiting pane first. `--undo lead` removes the hook and leaves the notes. |
| B2 | With 3 agents, `ph ls --json` has `lead` on one. After `ph restart` it is the same one. After it is closed, none. |
| C1 | `ph about p7 "round 3"`: the text is in both lists, in `ph ls`, in the JSON, and there after a restart. A text that is too long is cut in the list and whole in the JSON. |
| D2 | Two agents side by side in the tab in front: no banner when either ends, both in the log. The same two in a tab behind: a banner each. |


