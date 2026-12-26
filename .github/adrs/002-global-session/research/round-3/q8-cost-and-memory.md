# Question 8: what the global session knows, and what it costs



## The answer

3. **Other models.** Claude only in the first version. The first place for another model is a second opinion from Codex on a finished piece of work.

## What ran, and what did not

| | Count | What |
|---|---|---|
| Runs of ph with a fake agent | 2 | The first stopped at a command I had written wrongly, the second passed |

- **The task asked for 12 turns in 2 arrangements.** That is 24 runs and over the limit of 20. So the day has 7 turns with short notes, and 4 of the same turns with everything in the system prompt.
- **Your own settings, plugins and connectors were left out,** so a real session starts larger.


## A1. What a day costs

### Measured: the 7 turns on Sonnet


| Turn | What you said | Requests | Context at its end | New tokens | From the cache | Written by it | Dollars |
|---|---|---|---|---|---|---|---|
| 1 | "What waits for me?" | 5 | 30,901 | 11,745 | 131,150 | 1,338 | 0.074 |
| 2 | A question, a rule, a fact in passing | 3 | 36,013 | 5,112 | 97,461 | 1,925 | 0.050 |
| 3 | "Look at 3 screens" | 2 | 40,192 | 4,179 | 72,898 | 921 | 0.033 |
| 4 | A task, a rule, a fact | 3 | 43,761 | 3,569 | 123,601 | 1,558 | 0.042 |
| 5 | "Look at 2 screens" | 2 | 49,144 | 5,383 | 87,951 | 948 | 0.040 |
| 6 | "Write the brief" | 3 | 55,880 | 6,736 | 152,736 | 2,889 | 0.071 |
| 7 | "I am leaving" | 2 | 57,699 | 1,819 | 112,161 | 1,358 | 0.032 |
| | **All 7** | 20 | | 38,543 | 777,958 | 10,937 | **0.341** |

- The first request holds 26,100 tokens. About 19,000 are Claude Code itself.
- 95% of what was sent came from the cache.

### Measured: 2 ways to arrange what it knows

**Whole** puts all notes into the system prompt (23,300 bytes of ours). **Notes** gives it a list of the files, and it opens what it needs (8,300 bytes of ours).

| | Notes | Whole |
|---|---|---|
| First request | 26,111 tokens | 31,695 tokens |
| Turns 1 to 3 | 0.156 dollars | 0.173 dollars |
| Turn 4, after a note has changed | 0.042 dollars | 0.125 dollars |

- **The size hardly matters. The change does.** In turn 4 the whole prompt was built again from the changed files, and 26,768 tokens were written new in place of 3,569.
- By default Claude Code protects against this: it keeps the first system prompt until a compaction. Then a changed note is not seen in the prompt. I switched the protection off for turn 4 to see the price. So a note in the system prompt is either out of date or expensive.
- **The rule:** what stands still goes to the start. What changes comes at the end, with your words, or is read from a file.

The built version B follows this already: its instructions stand still, and the state comes with your words. **One thing in it I would mend, found by reading and not run:** the state has the line "waits 12 min" for a session that waits. The number changes every minute, so while anybody waits the whole state goes along with each message, up to 9,000 bytes or about 3,300 tokens. Leaving the minutes out of the comparison mends it.

### Measured: Opus on the same first 3 turns

Opus 5.6 cost 0.335 dollars where Sonnet cost 0.156, so 2.1 times. Twice is the price, the rest is more tokens. It was also better in this one try: it opened all 5 screens in the first turn without being asked, and found the 2 sessions that waited behind a state that said "at work" or "at rest". Sonnet opened 1 screen and told of neither in that turn. One try is not a proof.

### Measured: Haiku reads the 3 screens

0.002 dollars and 6 seconds. All 3 answers were right: larch finished, birch waits for a yes to a forced push, cedar silent for 44 minutes. For Opus only to take in the same 3 screens is about 0.056 dollars (worked out), and they stay in its context for the rest of the day.

### Worked out: a day of 40 turns


|---|---|---|


**What this says:**

- **Screens belong to Haiku.** This is the one clear saving, and it also keeps the context of the global session small.
- **Set the compaction at about 100,000 tokens.** By itself Claude Code waits until about 400,000. The setting exists and 100,000 is its lowest value.
- **A pause of more than an hour is dear with a long context:** all of it is written again. At 200,000 tokens that is 1.60 dollars on Opus, after a compaction 0.23. So compact in the evening.


