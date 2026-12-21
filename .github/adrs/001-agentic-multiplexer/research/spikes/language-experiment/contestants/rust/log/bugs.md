# Bugs found by the Rust contestant

One entry per bug: what it was, how it was found, the commit that fixed it, and minutes from finding to fix.

## Phase 0

- **Clippy: six nested `if let` blocks that could be one let-chain, a request message 256 bytes larger than the other channel messages, and one unused function.** How found: linter (`cargo clippy -- -D warnings`). None was a behaviour bug; the large message was boxed so every pty chunk on the channel does not carry 256 bytes of padding. Fixed in the phase 0 commit. Minutes: 3.
