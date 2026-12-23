# Working in phactory

- **Keep it simple.** Do the simplest thing that works: no frameworks, no abstractions for a future nobody asked for, no configuration systems. Fewer files and fewer lines win. If you reach for machinery, write down the simpler option you rejected and why.
- **Read the decisions first.** Start with `adrs/README.md` and the area file you are changing (see Architecture below). The design record behind them, `.github/adrs/001-agentic-multiplexer/`, holds the numbered ADRs, the plan and the learnings. Build only what your task names. `docs/protocol.md` is the daemon's contract; change it in the same commit as the behaviour.
- **Use the knowledge base.** Before building a feature another tool already has, read the matching page in `kb/` (start at `kb/index.md`), and update the page when you learn something durable.
- **Tests are workflows.** A test is a `.wf` file in `tests/workflows/` that runs against the real `ph` binary, with `phfake` standing in for agents and editors, and checks state after every step. No unit tests of one function in isolation, unless something must be pinned as a design decision, and then the reason goes in a comment at the top of the test (see the one in `src/vt.rs`). A new feature arrives with workflows that fail before it and pass after.
- **Never weaken, skip or delete a workflow to make it pass.** If you think one is wrong, say so and leave it.
- **Commit eagerly.** One logical change per commit, as soon as it works and its checks pass. Conventional subject (`feat:`, `fix:`, `test:`, `refactor:`, `docs:`, `chore:`, `build:`) and a body that says why and how it was verified.
- **Checks before a commit:** `make test` and `make lint` (clippy with warnings as errors). Before a change is merged: `make battery` (about 11 minutes; `make battery-quick` while developing) and `make bench` (about a minute).
- **A pane's state has three bins.** Every field of `Pane` is saved with the layout, handed over by `ph reload`, or lost on reload on purpose. A new one does not compile until it is named in `hand_pane` (`src/core/reload.rs`); raise `HANDOVER` when a handed-over field changes its meaning. The rest of the daemon is rebuilt by restore and needs no rule.
- **Learnings.** Append what surprised you, broke, or would change a decision to the current phase's file in `.github/adrs/001-agentic-multiplexer/learnings/` (now `phase-1-learnings.md`), one dated line each. If a finding invalidates an ADR or the plan, stop and say so.
- **Machine safety.** Temp files go in `./tmp` (gitignored). Test sockets live at `~/.ph-*` because of the 104-byte socket path limit; remove them and stop every process you start. Never touch the owner's tmux, terminal, shell rc or agent settings.
- **Writing.** No hard-wrapped Markdown, short plain sentences, no em-dashes, straight quotes. Code comments say why, not what.

## Commands

Run everything through `make`; `make` alone lists the targets.

- `make setup`: fetch the pinned libghostty-vt into `deps/` and the crates. `build`, `test` and `lint` run it on a fresh clone.
- `make build`: `target/release/ph`. `make install` copies it to `~/.local/bin`. `make reinstall` also reloads the owner's running daemon, or stops it if it cannot, so only he runs it.
- `make test`: every workflow in `tests/workflows/` plus the binding's one test. `make lint`: clippy.
- `make dev-reinstall`: put this build beside `ph` as `ph-dev` and stop the staging copy. `ph --dev` then runs it on `~/.ph-dev`, next to the owner's real `ph` and apart from it, so a build can be tried without stopping his sessions. Only he runs it.
- `make helper`: `φactory.app`, which shows the notifications, from the crate in `helper/`. `make install` ships it beside `ph`. `ph setup` signs and installs it, with the owner's keychain, so only he runs that. Notifications never go to his screen from a test: `PH_NOTIFY_DRY` sends them to a file.
- `make battery-quick`, `make battery`: the robustness battery, short and full.
- `make bench`: speed against tmux, failing on what the owner expects (`adrs/verification.md`) and on a regression. `make bench-update` rewrites the baseline, and the commit that does so says why.
- `make run`: a daemon on `~/.ph-dev.sock` in the foreground.
- `make walkthrough`: rebuild `docs/walkthrough.html`, the guided tour of the code, from `docs/walkthrough-src/`.
- `make ffi`: regenerate `src/vt/ffi.rs` after moving to a new libghostty-vt release; read the diff.
- `make clean`: remove build output and test leftovers.

## Architecture

- `adrs/` is the current architecture and the single source of truth. Read `adrs/README.md` first.
- A change that alters a decision updates its file in `adrs/` in the same pull request, and the description names the file and decision.
- If `adrs/` disagrees with the code, the code wins: fix the file in the same change.
- A change that adds, removes or changes a feature updates `adrs/features.md` in the same change. A change to the module graph regenerates it with `make modgraph`, and the commit says why.
- `.github/adrs/001-agentic-multiplexer/` is the design record of how decisions were reached. Do not rewrite it to match the code.

## Agent instruction files

- `.github/copilot-instructions.md` is the one real file. `CLAUDE.md` and `AGENTS.md` at the root are symlinks to it.
- Only ever edit `.github/copilot-instructions.md`. Path-scoped rules, if any are added, go in `.github/instructions/<name>.instructions.md` with the same globs in `applyTo:` and `paths:`, symlinked from `.claude/rules/<name>.md`.
