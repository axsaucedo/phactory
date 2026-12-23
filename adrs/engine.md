# Engine



## One daemon owns every pane; clients only draw and forward



Why: the owner closes windows and reboots; the panes and agents must not care. A failed connection does not prove that a daemon is dead, and taking it for dead would end his live panes.

## One core thread owns all state



Why: libghostty-vt terminals are not `Send`, so the compiler keeps them on one thread, and one owner makes every state change easy to reason about.

## Nothing the core does waits on a program or a client


Why: one stuck program or client must never freeze the other panes or the owner's typing.

## Each pane's screen is a libghostty-vt terminal from a pinned prebuilt release

Every pane has a `vt::Terminal`. The library is Ghostty's emulator, `libghostty-vt`, linked statically from the signed prebuilt release. `GHOSTTY_VT_VERSION` and `GHOSTTY_VT_SHA256` in `Makefile` are the one place it is pinned; `make setup` downloads it into `deps/ghostty-vt` and checks the checksum, and `build.rs` only links it and never touches the network (`GHOSTTY_DIR` points it at another copy by hand).

Why: Ghostty's emulator is the one the owner's terminal runs, so a pane's screen matches what he would see without us, and a prebuilt release needs no Zig toolchain.

## Our own thin binding to the C library


Why: nothing moves under us except the C library itself, and the community wrapper `libghostty-rs` remains the fallback.

## The daemon is the only answerer of terminal queries


Why: with two answerers a program gets two replies or the wrong one; the owner's terminal is not on the pane's pty.

## Length-framed JSON over a Unix socket, with `docs/protocol.md` as the contract


Why: the battery's fuzzers and the workflows can drive any daemon through it, and plain JSON keeps every client trivial.

## The daemon starts with a small, clean environment






## Each tab is a binary split tree, and every pane has a whole box



## Pane programs run on their own pty, as session leaders



## Scrollback is capped in bytes per pane

Each terminal keeps history up to `PH_SCROLLBACK_BYTES` (`Config::scrollback_bytes`, default 48 MiB in `server.rs`) with no line limit; the oldest rows go first. `ph read --history` returns it as text (`screen::history_text`).


## The layout is saved after every change and restored on start












## The log records commands and state changes, never pane output


Why: a bug the owner hits should be replayable as a workflow without his screen contents or keystrokes leaving the machine.
