# Worker B, the first bundle: 2, 4, 6, 8 and 10

**Nothing here was built or run by me.** I checked only the syntax of the scripts. `fast-tests` builds the faults of all 4 workers in 1 ph and plays the old and the new tests with it. What it needs to get to main: that run, green without a fault and red with it, and then the whole suite after the merge.

Branch `test/quick-b`, 1 commit for each test. The faults are on `wip/quick-proof-b` (a85d3f9f6), each with the number of its test. Nothing in `src/` or in the runner is changed on the branch with the tests, so no other test is touched. All conditions of the rows that check (`expect`, `within`) are word for word. r30 has 1 more.

## 2, mac7-heavy-suites (718b0e439)

- **Waited for:** `ph heavy` looks again after 8 s, or 2 s behind others (`AGAIN` and `TURN`, `src/heavy.rs:26-29`, slept in line 71), a quarter of that in tests. And for 8 sleeps in its scripts, 0.5 to 3 s each.
- **Changed:** `PH_PACE=20` in `h.sh`, so it looks 5 times as often. The sleeps are now a wait for what has to be there, for the next second (tickets are ordered by it), or for a full look of each one that waits, which its ticket shows by its time (`looks.pl`). "It isn't let in" is now seen after at least 1 full look of each, and before after 1.5 or 3 s.
- **Fault 2:** a suite doesn't show its ticket, so those behind it go first (`src/heavy.rs`).

## 4, r36-daemon-does-not-answer: stays as it is

- **Waits for:** a command gives up after 10 s of silence (`ANSWERS`, `src/client.rs:111`), and `ph wait` after 5 s and 10 more (`LOOK`, line 114). The last command has to wait on past all that, so its watch ends it after 22 s. The commands run side by side already.
- **Why not shorter:** these are the real times of a client whose daemon is silent, so `advance` reaches nobody. With a watch of 17 s a `ph wait` that gives up after 20 s would pass, and the room for a busy Mac would shrink from 7 s to 2.
- **What would help, in `src/`:** let both times go through `clock::paced`, with a variable of its own and not `PH_PACE`, or each command of every test would give up after 2.5 s on a busy Mac.

## 6, k67-phantom-backup (6022855f8)

- **Waited for:** 7 sleeps of 1 s, most to see that nothing was sent. `ph phantom-send` is a program of its own that outlives the turn (`save`, `src/lead/keep.rs`), so nothing said when it was over.
- **Changed:** `turn.sh` gives it an open pipe (`9>&1 | cat`), and `cat` ends when the turn and the sender have ended. So the check comes after all that could be sent, and before it came after 1 s, also if the sender was slower.
- **Fault 6:** the 10 minutes between 2 sendings aren't kept (`save`).
- **Left:** the page with the yes stands 1 s before a key counts (`STANDS`, `src/added.rs:20`), 2 times here. That's a real sleep in the client.

## 8, r30-the-app-ends (25c6fb495 and ae1dca270)

- **Waited for:** 4 s before the signal, since ph puts back what was so 3 s before it (`BEFORE`, `src/core/again.rs:13`, on the Mac's clock). Then 3 s for each of the 2 times that it comes back (`QUIET`, line 15), when it answers no request, so `advance` can't move it. And 0.5 s for each stop, because of the program that ignores SIGTERM (`src/core.rs:723`).
- **Changed:** 2 daemons side by side. One comes back twice, the other comes back once and is then stopped by a shutdown and by a person, with the same panes in the same states. The 4 s are now until no file of ph was written for 3.1 s. The first daemon still comes back a second time from having come back.
- **Not the same:** the daemon that is shut down has come back by itself once before, and in the old test twice. A new condition, `once:ABDH`, sees that it did come back.
- **Fault 8:** what the files said before the signal isn't put back (`src/core/again.rs`).
- **What stays:** about 9 s of real time (3 + 3 + 3).

## 10, k68-phantom-backup-refused (86c21dda7)

- **Waited for:** 2 sleeps of 1 s as in k67, and a slow push of 3 s in the stand-in for git.
- **Changed:** the same pipe (`whole.sh`). The slow push now ends when the file `slow` is gone, or after 3 s as before. The script removes it once it has looked that nothing was pushed when the turn was over, so a turn that waits for the network still turns the row red. The stand-in reads its path without a `cat` at each call.
- **Fault 10:** an address that anybody can read is told of, and the notes go there all the same (`send`, `src/lead/keep.rs`). They go only to a folder of the test's own.
- **Left:** 5 pages that stand 1 s each.

## What would help in `src/`

`STANDS` through `clock::paced` would save about 0.75 s for each such page. I didn't count the tests that open one.
