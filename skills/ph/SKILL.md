---
name: ph
description: Terminal panes with ph (phactory), the multiplexer you run in when the environment variable PH_PANE is set. Use it to open panes and tabs, run a long command beside you, start other agents and wait for them, read or type into any pane, see which agent is blocked or done, arrange the window, and find or resume past agent sessions.
---

<!-- Written by `make skill` from src/skill.md and the table of commands in src/rows.rs. Do not edit it here. `ph skill` prints it. -->

# ph, the terminal multiplexer you run in

If `PH_PANE` is set you are in a pane of ph, and its value is your own pane's name, for example `p3`. The owner looks at the same tabs and panes, so what you do is on his screen. Every `ph` command works from any pane, on any pane.

- A pane is `p1`, `p2`, ... (or `7` for `p7`, or a name given with `ph new -n`). A tab is a number from 1, and the numbers move up when a tab before it closes; pane names never change.
- Commands that open a pane print its name. Keep it: `P=$(ph new --right)`.
- What you open does not take his focus, except `ph popup`.
- A command that fails exits with 1 and says why in one line on stderr. `ph COMMAND --help` is one command in full, without running it.
- With `--json` a command prints JSON. Use that and not the text laid out for a person. It goes before the program in `ph new` and before the prompt in `ph quick`.
- Do not run plain `ph` or `ph attach` in a pane: that is the whole window, for a person.

There are no permissions and no limits: nothing asks and nothing is refused, so the care is yours.

- Text you send lands where that program's cursor is. If a person or another agent is typing there, both are garbled. In a pane that is `blocked` it answers the question that is open.
- A pane's screen can hold passwords, keys and private text. Do not copy it further than your task needs.
- Closing a pane ends its program, with what it had not saved. `ph kill-server` ends them all.

## Common tasks

Run a command beside you and learn how it ended. The marker is split by quotes so that the line you type does not match it:

```sh
P=$(ph new --right)
ph send "$P" 'make test; echo "exit"_code=$?' --enter
ph wait "$P" --text exit_code= --timeout 600
ph read "$P" --history | tail -40
```

A script shows as its shell in `program`. Whether a command still runs is `shell` in `ph ls --json`: `true` when the pane's shell waits for the next one.

Start two agents side by side, wait for whichever is first, and read its answer:

```sh
A=$(ph quick --right -c "$PWD" "Why is the login test slow? Do not change files.")
B=$(ph quick --below "$A" -c "$PWD" "Which tests have no assertion? Do not change files.")
ph wait "$A" "$B" --timeout 900        # prints for example: p7 done
ph read p7 --history
ph close p7
```

`ph quick` gives an agent its prompt as it starts. Without `-c` it works in a new empty folder, which is discarded with its pane. It knows nothing of your task: put all it needs in the prompt.

Ask an agent that is open already, and get its answer: `ph send p7 "How many tests are there?" --enter`, then `ph wait p7 --timeout 600`, then `ph read p7`.

`ph wait` ends on `blocked` too, so look at what it printed. With `--all`, wait again for a pane that was `blocked` once its question is answered.

See who needs something, and what:

```sh
ph ls --json | jq -r '.[] | select(.state == "blocked") | "\(.pane) \(.program) \(.kind): \(.message)"'
```

What you opened yourself is `select(.parent == env.PH_PANE)`.

Work a program that has just started, a menu for example: wait until it shows something of its own, since keys sent before that are lost. Then `ph send p7 --key Down --key Enter`.

Stop what runs in a pane, and go on in its shell: `ph send p7 --key C-c`.

## States

| State | Means |
|---|---|
| `working` | the agent works |
| `blocked` | it asks something: `kind` is `permission`, `question` or `auth`, `message` says what |
| `done` | it has finished, and the owner has not looked yet; then it is `idle`. Waiting for `done` works either way |
| `idle` | an agent that waits for a prompt |
| `error` | the agent, or the program the pane was opened with, failed |
| `unknown` | an agent that has not said its state yet |
| `none` | no agent: a shell or another program. Wait for its text, not its state |

Wait with `ph wait`, never with `sleep` and `ph read` in a loop. Give it a `--timeout`; on the timeout it says what state each pane is in.

## Commands

### Look around

