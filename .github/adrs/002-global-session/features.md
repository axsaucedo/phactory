# The global session: what we build


**On this page:** [a day with it](#a-day-with-it), [two leads, one ph](#two-leads-one-ph), [the first slice](#the-first-slice), [A. the way in](#a-the-way-in), [B. the lead](#b-the-lead), [C. the fleet](#c-the-fleet), [D. what reaches you](#d-what-reaches-you), [E. acting for you](#e-acting-for-you), [F. what it knows](#f-what-it-knows), [G. the Mac](#g-the-mac), [not built](#what-we-do-not-build), [are we overcomplicating](#are-we-overcomplicating), [tests](#tests-for-the-first-slice), [chosen without you](#chosen-without-you)

**Size.** Small is up to about 60 lines of Rust, medium up to about 150. They are guesses, to be replaced by the real count. Nothing here is large. **Slice** 1 is first, 2 is next, 3 is later. "Being built" names the branch.

**Lead** is the word for the session behind φ. **Fleet** is all the others.

## A day with it

You come to the desk. φ is amber: something waits. You press `M-0`. The lead says: 2 landed, 1 waits for you, 4 work. You press Enter on the one that waits, its page opens, you leave 3 notes and close it, and that session goes on. You say "start a session on the parser, research first, stop at the ADRs". A tab appears, and you go back with `M-0`. In the evening you say "I am leaving". The lead lists every yes it needs for the night in one go, turns on keep awake, and sleeps until something happens. In the morning it tells you what did.

## Two leads, one ph

It is built twice overnight, as you ordered, and does not wait for your approval (`plan/ab-plan.md`). `acceptance.md` has what both must pass.

| | S, shared, in ph | A, our own harness | B, Claude directly |
|---|---|---|---|
| What it is | Commands, lists and files | A program of ours in the pane `lead`. It gives each turn to `claude -p` on your plan | Interactive Claude Code in the pane `lead` |
| What it owns | Who waits, what each session is about, what was said and approved | The screen, the order of turns, what goes into each | Instructions and one hook |

**The rule: a feature is in ph, or in the text and files that both leads share.** Then they differ only in how they talk to you and to the model, one can take over from the other, and the one you drop costs little.

- **What A can do better:** the fleet beside the conversation in one screen, a click on a session named in an answer, news shown while it thinks.
- **What A has to build and B has for nothing:** editing a prompt, scrolling back, breaking off a turn, compaction, pictures in a prompt. And in `claude -p` a tool that is not allowed is refused at once and nobody is asked, so A's rights have to be right at the start.

## The first slice

Slice 1 is what the rest stands on. Slice 2 completes the product for the morning. Slice 1 has seven parts. Two of them are being built, the other five are about 370 lines of Rust and one page of instructions.

| | Part | What is better the next day |
|---|---|---|
| A1 | The way in | One key to the lead, one key back |
| B1 | The lead starts ready | You do not brief a master session again |
| B2 | Everyone knows which one leads | No message to the wrong session |
| C1 | One line for what each session is about | "What is running?" is answered by looking |

**If the night is too short,** cut from slice 2, first G3, then C3. Never B3 or E1: they are what the master did by hand all day.


## A. The way in

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|
| A1 | Click φ, or `C-a g`, or `M-0`, to be at the lead from anywhere. The same again takes you back. | The lead in a tab of its own with the number 0, so `M-1..9` stay as they are. | `ph lead` opens the pane `lead` with the command you set, or goes to it. `ph lead cmd=COMMAND` sets it. Without one the status line says how to. | Being built, `feat/the-way-in-to-the-lead`. Slice 1 | Your notes on decision 3 |

## B. The lead

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|


## C. The fleet

This is the list you have, `C-a w` and `C-a m`, with more to say on each row. No new screen in ph.

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|
| C2 | Open a session to see its workers. Closed, they stay a number. | Their names and how each one is. | Enter on the `+3`, from `children`, which ph has. | Small: 25 to 40 lines. Slice 2 | "I don't see any subagents, what is still running?" |
| C3 | Have the picture beside the lead: all agents as a map, the lead as an orb. | Cards with name, state and words, lines from who opened whom, lights to those that work, and at the side who waits for you. A click goes to that session. | The picture is an application of the 2D engine and not part of ph. `ph lead view=COMMAND` opens it at the right of the lead. ph gives it a stream with the changes of state alone, so that it need not ask once a second, and `about`, the reason and `lead` in `ph ls --json`. | Small in ph: 50 lines. Slice 2 | You tried it: "surprisingly good". About 60% of a core while lights run |

**What C3 starts from,** read only for us, in `engine-2d`:

1. The application `home`, orb and map, planned there for tonight. It is the one to use if it runs by the morning.
2. Or else `.github/adrs/001-engine-2d/research/spikes/stage/map.py`: 42 lines, fed by `ph ls --json` once a second (pane, parent, state, message, program), and a click runs `ph focus PANE`. `B.md` beside it is what such an application is written against.
3. `spikes/agents` there is the older one in Rust, with logos, details and a list of who waits, to look at for the content.

If none starts, the lead stands alone and nothing else changes. Its `PH-FEEDBACK.md` asks more of ph (motion without a button, a drag that leaves the pane, a word when nobody looks). Only the stream of changes is needed here.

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
| `CLAUDE.md` | What the lead is, how it works, ph for one who leads: states, waiting, restarts, what stays yours. The same text for A and B | ph. `ph setup --lead` may replace it, and nothing else here |
| `rules.md` | What you decided for good: small commits, absolute paths, research first and stop at the ADRs, the look. Goes into every brief | The lead, when you say it, and it tells you. You can edit it |
| `tasks.md` | `## Now`, `## Next`, `## Waits for you`, `## Done`: a line each, with the session that has it and where it ends | The lead. You add lines or just tell it |
| `learned.md` | What went wrong and what to do instead: "two slots starve seven sessions" | The lead |
| `days/2026-12-25.md` | What happened, a line each, with the time from the clock | The lead |

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|

What a project knows stays in the project: `STATUS.md`, `DECISIONS.md`, its ADRs. The lead reads them and keeps no copy. The state of a session is ph's and is never written into these files, or it would be wrong an hour later.

## G. The Mac

| | What you do, and why | What you see | What ph does | Size | Rests on |
|---|---|---|---|---|---|

## What we do not build

- **Calls to the API.** Both leads think on your plan.
- **Vector memory, or a search index.** Markdown files.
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
| Slice 1, the rest | About 370 | `ph about`, `ph tell` | One page of instructions, 3 empty files |
| Slice 2 | About 530 | `ph heavy`, `ph awake` | A line each in the skill |
| Slice 3 | About 100 | None | - |

ph's `src/` has 24,008 lines today, so slices 1 and 2 together add about 4%, without the two parts being built and without lead A's own program. That program is the one part that could grow without end. Its limit is what B gives you for nothing.

What was merged on the way here: the picture of who waits is `ph ls` and `ph waiting`, not a command of its own. Watching for stalls and for load is the same wait as watching for stops. Approvals in one place, opening a page and handing your notes on are one feature, E4. The knowledge base is files and no code.

If it has to be less, take slice 1 without C1: the lead can write the lines into its answer. Do not leave out B3 and E1. They are what the master did by hand all day.

## Tests for the first slice

Each fails before and passes after. `phfake` stands in for the agents.

| Part | The workflow |
|---|---|
| B1 | `ph setup --lead` in an empty home writes the folder and the hook. A second run changes no file but the instructions. The hook prints the waiting pane first. `--undo lead` removes the hook and leaves the notes. |
| B2 | With 3 agents, `ph ls --json` has `lead` on one. After `ph restart` it is the same one. After it is closed, none. |
| B3 | `ph wait --any` in a pane, 3 agents at work. One ends: it returns at once and names it. One says `ph needs`: the same, with the reason. One makes no progress past the limit, which the test sets to 2 seconds, **while its screen goes on changing**: "stalled". A commit in its repository starts the limit again. Two end between two waits: `--since` names both at once. Nothing happens: it does not return, and the pane that waits is not counted. |
| C1 | `ph about p7 "round 3"`: the text is in both lists, in `ph ls`, in the JSON, and there after a restart. A text that is too long is cut in the list and whole in the JSON. |
| E1 | To an idle agent: it arrives as one message with the sender and is submitted. To one at a question: nothing is typed, and the answer says why. Where the owner has just typed: the same. To a busy one: `queued`, and it is there when its turn ends. A text of 200 lines arrives as one message and is submitted. To 3 panes, one of them closed: 2 delivered, 1 named, exit 1. |
| D2 | Two agents side by side in the tab in front: no banner when either ends, both in the log. The same two in a tab behind: a banner each. |

## Chosen without you

| Choice | Why | To undo it |
|---|---|---|
| The lead writes only in its own folder | The master did pages and tools itself, and its context filled | A line in that folder's settings |
| A stall is 30 minutes | The master used it, and it found two real ones | A number |
| The status line says "1 needs you" for a session that works on and needs you, beside "1 blocked" for one that has stopped (26 December 2026). Before, both were "blocked" | One word everywhere: `ph ls` and `ph waiting` say it already, and the row says that it works | `counts[1]` back to `counts[0]` in `src/core/render.rs`, and one line of `a12` |
| B's turn is held at its end if it was woken and no wait runs, but only when a session works or waits for you, or a time is still to come (e175c475). Never after your own words, and once | Without a wait it hears of nothing, which a model forgets. With nobody at work nothing would come | For no hold at all: `"Stop": [turn[1]]` in `settings()` of `src/lead.rs`, then `ph setup --lead`. For one always: the condition with `any` in `held()` there. With it the step `held` of `k20`, and L16 of `tools/lead-eval/accept.py` |
| The day's file is named and timed in UTC, by both leads | Two leads and `date -u` write in the same file, and the ledger is in UTC. The price: after midnight here a line stands under the day before for an hour or two | In A: the two `true` in `day()` of `src/harness/known.rs`. In B: `date -u` in `src/lead.md` and in `state()` of `src/lead.rs` |
| Space, or a click on `+3`, opens the names of a row's workers in both lists (bec75dde). Before, Space did nothing on a row | You did not see what still ran behind a session. C2 of this page says Enter on the `+3`; Enter goes to the pane already | `git revert bec75dde`, which takes `b04` with it |
| The bench starts ph without the test's clock (3b8cbf32). The limit and the baseline are as they were | ph looked for the test's file at each key, 16 to 27 of 100 to 130 us, which only the bench paid | `git revert 3b8cbf32` |
| A and B share folder, files and instructions | The comparison is fair, and either can go | Two folders |

**One thing is only yours:** the Who line of the mandate. "The pane that ph calls the lead" would do.
