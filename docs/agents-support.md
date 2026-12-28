# What works with which agent

What ph needs of an agent, and what each of the three gives it. Claude Code comes first in ph. This page notes where the other two fall short, and designs nothing for them.

Every cell says how we know:

- **Real:** tried with the agent itself.
- **Fake:** tried only in a workflow, with a stand-in for the agent. The names are those in `tests/workflows/`.
- **Read:** from the agent's own documentation or from ph's code. Nobody ran it.
- **Not known:** nobody looked, or the pages do not say.

As of 28 December 2026. The versions tried were Claude Code 2.1.353 to 2.1.358, Codex 0.177.3 to 0.180.0 and Copilot CLI 1.0.130 and 1.0.130-6. They change often.

| What ph needs | Claude Code | Codex | Copilot CLI |
|---|---|---|---|
| **State:** working, idle, done, blocked | Works. It reports by itself (OSC 7501). Real: idle, working, blocked, done. Fake: failed (`d06`). When something still runs behind an ended turn, ph needs its hook from `ph setup --notify`. Fake: `a11`. | Works. It reports by itself (OSC 7501). Real: the reports for idle, working, blocked and done, recorded outside ph. Fake: how ph shows them (`d06`). It says done while a terminal of its own still runs. Real. | Works. It reports by itself (OSC 7501). Real, with 1.0.130-6: idle, working, blocked for a permission and for a question. It says `idle` while it starts and while it asks whether to trust the folder. |
| **Questions it asks you** | Works. blocked, with the question's words. Real: the report. Fake: `b02`. | Partly. ph would show a report of a question. Whether Codex sends one is not known: only permissions were seen. | **Missing.** ph hears of none. A `notification` hook has a type for it (`elicitation_dialog`). Read. |
| **Permission request:** you are told | Works. blocked, with the command, which a long one has cut. Real: the report. Fake: `w01`, and for a subagent `b02`. | Partly. blocked, but without words: Codex sends no message with it. Real: the report. A subagent's is not told apart. Read. | **Missing.** ph hears of none. The `notification` hook has the type `permission_prompt`. Read. |
| **Permission request:** handed over whole, and answered from elsewhere | For five acts, on a card of the Phactory Floor. Its `PermissionRequest` hook has the whole command, may answer allow or deny, and may wait as long as its `timeout` says (10 minutes if it says nothing). Read. An answer after 5 minutes was taken. Real, with a scripted model. Fake: `at02`, `at03`, `at04`. Its dialogs "Run anyway?" and "trust this folder" have a card too. Real, and fake: `at06`. | Its question before a command and "Trust this folder?" are cards of the Phactory Floor, read off its screen. Real, with a scripted model, and fake: `at08`. Its `PermissionRequest` hook can allow or deny too, with 10 minutes by default, and is not used: you must trust each hook in Codex first, and again after each change. Read. | Not in ph. Its `permissionRequest` hook can allow or deny, with 30 seconds by default. It runs before every check, so also for calls that would never have asked you. An allow does not count for leaving the sandbox. Read. |
| **Text of the level** in the system prompt | Works (`--append-system-prompt`), also when it is resumed. Fake: `j31`, `j33`. Real: short trials with the texts. | Works, as the setting `developer_instructions`. If you have one of your own, ph adds nothing. Fake: `j31`. With a real one: not tried. | **Missing.** ph gives it none, and we found no option for it. Fake: `j31` shows that nothing is added. |
| **Resumed after a restart** | Works, in its own conversation, or begun anew if nothing was said in it. Real, and fake: `r01`, `r02`, `r06`. It keeps the state that it reports. Fake: `r14`. It has the options it was started with (permissions, tools, model, settings, folders), but not a value of more than 500 bytes. Fake: `r15`, `r16`. With the real one: not tried. | Works for a conversation in which something was said. Real once, but not since a fix for the second restart. Fake: `r02`, `r04`. If nothing was said, a shell comes back. Real: it has no session until then. It has its sandbox, approvals, model and `-c` settings again. Fake: `r15`. With the real one: not tried. | Works, in its own conversation, or begun anew. Real, and fake: `r07`. **Missing:** the options it was started with, so it comes back with your defaults. |
| **Messages** (`ph tell`): delivered | Works, idle or busy. Fake: `j14`, `j18`. It is in daily use with real ones, which is no test. | Should work, in the same way. Fake with a stand-in of no particular make: `j14`. With a real one: not known. | Works while its line to type in is on the screen; else it is refused, since it may be asking something. Real, with 1.0.130-6, and fake: `at09`. |
| **Messages:** held while you have a line there that you have not sent | Works, until your next Enter, 30 minutes at most. Fake: `j34`. | Should work, in the same way. Not tried. | Should work, in the same way. Not tried. |
| **Standing rules** in the file it reads at every start | Works: `~/.claude/CLAUDE.md`. Fake for the writing: `s09`. Real: 3 of 3 sessions ended their work as the rules say. | Written to `~/.codex/AGENTS.md`, or `AGENTS.override.md` if you have one. Fake: `s09`. Whether a real one keeps to them: not tried. | Written to `~/.copilot/copilot-instructions.md`. Fake: `s09`. Whether a real one keeps to them: not tried. |
| **The skill** (`ph skill`) | Works. The standing rules say when to run it, and it is a plain command. Real: `make skill-eval`. | Should work, by the same rules. Not tried. Its list of skills shows names only since 0.176, so a skill folder alone would tell it nothing. Read. | Should work, by the same rules. Not tried. |

## What is missing, in short

- **Codex:** what a permission request says, and whether a question is reported at all. Little of it was tried with a real one inside ph.
- **Copilot:** what a permission request or a question says. The text of its level has no place either.

## Where this was read

- Claude Code: [hooks](https://code.claude.com/docs/en/hooks), read on 27 December 2026.
- Codex: [hooks](https://learn.chatgpt.com/docs/hooks), [settings](https://learn.chatgpt.com/docs/config-file/config-reference), [AGENTS.md](https://learn.chatgpt.com/docs/agent-configuration/agents-md) and [skills](https://learn.chatgpt.com/docs/build-skills), read on the same day.
- Copilot CLI: [hooks](https://docs.github.com/en/copilot/reference/hooks-reference), [commands](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference) and [instructions](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-custom-instructions), read on the same day.
- What was tried with real agents is in [adrs/features.md](../adrs/features.md) after the word "Real:", and in ph's design record.

A change to one of these belongs in this table, in the same commit.
