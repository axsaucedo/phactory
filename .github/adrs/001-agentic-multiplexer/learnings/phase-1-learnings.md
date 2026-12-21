# Phase 1 learnings

Appended as they happen, newest last.

- 2026-12-21. Step 1, scrollback. libghostty-vt's own viewport stays put when scrolled back, but once it is at the bottom it follows new output even after an explicit "scroll to row", so it cannot freeze copy mode at the bottom. A tracked cell (`ghostty_terminal_grid_ref_track`) on the view's first row does it, and it also follows a trimmed scrollback and a reflow, which plain screen rows do not. The calls are declared by hand in `vt.rs`, as the size callback was, since bindgen is not installed here.
- 2026-12-21. Keyboard copy mode is built in place, not as "open the scrollback in Neovim". Mouse selection inside one pane needs a drawn selection over the pane anyway, and once that exists the vi keys are a few hundred lines in one file; the Neovim route would add a second screen, up to 0.8 s to open at 50,000 lines, and his Neovim config's start-up on every use.
- 2026-12-21. libghostty-vt's plain formatter gives an empty string for a selection that starts past the end of a row's text and drops empty rows at the end of a selection, so copy mode adds those newlines itself.
- 2026-12-21. Measured with a 240x60 client and 50,000 lines printed: the 48 MiB cap kept 24,145 rows at 238 columns (about 50,000 at 118). A wheel notch to a frame on the client: p50 3.5 ms, p99 13 ms, max 16 ms over 300 notches. Idle with a client attached and the pane scrolled back: 0.00 s CPU in 10 s. Daemon RSS 55 MiB.
- 2026-12-21. Synthetic scroll-wheel events posted to our Ghostty's pid (CGEvent postToPid) never reached the terminal, with or without it in front, so the real wheel was not exercised in Ghostty; the wheel went through the daemon's input path with the bytes Ghostty sends. Key events posted the same way do arrive.