## A2. What it still knows after the day is shortened

15 facts were spread over the 7 turns. 5 stood in the notes from the start. 5 were said as a rule or a task. 5 were only said in passing, such as "I am at the dentist from 15:30 to 17:00".

| | In the notes | Said as a rule or a task | Said in passing | All |
|---|---|---|---|---|
| Not shortened | 5 of 5 | 5 of 5 | 5 of 5 | 15 |
| After a compaction, with its notes at hand | 5 of 5 | 5 of 5 | 5 of 5 | 15 |
| The summary alone, by searching its text | 4 of 5 | 5 of 5 | 5 of 5 | 14 |
| A fresh session with only the notes | 5 of 5 | 5 of 5 | 3 of 5 | 13 |

- **A compaction can be forced without a screen:** `/compact` as the message of `claude -p`. It is refused when commands are switched off with `--disable-slash-commands`, which cost the first try.
- **It wrote down more than it was told.** 3 of the 5 facts said in passing were in its notes. The 2 that a fresh session did not know were the blue theme and the dentist. It said "not known" and did not guess.
- **A reminder was set in the session itself** ("I'll remind you at 19:53") and was gone when the process ended. It also wrote the task down, and only that survived. Version B forbids this kind of reminder, rightly.



## A3. One line from anywhere

Run with ph as it is, in a ph of its own, with a fake agent in the place of the global session.

| From where, and when | What happens today |
|---|---|
| A plain shell outside of ph | It arrives, and is headed "From a program outside of ph, not typed by the owner" |
| A shell in a pane of ph | It arrives, and is headed "From sh (pane S), not typed by the owner" |
| It is at work | "queued", and it is there when the turn ends |
| It asks something | Refused, nothing is typed, and the line is not kept |
| It is not open | Refused, "no such pane lead". The line does not start it |
| You want the answer | Nothing comes back. `ph wait lead --state done` and then `ph read lead` shows its screen |

**What is missing, in the order it would bother you:**

2. **There is no box for it.** The quick prompt starts a new agent each time and cannot be pointed at the global session.
3. **The answer does not come back to you.**
4. **It does not start by itself.**


## B. Memory, in the others and in ours

Read in our [knowledge base](../../../../../kb/index.md), which was brought up to date on 25 December, and in the pages linked below.

| | Loaded always | Opened on demand | Who writes | How it is kept small |
|---|---|---|---|---|
| **Hermes** | Who it is (`SOUL.md`), `MEMORY.md` (2,200 letters), `USER.md` (1,375), one project file | Search in all past talks, skills | You the first. The agent the two memory files | A hard limit. A full file refuses the write, and the agent has to shorten it |
| **OpenClaw** | Rules, voice, name, `USER.md` (4,000 letters), `MEMORY.md` | Notes of each day, by search | You and the agent | Cut when loaded, at 20,000 letters a file. It took its nightly clean-up out again |
| **Claude Code** | `CLAUDE.md` (advice: under 200 lines), the index of its own memory (200 lines or 25 KB) | One file for each remembered thing, the body of a skill | You the first, Claude the second | It is told to shorten the index. What is over is not loaded |
| **Codex** | `AGENTS.md`, 32 KiB in all, and a summary of its memories if switched on | The rest of its memories | You the first. A model in the background the second | What is not used drops out. The background step used up plan limits for some people |
| **Honcho** | What your program puts in | It answers questions about you | A model that infers | It goes over its own conclusions |
| **Karpathy's wiki** | Not said. The file with the rules of the wiki | `index.md` first, then its pages. `log.md` for what happened when | The agent writes all of it. You bring the sources and ask | A check now and then for contradictions, old claims and lone pages. The index does for about 100 sources |


### Where the 5 files of version B come from


| File | Who has the like | Loaded by version B | Does it hold up |
|---|---|---|---|
| `CLAUDE.md` | All of them | Always | Yes |
| `rules.md` | Hermes and OpenClaw have `USER.md` | Always, with the state | Yes. It got both rules in the trial |
| `tasks.md` | Not in what I read as a loaded file. Hermes has a board, Gas Town a ledger | Always, with the state | Yes. It carried 4 of the 15 facts into a fresh session |
| `learned.md` | Claude Code and Hermes keep lessons, as memory or as skills | **Never,** though the design says all files are read at the start | Not as a file of its own. A lesson is a rule with a reason |
| `days/DATE.md` | OpenClaw has day notes, Karpathy one `log.md` | The last 12 lines of today | Not as it is. Nobody wrote it in the trial |

