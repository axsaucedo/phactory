# Architecture

These files are the architecture of phactory as it is now, one per area, and the single source of truth for it. Read this page first, then the file for the area you are changing. A change that alters a decision edits that decision in place in the same commit or pull request, and names the file and heading it changed; git history is the log. Where a file and the code disagree, the code wins and the file is fixed in the same change.

phactory, the phantom factory, is a terminal multiplexer built around agent sessions instead of shells, meant to replace tmux for someone who runs many coding agents at once. The command is `ph`. It is macOS only, built for Ghostty and kept working in iTerm2.

| File | Covers |
|---|---|
| `engine.md` | The daemon: the core thread, panes and their programs, the binding to Ghostty's emulator library, the socket protocol, layout, saving and restore, the log. |
| `client.md` | What the owner sees and types: the thin client, composing frames, the chrome, input and keys, scrollback, copy mode, the mouse, zoom. |
| `agents.md` | Agents and control: where a pane's status comes from, what is shown, finding and resuming agent sessions, the index of past ones and the finder, the `ph` commands and the skill for agents. |
| [`features.md`](features.md) | What the tool does for the person using it, feature by feature: the intent, the key or command, and the workflow that proves it. Also what is decided and not built. |
| `verification.md` | How we know it works: workflows against the real binary, the runner and the fake programs, the battery, the speed bench, the hidden workflows, the two unit tests. |

## These files and the design record

The design record in `.github/adrs/001-agentic-multiplexer/` is how the decisions were reached: research rounds, spikes, the language experiment, three numbered ADRs, the phase plan and the learnings of each phase. It stays as it is and is not edited to match the code. These `adrs/` files say what is true now and link to the record where a reader wants the reasoning or the measurements behind a choice. The numbered ADRs also hold decisions for later phases (temporary sessions, grants); those enter these files when they are built.

[`kb/`](../kb/index.md) holds what we know about other tools and the protocols around phactory: read the matching page before building something they already have.

## What runs

| Process | What it is |
|---|---|
| `ph daemon SOCK STATE [LOG] [restore]` | One per user. Owns every pane's program, pty and screen. For real use it is started by `ph` with `~/.ph/ph.sock`, `~/.ph/layout.json`, `~/.ph/log.jsonl` and `restore`, in its own session with no terminal, and writes stderr to `~/.ph/daemon.log`. |
| `ph`, or `ph attach` with no pane | The client in the owner's terminal: starts the daemon if nothing answers on the socket, then attaches. |
| `ph ls`, `ph new`, `ph send`, ... | One request each on its own connection, for the owner and for agents. There is one daemon and one session: `ph ls` lays it out for a person as tabs that hold panes, and `--json` is the stable flat list for agents. |
| `ph index` | Now and then, started by the daemon: brings the index of sessions up to date and ends. |
| Pane programs | Each on its own pty as a session leader, started by the daemon. |
| `target/tools/release/runner`, `target/tools/release/phfake` | Only in tests: the runner and the fake programs, with daemons on sockets in `~/.ph-run-<pid>/` and their files under `tmp/runner`. |

Everything the daemon keeps is in `~/.ph/` (mode 0700): the socket, the layout, the log, the daemon's stderr, the index of sessions and the owner's optional `resume.conf`. `PH_DIR` and `PH_SOCK` move it. `docs/protocol.md` lists every path and every request.

## Modules: who uses whom

An arrow means "names something in". From the top: `main` starts either side, `server` hands requests to `core`, `core` holds everything and uses the pieces, and `vt` is the one door to Ghostty's library. The client and the daemon share only `proto`. The files in `src/core/` are one node, because they are one struct: they call each other through `self`, which is not an arrow between modules (`engine.md` says what is in each).

The block is written by `make modgraph` from the paths in `src/`, and `make lint` fails when it is not what the code says. A new or missing arrow is a change to the architecture: regenerate it and say why in the commit.

<!-- modgraph: written by `make modgraph`, do not edit by hand -->
```mermaid
flowchart TD
  main --> client & find & input & notify & quick & rows & screen & server & setup
  agents --> proc
  client --> fx & proto
  copy --> input & screen & vt
  core --> agents & copy & draw & fx & input & layout & look & marks & notify & proc & proto & pty & rows & screen & stream & temp & vt
  draw --> fx & layout & look & marks & pty & rows & screen & vt
  find --> agents & client & draw & index & look & proc & rows & temp
  fx --> draw & layout & look
  index --> agents & client & temp
  input --> vt
  layout
  look
  marks --> look
  notify --> client & layout
  proc
  proto
  pty
  quick --> agents & client & find & input & look & rows & temp & vt
  rows --> layout
  screen --> vt
  server --> core & proto & pty
  setup --> client & fx & marks & notify
  stream --> layout
  temp --> agents & client
  vt
```
<!-- /modgraph -->

