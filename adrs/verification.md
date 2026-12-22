# Verification



## Tests are workflows against the real binary


Why: a multi-step workflow catches the bugs that live between features (a restart after a move, a paste after a resize), and it cannot be written against internals that change.

## Invariants are checked after every step



## Fake programs stand in for agents and editors


Why: real agents are slow, cost money and change every week; a fake that speaks the same protocol on a real pty is deterministic. Hard links, not symlinks, because macOS names a process after a symlink's target.

## The real client is tested in a real pty, read back through the real emulator


Why: drawing, input encoding and restoring the owner's terminal on exit can only be judged from the bytes his terminal receives.

## tmux is the reference wherever it can do the same thing


Why: the owner's habits are tmux's behaviour, details included, and asking tmux is cheaper and more exact than describing it.




## The battery abuses a daemon before every merge






## Test daemons never touch the owner's


Why: tests run on the owner's own machine next to his real daemon, tmux and terminals.
