# Working in phactory

- **Keep it simple.** Do the simplest thing that works: no frameworks, no abstractions for a future nobody asked for, no configuration systems. Fewer files and fewer lines win. If you reach for machinery, write down the simpler option you rejected and why.
- **Read the decisions first.** The ADRs are in `.github/adrs/001-agentic-multiplexer/adrs/`, the plan in `.github/adrs/001-agentic-multiplexer/plan/proposed-plan.md`. Build only what your task names. `docs/protocol.md` is the daemon's contract; change it in the same commit as the behaviour.
- **Tests are workflows.** A test is a `.wf` file in `tests/workflows/` that runs against the real `ph` binary, with `phfake` standing in for agents and editors, and checks state after every step. No unit tests of one function in isolation, unless something must be pinned as a design decision, and then the reason goes in a comment at the top of the test (see the one in `src/vt.rs`). A new feature arrives with workflows that fail before it and pass after.
- **Never weaken, skip or delete a workflow to make it pass.** If you think one is wrong, say so and leave it.
- **Commit eagerly.** One logical change per commit, as soon as it works and its checks pass. Conventional subject (`feat:`, `fix:`, `test:`, `refactor:`, `docs:`, `chore:`, `build:`) and a body that says why and how it was verified.
- **Checks before a commit:** `make test`, and `cargo clippy --all-targets -- -D warnings`. Before a change is merged: `make battery` (about 11 minutes; `make battery-quick` while developing).
- **Learnings.** Append what surprised you, broke, or would change a decision to `.github/adrs/001-agentic-multiplexer/learnings/phase-0-learnings.md`, one dated line each. If a finding invalidates an ADR or the plan, stop and say so.
- **Machine safety.** Temp files go in `./tmp` (gitignored). Test sockets live at `~/.ph-*` because of the 104-byte socket path limit; remove them and stop every process you start. Never touch the owner's tmux, terminal, shell rc or agent settings.
- **Writing.** No hard-wrapped Markdown, short plain sentences, no em-dashes, straight quotes. Code comments say why, not what.
