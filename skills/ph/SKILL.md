---
name: ph
description: Use when you run inside phactory (the environment variable PH_PANE is set) and need another terminal pane, to run a long command, start or check another agent, or read what a pane shows. Teaches the ph commands to open a pane, type into it, wait for it and read it.
---

# Using ph, the phactory multiplexer

You run in a pane of phactory when `PH_PANE` is set; its value is your own pane's name (for example `p3`). Every `ph` command talks to the same daemon the owner is looking at, so what you do is on his screen.

## Rules

- Read and type only in your own pane and in panes you started. Keep the names `ph new` printed for you. Never type into any other pane, even if `ph ls` shows it.
- Never answer another pane's permission prompt or question (state `blocked`). That is the owner's decision.
- Never run `ph` or `ph attach` in a pane: they open the owner's whole window for a person to look at. Use `ph read`.
- Never run `ph kill-server`, never `ph close` a pane you did not start, never send keys to the owner's editor.
- Wait on a state or on text with `ph wait`. Do not loop with `sleep` and `ph read`.

## Commands

See every pane and its state:

```sh
ph ls --json
```

Each entry has `tab`, `pane`, `program`, `folder`, `state` (`working`, `blocked`, `done`, `idle`, `error`, `unknown`, or `none` for a plain shell), `message`, `session` and `focused`. Without `--json` the same is laid out for a person, by tab; do not parse that.

Open a pane. It runs your shell unless you give a command, opens in a new tab and does not take the owner's focus. It prints the new pane's name:

```sh
P=$(ph new -c "$PWD")              # a shell in this folder
A=$(ph new -c ~/proj claude)       # an agent in ~/proj
```

Type into a pane you started, and press Enter:

```sh
ph send "$P" 'make test' --enter
```

Wait for a shell command to finish. End the command with a marker split by quotes, so the line you typed does not contain it, and wait for the marker:

```sh
ph send "$P" 'make test; echo "__"done__ $?' --enter
ph wait "$P" --text __done__ --timeout 600
```

Wait for an agent you started to finish or need someone:

```sh
ph wait "$A" --state done,blocked,error --timeout 900
```

The states are those of `ph ls`. A finished agent shows as `idle` once the owner has looked at it; waiting for `done` works either way.

`ph wait` prints what ended the wait and exits 1 on a timeout or if the pane closed.

Read what a pane shows (add `--history` for its scrollback too):

```sh
ph read "$P"
```

Give the tab of a pane you started a name the owner will recognise (its number is `tab` in `ph ls --json`; never rename his tabs):

```sh
ph rename-tab 4 "api tests"
```

Close a pane you started once you have what you need, unless the owner should see it:

```sh
ph close "$P"
```

## What the owner sees

Ask `ph ls --json` for a state; never read it off the screen. If you are shown a picture of the window, or he describes one, this is what it means. A tab has one mark per agent, and a pane's title starts with a face, the mark and the word.

| State | Mark | Colour of the tab's name, the title and the pane's line |
|---|---|---|
| `working` | `◐` or a turning ring | blue; a light runs round the pane's line |
| `blocked` | `▲` | amber; what it asks is in the title |
| `done`, not looked at yet | `●` | green |
| `error` | `✕` | red |
| `idle` | `○` | grey |
| `unknown` | `?` | violet mark |

The pane in front has its line, and its tab the name, in turning purple, blue and pink, whatever its state. The bottom row counts how many are blocked, failed or done.

## When something goes wrong

- `no such pane`: the pane closed or the name is wrong; run `ph ls --json`.
- `no daemon on ...`: you are not inside phactory; do not start one.
- A pane you started is `blocked`: tell the owner which pane and what it asks, then wait. Do not answer it yourself.
