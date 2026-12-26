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

{{commands}}
## When something goes wrong

- `no such pane`: it was closed, or the name is wrong. `ph ls --json` has them all.
- `no daemon on ...`: you are not inside ph. Do not start one.
- `the name of the pane is empty`: the command before, which should have printed the name, has failed. Nothing was done.
- `the agent in p7 has quit`: its pane is a shell again. `ph read p7` shows what it said last.
- An agent you started is `blocked`: read what it asks (`ph read`). `message` in `ph ls --json` often says more than the screen, as the name of a file. If the answer is within your task, send what the screen offers (`ph send p7 y --enter`, or `--key Down --key Enter` in a menu). If not, tell the owner the pane and the question.
