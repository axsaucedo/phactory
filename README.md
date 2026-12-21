# phactory

phactory, the phantom factory, is a terminal multiplexer built around agent sessions instead of shells, meant to replace tmux for someone who works with many coding agents at once. A background daemon, `ph`, owns every pane's program and keeps each pane's screen with Ghostty's emulator library, so closing the window loses nothing and the layout and agents come back after a crash. Agents and people drive it through the same small set of commands over a Unix socket.

It is early. Today there is the daemon and its tests; the client that draws tabs and panes in your terminal comes next. macOS only for now.

## Set up, build, test, run

You need Rust (rustup picks the stable toolchain from `rust-toolchain.toml`), Go 1.25 for the test tools, and `curl`, `shasum` and `unzip`.

```sh
make setup          # fetch the pinned libghostty-vt into deps/, checksum verified, and the crates
make build          # target/release/ph
make test           # every workflow in tests/workflows, one line each and a total
make battery-quick  # a shortened robustness battery, a couple of minutes
make battery        # the full battery with the 10-minute soak
make run            # a daemon on ~/.ph-dev.sock; Ctrl-C stops it
```

`make help` lists the targets. A build never downloads the library; only `make setup` does.

## Where things are

- `src/`: the daemon. `src/vt.rs` and `src/vt/ffi.rs` are our own thin binding to libghostty-vt (`tools/gen-ffi.sh` regenerates `ffi.rs` from a new release's headers).
- `tests/workflows/`: the tests, plain-text workflows run against the real binary.
- `tools/runner/`: the runner for the workflows and the battery, and `phfake`, the fake programs that stand in for agents and editors.
- `docs/protocol.md`: what the daemon speaks and where it keeps things.
- `.github/adrs/001-agentic-multiplexer/`: the design record: the ADRs, the plan, the research behind them and the learnings log.
