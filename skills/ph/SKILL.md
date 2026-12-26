---
name: ph
description: Terminal panes with ph (phactory), the multiplexer you run in when the environment variable PH_PANE is set. Use it to open panes and tabs, run a long command beside you, start other agents and wait for them, read or type into any pane, see which agent is blocked or done, arrange the window, run an agent at set times (every Saturday at 9), and find or resume past agent sessions.
---

<!-- Written by `make skill` from src/skill.md and the table of commands in src/rows.rs. Do not edit it here. `ph skill` prints it. -->

# ph, the terminal multiplexer you run in

If `PH_PANE` is set you are in a pane of ph, and its value is your own pane's name, for example `p3`. The owner looks at the same tabs and panes, so what you do is on his screen. Every `ph` command works from any pane, on any pane.

- A pane is `p1`, `p2`, ... (or `7` for `p7`, or a name given with `ph new -n`). A tab is a number from 1, and the numbers move up when a tab before it closes; pane names never change.
- Commands that open a pane print its name. Keep it: `P=$(ph new --right)`.
- What you open does not take his focus. A program that works for him from outside a pane, a script or a job without `PH_PANE`, counts as the owner, so there use `--no-focus` with `ph new` and `ph quick`. `ph focus`, `ph move`, `ph press` and `ph popup` do change what he looks at and types into: use them when he asked to see something.
- A command that fails exits with 1 and says why in one line on stderr. `ph COMMAND --help` is one command in full, without running it.
- With `--json` a command prints JSON. Use that and not the text laid out for a person. It goes before the program in `ph new` and before the prompt in `ph quick`.
- Do not run plain `ph` or `ph attach` in a pane: that is the whole window, for a person.

There are no permissions and no limits: nothing asks and nothing is refused, so the care is yours.

- Text you send lands where that program's cursor is. If a person or another agent is typing there, both are garbled. In a pane that is `blocked` it answers the question that is open.
- A pane's screen can hold passwords, keys and private text. Do not copy it further than your task needs.
- Closing a pane ends its program, with what it had not saved. `ph kill-server` ends them all.

## When you need the owner

When you stop for something only he can do, a decision, a yes, a login, run `ph needs "3 decisions wait for you: see plan.md"` before you end your turn. He is told in those words, and they stay on your pane until he types there, or the phantom gives you a yes that his mandate names; a turn that just ends looks finished to him. If it is a yes or a no that you want, say what each changes: `ph needs "may round 2 start?" --yes "it starts now" --no "it stops and waits"`. Use it as well when you can go on but want something from him. If it is settled in another way, `ph needs --done`. Not for work that is done, and not when you ask him with a question or a permission prompt of your own tool: those show by themselves.

When your work is done, say so with what shows it, as your last command: `ph done "41 tests pass, committed abc123"`. It is looked up before it is believed.

The phantom is the session behind the φ, which runs the others for the owner: in `ph ls --json` its pane has `phantom` true. If its message says that it started you, its answers are the ones you wait for. A yes in the owner's name counts only with a line of his mandate.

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

Open several sessions together, wait once for all of them, then write to all of them. Never `sleep` in between:

```sh
while read -r name folder id; do ph new -n "$name" -c "$folder" claude --resume "$id"; done < sessions.txt   # prints each name
ph wait shop infra docs --all --state idle,blocked --timeout 120   # prints: shop idle, a line for each
ph tell shop infra docs "Go on where you were."                    # prints: shop taken, a line for each
ph read shop infra docs                                            # each screen after a line: --- shop
```

If `ph wait` exits with 1, stderr names the pane and why: `ph read` that one, and go on with the others. If `ph tell` does, only the panes it names did not get the message: tell those again once the reason is gone.

If some of them are open already, or each belongs in a certain tab, use one `ph apply` in place of `ph new`, `ph move-pane`, `ph rename-tab` and `ph move-tab`. Name only the tabs you mean:

```sh
cat > window.json <<'END'
{"tabs": [
  {"name": "shop", "panes": [
    {"name": "shop-main", "folder": "~/code/shop", "session": "<id>", "about": "round 3, ends at the ADRs"},
    {"name": "shop-tests", "folder": "~/code/shop", "command": "make test", "place": "below"}]},
  {"name": "infra", "panes": [{"name": "infra-main", "folder": "~/code/infra", "session": "<id>"}]}
]}
END
ph apply --dry window.json   # what it would do; [] is nothing. Look for a "moved" that you do not want
ph apply window.json         # prints: [{"did":"opened","pane":"shop-main","tab":"shop"}, ...]
ph wait shop-main infra-main --all --state idle,blocked --timeout 120
```

