# phactory

phactory, the phantom factory, is a terminal multiplexer built around agent sessions instead of shells, meant to replace tmux for someone who works with many coding agents at once. A background daemon, `ph`, owns every pane's program and keeps each pane's screen with Ghostty's emulator library, so closing the window loses nothing, and the layout and the agents come back after a crash or a reboot. Agents and people drive it through the same small set of commands.

This is phase 0, "sit in it": tabs, splits and your tmux keys inside Ghostty, detach and attach, a status mark per agent pane, restore with agents resumed, the same keys across panes and Neovim splits, the basic commands and a skill for agents. macOS only, built for Ghostty and kept working in iTerm2.

## Install

You need Rust (rustup picks the stable toolchain from `rust-toolchain.toml`), Go 1.25 for the test tools, and `curl`, `shasum` and `unzip`.

```sh
make setup      # fetch the pinned libghostty-vt into deps/, checksum verified, and the crates
make build      # target/release/ph
make install    # copy it to ~/.local/bin, if that folder exists and is on your PATH
```

After an upgrade, a daemon from the older build keeps running. `ph` refuses to talk to it and tells you how to stop it: `pkill -TERM -f "ph daemon"` keeps your layout for the next start, `ph kill-server` forgets it.

## Before the first run: one line in `.zshrc`

Your shell attaches to tmux whenever `TMUX` is unset, and a shell in a ph pane has no `TMUX`. Every pane has `PH_PANE` set, so add it to the condition on the last line of `~/.zshrc`:

```sh
[[ -z $TMUX && -z $PH_PANE ]] && { tmux attach 2>/dev/null || tmux new -c ~; }
```

Until you do, a new ph pane opens your tmux inside it.

## First run

Run `ph` in a Ghostty window (not inside tmux, which eats shift-enter). It starts the daemon in the background if none is running and attaches. The top row is the tab bar, the bottom row the status line, and every pane has its own box, the focused one in blue. A tab is named after its focused pane's folder.

