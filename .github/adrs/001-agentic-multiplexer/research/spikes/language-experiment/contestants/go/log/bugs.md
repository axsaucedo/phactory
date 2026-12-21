# Bugs found by the Go contestant

One entry per bug: what it was, how it was found, the commit that fixed it, and minutes from finding to fix. "Baseline" means the bug was listed in baseline.md before I started (found by the referee's battery or race run); I still say how I confirmed it.

## Feature 1

**B1. Programs that ignore SIGHUP survive closing and daemon crashes** (baseline finding 7). Closing sent SIGHUP and closed the pty, nothing more; after a kill -9 restore the old copy kept running and a new one was started. How found: battery (baseline), confirmed by reading `ptyProc.Kill`. Fix: SIGKILL the group after 1 s; save the pid in the state file and on restore kill a stale program that still leads its own group with the same command. Commit 3eae4d3. Minutes: 2 (part of feature 1).

**B2. Data race: resize on a closed pty fd** (baseline finding 10). `ptyProc.Resize` did an ioctl on the master fd while the exit path could have closed it. How found: race detector (baseline), confirmed by reading. Fix: a per-process mutex and closed flag around the master fd. Commit 3eae4d3. Minutes: 1.

**B3. Fake programs built into the daemon; PH_DEFAULT_CMD ignored** (baseline accident). The daemon re-executed itself as `ph fake sh` for the default program, so `exit 3` in a default pane could never return 3. How found: reading the code against protocol.md section 1. Fix: removed fake.go and the in-process harness; default argv from PH_DEFAULT_CMD, then $SHELL. Commit 3eae4d3. Minutes: 2.

## Feature 3

**B4. The snapshot's `text` was the whole scrollback, not the visible screen.** The plain formatter covers the history too, so every `state` call formatted up to 10,000 rows per pane, and `text` did not match protocol.md ("the visible screen"). No core workflow caught it because they only use `~=` matches. How found: reading the runner's failure output for f5c in the first baseline run (A.text held 50 flood lines in a 9-row pane). Fix: `paneText` restricts the formatter to a selection over the active area unless history is asked for. Commit in feature 3. Minutes: 3.

## Feature 4

**B5. Stream clients leaked: a client that hung up kept its fd and goroutine until output flowed; a dropped client that stopped reading was never disconnected; the queue counted frames, so a client reading normally was dropped in a flood and lost output** (baseline finding 3). How found: battery and h4/f4a (baseline), confirmed by reading `serve` and `broadcast`. Fix: stream.go. Each client has a byte-counted queue written by its own goroutine; going over budget closes the connection (which also unblocks a write stuck on a full socket); a reader goroutine closes the client as soon as it hangs up. Commit in feature 4. Minutes: about 8 for the whole of feature 4.

**B6 (not a daemon bug, a dispute). f4a's `stuck.closed` stays false although the daemon closed the stalled client 1.6 s into the second flood.** How found: workflow f4a, then a debug print, `lsof` on the runner and a hand-made python client. See disputes.md D1. Minutes: about 6 spent before writing it up.

## Feature 5

**B7. Input to a new pane was echoed twice** (the pty's own echo before the program switched to raw mode, then the program's). How found: workflow f5b (5 of 5 failures), then a hand-made python client. Fix: hold a new pane's input until its first output or one second (host.go `setReady`), see disputes.md D3. Commit in feature 5. Minutes: about 8 from the first f5b failure to green.

No other bugs in feature 5: copy mode passed f5a and the copy logic of f5b on the first build. f5c fails on what I believe is a wrong expectation (disputes.md D2).
