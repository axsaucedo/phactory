# Bugs found by the Rust contestant

One entry per bug: what it was, how it was found, the commit that fixed it, and minutes from finding to fix.

## Phase 0

- **Clippy: six nested `if let` blocks that could be one let-chain, a request message 256 bytes larger than the other channel messages, and one unused function.** How found: linter (`cargo clippy -- -D warnings`). None was a behaviour bug; the large message was boxed so every pty chunk on the channel does not carry 256 bytes of padding. Fixed in the phase 0 commit. Minutes: 3.

## Feature 5

- **Text sent right after a pane opens was echoed twice.** f5b's `say` reached the pane before `phfake sh` had put its tty in raw mode, so the tty's cooked-mode echo printed the line first (`echo abc...` with no prompt), the workflow's `expect A.text~="0123"` matched that echo, and copy mode then worked on a screen the program had not drawn yet. A real shell or agent opened and typed into at once shows the same garbage. Fix: each pane's writer thread holds input until the program's first output, or 500 ms. How found: workflow (f5b), then a by-hand repro (`newtab` and `send` with no pause). Commit: the feature 5 commit. Minutes: 8.
