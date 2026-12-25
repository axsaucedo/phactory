# Verification



## Tests are workflows against the real binary


Why: a multi-step workflow catches the bugs that live between features (a restart after a move, a paste after a resize), and it cannot be written against internals that change.

## The suite runs several workflows at once


A suite, battery or bench that begins with more than 2 programs for each processor says so in its last line, since its times then say little. It neither waits nor refuses.


A workflow that fails only when others run beside it has found something: two that share what they should not, or an order of events that was luck. Find which. Never raise its patience for it.

## Invariants are checked after every step

After each step the runner checks rules that must always hold (`invariants` in `wf.rs`): every box stays between the tab bar and the status line, boxes do not overlap and cover the area (a zoomed pane and a popup float over the others), exactly one tab is active, the focus is in it or in the popup, every terminal and program has its pane's size, and a focused pane with a client attached is never unseen. With a real client that shows the whole window at the layout's size it also checks what the client drew (`drawn_invariants` in `term.rs`): that every cell shows what the daemon thinks it shows and has the link it should (the request `frames`), that nothing but printable ASCII was sent in a link, that the letters and lines are at the same places in a terminal that counts the columns of emoji in another way, and that the tab bar and the focused border are there.

Why: most layout bugs break one of these somewhere in the middle of a workflow, long before an `expect` would notice. The comparison of cells is there because a row that was moved by an emoji went unseen for days: two clients that are both wrong show the same, and the emulator that read them back counted as ph did and not as Ghostty does. `d29` makes hundreds of repaints like Claude Code's with such characters, and `phfake tui` is the program that does.

## Fake programs stand in for agents and editors

`phfake` (`tools/runner/src/bin/phfake`) is one small executable with many roles: a line shell with prompt marks, an agent that reports OSC 7501 states on cue, a Neovim with two splits and vim-tmux-navigator's logic, programs that ask for kitty keys, the mouse or colours, one that ignores SIGHUP, a soak agent and a hostile-output writer. `phfake transcript` writes a past session as Claude Code or Codex keeps it, for the finder's workflows; the runner sets `PH_STORES` for every daemon and command, so that no test ever indexes the owner's own. `fake:NAME` in a workflow runs it under a hard link called NAME (`claude`, `codex`, `copilot`, `nvim`), and those names come first on the daemon's `PATH`, so the daemon sees real process names. The daemon contains no fake programs and never special-cases them.

Why: real agents are slow, cost money and change every week; a fake that speaks the same protocol on a real pty is deterministic. Hard links, not symlinks, because macOS names a process after a symlink's target.

## The real client is tested in a real pty, read back through the real emulator


Why: drawing, input encoding and restoring the owner's terminal on exit can only be judged from the bytes his terminal receives.

## tmux is the reference wherever it can do the same thing

`tmuxcopy` (`tools/runner/src/bin/runner/tmuxref.rs`) runs tmux on a private server with no config, sends it the same copy-mode keys over the same file and keeps what it copied, so a workflow compares our buffer with tmux's (`c02`).

Why: the owner's habits are tmux's behaviour, details included, and asking tmux is cheaper and more exact than describing it.

## The runner is a crate of its own that shares no code with ph

The runner and the fakes are in Rust, like the daemon, in `tools/runner/` with their own `Cargo.toml` and lock file. The crate never imports or copies code from `ph`: no `proto.rs`, no `vt.rs`, no path dependency. It has its own copy of the wire format, written from `docs/protocol.md`, and knows the daemon only through the socket and the binary.

Why: one language keeps the project easier to hold in mind, and separate code means one bug cannot hide in both the daemon and its tests.

## Workflows only, with two documented exceptions

There are no unit tests of one function or module, except where something must be pinned as a design decision, with the reason in a comment above it. `terminal_life` at the end of `src/vt.rs` is one: the binding's ownership rules cannot be seen through the socket, and breaking one is memory corruption that a workflow could pass by luck. `the_rule` at the end of `src/notify.rs` is the other: the owner's rule for notifications as one table, which twenty workflows would only hide. Beside them are the three pictures of `ph-view` (`view/src/golden.rs`): how a page is laid out is a decision too, and to a workflow a page is bytes. They are compared with some tolerance, since letters differ a little between versions of macOS. `view/tests/scroll.rs` drives the real `ph-view` in a terminal of its own and looks at every frame of a swipe, because a workflow looks only once the screen is quiet, and a page that jumps back on the way is right again by then. A new feature arrives with workflows that fail before it and pass after, and a workflow is never weakened or deleted to make it pass.

Why: tests of internals freeze the design and pass while the tool is broken. The exceptions are a rule whose failure is invisible from outside, and one that is a table and best read as such.

## The battery abuses a daemon before every merge



## The speed bench compares us with tmux, in the same run


For times the fast tenth of the samples is judged. On a busy machine the median moves by several times, for tmux as for us, while the ratio of the fast tenths stays put. What makes only some keys slow does not show in it, so the ratio of the medians may also be at most 1.75 times the baseline's; a slowdown of fewer than half of them still shows only in the table. A measure that misses is measured a second time and fails only if it misses again. With more than 8 programs waiting for each processor (`SWAMPED`) a time that misses is said but does not fail the bench: a key goes through more threads in ph than in tmux, so with every processor taken its echo is 2.5 to 3 times tmux's whatever the build. Run it again when the machine is quieter.

Memory is the physical footprint, which Activity Monitor shows. The resident size that `ps` shows leaves out what macOS has compressed, so it says anything from 14 to 160 MB for a daemon whose footprint is 156 MB. CPU is read once the daemon has been left alone for more than a second, because it looks at what a new pane runs a second after its output.

Why: features make a terminal slow a little at a time, and nobody notices the day it happens. A number in milliseconds depends on the machine and on what else it is doing; the ratio to a program that did the same work a moment ago does not.

## What the owner expects of our speed

He approved these, and `make bench` fails on each. They are in `MEASURES` in `bench.rs`.

| What | At most | Why |
|---|---|---|
| Echo of a key, 1 pane | 2 times tmux, and 0.5 ms | Typing is what he does all day, and tmux is what he is used to. |
| Attach, switch tab, switch focus, wheel, print 200,000 lines with and without a client | tmux | phactory replaces tmux for him, so it must not feel slower. |
| Open a pane | 1.5 times tmux | Most of it is the program starting. |
| Memory for each extra pane | 0.25 MB | Twenty and more panes stay open for weeks. |
| CPU with 1 pane and with 22, and nothing happening | 1% | Panes that wait must not cost battery. |

"No worse than with 1 pane" is judged as: from 1 pane to 22 we lose no more than tmux does. The two are measured half a minute apart, and the machine may have got busier. A time in milliseconds is allowed to grow by as much as tmux's own time grew since the baseline, for the same reason; the ratio is not.

**When a change cannot meet one:** say so, with the number, and bring it to the owner before merging. Never raise a number here or in `bench.rs`, and never take a new baseline to make a change pass, without his word.

Why: a ratio to the last baseline alone lets us get a little worse every month. These do not move.

## The shader is checked off screen


Why: a shader that hides what it was not told of blacks out the whole window, and no test that reads cells can see that.

## A hidden set of workflows, which builders are trusted not to read


Why: an agent that fits its work to the tests it knows can miss the behaviour. Keeping them somewhere else would stop only an agent that cheats, and the owner decided against it: "we have to trust the agents to be honest, so let's not over-engineer".

## Test daemons never touch the owner's


Why: tests run on the owner's own machine next to his real daemon, tmux and terminals.
