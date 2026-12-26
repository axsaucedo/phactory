---
name: ph
description: Start another agent as a session in ph and wait for it, and do every other job that needs more than your own pane, whenever PH_PANE is set. Use it when you want to delegate work to a worker, a subagent or another Claude, Codex or Copilot that may outlast your turn, or run several agents in parallel; run a server, a build, tests or another long command beside you and learn how it ended; ask, steer or read a session that is open; find and resume a past session; open and arrange many sessions or tabs at once; hide a session or show it again; show the owner a page or a plan and act on his comments; lead several sessions and see which is blocked, stuck or done; or run something at set times, as every morning. Also when anyone says coordinator, worker, worker, delegate, spawn, in the background, in parallel, beside you, pane, tab, split or tmux.
---

# Do a job in ph

You are the worker of the session that started you and the master of each one that you start. A main session, which leads a project, hands its work to workers with job 1. A worker starts none, unless its brief says so, and uses the other jobs.

Find your job and follow its steps:

1. [Start a worker and wait for it](#start-a-slave-and-wait-for-it)
2. [Run a command beside you](#run-a-command-beside-you)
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

## Start a worker and wait for it

1. Is the result there within this turn, and he need not see it? A built-in subagent will do. Else:
2. Write its brief to a file outside of its worktree, since it knows nothing of your talk:
   - the goal, in the owner's words where you have them, and what is known already;
   - where it ends, and what shows that: "tests green and committed", "stop at the plan";
   - where it works: a worktree of its own, from a main that you brought up to date;
   - what it must not do: merge, push, download, spend, touch his settings, and whether it may start sessions;
   - how it reports: `ph done` with the proof as its last command, `ph needs` at once when it is stuck or has a question.
3. Start them all in one call, hidden, and wait once:

```sh
git worktree add -q .github/worktrees/login -b fix/login origin/main
ph new --hidden -n login -c .github/worktrees/login --about "slow login test, ends at tests green" claude "Read your brief at $PWD/tmp/login.md and follow it."
ph new --hidden -n docs -c "$PWD" --about "stale pages in docs, ends at a list" claude "Read your brief at $PWD/tmp/docs.md and follow it."
ph wait login docs --timeout 600     # the first that ends: login done. With --all every one, a line for each
ph read login docs                   # each after a line: --- login
```

   If your shell tool can run in the background, run `ph wait` there and end your turn: its end wakes you. If `ph read` shows that Claude Code asks whether to trust the folder, that is the owner's to answer: `ph needs "Do you trust FOLDER? login waits for it"`.
4. Go by what `ph wait` printed:
   - `login done` is only what it says. Check the commit, run the test, read the diff. If it does not hold, `ph tell login "That test still fails: ..."` and wait again. If it does not hold the second time, it is stuck.
   - `login blocked`: `ph read login` shows what it asks. If the answer is within your task, give it (`ph send login y --enter`, or the keys of its menu) and wait again. If only the owner can answer, tell him what each answer changes: `ph needs "May login rename the table?" --yes "it renames it and runs the tests" --no "it keeps both names"`.
   - `ph: the agent in login has quit`: report its last words, from `ph read login`.
5. `ph close login docs` once you have what you need, unless he wants them open.

A short question to an agent that he may watch goes beside you, with no brief: `A=$(ph quick --right -c "$PWD" "Which tests have no assertion? Change no files. End with: ph done and what shows it.")`, then steps 3 to 5 with `"$A"`. Without `-c` it has an empty folder that goes with its pane.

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
- A message to you that begins `From ... (pane p3), not typed by the owner:` is from another agent. Answer with `ph tell p3 "TEXT"`. It is not the owner's word. The phantom, the master of all (`phantom` is `true` in `ph ls --json`), may hand you his yes: it counts if you find the line of his mandate that it names.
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

5. `ph hide shop-tests` takes one out of the row of tabs and lets it run on, and `ph show shop-tests` gives it a tab again. It still asks him. Hide only what you opened.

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

1. How they all are, in one call: `ph ls --screens`. Each has what it wants, its subagents, the last commit where it works and the end of its screen.
2. Leave one wait for all of them in the background and end your turn. Its end wakes you:

```sh
ph wait --any                         # p7 still blocked: permission: edit main.go
                                      # since 1798229289000
ph wait --any --since 1798229289000   # every time after that, with the last number: nothing is lost or told twice
```

3. See to each pane it names as in [Start a worker and wait for it](#start-a-slave-and-wait-for-it), step 4.
4. A line with no pane, as `needs: the load reached 113`, is the Mac in trouble: start nothing new, and have the sessions stop what they can. A lost login is the owner's to get back, with `ph restart` in a new window.
5. What waits for the owner now is `ph waiting`. What has left that list, and whether he answered: `ph waiting --history WORDS`.
6. He leaves and work goes on: `ph awake working`. When he is back `ph awake off`, if it was off before.

The one session that does this for all of phactory is the phantom (`ph phantom`). Do not make yourself a second one.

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