A pane running an agent shows a face and a mark for what the agent says it is doing: working `◐`, blocked `▲` (with the agent's message), done and not seen yet `●`, idle `○`, error `✕`. A known agent (Claude Code or Codex) that has not said anything yet shows `?` unknown. A shell, an editor or anything else shows no mark at all. Each tab shows one mark per agent pane and takes the colour of its most urgent one.

## Keys

Your tmux keys, with `C-a` as the prefix:

| Keys | What they do |
|---|---|
| `C-a s`, `C-a i` | split right, split below, in the folder the pane's program is in now |
| `C-a c` | a new tab there |
| `C-a x` | close the pane |
| `C-a d` | detach; everything keeps running |
| `C-a` and an arrow or `h/j/k/l` | resize; press again quickly to repeat |
| `C-a n`, `C-a p`, `C-a 1`..`9` | next, previous, or numbered tab |
| `C-a N` | the pane waiting longest for you |
| `C-a C-a` | a literal `C-a` |
| `C-h/j/k/l` | move between panes, wrapping at the edge; Neovim splits first, see below |
| `C-\` | back to the pane you were in before |
| `M-1`..`M-9`, `C-PageUp`, `C-PageDown` | pick a tab |

Click a pane to focus it, click a tab to switch. The wheel scrolls the pane under the pointer when its program handles the mouse (Claude Code, Neovim, less).

## Commands

The other commands talk to the same daemon and are meant for agents as much as for you. `ph help` lists them, and each prints JSON with `--json`:

```sh
ph ls --json                      # tabs and panes: program, folder, state, message, session
ph new -c ~/proj claude           # a new tab in ~/proj running claude; prints the pane name
ph send p3 "run the tests" --enter
ph wait p3 --state done,blocked --timeout 600
ph wait p3 --text "__done__"      # until that text is on the pane's screen
ph read p3                        # what the pane shows (--history for scrollback)
ph close p3
ph attach p3                      # that one pane alone, no chrome
ph move left                      # focus the pane to the left (for editors)
ph kill-server                    # stop everything and forget the layout
ph --skill                        # the skill that teaches an agent all this
```

`ph new` runs a program, not a shell function. To start Claude Code with your profile function, open a pane and type `claude` in it as usual.

The skill lives in `skills/ph/` as a normal skill folder; install it the way your agent harness installs skills, or point the agent at `ph --skill`.

## What comes back after a crash or a reboot

The daemon saves the layout in `~/.ph/layout.json` as it changes. When `ph` starts the daemon again it brings back:

- every tab, split, pane name, the focus and the window size;
- every pane as a shell (yours if the pane was a shell, else your default shell), in the folder it was last in; if that folder is gone, in your home folder with a note in the pane;
- in each pane where Claude Code or Codex was running, that agent's own session, resumed by typing its resume command into the shell;
- the colours your terminal reported, so programs that ask get yours.

What does not come back: any other program that was running (an editor, a build, `less`, a server), scrollback, and an agent that had already exited. Agents started with `ph new ... --session-id X` come back as their own program with `--resume X`. `ph kill-server` forgets the layout on purpose.

The daemon notices an agent session a second after its pane's output settles. For Claude Code it reads the session id from Claude's own `~/.claude/sessions/<pid>.json`. For Codex it uses the id in `codex resume <id>` if that is how it was started, else the newest session file in the agent's folder made after it started; two Codex sessions started in one folder at the same moment can be mixed up.

**Your own resume commands.** By default it types `claude --resume <id>` or `codex resume <id>`. If you start agents through a shell function or with a profile, write `~/.ph/resume.conf`, one rule per line: the agent, a match (`*`, or text that appears in the agent's command line), and the command, with `{id}` for the session id. The first matching rule wins:

```
# agent  match                command
claude   my-proxy.example     MY_PROFILE=work claude --resume {id}
claude   *                    MY_PROFILE=home claude --resume {id}
codex    *                    codex resume {id}
```

## Neovim

`C-h/j/k/l` and `C-\` go to Vim or Neovim when it is anywhere in the pane's foreground job, even when another program started it (a notes app, for example), so it moves between its own splits. To leave Neovim at its edge into the next pane, it needs to ask ph to move. vim-tmux-navigator only does that inside tmux, so add these lines to `~/.config/nvim/after/plugin/ph.lua` (after plugins load, so they win over vim-tmux-navigator's own mappings):

```lua
-- In a phactory pane, C-h/j/k/l leave Neovim at its edge into the next pane.
if vim.env.PH_PANE then
  for key, dir in pairs({ h = 'left', j = 'down', k = 'up', l = 'right' }) do
    vim.keymap.set('n', '<C-' .. key .. '>', function()
      local win = vim.fn.winnr()
      vim.cmd('wincmd ' .. key)
      if vim.fn.winnr() == win then vim.fn.system({ 'ph', 'move', dir }) end
    end)
  end
end
```

## Copying text

There is no copy mode yet (phase 1). The client takes the mouse so that clicks and the wheel reach the right pane, so a plain drag selects nothing. Hold shift while dragging to use Ghostty's own selection instead: it copies whole screen lines, so with panes side by side it takes the neighbouring pane's text and the borders too. For a column of one pane, Ghostty's rectangular selection (shift and option while dragging) is the least bad answer until copy mode. `ph read <pane> --history` prints a pane's text, which you can pipe to `pbcopy`.

## Going back to tmux

Nothing about tmux is changed. Close the Ghostty window or press `C-a d`, open a new window, and your shell attaches to tmux as before. The ph daemon keeps running in the background until `ph kill-server`.

## Not there yet

| What | Phase |
|---|---|
| Copy mode, zoom, moving panes and tabs with keys, the scratch popup, scrollback with keys, keys shown on screen, the glow shader, usage across providers | 1 |
| The finder for sessions and projects | 2 |
| Notifications when an agent needs you | 3 |
| Quick temporary sessions | 4 |
| The full command set, grants between panes, the event stream | 5 |

## For developers

```sh
make test           # every workflow in tests/workflows, one line each and a total
make battery-quick  # a shortened robustness battery, a couple of minutes
make battery        # the full battery with the 10-minute soak
make run            # a daemon on ~/.ph-dev.sock; Ctrl-C stops it
```

- `src/`: the daemon and the client. `src/draw.rs` composes the screen, `src/client.rs` is the thin client, `src/agents.rs` finds agent sessions, `src/main.rs` the commands. `src/vt.rs` and `src/vt/ffi.rs` are our own thin binding to libghostty-vt (`tools/gen-ffi.sh` regenerates `ffi.rs`).
- `tests/workflows/`: the tests, plain-text workflows run against the real binary.
- `tools/runner/`: the runner for the workflows and the battery, and `phfake`, the fake programs that stand in for agents and editors.
- `skills/ph/`: the skill for agents.
- `docs/protocol.md`: what the daemon speaks and where it keeps things.
- `.github/adrs/001-agentic-multiplexer/`: the design record.
