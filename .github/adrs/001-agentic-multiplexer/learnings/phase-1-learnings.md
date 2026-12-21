# Phase 1 learnings

Appended as they happen, newest last.

- 2026-12-21. Step 1, scrollback. libghostty-vt's own viewport stays put when scrolled back, but once it is at the bottom it follows new output even after an explicit "scroll to row", so it cannot freeze copy mode at the bottom. A tracked cell (`ghostty_terminal_grid_ref_track`) on the view's first row does it, and it also follows a trimmed scrollback and a reflow, which plain screen rows do not. The calls are declared by hand in `vt.rs`, as the size callback was, since bindgen is not installed here.
