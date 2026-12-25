# Round 2: what the global session runs on

Status: started on the owner's word, 2026-12-25. He read the findings of the desk research and did not accept one of them.

## What he said



1. **An ordinary session with a fixed place.** What the desk research found in seven products.
2. **A highly configured version of an existing harness.** Claude Code (or another) with its own folder, instructions, skills, hooks, memory, tools for ph and a way to be reached from anywhere: set up by ph, not by hand.
3. **Our own harness.** A program of ours that runs the model loop itself, with ph's state and commands as its own tools, its own memory and its own way of showing itself in ph.

## Corrections to round 1

- **Instinct is the assistant at instinct.com**, not the learning skill for Claude Code. Its page is to be written again for the right product. The page on the skill stays as a record of a memory that trusted itself and went wrong.
- **Muse is Meta's assistant**, as studied.

## Reading

- **The other ways to build our own:** the Claude Agent SDK (Claude Code's loop as a library), OpenAI's Agents SDK, and one or two small open harnesses, compared on the same points, so that "our own" is not judged on one option.
- **Instinct, the assistant**, on the eight questions of round 1.
- **What "highly configured" can reach:** everything a harness lets ph set from outside without forking it, for Claude Code first: the folder, instruction and memory files, skills, hooks at session start and after compaction, subagents, MCP servers or plain commands as tools, the status line, permissions, output styles, scheduled prompts, messages between sessions, remote control. This is the ceiling of shape 2, and it decides whether shape 3 is needed.

## Spikes


1. **Shape 2, the configured session.** `ph home` (or the φ) opens Claude Code in `~/.ph/home` with files ph writes: instructions, a skill with the whole of ph, a hook that prints the live picture at start and after compaction, notes it keeps. Show what he sees and what the session knows at its first turn and after a compaction.
2. **Shape 3 on Pydantic's harness.** The smallest agent of our own: ph's commands as typed tools, the live picture as its context, its own notes file, started by ph in a pane and reachable by one key. Count the lines, and list what we would have to build that Claude Code gives for nothing (editing files, permissions, compaction, subagents, the terminal interface itself).
3. **Shape 3 on the Claude Agent SDK**, the same agent, for the same count.
4. **What it looks like in ph.** The same day of use drawn for the three shapes: where the session sits, how it shows what it is doing, how he talks to it from another pane, what a restart brings back. As a page of mockups in ph's register.

## What this round ends with

A findings note with the three shapes side by side: what he would see, the lines of code we would own, what each can and cannot do, what each costs to run, and a recommendation. Then the questions that are his.