- `main`: the `ph` commands and their output.
- `client`: the pipe between the owner's terminal and the daemon, and starting the daemon.
- `server`: the socket, its connections and their limits, and the stop signals.
- `core`: every pane, tab and client, on one thread, and everything that changes them.
- `agents`: which agent session runs in a process, and the command that resumes it.
- `copy`: copy mode's cursor, selection, search and vi keys.
- `find`: `ph find`, `ph show`, `ph open`, and the palette and the pickers of projects and folders, which are fzf over them.
- `rows`: what a list shows of a pane and how typing picks from it, for the overview, the sidebar and the palette, and the one list of ph's keys.
- `index`: the index of past agent sessions, made from the agents' own files.
- `draw`: the grid of cells a client sees, the chrome, and the bytes from one frame to the next.
- `marks`: the logos of the agents' tools: the official ones he has and ours, as pictures for the terminal, and the number that says what one shows.
- `setup`: `ph setup`: everything ph needs outside itself, by flags or by asking, and back.
- `input`: bytes from the owner's terminal into keys, pastes and mouse events, and keys back into bytes for one pane.
- `notify`: when an agent is worth a notification, the log of that, and `ph notify`.
- `layout`: a tab's tree of splits and the arithmetic of its boxes.
- `stream`: the queue to one attached client, with its byte budget.
- `screen`: a terminal as text, as redraw bytes, or as a dump to compare.
- `proto`: the frames, requests and replies on the socket, and the protocol version.
- `pty`: a pane's program on its own pty: start, resize, signal, reap.
- `proc`: what a process is: name, folder, command line, start time, group.
- `vt`: our binding to Ghostty's emulator, with the raw declarations in `vt/ffi.rs`.

## How to run it

```sh
make setup          # fetch the pinned libghostty-vt into deps/ (checksum verified) and the crates
make build          # target/release/ph
make install        # copy ph to ~/.local/bin
make test           # every workflow in tests/workflows, plus the binding's test and the table of the notification rule
make helper         # φactory.app, which shows the notifications; make helper-sign signs it (only the owner)
make lint           # clippy with warnings as errors, the module graph above against src/, and the skill against the commands
make modgraph       # write that graph again after a change to who uses whom
make battery-quick  # a shortened robustness battery, a couple of minutes
make battery        # the full battery with the 10-minute soak, before a merge
make bench          # speed against tmux: what the owner expects, and no regression (a minute)
make shader-check   # the Ghostty shader off screen: it compiles and never hides a pane
make run            # a daemon on ~/.ph-dev.sock in the foreground; Ctrl-C stops it
make ffi            # regenerate src/vt/ffi.rs after moving to a new library release
make clean          # remove build output and test leftovers
```

`make` lists the targets. `make start` and `make serve` are aliases of `make run`, `make tests` of `make test`.

## Repo map

| Path | What is there |
|---|---|
| `src/` | The `ph` crate: daemon, client and commands in one binary. `main.rs` the commands, `server.rs` the socket, `core.rs` and `src/core/` the core thread, `vt.rs` and `src/vt/ffi.rs` the binding. |
| `docs/protocol.md` | The daemon's contract: paths, framing, requests, the state snapshot, keys, layout. |
| `tests/workflows/` | The tests: plain-text `.wf` workflows. |
| `tools/runner/` | The test tools, a Rust crate of its own that shares no code with `ph`: the workflow runner, battery and speed bench (`src/bin/runner/`) and the fake programs (`src/bin/phfake/`). |
| `helper/` | φactory.app, which shows the notifications: a Rust crate of its own, its icon and the script that makes the bundle (`make helper`). |
| `tools/gen-ffi.sh` | Regenerates `src/vt/ffi.rs` (run through `make ffi`). |
| `shader/phactory.glsl` | The Ghostty shader that draws the chrome. The binary carries it; `ph setup --ghostty` writes it out and sets Ghostty up to load it. |
| `shell/prompt.zsh` | The look's colours for a powerlevel10k prompt, written out by `ph setup --prompt`. |
| `shell/nvim.lua` | The keys that leave Neovim at its edge, written out by `ph setup --neovim`. |
| `docs/look.md` | How the look is made and how to change it. |
| `tools/shadercheck.py` | Runs the shader off screen: checks, and pictures (`make shader-check`). |
| `tools/modgraph.py` | Writes and checks the module graph on this page (run through `make modgraph` and `make lint`). |
| `skills/ph/` | The skill that teaches agents the `ph` commands, written by `make skill`. |
| `tools/skill-eval/` | Small tasks for a model that has only that skill, in a ph of its own (`make skill-eval`; it costs tokens). |
| `build.rs`, `Makefile` | Linking libghostty-vt, and the one place its version and checksum are pinned. |
| `.github/adrs/001-agentic-multiplexer/` | The design record. |
