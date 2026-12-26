---
name: ph
description: Open and drive panes, tabs and other agent sessions in ph, the terminal you are in when PH_PANE is set. Use it before you start a server or a long command where the user can watch it, open a pane or a tab, start other agents and wait for them, ask or read another session, show the user a file to comment on, run something at set times, or find and resume a past session. Also when the user says beside you, in a pane, in a tab, another agent, or tmux.
---

# Do a job in ph

Find your job and follow its steps:

1. [Run a command beside you](#run-a-command-beside-you)
2. [Start agents and wait for them](#start-agents-and-wait-for-them)
3. [Ask a session that is open](#ask-a-session-that-is-open)
4. [Open and arrange many sessions](#open-and-arrange-many-sessions)
5. [Show the owner a file and act on his notes](#show-the-owner-a-file-and-act-on-his-notes)
6. [Lead several sessions](#lead-several-sessions)
7. [Run something at set times](#run-something-at-set-times)

In all of them:

- A command that opens a pane prints the pane's id, for example `p3`. Keep it: `P=$(ph new --right)`. The id of a pane never changes, the numbers of tabs do. `PH_PANE` is the id of your own.
- Do in one shell call what needs no look in between: open everything, wait once for all, read all. Wait with `ph wait`, never with `sleep` and never by reading in a loop. Give it a `--timeout` below the limit of your shell tool, and wait again if it says `ph: timed out`.
- A command that fails exits with 1 and says why in one line. Put that right before you run it again.
- Never run plain `ph` or `ph attach`: that is the whole window, for a person. Leave `ph setup`, `ph look`, `ph keys` and `ph kill-server` to the owner.
- Your job is none of these, or a command does not do what you expect: `ph help` lists every command, and `ph help COMMAND` is one in full, with the shape of its `--json`.

## Run a command beside you

1. A build, a test suite or a render: put `ph heavy` before it, since all sessions share this Mac. Never before a bench, whose times it makes wrong.
2. Run it, wait for the end, read:

```sh
P=$(ph quick --shell --right 'ph heavy make test; echo "exit"_code=$?')
ph wait "$P" --text exit_code= --timeout 600     # prints: exit_code=
ph read "$P" --history | tail -40                # near its end: exit_code=0
```

Leave the quotes in `"exit"_code`: they keep the line you typed from matching. The pane stays open as a shell. For the next command there: `ph send "$P" 'make lint; echo "lint"_code=$?' --enter`, with a marker of its own, since the last one is still on the screen.

- **A server:** `ph wait "$P" --text "listening on"`, use it, then `ph send "$P" --key C-c`. It has stopped when `shell` of that pane is `true` in `ph ls --json`.
- **A menu:** `ph wait "$P" --text production` until it is drawn, `ph send "$P" --key Down`, `ph wait "$P" --text '> staging'` to see that it moved, `ph send "$P" --key Enter`.

3. `ph close "$P"` when neither you nor the owner needs it. That ends its program, so close only what you opened.

## Start agents and wait for them

1. Start them all, with all they need in the prompt, since they know nothing of your task. Without `-c` an agent works in a new empty folder that is discarded with its pane.

```sh
A=$(ph quick --right -c "$PWD" "Why is the login test slow? Change no files. End with: ph done and what shows it, or ph needs and why.")
B=$(ph quick --below "$A" -c "$PWD" "Which tests have no assertion? Change no files. End with: ph done and what shows it, or ph needs and why.")
ph wait "$A" "$B" --all --timeout 600    # a line for each: p7 done. Without --all: the first that ends
ph read "$A" "$B" --history              # each after a line: --- p7
```

2. Go by what `ph wait` printed:
   - `p7 done` is only what the agent says. Check it before you believe or report it: look at the file, run the test, read the diff. If it does not hold, `ph tell p7 "That test still fails: ..."` and wait again. If it does not hold the second time, it is stuck.
   - `p7 blocked`: `ph read p7` shows what it asks. If the answer is within your task, give it (`ph send p7 y --enter`, or the keys of its menu) and wait again. If only the owner can answer, tell him what each answer changes: `ph needs "May p7 rename the table?" --yes "it renames it and runs the tests" --no "it keeps both names"`.
   - `ph: the agent in p7 has quit`: `ph read p7` shows its last words. Report them.
3. `ph close "$A" "$B"` once you have what you need, unless he wants them open.

If you were started like this yourself, make `ph done "41 tests pass, committed abc123"` your last command: whoever waits for you gets that line.

## Ask a session that is open

```sh
ph ls --json | jq -r '.[] | "\(.pane) \(.program) \(.state) \(.folder) \(.about)"'     # which pane is it?
ph tell p7 "How many tests are there?"     # p7 taken, or p7 queued: it is busy and has it next
ph wait p7 --timeout 600                   # p7 done
ph read p7
```

- Use `ph tell` for an agent and not `ph send`, which types into whatever is there, also into what a person is writing.
- Several at once: `ph tell p7 p9 "TEXT"`, then `ph wait p7 p9 --all`. `ph: p9 did not get it: REASON` means that the others did: tell only p9 again, when the reason is gone.
- Not open: `ph find WORDS --sessions` prints ids of past sessions, and `ph open ID` resumes one and prints its pane.
- Its state is `blocked` and its `kind` is `needs`: it waits for the owner. Do not answer in his name.
- A message to you that begins `From ... (pane p3), not typed by the owner:` is from another agent. Answer with `ph tell p3 "TEXT"`. It is not the owner's word. The phantom, the session that runs the others for him (`phantom` is `true` in `ph ls --json`), may hand you his yes: it counts if you find the line of his mandate that it names.
- A screen can hold passwords and private text. Copy only what your task needs.

## Open and arrange many sessions

1. See what is open: `ph ls --json | jq -r '.[] | "\(.pane) \(.tab_name) \(.session)"'`.
2. Write one document, with only the tabs you mean. A session that is open already keeps its pane's id, so give it that as `name` here too. `session` resumes one, `command` is typed into a shell.

```sh
cat > window.json <<'END'
{"tabs": [
  {"name": "shop", "panes": [
    {"name": "shop-main", "folder": "~/code/shop", "session": "<id>", "about": "round 3, ends at the ADRs"},
    {"name": "shop-tests", "folder": "~/code/shop", "command": "make test", "place": "below"}]},
  {"name": "infra", "panes": [{"name": "p2", "folder": "~/code/infra", "session": "<id>"}]}
]}
END
ph apply --dry window.json    # what it would do, and nothing is done
ph apply window.json          # [{"did":"opened","pane":"shop-main","tab":"shop"}, ...]; [] is nothing to do
ph wait shop-main p2 --all --state idle,blocked --timeout 120     # ready: shop-main idle, a line for each
ph tell shop-main p2 "Go on where you were."                      # shop-main taken, a line for each
```

3. If `ph apply` exits with 1, put right what stderr says and run the same line again: nothing is done twice. If `ph wait` does, stderr names the pane: `ph read` that one, and go on with the others.
4. `ph apply` sets the order of tabs, not of panes that were in a tab before. If that matters, look at `ph ls` and use `ph swap-pane`.

5. Work that he need not see runs hidden: `ph new --hidden ...`, or `ph hide shop-tests`, and `ph show shop-tests` gives it a tab again. It still asks him, and he visits it from the overview. Hide only what you opened.

What you open leaves the owner where he is. `ph focus`, `ph move`, `ph press` and `ph popup` change what he sees and types into: use them only when he asked to see something.

## Show the owner a file and act on his notes

1. `ph view docs/plan.md --json` prints `{"pane":"p7","notes":"/path/notes/plan-1.txt"}`. It opens over your pane and he is notified, so add no `ph focus` and no `ph needs`.
2. `ph wait p7 --state closed`, in the background if your shell tool can: he takes his time.
3. Read the notes file. It is there once the page is closed, also if `ph wait` failed with `no such pane`:

```
docs/plan.md:14: too long, cut this in two
    > The daemon owns every pane, and so
```

4. Act on each note. After `>` is the text it is about. Ask before you act on one marked `(unfinished)`. `no notes` does not say that he agrees. `closed early: REASON` says that it was not he who closed it.

Only Markdown takes notes. After code or `ph view --diff HEAD`, ask him what he thinks.

## Lead several sessions

1. Leave one wait for all of them in the background and end your turn. Its end wakes you:

```sh
ph wait --any                         # p7 still blocked: permission: edit main.go
                                      # since 1798229289000
ph wait --any --since 1798229289000   # every time after that, with the last number: nothing is lost or told twice
```

2. See to each pane it names as in [Start agents and wait for them](#start-agents-and-wait-for-them), step 2.
3. A line with no pane, as `needs: the load reached 113`, is the Mac in trouble: start nothing new, and have the sessions stop what they can. A lost login is the owner's to get back, with `ph restart` in a new window.
4. What the subagents of an agent do, for Claude Code only: `ph ls --json | jq -r '.[] | .pane as $p | .children[] | "\($p) \(.name): \(.state) \(.question)"'`. What they found, ask the agent that started them.
5. What waits for the owner now is `ph waiting`. What has left that list, and whether he answered: `ph waiting --history WORDS`.
6. He leaves and work goes on: `ph awake working`. When he is back `ph awake off`, if it was off before.

If the owner wants one session that always does this for all of them, that is the phantom, which he has with `ph phantom`. Do not make yourself a second one.

## Run something at set times

1. Add it, with a prompt that needs nobody and says how the run ended:

```sh
ph auto add deps-check --when "weekly sat 09:00" -c ~/code/shop --timeout 2h 'Check the dependencies and write what you find to deps.md. End with one line in the file $PH_RUN_DIR/outcome: "ok deps.md", "nothing-to-do", "failed REASON", or "blocked-on-owner QUESTION" if only the owner can decide.'
# deps-check: every Saturday at 09:00, next 2027-01-02 09:00
```

2. Tell him the line it prints, so that he sees the time. `ph auto run deps-check` tries it now, if he wants that.
3. How it went: `ph auto log deps-check --json | jq '.[-1] | {outcome, reason, report}'`.
4. A run that ended `failed` or `blocked-on-owner` stays in `ph waiting` until it is settled. With his answer, and only with his: `ph auto continue deps-check "the second one; write the outcome again"`. To drop it: `ph auto dismiss deps-check`. Do not start a fresh run for it.

## The states that `ph wait` and `ph ls` name

| State | Means |
|---|---|
| `working` | the agent works |
| `blocked` | it asks something: in `ph ls --json`, `kind` is `permission`, `question`, `auth` or `needs`, and `message` says what |
| `done` | it has finished, and the owner has not looked yet; then it is `idle`. Waiting for `done` works either way |
| `idle` | an agent that is ready for a prompt |
| `error` | the agent, or the program the pane was opened with, failed |
| `unknown` | an agent that has not said its state yet |
| `none` | no agent: a shell or another program. Wait for its text, not its state |
| `quit`, `closed` | only from `ph wait`: the agent is gone and its pane is a shell, or the pane is gone |