There is also a sixth, unnamed: Claude Code's own memory is on in that folder unless it is switched off. Then the same fact can stand in 2 places.

### Recommended: 3 files and a map

```mermaid
flowchart LR
    subgraph start[Loaded at the start and after a compaction, about 16 KB]
        A[CLAUDE.md, 8.6 KB<br/>what it is, and the map of your bases]
        R[rules.md, 2 KB at most<br/>your rules, and lessons with their reason]
        T[tasks.md, 3 KB at most<br/>now, next, waits for you, promises]
        S[The sessions, from ph, about 2.5 KB]
    end
    subgraph demand[Opened when a question needs it]
        L[log.md<br/>one dated line for each thing that happened or was said]
        B[briefs/NAME.md]
        K[Your knowledge bases, index first]
        P[STATUS.md of a project]
    end
    A -.-> K
    start -.-> demand
```

- **Limits as in Hermes:** over the limit it shortens the file. ph says so with the state and never cuts silently.
- **`learned.md` goes into `rules.md`,** and `days/` becomes one `log.md` that is searched and never loaded.
- **Claude Code's own memory is switched off in this folder,** so that there is one place, which you can open.
- **The simplest option of all** is no files of ours: `CLAUDE.md` and Claude Code's own memory. It would be less to keep. It was not enough for me because a list of open tasks that you also edit has no place in it. It was not tried.





```



All read, nothing run.

| | Without a screen | On which plan | The catch |
|---|---|---|---|
| **An OpenAI-compatible endpoint** | The same setting in Copilot, or a small program | Whoever runs the endpoint | Claude Code does not support models that are not Claude, by its own documentation |

**Recommended: Claude only for the first version.** The cheap place is taken: Haiku 5.5 costs 0.10 dollars for a million tokens, so another maker's small model could save cents a day and would bring a second login, a second way to fail and a second place that sees your screens.

**The one place where another model is worth it later:** a second opinion on finished work. Codex reads the change of a worker and says what is wrong. A model of another maker does not share the blind spots of the first, 8 of 10 tools believed a worker that said "done", and `codex exec` cannot write unless told to. It needs no code: the global session starts it as it starts any session.

## What remains to be run


| | What | Runs | What it would answer |
|---|---|---|---|



## For you to decide

1. **3 files in place of 5** (`rules.md`, `tasks.md`, `log.md`)? I recommend yes.
2. **A helper on Haiku for screens,** and compaction at 100,000 tokens? I recommend yes to both.

## Sources

Read on 26 December 2026 by plain fetch. No page needed a browser.

- Claude Code: [prompt caching](https://code.claude.com/docs/en/prompt-caching), [memory](https://code.claude.com/docs/en/memory), [running without a screen](https://code.claude.com/docs/en/headless), [subagents](https://code.claude.com/docs/en/sub-agents), [gateways](https://code.claude.com/docs/en/llm-gateway).
- Anthropic: [prices](https://platform.claude.com/docs/en/about-claude/pricing), [`claude -p` on a plan](https://support.claude.com/en/articles/15036540-use-the-claude-agent-sdk-with-your-claude-plan).
- [Karpathy's note on a wiki kept by a model](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f).
- Codex: [without a screen](https://learn.chatgpt.com/docs/non-interactive-mode), [login for automation](https://learn.chatgpt.com/docs/auth/ci-cd-auth), [plans](https://learn.chatgpt.com/docs/pricing). For `AGENTS.md` and its limit only a search summary of [the page](https://learn.chatgpt.com/docs/agent-configuration/agents-md) was read.
- [Copilot in the terminal](https://docs.github.com/en/copilot/concepts/agents/copilot-cli/about-copilot-cli).
- Hermes, OpenClaw, Honcho and Codex's memories: our pages in `kb/projects/`, read on 25 December, not read again at the source.
- Ours: `src/lead.md`, `src/lead.rs`, `features.md`, `research/desk-research.md`.
