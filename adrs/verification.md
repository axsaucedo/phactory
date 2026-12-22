# Verification



## Tests are workflows against the real binary


Why: a multi-step workflow catches the bugs that live between features (a restart after a move, a paste after a resize), and it cannot be written against internals that change.

## Invariants are checked after every step



## Fake programs stand in for agents and editors


Why: real agents are slow, cost money and change every week; a fake that speaks the same protocol on a real pty is deterministic. Hard links, not symlinks, because macOS names a process after a symlink's target.

## The real client is tested in a real pty, read back through the real emulator


Why: drawing, input encoding and restoring the owner's terminal on exit can only be judged from the bytes his terminal receives.

## tmux is the reference wherever it can do the same thing

`tmuxcopy` (`tools/runner/src/bin/runner/tmuxref.rs`) runs tmux on a private server with no config, sends it the same copy-mode keys over the same file and keeps what it copied, so a workflow compares our buffer with tmux's (`c02`).

Why: the owner's habits are tmux's behaviour, details included, and asking tmux is cheaper and more exact than describing it.

## The runner is a crate of its own that shares no code with ph

The runner and the fakes are in Rust, like the daemon, in `tools/runner/` with their own `Cargo.toml` and lock file. The crate never imports or copies code from `ph`: no `proto.rs`, no `vt.rs`, no path dependency. It has its own copy of the wire format, written from `docs/protocol.md`, and knows the daemon only through the socket and the binary.

Why: one language keeps the project easier to hold in mind, and separate code means one bug cannot hide in both the daemon and its tests.




## The battery abuses a daemon before every merge



## The speed bench compares us with tmux, in the same run




## The shader is checked off screen


Why: a shader that hides what it was not told of blacks out the whole window, and no test that reads cells can see that.

## A hidden set of workflows, which builders are trusted not to read


Why: an agent that fits its work to the tests it knows can miss the behaviour. Keeping them somewhere else would stop only an agent that cheats, and the owner decided against it: "we have to trust the agents to be honest, so let's not over-engineer".

## Test daemons never touch the owner's


Why: tests run on the owner's own machine next to his real daemon, tmux and terminals.
