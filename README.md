# phactory

phactory, the phantom factory, is a terminal multiplexer built around agent sessions instead of shells, meant to replace tmux for someone who works with many coding agents at once. A background daemon, `ph`, owns every pane's program and keeps each pane's screen with Ghostty's emulator library, so closing the window loses nothing and the layout and agents come back after a crash. Agents and people drive it through the same small set of commands over a Unix socket.

It is early: phase 0 of the plan. macOS only for now, built for Ghostty and kept working in iTerm2.

## Use it

Run `ph` in a terminal window (not inside tmux, which eats shift-enter). It starts the daemon in the background if it is not running and attaches. The top row is the tab bar, the bottom row the status line, and every pane has its own box, the focused one in blue. The face and mark on each pane say what its agent is doing: working `◐`, blocked `▲` (with the agent's message), done and not seen yet `●`, idle `○`, error `✕`, unknown `?`. A plain shell shows `·`. Each tab shows one mark per pane and takes the colour of its most urgent one.

Your tmux keys work: `C-a` is the prefix. `C-a s` and `C-a i` split right and below in the folder the pane's program is in now, `C-a c` opens a tab there, `C-a x` closes the pane, `C-a d` detaches and leaves everything running, `C-a` and an arrow or `h/j/k/l` resizes (press again quickly to repeat), `C-a C-a` sends a literal `C-a`. Without the prefix, `C-h/j/k/l` move between panes, `M-1`..`M-9` pick a tab and `C-PageUp`/`C-PageDown` go to the previous and next one. Click a pane to focus it, click a tab to switch, and the wheel scrolls the pane under the pointer when its program handles the mouse.

The other commands talk to the same daemon and are meant for agents as much as for you; each prints JSON with `--json`. `ph help` lists them:

```sh
ph ls --json                      # tabs and panes: program, folder, state, message
ph new -c ~/proj claude           # a new tab in ~/proj running claude; prints the pane name
ph send p3 "run the tests" --enter
ph wait p3 --state done,blocked --timeout 600
ph read p3                        # what the pane shows (--history for scrollback)
ph attach p3                      # that one pane alone, no chrome
ph kill-server                    # stop everything and forget the layout
```

Everything lives in `~/.ph`: the socket, the layout (restored when the daemon starts again after a crash or a reboot) and `log.jsonl`, one line per command and state change, never what a pane printed or what you typed.

**One line in your `.zshrc`.** Your shell attaches to tmux whenever `TMUX` is unset, and a shell in a ph pane has no `TMUX`. Every pane has `PH_PANE` set, so add that to the condition on the last line of `~/.zshrc`, for example:

```sh
[[ -z $TMUX && -z $PH_PANE ]] && (tmux attach || tmux new -c ~)
```

Until you do, a new ph pane opens your tmux inside it.

## Set up, build, test, run

You need Rust (rustup picks the stable toolchain from `rust-toolchain.toml`), Go 1.25 for the test tools, and `curl`, `shasum` and `unzip`.

```sh
make setup          # fetch the pinned libghostty-vt into deps/, checksum verified, and the crates
make build          # target/release/ph
make test           # every workflow in tests/workflows, one line each and a total
make battery-quick  # a shortened robustness battery, a couple of minutes
make battery        # the full battery with the 10-minute soak
make run            # a daemon on ~/.ph-dev.sock; Ctrl-C stops it
target/release/ph   # attach (starts the real daemon in ~/.ph if needed)
```

`make help` lists the targets. A build never downloads the library; only `make setup` does.

## Where things are

- `src/`: the daemon and the client. `src/draw.rs` composes the screen, `src/client.rs` is the thin client, `src/main.rs` the commands. `src/vt.rs` and `src/vt/ffi.rs` are our own thin binding to libghostty-vt (`tools/gen-ffi.sh` regenerates `ffi.rs` from a new release's headers).
- `tests/workflows/`: the tests, plain-text workflows run against the real binary.
- `tools/runner/`: the runner for the workflows and the battery, and `phfake`, the fake programs that stand in for agents and editors.
- `docs/protocol.md`: what the daemon speaks and where it keeps things.
- `.github/adrs/001-agentic-multiplexer/`: the design record: the ADRs, the plan, the research behind them and the learnings log.
