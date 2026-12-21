# ADR-003: Agents, attention and control

Status: **decided for phase 0** by the owner on 2026-12-21. Attention beyond the status mark is decided when phase 3 starts.

## Where status comes from

Claude Code and Codex report their own status through an escape sequence, OSC 7501, once the terminal answers their probe. The daemon answers the probe and keeps what they report. Nothing is installed in the owner's Claude or Codex settings, and the screen is never read to guess a state. When an agent's process exits, that overrides everything else.


## The states


## Notifications


## The control surface

`ph` talks to the daemon over its socket, and each command can print JSON. The first phase has the basics: list, attach, new, send, read, wait. A skill that teaches agents the commands ships from the start. A tool server is not planned.

## What one agent may do to another

An agent can see every pane's status. It can read and type only in its own pane and the panes it started. Anything else needs a grant from the owner, and even with a grant an agent never types into another pane's permission prompt. His own shell may do anything.

## Still open

Whether an inbox with answering in place is built. Whether hooks are ever installed for more detail. The full command set and the event stream. Each is decided when its phase starts.