If `ph apply` exits with 1, put right what stderr says and run the same line again: what was done is not done twice.

`ph quick --shell "make test"` runs a command in a new tab (`--right`: beside you), in your folder and in the owner's own shell, which stays open for you or for them to go on in.

Ask an agent that is open already, and get its answer: `ph tell p7 "How many tests are there?"`, which says who asks, submits it, types nothing into an open question and answers `taken`, `queued` or why not. A message that begins with `From ... (pane p3), not typed by the owner:` came to you that way: answer with `ph tell p3 TEXT`, and do not take it for the owner's word. Then `ph wait p7 --timeout 600`, then `ph read p7`.

`ph wait` ends on `blocked` too, so look at what it printed. `blocked, needs the owner: REASON` is a session that waits for him and not for you: do not answer in his name. With `--all`, wait again for a pane that was `blocked` once its question is answered.

He asks you to open a file for him to read or review: open it, wait until he closes it, and act on what he wrote.

```sh
ph view docs/plan.md --json        # {"pane":"p7","notes":"/Users/sam/.ph/notes/plan-1.txt"}
ph wait p7 --state closed          # returns when he closes it: run it in the background
cat /Users/sam/.ph/notes/plan-1.txt
# docs/plan.md:14: too long, cut this in two:
#     what it owns, and what it does not
#     > The daemon owns every pane, and so
# docs/plan.md:31: (unfinished) and here I would
#     > Later we add
```

The file is the signal: it is not there while the page is open, and it is there once the page is closed. So if `ph wait` says `no such pane` or that the program failed, read the file all the same. What is in it:

- Notes: each begins with the file and the line, then what he wrote. Further lines of it are set in by 4 spaces, and the text it is about comes last, after `>`. Act on them. `(unfinished)` is one that he was still writing when the page closed: ask before you act on that.
- `no notes`: he closed it and wrote nothing. Go on, but it does not say that he agrees.
- `closed early: ` and why, as the last line: it was not he who closed it. What he had written until then is above it.

Only Markdown takes notes. Code and a diff (`ph view --diff HEAD`) work the same way, but their file always says `no notes`, so ask him what he thinks. The page opens over your own pane and does not come to the front: if he is elsewhere it waits there, your row in his lists says `read docs/plan.md` until he closes it, and he is notified. So do not call `ph focus`, or `ph needs` for the same thing. Your pane runs on under it. One page at a time over a pane: a second is refused. `--full` puts it in front of him wherever he is, so use that only if he asked for it. Only open something when he asked: if he is in your pane, the page takes his keys while he may be typing. To show something in your own pane, `ph view --print FILE` prints it and takes nothing. A block marked `mermaid` is drawn if it is a flowchart, sequence or state diagram, so write those and no drawings made of characters.

Say what your session is about and where it ends, and again when that changes: `ph about "round 3, ends at the ADRs"`. It stands under your pane in the owner's lists, which is where he looks before he asks. Give a session that you open its line at once: `ph new -n parser -c ~/parser --about "research, ends at the ADRs" claude`.

The Mac is shared by all sessions, and enough of them building at once have brought it down. Builds, test suites and renders go through `ph heavy`: `ph heavy make test`. A command that mostly waits for a model does not, since it would keep one of the few slots from the others. `ph heavy` can wait long for its turn, so run it in the background if your shell tool has a limit. Run a bench, or anything whose time counts, without it: `make bench`. Under `ph heavy` its times are wrong.

The owner leaves and work goes on: `ph awake working` keeps the Mac awake and its screen unlocked while any agent works. `ph awake off` when he is back, if it was off before.

`ph wait --any` and `ph waiting` also name no pane when the Mac itself is in trouble: `needs: the load reached 113`. Then start nothing new, and have the sessions stop what they can. A login that is lost is the owner's to get back: `git push` and the agents' own logins fail until he has run `ph restart` in a new window.

You lead several sessions: do not ask each how it is. Leave one wait for all of them running in the background, end your turn, and its end wakes you:

```sh
ph wait --any                       # p7 still blocked: permission: edit main.go
                                    # since 1798229289000
ph wait --any --since 1798229289000 # the next time, with that number: nothing is lost in between
```

