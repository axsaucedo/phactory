# `ph reload`, the full version (not taken)

**What it was.** `ph reload` swaps the running daemon for a newly installed build while every program in every pane keeps running. This version handed over everything the daemon holds: panes with their screens and scrollback, attached clients with half a paste in flight, popups, the palette, the overview, the sidebar's hold on the keys, notifications that were up or due, the copy buffer.

**Why it was not taken (2026-12-23).** It came to 1,143 lines added in `src/`, where the owner had been told about 300 to 400. His words: "what do you mean palette overview sidebar notifications attached clients, why you need all that? Is that all really necessary (vs inferred)? could we not just have indeed the minimal panes and then everything else infers from there?" It was cut down to panes only, which is `reload-small` beside this folder.

**What it measured.** 200 reloads under load with the same pids and 130,256 lines whole and in order. 30 reloads with 20 panes: memory 102 MB before, 130 after the first, 128 after the 30th. The window stood still for 55 to 96 ms. Real Claude Code and Codex, logged out, kept pids, sessions and input modes through 6 reloads.

**What it taught.**
- An estimate taken from a spike that handed over only panes did not cover the state added since: popups, lists, notifications, clients. Count the state before quoting a size.
- Handing over everything makes a reload invisible, and nobody had asked for invisible. Most of the daemon's state can be rebuilt the way a restart rebuilds it.
- Naming every field of a struct without `..` makes the compiler refuse a new field until someone says where it goes on a reload. That check caught three fields added on main the same day.
- `make install` must move a new binary into place and never write over the file a running daemon was started from: macOS kills the next launch. This fix was on this branch and was missed when it was parked; it reached main a day later, after it had bitten.
- Polling before every pty read made floods about 40% slower; a signal that interrupts the readers costs nothing.

## Its commits

Branch `feat/reload`, from `2a98214`. They are in main's history through the merge of this folder.

- `8ac4f42` refactor: threads that read can stop before a read, and typed input is counted to the byte
- `9d00a42` test: the runner can reload the daemon and swap the ph at its path
- `057096d` build: make install moves ph into place, and make reinstall reloads the daemon
- `46f3a00` feat: ph reload puts the installed ph in the place of the daemon and stops nothing
- `9dbd675` test: the battery reloads the daemon 200 times under load
- `2b213d8` docs: ph reload: the decision, the rule of three bins, the protocol and how to upgrade
- `6ea54c0` fix: a pane's reader waits in the read again, and a reload interrupts it
- `ebb5109` fix: ph reload is answered only once the old daemon takes no more requests
- `192393f` docs: why a pane's reader is interrupted and does not poll
- `4c8023f` Merge branch 'main' into feat/reload
- `ef71eab` Merge branch 'main' into feat/reload
- `57c62e4` Merge branch 'main' into feat/reload
- `1adf5a5` test: the scripts of u03 and u09 use a descriptor that nothing else has

## The code

`code.patch` is everything the branch changed outside its own spike folder, against `2a98214`: 2954 lines. Read it, or try `git apply --3way code.patch` on a branch from that commit.
