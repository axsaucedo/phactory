# Write a plugin for ph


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
| `place` | Where the key opens the view: `popup` (when left out), `right`, `below` or `tab`. One in a popup is closed by the same key. Anywhere else it is there once, and the key goes to it |


## What a program is given

`PH_BIN` (this ph: call it and not `ph`), `PH_PLUGIN` (NAME), `PH_DIR` and `PH_SOCK`, and in a pane `PH_PANE` (its name). A program that a command started outside of ph has no `PH_PANE`. Every command of ph works from a plugin: `$PH_BIN help` lists them, `$PH_BIN help COMMAND` tells of one. Often used: `ls --json` (every pane with its state, folder and program), `read PANE`, `new COMMAND`, `send PANE TEXT`, `view FILE`.


- A pane that a plugin opens with `new` is an ordinary pane: its program has no `PH_BIN` or `PH_PLUGIN` and is not held back, so that an agent can be started there. Call `ph` in it.


A pane can be given variables: `ph new --env NAME=VALUE COMMAND`, and `ph popup` too. Those of a pane in a tab come back after a restart of ph, so they are saved in plain text: no passwords.

## Check it

```sh
ph plugins --json       # the same for a program
ph help todo            # its about line
ph todo; echo $?
ph press "C-a t"        # opens the view as the key does, or says why not; also with no window of ph open
ph ls --json            # the view is a pane there; one in a popup has "tab_name": "popup"
ph read PANE            # what it shows
ph send PANE --key Enter
```