The first one, without a number, ends at once if a session needs the owner, is blocked, has failed or has stalled already, and says `still` of each. Only else does it wait. So always give the number after that, or the same ones end your wait again.

See who needs something, and what:

```sh
ph ls --json | jq -r '.[] | select(.state == "blocked") | "\(.pane) \(.program) \(.kind): \(.message)"'
```

List the panes that you opened, to close them when you are done:

```sh
ph ls --json | jq -r '.[] | select(.parent == env.PH_PANE) | .pane'
```

Work a program with a menu: `ph wait p7 --text production` until it is there, since keys sent before that are lost (a new shell is fine, it gets them when it is ready), `ph send p7 --key Down`, `ph wait p7 --text '> staging'` to see that it moved, `ph send p7 --key Enter`.

He says "check the dependencies every Saturday at 9". That is one command:

```sh
ph auto add deps-check --when "weekly sat 09:00" -c ~/code/shop --timeout 2h "Run the weekly dependency check skill"
# deps-check: every Saturday at 09:00, next 2026-12-26 09:00
ph auto --json | jq -r '.[] | select(.overdue) | "\(.name): \(.last.outcome) \(.last.reason)"'
ph auto log deps-check --json | jq '.[-1] | {outcome, reason, report, counters, log}'
```

Tell him the line it prints, so that he sees the time. The prompt is all the agent gets, and nobody may be there to answer it: what it may do is up to its own permissions, and one that asks waits in its pane. `ph auto run deps-check` tries it now. In a run, `$PH_RUN_DIR` is set, and the job says how it ended by writing `$PH_RUN_DIR/outcome`: first `ok`, `nothing-to-do`, `failed` or `blocked-on-owner`, then what you like, such as the path of a report and numbers as JSON. Put that in the prompt or in the skill it runs:

```sh
echo 'ok reports/2026-12-26.md {"new": 3}' > "$PH_RUN_DIR/outcome"
```

Without it a run is `ok` when the agent's turn is over, or its command exits with 0.

A run that ended with `failed` or `blocked-on-owner`, or was cut off twice, is unfinished: `ph waiting` has it until it is settled. With his answer, and only with his, `ph auto continue deps-check "the second one"` goes on in the run's own conversation; `ph auto dismiss deps-check` ends the matter. Do not start a fresh run for it. A continued run writes its `outcome` again, or it stays as it was.

Stop what runs in a pane, and go on in its shell: `ph send p7 --key C-c`.

## States

| State | Means |
|---|---|
| `working` | the agent works |
| `blocked` | it asks something: `kind` is `permission`, `question`, `auth` or `needs` (it said so with `ph needs`), `message` says what. `needs` can also stand beside `working` |
| `done` | it has finished, and the owner has not looked yet; then it is `idle`. Waiting for `done` works either way |
| `idle` | an agent that waits for a prompt |
| `error` | the agent, or the program the pane was opened with, failed |
| `unknown` | an agent that has not said its state yet |
| `none` | no agent: a shell or another program. Wait for its text, not its state |
| `quit`, `closed` | only from `ph wait`, with exit 1 unless you asked for it with `--state`: the agent is gone and its pane is a shell again, or the pane is gone. For a program that failed it is `error` |

The subagents of another agent: `children` in `ph ls --json` has, for each that its agent reports, an `id`, a `name`, a `state`, the `question` it asks and `since` when (seconds, as `date +%s`). Claude Code reports its own, at any depth but without saying whose child one is, and its background commands too; Codex and Copilot report none, so an empty list there does not say that none runs. A subagent that waits for a permission makes its pane `blocked`, with its name first in `message`, so `ph wait` ends there as for the agent itself. What a subagent found out is not in ph: its result goes to the agent that started it, so ask that one.

```sh
ph ls --json | jq -r '.[] | .pane as $p | .children[] | "\($p) \(.name): \(.state) \(.question)"'
```

Wait with `ph wait`, never with `sleep` and `ph read` in a loop. Give it a `--timeout`, shorter than the limit that your own shell tool has for a command, and wait again if it runs out; it says then what state each pane is in.

## Commands

### Look around

