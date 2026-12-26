# Proposed ADRs for the global session, after round 3

Written on 2026-12-26, after your notes on the full report. Every decision here is **proposed**. You have decided none of them unless a line says "you decided".

**On this page:** [at a glance](#at-a-glance) · [in practice](#in-practice-with-your-projects) · [how to read it](#how-to-read-it) · decisions [1 shape](#1-what-the-global-session-is-made-of) · [2 framework](#2-whether-it-needs-an-orchestration-framework) · [3 done, stuck, asks](#3-who-says-that-work-is-done-stuck-or-waiting-for-you) · [4 pane or background](#4-how-a-main-session-and-its-workers-are-held) · [5 life of a main session](#5-the-life-of-a-main-session) · [6 folders](#6-folders-and-worktrees) · [7 waking](#7-what-wakes-it-and-how-often) · [8 what reaches you](#8-what-reaches-you) · [9 sidebar](#9-what-the-sidebar-is-for) · [10 acting for you](#10-how-it-acts-for-you) · [11 what it knows](#11-what-it-knows) · [12 models](#12-which-models) · [13 screen](#13-your-screen-and-how-you-see-what-runs) · [14 always there](#14-how-it-is-simply-there) · [15 parts you have](#15-automations-and-the-other-parts-you-have) · [16 later](#16-left-for-later-on-purpose) · [where is what you asked](#where-is-what-you-asked) · [what to build first](#what-to-build-first)

## At a glance

| # | Decision | Recommended |
|---|---|---|
| 1 | What it is made of | Claude Code itself, set up, in the pane behind the φ. The wrapper stays as the second choice, one setting away |
| 2 | A framework | None. A small program holds six things that a model forgets or may not decide |
| 3 | Who says "done" | A session ends its work with a call: done, stuck or asks. A claim of "done" needs a check |
| 4 | How main sessions run | Your picture: out of sight, watched, brought to you when you must act. First as a hidden ph session, and in Claude's background for work that must outlive ph |
| 5 | Their life | Continue by default. Stopping is free. Five defaults in place of the six rules |
| 6 | Folders | Main session at the top of the repository, workers in worktrees, told in two sentences. No mechanism |
| 7 | What wakes it | At once for what stands still, gathered for the rest. A cheap model reads endings, it does not guard the door |
| 8 | What reaches you | All to the global session. Fixed rules it cannot lower. What blocks work is asked alone, and again as it ages |
| 9 | The sidebar | Your proposal: the list of what needs you and what stalled. The sessions become one line at the bottom |
| 10 | Acting for you | A yes under the mandate at once. "As you" only for lines that you mark so |
| 11 | What it knows | Three notes files, a map of your knowledge bases, your words logged by the program |
| 12 | Models | Opus on top, Haiku underneath, Claude only at first |
| 13 | Your screen | A tab only for what you use. One picture of all that runs, and a page with a subagent's full record |
| 14 | How it is there | Opens with ph, a setting and not a setup, part of ph and not a plugin, called "global" |
| 15 | What you have built | Used as it is. Five small mends |
| 16 | Later | The slow brain, the session finder, ph improving itself, your phone, a second global session |

```mermaid
flowchart TD
    you[You] <-->|talk| g[Global session: Claude Code on Opus]
    list[Sidebar: what needs you, what stalled] --> you
    g -->|looks, starts, tells, says yes| ph[ph: state, waking, rights, list, log]
    ph -->|wakes it: at once or gathered| g
    ph -->|fixed rules and repeats| list
    g -->|adds, never removes a fixed one| list
    h[Haiku: reads screens and endings] --> g
    notes[Rules, tasks, log, map of your knowledge bases] <--> g
    ph --> m1[Main session of project A, hidden until needed]
    ph --> m2[Main session of project B, hidden until needed]
    m1 --> w1[Workers in worktrees]
    m2 --> w2[Workers in worktrees]
    m2 --> bg[Long work in Claude's background]
```

## In practice, with your projects

You asked for "practical not theoretical". This is one day as the design would have it. It is a drawing: nobody has run it.

1. **08:55.** The 2D engine's main session has a proposal ready. It ends its turn with a call: "asks: may round 2 start as proposed?". Its row goes to the top of your sidebar with its age. The global session is woken at once.
2. **It reads the mandate.** A plan that downloads and spends nothing is line 1, so it says yes at once and you see "yes given under line 1". If the plan has a download, it is yours: you get one question, alone, with what a yes and a no change.
4. **Meanwhile** two workers of the harness project finish. That wakes nobody at once: the two ends are gathered and read together.
5. **You say "show me the engine".** Its main session, which ran without a tab, opens in front of you. You type to it, close it, and it runs on.
6. **You say "I am leaving".** The global session asks for every yes it will need, shortens its own conversation, and keeps the Mac awake while something works.

## How to read it

- Each number says how we know it. **Measured:** somebody ran it and counted. **Worked out:** calculated from measured numbers. **Read:** from documentation or source. **Guess:** mine or a worker's, mostly sizes.
- Reports are named by a letter and stand in `../research/round-3/`: **Q1** which shape, **Q2** holding and idle sessions, **Q4** the other tools, **Q6** approvals, **Q7** what reaches you, **Q8** cost and memory, **Q10** screen and state. Other records are named in words, and [the last table](#the-records) says where each one is.
- **Most runs were done once or twice,** on made-up sessions with tidy screens. Where that weakens a point, it says so.
- **Question 9 of round 3, "how is it there", never got a report.** The full report did not tell you. Decision 14 is reasoned from older records and says so.

---

## 1. What the global session is made of

**The question.** Which program thinks and talks behind the φ? It comes first, since it sets how much we build and look after.


**The options.** All but the last two took the same made-up case: 4 projects, 12 sessions, 6 requests, scored of 51 (Q1, measured).

| Option | In one line | For | Against |
|---|---|---|---|
| **B. Claude Code, set up** | Claude Code with one page of text, a few hooks and its rights | 49 and 49.25. 278 lines, built. Typing, scrolling, breaking off, subagents, web and your skills come for nothing | Its conversation grows. It follows Claude Code's changes. Claude only |
| C. The wrapper with tools | Our program keeps state and screen, and asks `claude -p` afresh for each thought | 49 and 50.5, the best single score. Cannot get worse as a talk grows. Your words are logged by the program | 1,291 lines, built. Every comfort of typing is ours to build. A later `claude -p` may start in a mode that cannot use your plan (read) |
| E. Hermes, with Claude behind it | A finished agent program that asks Claude for each step | Memory, a board and chat are there | 20 of the 26 points it was asked for: it ran out of allowed runs after 2 of 6 requests. A second system with its own memory, rights and updates |
| F. A harness that reaches Claude over A2A | The bridge you named | Would let any agent stand behind it | **Not researched,** see below |

### What we know of a harness, form by form

| Form | What happened | What it teaches |
|---|---|---|
| **The wrapper without tools** (night of 25 December) | With Sonnet it passed 4 of 5 lines, and the fifth after a mend. It needed 2.4 requests a run where Claude Code needed 7.8, and 5,400 new tokens against 24,000 (measured, comparison of that night) | Asking afresh each time is cheap and forgets nothing. But what the program leaves out, the model never sees: that was its one failure |
| **The wrapper with tools** (26 December) | The fewest mistakes of all five (Q1) | You were right about the tools. The change was a few settings, one sentence and the page of text |
| **Our own small loop** (109 lines) | The program reads every screen for every word of yours, then asks Claude once. 0.33 dollars for all 6 requests against 0.54 to 0.58 for B. It ran 47 commands for one overview (Q1, measured) | Looking can be done by a program and judging by the model. With 13 sessions that works, with 60 it breaks (guess) |
| **A leading loop through ph on a cheap model** (257 lines, stand-in agents) | A scripted day for about 1 cent, and nothing while idle. It once answered another session's question by quoting words you had said about something else. A rule in the program stopped that; the sentence in its instructions had not (measured, meta-harness trial) | Rights belong in the program, whatever the shape. And it could only repeat what its agents said: it had no way to look whether it was true |
| **The same loop on Pydantic's library** | 62 lines in place of 61, 27 more packages, 2.5 s to start in place of 0.1 s (measured) | A library does not make it smaller. It brings trimming, limits and other makers' models, for the day we need them |
| **Pydantic's harness with the real Claude Code as its model** | Its page says so, for your own use only (read) | This is a bridge that exists for "our harness, Claude's brain, your plan". Nobody here ran it |
| **Hermes with Claude behind it** | Each step of its loop was one run of `claude -p`, through a small bridge we wrote. **That was not A2A** (Q1) | It works, and a request costs many starts of Claude |
| **The runner that a worker cannot fool** (2,700 lines, finished) | 8 of 10 tools believed a model that said "done" and had done nothing. This one did not (measured, scripted model) | Worth keeping as a tool for one job with a check. It never talks or thinks, which is why it felt shallow |
| **The first harness that hands out checked work through ph** (366 lines) | A worker that says "done" while its check fails is sent back by the program (scripted model only) | The same lesson, already joined to ph. No real model ever led with it |
| **Claude's subagents, agent teams, Codex, Hermes, OpenClaw** | All five hand out work by one tool call with a written brief. None has a planner in the program (Q4) | A harness of ours would have no secret to add there. What it could add is around the loop: see decisions 2 and 3 |

**On A2A, plainly.** The records hold one line on it: a task can stop at "input required" and the caller sends another message (read, Q6). By its nature it is a way for two agents to talk, not a way to use Claude as the brain of a third. Claude Code would need a small server in front of it that speaks A2A. That is my reasoning. Nobody has looked for one, or tried it.

**The trade-off.** You give up a program that is wholly yours: B changes when Claude Code changes, runs on Claude only, and its talk grows. You gain a quarter of the code and a finished interface. The parts that would make your own harness worth having (rights, waking, the list, the log) go into ph, where every shape can use them. So moving to C or D later costs a setting and a screen, not a restart.

**Recommended: B, and keep C built and unused until B has had two real days.** B and C tie; half a point means nothing (Q1). B wins on 278 lines against 1,291. What made the difference was the page of text and not the shape: without that page the B in ph today scored 9.5 and 9 of 16 on "what is running" (Q1, measured).

**When a harness of your own becomes right:** a long day makes B worse and C's bare screen bothers you; or you want another maker's model on top; or Claude Code takes away something we stand on.

**Not known.** Whether B gets worse over a long real day, as your master session did. Two real days of use show it for nothing; the made-up version is about 40 runs (guess). Whether A2A or Pydantic's bridge gives anything that `claude -p` does not: about half a day to read, and one small trial for each (guess). The one who scored Q1 also wrote the page and the checklist, so it shows "does what it is told", not "would think of it".

**What it takes.** 31 lines of text into the φ session, and the line that tells it not to look taken out. **But not as the full report proposed it:** that page still holds the six rules you did not accept. Decision 5 replaces them. The changed page needs one more pass of the same case, about 6 requests.

---

## 2. Whether it needs an orchestration framework

**The question.** Is a well-set session enough, or must something else run the sessions beneath it? You called this "a big question potentially".

**What you said.** 26 December: "i would like a lot to be leveraged through the actual agent loop, as opposed to hard coded stuff. the tooling should be to augment and aid". On describing the tabs: "spike to see if this is a reconciliation pattern or something one off, i'd lean towards the latter".

| Option | In one line | For | Against |
|---|---|---|---|
| A. Only the session and its text | No program of ours at all | Simplest. All in the agent's loop | Where text gives way was seen: Sonnet checked claims of "done" in one run and not in the next (Q4). An own rule was broken by a model quoting you (meta-harness trial) |
| **B. The session, and a small program for what a model forgets** | ph holds a few facts and rights, the model does all judging | Keeps your principle. Most of it exists in ph | Each part has to be earned, or it grows |
| C. A framework of someone else | Hermes' board, OpenClaw, or an orchestrator app | They check their table every 60 s against what really runs, and take work up again after a crash (Q4) | Hermes was not better at your case and needed a bridge to see your sessions (Q1). OpenClaw needs over 60 source files for its subagents alone (read, Q4). One orchestrator app delivered one report up to 51 times (read) |
| D. A wanted state that ph enforces | You write how things should be, a loop keeps them so | Repairs itself | It fights your hand: a tab you closed was open again within a second (measured, driving ph from a program) |

**What the small program holds,** and why a sentence was not enough:

| # | It holds | State |
|---|---|---|
| 1 | What is open and how it is, true at every moment. No database: ph answers it, and which session is the main one is one line for each project in a notes file (Q10) | Built, but for that line |
| 2 | Waking the global session when something happens | Built. Gathering is decision 7 |
| 3 | The list of what waits for you, which a later event cannot cover up | Half built, decisions 8 and 9 |
| 4 | How a session ended: done, stuck or asks | Half built, decision 3 |
| 5 | What it may do and say yes to, and a record of each yes | Built, decision 10 |
| 6 | Your words, written down as you say them | Missing, about 10 lines (guess, Q1) |

**The pattern.** The model looks, compares and acts at set moments: when you speak, when something happens, when you come back. Between them your hand wins (Q10). Arranging many tabs is a one-off order, `ph apply`, built today. It put 15 sessions back in 0.5 s, and doing it twice did nothing (measured, fake agents).

**The trade-off.** You give up self-repair: if a session dies in the night, it comes back only when the global session notices and acts. You gain that nothing undoes what you do, and that there is no second truth beside ph.

**Recommended: B.** The same page of text took 5 different set-ups to 13.5 to 16 of 16 on "what is running" (Q1, measured). The orchestration sits in the words and the loop.

**Not known.** Workers that hand work to each other for days, and 60 sessions at once. Only use will show it.


---

## 3. Who says that work is done, stuck or waiting for you

**The question.** When a session ends its turn, how do ph and the global session know what kind of end it was? This is the fault behind both cases in which you were not told.


| Option | In one line | For | Against |
|---|---|---|---|
| A. Its last words | As today when nothing is called | Nothing to do | In Claude's subagents, Codex, Hermes and OpenClaw a worker that wrote "I am stuck" counted as completed or ok (measured, Q4) |
| **C. A cheap model reads the last words** of an end without a call | Catches the forgotten call | Right 16 of 20 times on the last message alone (measured) | Wrong 4 of 20 times. So it may put something on your list, never take it off |
| D. The program refuses an end without a call | A reminder, as on Hermes' board, twice at most | Nothing ends silently | It costs a turn each time. A silent but right worker was counted as crashed there (measured, scripted, Q4) |

**And who checks "done"?** Its own word (simple, and 8 of 10 tools fell for a false one), the global session that looks (in Q1 it found "40% faster" without a results file, both times), or a check that the worker cannot change (the finished runner does that).

**The trade-off.** You give up a little of each session's freedom: every brief ends with "say how you end". You gain that a question can no longer pass for a finished turn.

**Recommended: B with C behind it.** For "done": a brief names its check, the global session looks for the proof before it repeats a claim, and a job with a clear check and no person near may go to the finished runner. Three decisions of the harness session waited for your word and were on no card. They fit here, and I recommend all three: borrow the loop (decision 1), let a check decide what is done, and hold a worker back with the system's sandbox and not with rules on words.

**After a crash** the state is "unknown, look first" and not "failed". Hermes, OpenClaw and Claude all say it that way (Q4).

**Not known.** Whether long, real sessions call it. That can be counted from ph's own log after a week: ends with a call, ends without, and questions found later. Whether the runner works with a real model: its trial is ready, limited to 10 dollars, and waits for one command from you.

**What it takes.** "asks" exists. "stuck" and "done, proof is here" need two more words for the same command, about 30 lines (guess). The cheap reader is part of decision 7. A paragraph for the skill that every agent gets.

---

## 4. How a main session and its workers are held

**The question.** Does a project's main session sit in a tab, or does it run out of sight and come to you when needed? **This is open.** The report favoured a pane, and you did not accept it.

**What you said.** 26 December, on the report's line "Your picture is the second": "so why not the second? i feel like we should be able to understand what is running. perhaps through a viz or panel or etc. But the global sess should tell us what's there" (typos mended). And earlier: "as long as its running, and the main session is monitoring it [...] and bring it as an attach session for whenever the user needs to action it".


| | A. A pane in a tab | **B. A hidden ph session** | **C. Claude's background, attached on demand** | D. Headless, `claude -p` |
|---|---|---|---|---|
| In one line | As today | The same session with no tab, opened when you or the global session want it | Claude's own supervisor runs it; `claude attach` opens it in a pane | A run with no screen |
| You see it | Tab and row | Row, no tab | Row, if ph is fed from Claude's list | No |
| It asks | With the question and its choices | The same | "blocked", with the words | Only as its last text |
| Answered by the global session | Yes | Yes | After opening it; ph refuses to type to a row (read) | With a second command |
| Restart of ph | Conversation back, running work cut | The same | **Goes on.** One finished its job a minute later | Cut, 2 of 2, nothing committed |
| Agents | All | All | Claude only, marked as a preview by its maker | All |
| Memory | 85 to 95 MB | The same | 85 MB, 20 for its helper, 34 more while open | 50 to 55 MB |
| Against | Clutter, which you named | Not built, about 80 lines (guess, Q10) | It made its own worktree and **pushed a branch unasked,** 2 of 2. It said "blocked" of a finished session 1 time of 2 | Nobody can look in |

Numbers from Q2 and Q4, measured, one run for each cell where no count is given.

**What your option needs to work well,** whether by B or C:

1. **A real row for a session without a pane.** A script of 23 lines fed the real rows into ph once (Q2). It has to become the source of the plugin `detached`, asked every few seconds. A row wakes the global session and counts as waiting like any pane (read, ph's protocol), so the "nothing wakes its starter" of Q2 falls away with it. Nobody has run that.
2. **The view of what runs:** decision 13. The global session tells you in words, the picture shows it.
3. **Opening and putting back:** going to the row opens it, closing the view leaves it running. For C this was seen in a ph pane (scripted model), and an answer typed there reached the same session (real model, Q4).
4. **Manners for C:** start it inside our worktree and say "do not push" in the brief. By the documentation it then stays there. Not run.

**The same for workers.**

| Worker | Held as | Why |
|---|---|---|
| Short, its result needed in this turn | Built-in subagent | Starts in 20 ms, wakes its parent, and dies with it (measured, scripted). You want these "sparringly" |
| Longer, or you may step in | Hidden ph session | Seen, answered, stopped in one way |
| Hours, must outlive ph | Claude's background | The only one that went on |
| One question, one answer | Headless | 10,000 tokens less at the start (Q2) |


**The trade-off.** With B you give up that work goes on through a restart of ph. With C you give up one way for all agents, and take on Claude's own ideas about git. Using B first and C for long work gives you your picture with the parts we know best.

**Recommended: your second option, in two steps.** Hidden ph sessions for main sessions and workers (B), and C for work that must outlive ph. **This departs from the report,** which wanted a pane or first another comparison. What you described needs no visible tab, and nothing in the trial spoke for the tab itself.


**What it takes.** Until B is built, one tab named `background` holds them: 12 tabs became 5 in the trial, with today's commands (Q10). `ph hide` about 80 lines. The feeder about 25 lines beside the 67 that are there.

---

## 5. The life of a main session

**The question.** When is a main session started, continued, branched, shortened, stopped and brought back, and by whom?

**What you said.** 26 December, on the six rules: "these rules sound quite random [...] let's be careful from being too prescriptive when we dont know yet the setup". In your notes on the report, at "The rules for main sessions": "ok where are they?" **Here they are, as a proposal.** The six are withdrawn.

**Did they come from research?** Partly. They came from one run of each case (Q2) and one trial of tidying (Q10). The "3 days" was a guess. So they are defaults to try and not validated rules.

**Your words for the states:** *idle* is running with nothing to do, and still active. *Inactive* is a stopped process whose conversation can come back.

### The five defaults, for the global session's page

```markdown
Defaults, not laws. His word goes first, and use your judgement.

1. Each project has one main session, and you know which it is: one line for each in tasks.md.
2. Go on with the one there is. If it is inactive, resume the same conversation.
3. Start or branch a new one when he asks, when the work is new, or when a history should stay apart. Tell it in a few lines what it must know.
4. Stopping an idle one is free if nothing runs behind it. Ask it first what it left running. There is no hurry: do it when you tidy.
5. After a restart, you look what was cut, and have it go on. Not every session for itself.
```

| Choice | Options | For and against | Recommended |
|---|---|---|---|
| **Going on or starting afresh** | Continue; fresh with a handover | Stopped and resumed knew 8 of 8, fresh with a handover 7 of 8 (Q2, measured once). Fresh is cheaper after a pause of more than an hour: about 0.12 dollars against 0.29 on Sonnet (worked out) | Continue |
| **A long conversation** | Let it grow to about 400,000 tokens; shorten at 100,000; shorten in the evening | After two shortenings it knew 15 of 15 facts (Q8, measured). Writing 200,000 tokens again after a pause costs 1.60 dollars on Opus, after a shortening 0.23 (worked out) | At 100,000, and when you leave |
| **An idle one** | Leave it; stop it after N days; stop when tidying | Idle asks nothing of the model and holds about 85 MB. Coming back took 2.5 s (measured). Claude's background may stop one after an hour by itself and brings it back when opened (read) | When tidying, no number of days |
| **After a restart** | Each session looks; the global session looks | One place that looks costs less and can tell you once | The global session, as you said |

**Rule 5 that you did not understand** meant: do not stop a session while something it started still runs. That still matters: a program cut loose with `nohup` lived on and belonged to nobody, 2 of 2, and ph does not see it (Q2, measured). Killing an agent left its running command alive in 7 of 9 tools (measured, scripted). And before resuming, the first process must be gone: Claude lets two write in one conversation, Codex refuses.

**The trade-off.** Looser words mean that it will sometimes do it differently than you would. You gain that nothing is stopped or replaced by a clock.

**Recommended:** the five defaults, tried for two days and then changed from what went wrong.


**What it takes.** Text. Continuing, finding and resuming exist. A resumed session loses its name and its line of what it is about: about 30 lines to mend (guess, Q10).

---

## 6. Folders and worktrees

**The question.** Where does a main session run, who keeps the repository up to date, and do workers always get a worktree?

**What you said.** 26 December: "how do we think about these main sessions running on which folder, whether we expect it to always be top level repo, and to keep the repos up to date, and always run subsessions in worktrees [...] That's something that happens in github copilot, any new session that is started inside a project starts in a worktree. Probably not necessary as long as they just know that work happens on worktrees, and is coordinated via main session" (typos mended).

**This was not researched in round 3.** The table is reasoned from what other trials happened to show.

| Option | In one line | For | Against |
|---|---|---|---|
| **A. They know it** (your lean) | Two sentences in each brief: work happens in a worktree, the main session coordinates | Nothing to build. Your global instructions say it already | A session can forget. Nothing stops it |
| B. As Copilot, by your description | Every new session starts in its own worktree | No two can meet in one folder | Main sessions then see a copy and not the repository. Each worktree brings its own builds and disk. We did not read how Copilot cleans up |
| C. ph makes the worktree for a worker | `ph new --worktree NAME` | One command, always the same place, removed at the end | A mechanism before we know that A fails |
| D. No rule | All in one folder | Simplest | In 6 tools, three pieces of work in one folder read each other's numbers (measured, scripted, one case) |

**Who does what, proposed:**

- **The main session** sits at the top of the repository. It reads, plans, hands out and merges, and changes no files there but its notes.
- **It keeps the repository up to date:** a fetch and a fast-forward before each new worktree. If that fails, it says so.
- **A worker** changes files in its own worktree only, commits often, and does not push unless told.
- **The global session** touches no repository. It only asks a main session how things stand.

**The trade-off.** You give up a guarantee for simplicity. A forgotten worktree shows as two sessions changing one folder, which the global session can look for.

**Recommended: A, your lean.** Claude's own background sessions already make a worktree by themselves, in a folder of their choosing, and then pushed unasked (Q2). So the sentence also has to say **where**.

**Not known.** How often real workers forget. Count for a week: changes made at the top of a repository by a worker. If it happens more than once or twice, take C, about 40 lines (guess). Reading how Copilot and Codex do it: about an hour.

**What it takes.** Two sentences in the brief.

---
