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
[ "$1" = --view ] && read -r _
exit 0
END
chmod +x ~/.ph/plugins/todo/tasks
ph plugins
ph todo
```

`C-a t` now opens it over the tab, about the folder of the pane in front, and Enter ends it.

## plugin.conf


| Line | Means |
|---|---|
| `about` | One line for `ph help` and `C-a ?` |
| `run` | What `ph NAME ARGS` runs, with ARGS after it, in the folder and the terminal it is called from. Its exit code is the command's |
| `view` | A program that draws in a terminal. The key opens it in the folder of the pane in front |
| `feed` | A program that ph starts when it starts, and that goes on: see below |


## What a program is given

`PH_BIN` (this ph: call it and not `ph`), `PH_PLUGIN` (NAME), `PH_DIR` and `PH_SOCK`, and in a pane `PH_PANE` (its name). A program that a command started outside of ph has no `PH_PANE`. Every command of ph works from a plugin: `$PH_BIN help` lists them, `$PH_BIN help COMMAND` tells of one. Often used: `ls --json` (every pane with its state, folder and program), `read PANE`, `new COMMAND`, `send PANE TEXT`, `view FILE`.



A pane can be given variables: `ph new --env NAME=VALUE COMMAND`, and `ph popup` too. Those of a pane in a tab come back after a restart of ph, so they are saved in plain text: no passwords.

## Show something all the time: a feed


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
{"op":"row","pane":"job-7","state":"closed"}
```

- **`status`** is at most 60 characters in the status line, when ph has nothing to say there. Empty takes it away.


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
ph plugins --json       # the same for a program
ph help todo            # its about line
ph todo; echo $?
ph ls --json            # the view is a pane there; one in a popup has "tab_name": "popup"
ph read PANE            # what it shows
ph send PANE --key Enter
```