- `ph ls`: every pane: its tab (0 and hidden for one that ph hide took out of the row), program, folder, state, and what its agent asks or does. With --json also the command it was opened with (command, an array as it was given; for a shell the default one), how its program ended if the pane is still there (exit: 3 for that status, sig9 for a signal, empty while it runs; one that ends with 0 closes its pane), the project it is in (project: a repository's folder, that the shell or the agent in it was started in; it stays when the folder changes; empty if that was none), the pane whose command opened it (parent, empty if that was none), whether its shell waits for a command (shell), whether it is the phantom, the session behind the φ (phantom; its tab is 0), and the subagents that its agent reports (children, since: the second it came into its state). Every pane also has stuck, a list of pids, while a program of a closed pane does not end: open no more panes then and tell the owner, since macOS may need a restart. Prints the tabs and their panes, laid out for a person. `--json`: `[{"pane":"p2","tab":1,"tab_name":"shop","program":"claude","command":["claude"],"exit":"","shell":false,"folder":"/path/src","project":"/path","state":"blocked","kind":"permission","message":"tests: approve Bash: make","about":"round 3, ends at the ADRs","needs":"","yes":"","no":"","why_done":"","waiting_since":1798229289,"children":[{"id":"a1","name":"tests","state":"blocked","question":"approve Bash: make","since":1798229289}],"session":"<id>","parent":"p1","phantom":false,"focused":false,"zoomed":false,"over":"","temporary":false,"hidden":false}]`
- `ph waiting [--history [TEXT]]`: what waits for the owner, the newest first, the same rows as his sidebar. It asks something, says that it needs him (ph needs), has failed or ended while it worked, or has finished and he has not looked yet. A row stays whatever its pane shows next, until he answers there, the need is settled, it goes on, or he opens what is to read; its state is gone if its pane is. --history: what has left the list, the last first, with TEXT only what has these words; its --json has since, left and how. A run of ph auto that stopped short is among them until it is finished or dismissed, also when its pane is gone (pane is empty then, and run_id says which). The Mac itself is among them, with no pane, while its load is above 100 or ph has lost the login. C-a N goes to one after the other. Prints a line for each: pane, tab, state, for how long, and what it says. `--json`: as ph ls for these, with waiting_since in seconds, as date +%s, who, and group: holds (it holds up work), broke (it broke off), read (to read).
- `ph files <pane> [FOLDER]`: what is in the folder that a pane works in, or in a FOLDER of it: to see whether what its session calls done is there. Prints names, then what is not committed and the last 5 commits.
- `ph about [<pane>] TEXT`: say in one line what the session in a pane (default: this one) is about and where it ends: "round 3, ends at the ADRs". It stands under the pane in the sidebar, the overview and ph ls until it is changed; an empty TEXT takes it away. TEXT in quotes.
- `ph feed [NAME]`: for a program that stays connected (docs/plugins.md): each line of its input, one object of JSON, shows something in ph until it ends. NAME is the plugin it is of; without one it only listens. Prints a line of JSON for each thing that happens, and for each wrong line.
- `ph plugins`: the plugins in ~/.ph/plugins (docs/plugins.md): the command, the key and the kinds of file that each one has, how its feed is and what that shows now, and what is wrong with its plugin.conf, its programs or its key, with what to do about it. Prints for each its name and about line, what it has, and a line for each problem. `--json`: `[{"name":"todo","about":"...","folder":"/path","command":"ph todo","key":"C-a t","opens":["gltf"],"feed":"running","entry":"3 open","status":"","refused":"","rows":[{"pane":"...","name":"...","state":"blocked","message":"...","open":false}],"problems":["..."]}]`
- `ph plugins restart NAME`: start the feed of a plugin again, or for the first time if ph has not started since it was put there.
- `ph skill`: print the skill that teaches an agent to use ph; ph --skill too. Prints the skill.
- `ph help [COMMAND]`: every command, or one; so does ph COMMAND --help. Prints this.

### Open a pane or an agent

- `ph new [--right [PANE] | --below [PANE]] [-c DIR] [-n NAME] [--about TEXT] [--env NAME=VALUE]... [--no-focus] [--hidden] [COMMAND ARGS...]`: a pane in DIR (default: here) running COMMAND (default: your shell), in a new tab, or right of or below PANE (default: this one). From a pane it leaves the owner where he is; a program outside of any pane says --no-focus for that. --hidden is ph hide at once. --about is as ph about. --env gives the program a variable, which the pane has again after a restart: the value is saved in plain text in layout.json, so never a password or a key. Its own options come before COMMAND; -- ends them. Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph apply [--dry] FILE | -`: open and arrange many panes in one call, from one JSON document (- is the standard input): {"tabs":[{"name":"shop","panes":[{"name":"shop-main","folder":"~/shop","about":"ends at the ADRs","session":"<id>"},{"name":"shop-tests","folder":"~/shop","command":"make test","place":"below"}]}]}. Tabs in their order, and in each its panes. A pane needs a name; folder (default: here, or that of its session), about, and session to resume or command to type into its shell are optional; place is right (the default) or below, seen from the pane before it, and with "hidden":true it is in no tab of the row (ph hide). What is open already, by its session or else its name, is not opened again, but moved to its tab if it is in another. A tab is known by its name, or by its panes. Nothing is ever closed, tabs that it does not name stay, and ph does not keep it: the same document again does nothing, unless something was closed or moved since. --dry only says what it would do. It returns before the agents are ready: ph wait P1 P2 --all --state idle. Prints what it did, as JSON, and [] if there was nothing to do.
- `ph popup [--size 80x80] [--at 50x50] [--title TEXT] [-c DIR] [--env NAME=VALUE]... [COMMAND ARGS...]`: a pane that floats over the tab in front and takes the keys until COMMAND ends (default: your shell) or Escape closes it. Size and place in percent. One at a time. Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph view [--split | --tab | --full] [--line N] FILE`: a file for him to read, over this pane while its program runs on, or beside it, in a tab, or over the whole tab (--full). It never comes in front of him: if he is in another pane it waits over yours, and your row says so until he closes it. Markdown as a page, code with its colours. In a page he can leave notes with c. The file it names appears once the page is closed, with each note, its line and the text it is about, or with the line "no notes", or, if he did not close it himself, with "closed early: " and why as the last line. HTML and pictures open outside of ph. Prints the pane's name, then the path of the file that appears when it is closed, then a line that says so. `--json`: `{"pane":"p5","notes":"/path/notes/plan-1.txt"}`
- `ph view --diff REF [FILE]`: what has changed since a commit, in the same way. A diff and code take no notes, so their file only says that he has closed them. Prints the pane's name, then the path of the file that appears when it is closed, then a line that says so. `--json`: `{"pane":"p5","notes":"/path/notes/plan-1.txt"}`
- `ph view --print [--all] [FILE]`: Markdown as a page into the output here, as cat would, also from a pipe; the first 240 rows, or --all. In a terminal without pictures it is coloured text. Prints the page.

### Type, wait, read

- `ph send <pane>[,<pane>...] [TEXT] [--key KEY]... [--enter]`: type TEXT into a pane, or into several with commas between them (p3,p4), then press the keys, then Enter with --enter. KEY is Enter, Escape, Tab, Space, Backspace, Up, Down, Left, Right, Home, End, PageUp, PageDown or a character, with C-, M- or S- before it: C-c, S-Tab.
- `ph tell <pane>... TEXT`: a message for the agents in these panes, typed and submitted in one step, with who sends it on its first line. Nothing is typed where a question is open, where the owner typed in the last 10 seconds, or where no agent runs: that pane is named with the reason, the others get it, and the exit code is 1. A session that needs the owner (ph needs) gets it, and needs him still. TEXT in quotes, of any length. Prints for each pane its name and taken (its agent began a turn with it) or queued (it was busy, and has it when its turn ends). `--json`: `[{"pane":"p7","answer":"taken","why":""},{"pane":"p9","answer":"","why":"no such pane p9"}]`
- `ph tell <pane> --yes LINE TEXT`: a yes in the owner's name, only from the phantom's own pane, and only if the Who line of mandate.md in ph's folder names "the phantom" and it has a line with that number; only the owner writes that file. It adds a line to mandate-ledger.md beside it (when, who asked and for what, the answer, which line), one for each yes, and one more only if it did not arrive, and tells that session to read the mandate for itself. What the session needs the owner for (ph needs) is over once it has the yes. Else nothing is sent. Prints the same. `--json`: the same.
- `ph read <pane>... [--history]`: the visible text of a pane, or of several (--history: scrollback too). Prints the text; of several panes each after a line with its name: --- p5. `--json`: `{"text":"..."}, or of several [{"pane":"p5","text":"..."}]`
- `ph wait <pane>... [--state S[,S2]] [--text TEXT] [--any | --all] [--timeout SECS]`: wait until one of the panes (--all: every one) is in one of the states (default: done,blocked,error), or has TEXT on its screen. A session that needs the owner (ph needs) is blocked to it, also while it works, and the reason is printed. The states are those of ph ls: working blocked done idle error unknown none. After ph send it waits for what comes of that, not for the state from before. It ends at once, with exit 1, if a pane is closed, its agent quit or its program failed; and on the timeout. Prints the state or the text that ended it; with several panes a line for each, its name first. `--json`: `[{"pane":"p5","state":"done","text":false,"ok":true}]`
- `ph done PROOF`: say that your work is done, and what shows it, in one line: "41 tests pass, committed abc123". It stands on your row once your turn has ended, and whoever waits for you gets it. Run it last. Not when you wait for something: that is ph needs.
- `ph needs REASON | --done`: say that your session needs the owner, and for what, in one line: he is told, and REASON stands on your row until he types Enter in your pane, or the phantom gives you a yes under his mandate. Also while you go on working. --done takes it back, when it is settled in another way.
- `ph needs REASON --yes TEXT --no TEXT`: the same for a yes or a no that you want, with what each would change, in a few words.
- `ph wait --any [--since NUMBER] [--stall SECS] [--until HH:MM | --timeout SECS]`: wait for all other panes at once, for whoever leads other sessions: until an agent is done, blocked, failed, quit, closed, needs the owner (p5 needs: 3 decisions wait, also while it works) or the Mac itself is in trouble (no pane; needs: the load reached 113), or an agent is stalled, which is that it works for 1800 seconds, or SECS, with no turn ended, no commit in the repository or worktree it is in, and no worker of its own started or finished. Without --since it first looks at what stands already: if a pane needs the owner, is blocked, has failed or has stalled, or the Mac is in trouble, it ends at once with those, each with the word still, and else it waits. With --since and the number of the last answer it ends at once if something has happened after that and does not say again what stands, so nothing is lost between two waits and nothing is told twice. With --until it ends at that time in any case, by the clock of this Mac (local time; the next time it is HH:MM, or "2026-12-27 07:30"), with the line time: 07:30. No wait outlives a restart of ph. Prints a line for each thing that happened (p5 done, p7 blocked: permission: edit main.go) or that stood before a wait without --since (p7 still blocked: permission: edit main.go; in JSON "standing":true), then a line with the number to go on from: since 1798229289000; and with --stall or --until a line that says them again: with --until "2026-12-27 07:30". `--json`: `{"since":1798229289000,"events":[{"pane":"p7","why":"blocked","kind":"permission","message":"edit main.go"}]}`
- `ph copied`: what was last copied in ph, with the mouse or in copy mode. Prints the text. `--json`: `{"text":"..."}`

### Arrange and close

- `ph close <pane>...`: close panes and end their programs; a temporary one is discarded, and held for a day.
- `ph close-tab <tab>`: close every pane in a tab. A tab, here and below, is its number, its name if no other has that, or last.
- `ph focus <pane> | --tab <tab>|next|previous | --waiting`: bring a pane to the front, or a tab, or the pane that has waited longest for you. It moves what you look at, whoever asks. Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph move left|right|up|down [<pane>]`: focus the pane next to this one, or to <pane> (for an editor at its edge; docs/guide.md has the lines for Neovim).
- `ph hide <pane>...`: take sessions out of the tab row while they run on. Each still asks him as before, but its end makes no notification; he finds it under hidden in the overview, and going there is a visit: it is hidden again once he leaves. The panes of a tab that are not named stay.
- `ph show <pane>...`: give hidden sessions a tab again, the last one.
- `ph zoom <pane> [--off]`: a pane floats over nearly all of its tab and is in front there, or goes back to its place. The tab in front stays: ph focus after it brings the pane into view, still zoomed.
- `ph resize <pane> left|right|up|down [CELLS]`: move the nearest line beside or below a pane that way, by 5 cells or CELLS. The sidebar's width: ph look width=40.
- `ph move-pane <pane> [<tab>] [--below]`: move a pane, with its program, to a tab of its own, or into a tab, right of or below the pane in front there. Prints the number of its tab. `--json`: `{"tab":3}`
- `ph swap-pane <pane> [--back]`: a pane changes places with the next pane of its tab, or with the one before, going round at the ends; both keep their programs.
- `ph layout <tab> [next|columns|rows|main-left|main-top|tiled|own]`: arrange all panes of a tab: side by side, one above the other, the one in front large at the left or on top and the rest beside or under it, or in a grid. next, the default, goes round them, and own is how they were before. Programs keep running and are told their new size. Prints which one it is now. `--json`: `{"layout":"tiled"}`
- `ph move-tab <tab> <to>`: move a tab to another place in the row: a number, or last.
- `ph rename-tab <tab> [NAME]`: name a tab (without NAME: after its first pane's folder).
- `ph press KEY`: press a key of ph's own (ph keys lists them) in the window used last. C-a in it is ph's prefix, also if that was changed: C-a w for the overview, C-a a for the automations, C-a S for the settings, C-a f for the palette, C-a d to detach.

### Find past sessions and projects

- `ph find [WORDS] [--sessions | --projects] [--agent A] [--project DIR] [--live] [--temporary] [--all]`: agent sessions, past and running, and projects that have all the words. Looks in titles, folders and all you typed (--all: also what agents ran by themselves; --live: only what is open). Prints one a line, its id first, the best match first. `--json`: `[{"kind":"session","id":"<id>","title":"...","agent":"claude","project":"/path","folder":"/path","changed":1790000000,"turns":4,"last_prompt":"...","match":"...","pane":"p5","state":"idle"}]`
- `ph show <id>`: what a session was about, or what happened in a project. Prints the text. `--json`: as find for this one, with "prompts" and "reply"; a project has "all", its sessions.
- `ph open <id> [--tab | --right [PANE] | --below [PANE] | --here]`: resume a session, or open a shell in a project, in a new tab, beside a pane or in this one. If the session runs in a pane already, that pane's name, and nothing is opened. Prints the pane's name. `--json`: `{"pane":"p5"}`

### Temporary work

- `ph quick [--right [PANE] | --below [PANE] | --tab] [--agent claude|codex|copilot | --shell] [-c DIR] [--no-focus] [PROMPT]`: start an agent with PROMPT in a new tab: Claude Code in a temporary folder (or in DIR). With --shell PROMPT is a command, in one pair of quotes: it runs in the owner's shell, here (or in DIR), and the shell stays open. --no-focus as for ph new. Without PROMPT, a box to type it in (C-a Space). Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph keep [<pane or session>] [--name NAME] [--to DIR]`: a temporary session stays: it gets a name, and its folder moves to ~/.ph/kept, or to DIR. Prints where it is now. `--json`: `{"folder":"/path"}`
- `ph tmp list`: temporary work that is open, was left behind, or was discarded and is still held. Prints one a line. `--json`: `[{"name":"...","key":"...","pane":"p5","session":"<id>","folder":"/path","files":2,"changed":1790000000,"held":null}]`
- `ph tmp restore [NAME]`: what was discarded comes back in a new tab (without NAME, the latest); after a day it is deleted. Prints the pane's name. `--json`: `{"pane":"p5"}`
- `ph tmp clean [--older-than 7d]`: discard what was left behind. Prints how many. `--json`: `{"discarded":2}`

### Automations

- `ph auto`: agents and commands that ph starts by itself at set times. A run that ended with failed, blocked-on-owner or interrupted, and was not started again, is unfinished until auto continue or auto dismiss, whatever runs after it. Prints a line for each: when, how its last run went, when the next is, whether it is overdue. `--json`: `[{"name":"deps-check","when":"weekly sat 09:00","says":"every Saturday at 09:00","next":1790000000,"paused":false,"overdue":false,"error":"","agent":"claude","model":"","folder":"/path","prompt":"...","cmd":"","skip_if":"","timeout":7200,"resume":true,"file":"/path","registered":false,"last":{a run},"running":{a run},"unfinished":[{a run}],"pane":"deps-check","state":"working"}]`
- `ph auto add NAME --when WHEN [--agent claude|codex|copilot] [--model ID] [-c DIR] [--skip-if CMD] [--timeout 2h] [--resume no] PROMPT`: run an agent with PROMPT in DIR (default: here); for a person, ph auto add alone is a box to type it in. WHEN is hourly, "daily 07:00", "weekly sat 09:00" or five fields of cron, in local time. --model takes a whole model id. --skip-if is a cheap command that runs first: if it exits with 0 there is nothing to do and no agent is started. Over its --timeout a run is ended. A run that was cut off by a restart is resumed once, or not with --resume no. One that was missed, since the Mac slept, runs once when it is awake. Prints when it will run, in words, and the next time. `--json`: as ph auto for this one.
- `ph auto add NAME --when WHEN --cmd COMMAND [-c DIR]`: the same with a command in the owner's shell in place of an agent. Prints the same. `--json`: the same.
- `ph auto add FILE.conf`: take one that is declared in a file of key = value lines (when, agent, model, folder, prompt, cmd, skip-if, timeout, resume), beside a skill in a repository for example. The file stays where it is and is read at each run. Its folder is seen from the file. Prints the same. `--json`: the same.
- `ph auto edit NAME [--when WHEN] [any option of add] [PROMPT]`: change what is said, in its file; an empty value takes an option out. For a person, ph auto edit NAME alone is a box with what it has. Prints the same. `--json`: the same.
- `ph auto run NAME`: run it now. Its pane is in the tab auto and has its name, and nobody's focus moves. Prints the id of the run. `--json`: the same, with run_id.
- `ph auto continue NAME [ANSWER]`: go on with its unfinished run, the latest, in its own conversation and as the same run, with ANSWER as what the owner says to it. An error if it was a command or left no conversation. Prints the id of the run. `--json`: the same, with run_id.
- `ph auto dismiss NAME`: its unfinished runs need the owner no more. Nothing runs. `--json`: the same.
- `ph auto pause|resume NAME`: stop starting it, and go on. What was due meanwhile is not made up for. `--json`: the same.
- `ph auto log NAME [RUN]`: how its runs went. Outcomes: ok, nothing-to-do, failed, blocked-on-owner; interrupted when ph was stopped; missed and skipped when it was due and did not run. Prints its runs, the latest last, and all that happened to one that was cut, continued or dismissed; with RUN what was on the screen of that one. `--json`: `[{"run_id":"deps-check-20261226-0900","name":"deps-check","trigger":"clock","scheduled_at":1790000000,"start":1790000000,"end":1790000300,"exit":0,"outcome":"ok","reason":"","agent":"claude","model":"","session":"<id>","folder":"/path","log":"/path","report":"/path","counters":{},"resumed_from":"","trail":[{"at":1790000300,"what":"blocked-on-owner","why":"which of the two"},{"at":1790003600,"what":"continued","why":"the second"}]}]`
- `ph auto rm NAME`: forget it. What its runs left stays, and so does a file in a repository. `--json`: `{"name":"deps-check"}`

### The Mac

- `ph heavy COMMAND ARGS...`: run a build, a test suite or a render so that the Mac stays usable: it waits while the load is above 40 (HEAVY_LOAD) and until one of 6 slots (HEAVY_SLOTS) for the whole Mac is free, and says so once on stderr, then runs COMMAND here at low priority with 2 parallel jobs for cargo and make, and exits as it does. Not for a command that mostly waits, as for a model: it would keep a slot. Not for a bench or anything that is timed: the low priority makes short waits 5 times as long. Prints what the command prints.
- `ph awake [on | off | working]`: keep the Mac awake and its screen unlocked: on, or working: only while an agent works. Kept for next time, and while it does the status line says awake. A closed lid still puts it to sleep. Prints on, off or working, and with working whether it is awake now.

### For the person at the screen

`ph attach`, `ph finder`, `ph keys`, `ph phantom`, `ph p`, `ph ph`, `ph a`, `ph project`, `ph look`, `ph notify`, `ph kill-server`, `ph restart`, `ph setup`, `ph version`. They need a person, change how ph looks and works for him, or end it: leave them unless he asks. `ph help COMMAND` says what each does, and `ph setup --check` and `ph notify log` change nothing.

## When something goes wrong

- `no such pane`: it was closed, or the name is wrong. `ph ls --json` has them all.
- `no daemon on ...`: you are not inside ph. Do not start one.
- `the name of the pane is empty`: the command before, which should have printed the name, has failed. Nothing was done.
- `the agent in p7 has quit`: its pane is a shell again. `ph read p7` shows what it said last.
- An agent you started is `blocked`: read what it asks (`ph read`). `message` in `ph ls --json` often says more than the screen, as the name of a file. If the answer is within your task, send what the screen offers (`ph send p7 y --enter`, or `--key Down --key Enter` in a menu). If not, tell the owner the pane and the question.
