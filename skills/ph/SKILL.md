---
name: ph
description: Use when you run inside phactory (the environment variable PH_PANE is set) and need another terminal pane, to run a long command, start or check another agent, read what a pane shows, hand a side question to a throwaway agent, or find and reopen a past agent session. Teaches the ph commands to open a pane, type into it, wait for it and read it, and to search sessions and projects.
---

# Using ph, the phactory multiplexer

You run in a pane of phactory when `PH_PANE` is set; its value is your own pane's name (for example `p3`). Every `ph` command talks to the same daemon the owner is looking at, so what you do is on his screen.

## Rules

- Read and type only in your own pane and in panes you started. Keep the names `ph new` printed for you. Never type into any other pane, even if `ph ls` shows it.
- Never answer another pane's permission prompt or question (state `blocked`). That is the owner's decision.
- Never run `ph` or `ph attach` in a pane: they open the owner's whole window for a person to look at. Use `ph read`.
- Never run `ph kill-server`, never `ph close` a pane you did not start, never send keys to the owner's editor.
- Never change how the owner is notified: no `ph notify` with a setting, `install` or `test`. Reading is fine: `ph notify --json`, and `ph notify log --json` for what was sent to him and why the rest was not.
- Never run `ph setup` with anything but `--check`: no profile (`minimal`, `standard`, `full`, `--again`), no flag, not plain `ph setup`, nor `ph look install` or `ph notify install`. They change the owner's own configs, sign with his keychain and switch on his notifications. `ph setup --check` is fine; tell him what it says is missing and which command would do it.
- Never open a popup (`ph popup`) unless the owner asked you to show him something in one: it lies over his work and takes his typing the moment it opens. For your own work use `ph new`.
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

Only when he asked for it, show him something in a popup, a pane that floats over his tab. It closes when the command ends or he presses Escape. There is one at a time: if you get `a popup is open`, do not try again until he has closed it:

```sh
ph popup --title "the plan" less PLAN.md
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

## A throwaway agent for a side task

Start an agent with a prompt when a question would take you off your task. It runs in a new tab, in a new empty folder, and is discarded when its pane is closed:

```sh
A=$(ph quick "which of these three regexes is fastest, and why? ...")
A=$(ph quick -c "$PWD" "count the tests in this repository")     # in this folder; --agent codex or copilot
ph wait "$A" --state done,blocked,error --timeout 900
ph read "$A" --history
```

It does not know what you know: put all it needs into the prompt. When you have the answer, close it: `ph close "$A"`. Its folder and its conversation are then deleted after a day; `ph tmp restore` brings them back before that. If it made files worth keeping, keep it first, which gives the session a name and moves its folder to `~/.ph/kept` (or to `--to DIR`), and tell the owner where it is:

```sh
ph keep "$A" --name "regex timings"
```

Keep, close or discard only what you started yourself in this session. Everything else that is temporary (`temporary` in `ph ls --json`) is the owner's, however old or empty it looks. Never run `ph tmp clean`.

## What the owner sees

Ask `ph ls --json` for a state; never read it off the screen. If you are shown a picture of the window, or he describes one, this is what it means. A tab has the logo of each agent's tool in the colour of its state, and a pane's title starts with a face, the logo and the word. In a terminal without pictures the logo is a character (`✻` Claude Code, `⬢` Codex, `∞` Copilot). With `ph look tools=off` the marks below stand in place of the logos; the bottom row always has them.

| State | Mark | Colour of the tab's name, the title and the pane's line |
|---|---|---|
| `working` | `◐` or a turning ring | blue; a light runs over the logo, and a light runs round the pane's line |
| `blocked` | `▲` | amber; what it asks is in the title |
| `done`, not looked at yet | `●` | green |
| `error` | `✕` | red |
| `idle` | `○` | grey |
| `unknown` | `?` | violet mark |

The pane in front has a bright line in purple, blue and pink, whatever its state, and its tab has the same line over it; other panes have it dimmed. The bottom row counts how many are blocked, failed or done.

## Find past sessions and projects

Search every Claude Code and Codex session on this machine by what was typed in it, its title or its project. All words must match; use few and plain ones, and try others if nothing comes:

```sh
ph find basket rounding --json
ph find login --project ~/code/shop --agent codex --json
```

Each entry has `kind` (`session` or `project`), `id`, `title`, `project`, `folder`, `changed` (seconds since 1970) and, for a session, `agent`, `turns`, `last_prompt`, `match` (the words around the hit), and `pane` and `state` if it runs in a pane now. `--sessions` or `--projects` gives only one kind, `--live` only what is open, `--all` also sessions that agents or scripts ran by themselves. The best match comes first.

Read what one was about before you name it to the owner, and tell him its title, project and id:

```sh
ph show <id>
```

Open it only if you were asked to. It is resumed in its own folder in a new tab (`--right` or `--below` your pane), does not take the owner's focus, and the pane's name is printed:

```sh
P=$(ph open <id>)
```

If the session already runs in a pane you get that pane's name, and it is not yours: do not type into it. Never use `--here`, which types into the pane's shell. The sessions are the owner's own words: do not copy them into files, commits or messages.

## When something goes wrong

- `no such pane`: the pane closed or the name is wrong; run `ph ls --json`.
- `no daemon on ...`: you are not inside phactory; do not start one.
- A pane you started is `blocked`: tell the owner which pane and what it asks, then wait. Do not answer it yourself.
