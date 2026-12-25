# Lead A: a harness of our own, inside ph

The design of track A of [ab-plan.md](ab-plan.md), by the meta-harness session, 2026-12-25.

## Shape

`ph harness` is a program that runs in the pane `lead`. The way in (track S) starts it: it is the value of the lead's command. It is part of the ph binary, in `src/harness/`.

The loop, the state, the context and the hands are ours. The thinking is `claude -p` on the owner's plan, never the API.

```
owner types, or a session changes state
  -> ph harness puts together: what it knows (Markdown), the fleet now (ph), the last lines said, the event
  -> claude -p, with no tools of its own, answers as JSON: what to say, and which actions
  -> ph harness does the actions, or refuses them, and gives the results back
  -> until there are no more actions
```

The model has no tools. Every act goes through one function of ours, so the limits are code and not instructions, and a scripted stand-in tests the whole of it.

## Decisions

1. **It wakes only for a reason:** the owner's message; a worker of its own that blocks, ends, fails or goes quiet for 15 minutes; any pane that has waited for a while; the login or the load breaking. Idle costs nothing.
2. **Each wake is a fresh Claude session** (`--resume` only within that wake). Context comes from ph and the knowledge base, so a restart, a compaction or a dead login loses nothing.
3. **Actions:** look at a pane, send to a pane, start a worker with a brief, close a worker of its own, watch, note, task, tell the owner, answer a prompt.
4. **Refusals in code:** no send into a pane that asks; no send into the pane the owner looks at; no close of a pane it did not start; no answer to a prompt unless `~/.ph/mandate.md` names the lead, and then one ledger line first. The mandate of 2026-12-26 does not name it, so today it answers nothing.
5. **Workers know the master:** every brief it gives begins by saying that the lead in pane `lead` is the master, and how to report and to ask.
6. **Knowledge base:** Markdown files only, in the place track S gives it.
7. **Screen:** in phactory's purple: what waits for the owner first, then the fleet as tabs, panes and their subagents, the tasks, what was said, and a line to type in. A click or a key goes to a pane.
8. **It keeps the Mac awake** while any session works.
9. **A dead login is said, not hidden:** shown on screen and sent as "needs you". What was to be thought about is kept until it works.

## Not in it

No vector memory, no plugin API, no second model provider, no tools for the model, no daemon of its own.

## Verified by

Workflows on a daemon of their own with a scripted stand-in for `claude`, one for each decision; then a real run on the plan, counted; then `acceptance.md`.
