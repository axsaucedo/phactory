# Disputes

## D1. f4a line 19: `stuck.closed=true` never becomes true, though the daemon has closed the stalled client

What the workflow says: after `say A flood 100000`, the stalled stream client `stuck` must be closed by the daemon (`stuck.closed=true drops>=1`).

What the daemon does (measured 2026-12-21, my feature 4 commit): when a pane stream's unsent bytes pass `PH_CLIENT_BUFFER`, it closes the connection and adds one to `drops`. In the runner's own f4a run, a debug print showed the drop at 11:47:58.342, 1.6 s after the two subscribes (pending 8,389,337 bytes, 8,152 frames queued), and the runner then waited the full 30 s and reported `stuck.closed=false`, `stuck.bytes=0`, `drops=1`, `subs=1` (only `late` left).

Evidence that the connection really is closed from the daemon's side:

- `lsof -p <runner pid> -a -U` at 8 s into f4a lists two unix sockets: the `late` stream (connected) and one whose peer is `->(none)`, the stalled client's socket with its peer gone.
- A hand-made stalled client (python, subscribe to a pane, never read, then `flood 150000`, socket `~/.r5-go-man.sock`) sees, after the drop: `poll()` returns POLLIN|POLLHUP, `send()` fails with EPIPE, and a non-blocking read returns the 7,371 bytes left in its receive buffer and then EOF. `lsof` on the daemon shows only its listening socket.

So any check that looks at the socket (poll, a write, lsof, or reading to the end) sees it closed. My reading is that the runner's `stall` client never looks at its connection at all, or looks only through a read it never makes, so `closed` cannot become true for any daemon. I did not read the runner's source (not allowed), so this is an inference from its outputs. I left the daemon as specified and did not try to game the check.

Everything else in f4a passes in the same run: `late` gets the R frame first, all 40,000 and then all 100,000 lines with no gaps within a flood, is never closed, and `responsive 250` holds.
