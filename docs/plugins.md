# Write a plugin for ph

ph is a terminal multiplexer for agents. A plugin gives it a command, a key that opens a program, a program that `ph view` opens a kind of file with, or a feed, which shows something in ph all the time. It is a folder with a file `plugin.conf`, and with programs of its own in any language if it needs them. There is nothing to import, to register or to reload.

## A first one

```sh
mkdir -p ~/.ph/plugins/todo
cat > ~/.ph/plugins/todo/plugin.conf <<'END'
# lines of key = value
about = the open tasks of this folder
run = ./tasks
view = ./tasks --view
key = t
size = 60x50
END
cat > ~/.ph/plugins/todo/tasks <<'END'
#!/bin/sh
grep -rn --exclude-dir=.git TODO . | head -20
[ "$1" = --view ] && read -r _
exit 0
END
chmod +x ~/.ph/plugins/todo/tasks
ph plugins
ph todo
```

`C-a t` now opens it over the tab, about the folder of the pane in front, and Enter ends it.

## plugin.conf

The folder is `~/.ph/plugins/NAME/`, or `$PH_DIR/plugins/NAME/` if that is set. NAME is letters, digits, `-` and `_`. `ph NAME` is ph's own if ph has a command of that name, so choose one that `ph help` does not list.

| Line | Means |
|---|---|
| `about` | One line for `ph help` and `C-a ?` |
| `run` | What `ph NAME ARGS` runs, with ARGS after it, in the folder and the terminal it is called from. Its exit code is the command's |
| `view` | A program that draws in a terminal. The key opens it in the folder of the pane in front |
| `key` | One character, pressed after ph's prefix (`C-a`), but not Space or Tab. A key that ph has is not taken, and of two plugins with a `view` the first by name has it. `ph keys --json` lists ph's; they grow, so a capital letter is the safe choice |
| `place` | Where the key opens the view: `popup` (when left out), `right`, `below` or `tab`. One in a popup is closed by the same key. Anywhere else it is there once, and the key goes to it |
| `size` | Of the popup that the key opens, width x height in percent of the window: `80x60`. `ph view` has a size of its own |
| `feed` | A program that ph starts when it starts, and that goes on: see below |

Words are split at spaces and no shell reads them, so quotes, `~` and `$HOME` do not work: put those in a script. A word that begins with `./` is a file in the plugin's folder, and must be executable. Any other program is looked for on the `PATH`, for the key and the feed on the one that ph was started with. Those two do not get the variables of the person's shell either: write `view = /usr/bin/env NAME=VALUE program` for one that needs one. The files are read each time, so a change counts at once. A line that ph does not know is ignored, of two lines with the same name the first counts, and `ph plugins` says so.

## What a program is given

`PH_BIN` (this ph: call it and not `ph`), `PH_PLUGIN` (NAME), `PH_DIR` and `PH_SOCK`, and in a pane `PH_PANE` (its name). A program that a command started outside of ph has no `PH_PANE`. Every command of ph works from a plugin: `$PH_BIN help` lists them, `$PH_BIN help COMMAND` tells of one. Often used: `ls --json` (every pane with its state, folder and program), `read PANE`, `new COMMAND`, `send PANE TEXT`, `view FILE`.


- A pane that a plugin opens with `new` is an ordinary pane: its program has no `PH_BIN` or `PH_PLUGIN` and is not held back, so that an agent can be started there. Call `ph` in it.

A view beside a pane or in a tab runs again after a restart of ph, as `plugin.conf` says then, and one in a popup does not. So a view that does something, and does not only show it, does it a second time: a build monitor would start its build again. Put such a program in `run`, or let it ask before it begins. A view closes when its program ends. If it fails, it stays and shows what it printed, with its exit code. Let `q` and Escape end it: in a popup ph closes on Escape itself only when the program is on the normal screen. Read the size of the terminal again when it changes, and try it in 60 columns and 15 rows. Keep files of your own in `$PH_DIR/plugins-data/NAME/`, which you make, and not in the plugin's folder.

A pane can be given variables: `ph new --env NAME=VALUE COMMAND`, and `ph popup` too. Those of a pane in a tab come back after a restart of ph, so they are saved in plain text: no passwords.

## Show something all the time: a feed