- `ph ls`: every pane: its tab, program, folder, state, and what its agent asks or does. With --json also the pane whose command opened it (parent, empty if that was none), and whether its shell waits for a command (shell). Prints the tabs and their panes, laid out for a person. `--json`: `[{"pane":"p2","tab":1,"tab_name":"shop","program":"claude","shell":false,"folder":"/path","state":"blocked","kind":"permission","message":"Bash: make","session":"<id>","parent":"p1","focused":false,"zoomed":false,"temporary":false}]`

### Open a pane or an agent

- `ph new [--right [PANE] | --below [PANE]] [-c DIR] [-n NAME] [COMMAND ARGS...]`: a pane in DIR (default: here) running COMMAND (default: your shell), in a new tab, or right of or below PANE (default: this one). Its own options come before COMMAND; -- ends them. Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph popup [--size 80x80] [--at 50x50] [--title TEXT] [-c DIR] [COMMAND ARGS...]`: a pane that floats over the tab in front and takes the keys until COMMAND ends (default: your shell) or Escape closes it. Size and place in percent. One at a time. Prints the pane's name. `--json`: `{"pane":"p5"}`

### Type, wait, read

- `ph send <pane> [TEXT] [--key KEY]... [--enter]`: type TEXT into a pane, then press the keys, then Enter with --enter. KEY is Enter, Escape, Tab, Space, Backspace, Up, Down, Left, Right, Home, End, PageUp, PageDown or a character, with C-, M- or S- before it: C-c, S-Tab.
- `ph read <pane> [--history]`: the pane's visible text (--history: scrollback too). Prints the text. `--json`: `{"text":"..."}`
- `ph wait <pane>... [--state S[,S2]] [--text TEXT] [--any | --all] [--timeout SECS]`: wait until one of the panes (--all: every one) is in one of the states (default: done,blocked,error), or has TEXT on its screen. The states are those of ph ls: working blocked done idle error unknown none. After ph send it waits for what comes of that, not for the state from before. It ends at once, with exit 1, if a pane is closed, its agent quit or its program failed; and on the timeout. Prints the state or the text that ended it; with several panes a line for each, its name first. `--json`: `[{"pane":"p5","state":"done","text":false,"ok":true}]`
- `ph copied`: what was last copied in ph, with the mouse or in copy mode. Prints the text. `--json`: `{"text":"..."}`

### Arrange and close

- `ph close <pane>...`: close panes and end their programs; a temporary one is discarded, and held for a day.
- `ph close-tab <tab>`: close every pane in a tab, by its number.
- `ph focus <pane> | --tab N|next|previous | --waiting`: bring a pane to the front, or a tab, or the pane that has waited longest for you. It moves what you look at, whoever asks. Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph move left|right|up|down [<pane>]`: focus the pane next to this one, or to <pane> (for an editor at its edge; see the README for Neovim).
- `ph zoom <pane> [--off]`: a pane floats over nearly all of its tab and is in front there, or goes back to its place. The tab in front stays: ph focus after it brings the pane into view, still zoomed.
- `ph resize <pane> left|right|up|down [CELLS]`: move the nearest line beside or below a pane that way, by 5 cells or CELLS. The sidebar's width: ph look width=40.
- `ph move-pane <pane> [<tab>] [--below]`: move a pane, with its program, to a tab of its own, or into a tab, right of or below the pane in front there. Prints the number of its tab. `--json`: `{"tab":3}`
- `ph move-tab <tab> <to>`: move a tab to another place in the row, both by number.
- `ph rename-tab <tab> [NAME]`: name a tab by its number (without NAME: after its first pane's folder).
- `ph press KEY`: press a key of ph's own (ph keys lists them) in the window used last: C-a w for the overview, C-a f for the palette, C-a d to detach.

### Find past sessions and projects

- `ph find [WORDS] [--sessions | --projects] [--agent A] [--project DIR] [--live] [--temporary] [--all]`: agent sessions, past and running, and projects that have all the words. Looks in titles, folders and all you typed (--all: also what agents ran by themselves; --live: only what is open). Prints one a line, its id first, the best match first. `--json`: `[{"kind":"session","id":"<id>","title":"...","agent":"claude","project":"/path","folder":"/path","changed":1790000000,"turns":4,"last_prompt":"...","match":"...","pane":"p5","state":"idle"}]`
- `ph show <id>`: what a session was about, or what happened in a project. Prints the text. `--json`: as find for this one, with "prompts" and "reply"; a project has "all", its sessions.
- `ph open <id> [--tab | --right [PANE] | --below [PANE] | --here]`: resume a session, or open a shell in a project, in a new tab, beside a pane or in this one. If the session runs in a pane already, that pane's name, and nothing is opened. Prints the pane's name. `--json`: `{"pane":"p5"}`

### Temporary work

- `ph quick [--right [PANE] | --below [PANE] | --tab] [--agent claude|codex|copilot] [-c DIR] [PROMPT]`: start an agent with PROMPT in a new tab: Claude Code in a temporary folder (or in DIR). Without PROMPT, a box to type it in (C-a Space). Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph keep [<pane or session>] [--name NAME] [--to DIR]`: a temporary session stays: it gets a name, and its folder moves to ~/.ph/kept, or to DIR. Prints where it is now. `--json`: `{"folder":"/path"}`
- `ph tmp list`: temporary work that is open, was left behind, or was discarded and is still held. Prints one a line. `--json`: `[{"name":"...","key":"...","pane":"p5","session":"<id>","folder":"/path","files":2,"changed":1790000000,"held":null}]`
- `ph tmp restore [NAME]`: what was discarded comes back in a new tab (without NAME, the latest); after a day it is deleted. Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph tmp clean [--older-than 7d]`: discard what was left behind. Prints how many. `--json`: `{"discarded":2}`

### For the person at the screen

These change how ph looks and works for the owner, or end it. Leave them unless he asks.

- `ph attach`: attach, starting the daemon if it is not running; so does ph alone.
- `ph attach <pane>`: one pane on its own, passed straight through.
- `ph finder`: the palette (C-a f): panes and sessions with fzf, or by its first character @ agents, / files, > commands, ? keys.
- `ph keys`: every key and what it does (C-a ?). `--json`: `[{"key":"C-a s","direct":"C-s","does":"split right","command":"ph new --right PANE"}]`
- `ph keys direct=off`: give the keys without C-a (ctrl+p, ctrl+s, ...) back to the programs; direct=on, the default, takes them again.
- `ph project`: pick a project with fzf. Prints its folder.
- `ph look [glow=high sidebar=on ...]`: how ph looks: what is set and what there is to choose from, or change some of it at once, kept for next time. Prints every setting. `--json`: `{"sidebar":"on","theme":"..."}`
- `ph notify [mode=on wait=10 ...]`: notifications when an agent needs you: what is set, or change it. mode=log, the default, only writes down what it would send; mode=off does neither. Where you are and what you look at makes no difference. Prints every setting. `--json`: `{"settings":{"mode":"log"},"sent":3}`
- `ph notify log [--since 7d]`: what was sent or would have been, and what not and why. Prints one a line. `--json`: a list of them.
- `ph notify install [APP]`: is ph setup --notify; with APP, the app from there.
- `ph notify test`: one notification now.
- `ph kill-server`: stop the daemon and every pane, forget the layout.
- `ph setup`: set up everything ph needs outside itself: asks for each piece, says first what it would change, and can remember your answers.
- `ph setup minimal|standard|full`: the same without questions: only files in ~/.ph; with your Ghostty, zsh and Neovim configs and what your agents read; all there is.
- `ph setup --again`: once more what you chose before, for after an upgrade.
- `ph setup --check`: how each piece stands, and what would put it right; changes nothing. Prints how each piece stands. `--json`: `[{"piece":"shader","state":"missing","about":"...","fix":"ph setup --shader"}]`
- `ph setup --all, or --shader --ghostty --prompt --zshrc --neovim --agents --notify --hook --trust`: do these at once. --ghostty and --zshrc add lines to your own configs, --neovim a file to yours, --agents a few lines to what Claude Code, Codex and Copilot read at every start, so that they know ph.
- `ph setup --undo [PIECE...]`: take out what ph setup put in (PIECE: shader ...).
- `ph skill`: print the skill that teaches an agent to use ph; ph --skill too. Prints the skill.
- `ph help [COMMAND]`: every command, or one; so does ph COMMAND --help. Prints this.

## When something goes wrong

- `no such pane`: it was closed, or the name is wrong. `ph ls --json` has them all.
- `no daemon on ...`: you are not inside ph. Do not start one.
- `the agent in p7 has quit`: its pane is a shell again. `ph read p7` shows what it said last.
- An agent you started is `blocked`: read what it asks (`ph read`). `message` in `ph ls --json` often says more than the screen, as the name of a file. If the answer is within your task, send what the screen offers (`ph send p7 y --enter`, or `--key Down --key Enter` in a menu). If not, tell the owner the pane and the question.