`$PH_BIN feed NAME` stays connected: it reads one JSON object from each line of its input, and prints one for each thing that happens. This is a whole feed, with `feed = ./free` in `~/.ph/plugins/free/plugin.conf`. Put it beside that as `free`, `chmod +x` it, and `ph plugins restart free` starts it:

```sh
#!/bin/sh
while :; do
    df -h "$HOME" | awk 'NR == 2 { printf "{\"op\":\"entry\",\"text\":\"%s free\"}\n", $4 }'
    sleep 60
done | "$PH_BIN" feed "$PH_PLUGIN" > /dev/null
```


You write:

```
{"op":"entry","text":"3 open"}
{"op":"status","text":"the build is red"}
{"op":"row","pane":"job-7","name":"nightly build","state":"blocked","kind":"question","text":"which branch?","cwd":"/tmp","argv":["/bin/sh","-c","echo main or dev?; read -r a; echo $a it is; exec cat"]}
{"op":"row","pane":"job-7","state":"closed"}
```

- **`status`** is at most 60 characters in the status line, when ph has nothing to say there. Empty takes it away.
- **`row`** is something that runs without a pane, an agent elsewhere for example. ph lists and counts it as it does an agent's pane, and notifies when it asks. `pane` is its key, which no other pane may have, nor may it be a name that ph uses itself: `phantom`, `p` and a number, or one that begins with `-` or `+`. `state` is `working`, `blocked`, `done` (which shows as `idle` once the person has seen it), `idle`, `error`, `unknown`, or `closed` to take it away. `kind` says what a blocked one wants: `question`, `permission` or a word of yours, and `text` its words. Say all of it again when something of it changed, and only then. `argv` runs in a new tab when the person goes to the row, in `cwd` and with the variables in `env` (an object, saved in plain text). `cwd` is a whole path of a folder that is there, or ph refuses the row; `~` does not work. From then on the row is that pane: what you say of it still counts, `closed` does not end it but `ph close KEY` does, and after a restart of ph its tab is there again and runs `argv` again. `ph focus KEY` goes to a row, and `ph plugins --json` says which are `open`. Nobody can answer from a row, only in the pane. Also `parent` (the pane or row that started it, which may also come later; the sidebar names it after an arrow and still puts those first that wait) and `children` (`docs/protocol.md`, section 13). At most 100 that are not open.

Entry and status go when the feed ends. Its rows stay and say `unknown`, so that nobody takes an old state for a new one. When a feed of that name connects, the rows that are not open go away, so say all that there are at the start. They are new to ph then: one that still asks notifies again. One that the person has opened stays, and is yours again when you say its key.

ph refuses a wrong row and goes on with the next. The old one stays as it was, so say it again once it is right. The answer begins with its key, and `ph plugins` shows the last one.

You read:

```
{"event":"opened","pane":"p4","parent":"","state":"none","kind":"","message":"","tab":2,"program":"bash","folder":"/path","since":1798247540}
{"event":"state","pane":"p4","state":"blocked","kind":"permission","message":"run make?", ...}
{"event":"focus","pane":"p4", ...}
{"event":"closed","pane":"p4"}
{"event":"run","name":"nightly","pane":"p9","run_id":"...","outcome":"ok"}
```


This keeps a map of all panes:

```python
import json, os, subprocess
panes = {}
feed = subprocess.Popen([os.environ["PH_BIN"], "feed"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
for line in feed.stdout:
    e = json.loads(line)
    if e["event"] in ("opened", "state", "focus"):
        panes[e["pane"]] = e
    elif e["event"] == "closed":
        panes.pop(e["pane"], None)
```

## Check it

```sh
ph plugins              # its command, its key, its kinds of file, its feed, what that shows now and its last wrong line, and each problem with what to do
ph plugins --json       # the same for a program
ph help todo            # its about line
ph todo; echo $?
ph press "C-a t"        # opens the view as the key does, or says why not; also with no window of ph open
ph ls --json            # the view is a pane there; one in a popup has "tab_name": "popup"
ph read PANE            # what it shows
ph send PANE --key Enter
```

Four are in `plugins/` of ph's repository: `models` is only a manifest, `disk` and `worktrees` have a view and an entry, and `detached` has rows, from a file of made-up sessions. `worktrees` counts at the start and then at most every 15 minutes, since a look at many worktrees is slow. Copy a folder to `~/.ph/plugins/` to use it; the first line of each says which program it needs.