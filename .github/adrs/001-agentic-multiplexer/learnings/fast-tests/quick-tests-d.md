# Worker D: quick tests, even numbers 12 to 50

Nothing was built or run. Times are worked out from the source. Tests: `test/quick-d`. Faults: `wip/quick-proof-d`, commit `59e1ccdcf`, each with its test's number.

## 12 f1h-ended-program-is-not-stuck (`aaa7df256`)

- Waited: `sleep 12500` for `KILL_GRACE` 1 s and `MUST_END` 10 s (`src/core.rs:97` and `:101`), both ph's clock. Expected: about 12 s less.
- Change: `advance 12500`, after a new row `expect tabs=1` so that ph has closed the pane before the clock moves. All rows of the old test are word for word.
- Fault 12 (`close_pane`, `src/core.rs`): ph waits for a program that has ended as for one that runs, and calls it stuck after 10 s. It signals nothing, since the pid is nobody's by then.

## 14 k35-phantom-wakes (`bc4dfbafe`)

- Waited: `sleep 1900`, 1900 and 1800 for `ph phantom-wait`, which sleeps `SETTLE` itself (`src/lead/wait.rs:18`, 1 s under `PH_PACE`) and then decides. Its own process, so `advance` can't end it. Expected: about 2.5 to 3 s less, the 1 s of `SETTLE` stays each time.
- Change: scripts wait until `phantom/.wake` shows the decision (the end kept in `ended`, or `since` moved on). All old rows are word for word. New rows are the scripts, `was.txt` and 3 `expect S.text~=`. `expect W.code=` can now come a few ms before a wrong exit; the later `W.err` rows still catch it, since W ends only once.
- Fault 14 (`open`, `src/lead/wait.rs:211`): a question that was answered at once still wakes. Old red at the second `expect W.code=`, new there or at `W.err~=" A \"shop\" needs: 4 downloads..."`.

## 16 j42-a-wait-that-was-killed (`6079e5599`)

- Waited: `many.pl` paused 10 ms after each of 600 waits (6 s at least), so that ph did not reach `MAX_CONNS` 512 (`src/server.rs:32`). Expected: about 6 s less or more.
- Change: each closes only its sending side, which `until_gone` (`src/server.rs:343`) sees as before, and waits for ph to close the connection. If one takes 1 s, the rest go at the old pace. All rows are word for word.
- Fault 16 (`serve`, `src/server.rs:338`): the connection of a wait whose client has gone keeps its place. Both should go red at `expect L.code=0`.

Fault 12 was changed after the first report (`c6e64f4ce`): it now waits for pid 2000000000, so that a stop signals nobody.

## 18 r09-broken-settings (`3b3993023`)

- Waited: `expect@15 S.text!~="could not be read"` for the 10 s of the notice (`src/core/requests.rs:623`), the clock of the test's own second daemon. Expected: about 9 s less.
- Change: once the window shows the words (new row), pane Q sends that daemon `advance 10000` by `ph do`. All old rows are word for word. `own.sh` also writes the socket's path to `sock.txt`.
- Fault 18: the words stand for 60 s. Both should go red at `S.text!~="could not be read"`.

## 20 at15-something-comes-of-a-yes: stays

- Its waits are many short ones for ph to type and to visit `/permissions` (`src/core/recent.rs:28-34`), where each step also waits until the program has read the key. A clock sent ahead would race the stand-in.

## 22 r52-enter-runs-it-again: stays

- `ran()` sleeps 0.5 s, 7 times, to see that no more runs than should. That is real time of real shells, and nothing later is sure to come after a wrong run. 2 to 3 s could go if only the last one kept it, which I would call weaker.

## 24 j21-closed-pipe (`dfe80e7a0`)

- Waited: `sleep 0.2` in front of each of 25 commands, so that the reader `true` had ended before ph wrote. Expected: about 5 s less.
- Change: the commands write into a named pipe whose reading end is closed before the first one (`exec 4<>pipe 5>pipe 4<&-`). All `expect` rows are word for word.
- Fault 24 (`end_with_the_reader`, `src/main.rs`): a closed pipe ends ph with a panic. Both should go red at `S.text!~="BAD"`.

## 26 pl22-restarts (`cffa03798`)

- Waited: `sleep 1.5` 4 times, for the `ph feed` of an earlier start to connect late (`src/core/feed.rs:34`, `WATCH` kills it within 1 s). Expected: about 5 to 6 s less.
- Change: each start writes its process group to `pids`. The script waits, at most 100 looks, until only 1 group lives and `ph plugins` shows its entry, and then prints as before. It asks with `kill -0`, which signals nothing. All `expect` rows are word for word.
- Fault 26 (`restart_feed`, `src/core/feed.rs`): a restart of a feed that ph has started ends its connection and starts none. Both should go red at `R.text!~="not connected"`. It doesn't test the late connect itself, which only chance brings, as before.

## 28 at01-only-the-keyboard-answers (`d0a39b5f6`)

- Waited: `sleep 1` 3 times in each of 2 windows that a program opens (about 3.5 s each). Expected: about 5 s less.
- Change: the window types once `Allow` stands in what it drew, waits 0.3 s after the `y` as the test's own `sleep 300` does, and keeps its input open until it has said `detached`. The second window writes `forged-below`. All `expect` rows are word for word. The time that a wrong `approved` has to show is 0.3 s and some, and was 2 s: that is the 1 thing that is narrower.
- Fault 28 (`src/server.rs`, where `req.hand` is set): every window of ph counts as the host user's. Both should go red at `expect A.state=blocked A.text!~="approved"` after `loose-2`.

## 30 mac11-calm-has-an-end (`45abac618`)

- Waited: the next look of `ph heavy`, every `AGAIN` 8000 ms / `PH_PACE` 4 = 2 s (`src/heavy.rs:30`). Expected: about 6 s less.
- Change: `h.sh` sets `PH_PACE=40` for `ph heavy` only. All rows are word for word. Load and idle come from a file, so no real time is measured.
- Fault 30 (`calm`, `src/heavy.rs`): an end that has passed still holds. Both should go red at `S.text~="went at once\npast-2"`.

## 32 s10-setup-turns (`10b281483`)

- Waited: 12 parts of `ph setup` one after the other. Expected: well under half of 8.7 s, not sure.
- Change: `all.sh` runs `t.sh` once for each part, in a folder of its own, all at once. `t.sh` and the `expect` rows are word for word. The parts share the daemon, whose settings none of them reads.
- Fault 32 (`hooks`, `src/setup/agents.rs`): a rule of ph that is gone is not noticed. Both should go red at `S.text~="rules: ok"`.

## 34 k51-quit-is-gone-for-good: stays

- Its sleeps wait for a helper process to be gone (no state shows it) and for nothing to come from the hook, which decides in its own real time. Only the last of 3 has a state to wait for, under 1 s, and reading it needs another pane, which changes what is in front.

## 36 s05-setup-profiles and 38 s06-setup-hook: stay

- Their parts set and read `ph set mode` and `hook` in the 1 daemon of the test, so side by side they would undo each other. A daemon for each part is possible and I didn't want to write that blind.

## 40 d36-a-start-keeps-the-settings (`94fb95087`)

- Waited: a watcher that reads `settings.json` for 6 s, and `sleep 1` for it to begin. Expected: about 5 s less.
- Change: the watcher writes `on` when it reads, and ends once `enough` is there, which is after `A.state=idle`. 6 s stays as its longest. All `expect` rows are word for word. It no longer watches what ph saves later than the start.
- Fault 40 (`src/server.rs`): the tabs come back before the settings are read. Both should go red at `W.text~="saw: True."`.

Faults of 28 to 40: `d1ccbf9fc` (30, 32, 40), `8ecd95310` (28).

## 42 k49-phantom-panel (`412b105c7`)

- Waited: `sleep 2` for the page to read `tasks.md` again. Expected: under 2 s less.
- Change: a new row `expect@10 T.screen~="a new task"` in place of the sleep. All old rows are word for word. `sleep 2100` stays: the hook looks in its own real time and nothing must come.
- Fault 42 (`untold`, `src/lead/panel.rs`): a note that is not finished goes to the phantom. Both should go red at `expect W.code=` or at `W.err!~="unfinished"`.

## 44 pl16-bad-feeds: stays

- It waits for 30,000 lines of a flood to go through `ph feed`, and the flood is what it tests.

## 46 k43-restart-wakes-the-phantom: stays

- Its sleeps give `ph phantom-wait` real time to look, and then nothing must come. No state shows that it looked.

## 48 r14-resumed-says-its-state: stays

- Its sleeps wait for a real helper process of 1.5 s to end and for ph to look at who runs there. Neither has a state.

## 50 pl28-own-test (`b1df6fed8`)

- Waited: `sleep 2` before the kill and `sleep 2` after it, in `killed.sh`. Expected: about 3.5 s less.
- Change: the test of plugin `odd` writes `started` and then sleeps 30 s, where it was `/bin/sleep 30` alone. The script waits for that file, and after the kill up to 40 looks of 50 ms for the folder to go. All `expect` rows are word for word.
- Fault 50 (`test`, `src/plug.rs`): what the feed wrote to its errors is not said. Both should go red at `T.text~="the feed was here"`. It is not at the kill, where no fault may stand.

## Also

- `a6279f40d`: the new loops of 14 and 40 end by themselves.
- Faults of 42 and 50: `71b8d6b64`.
- The changed scripts pass `bash -n`, `perl -c` or Python's `compile`. That is parsing only.
- To get to main: the run at a GO (old and new, with and without each fault), then `make lint` and `make test-all`. `wip/quick-proof-d` never goes into main.

## After the first round

- 14: `was.txt` is written by `printf %s`, since `>=` does not read a number with a newline behind it (`514ae3063`). It is the only row of mine that compares a file as a number.

- 42 stays after all: the row on `a new task` was red 3 of 3, since with the shader the page draws its words as pictures. Taken back in `693dce187`. Fault 42 is not needed.

## Third bundle: 128 to 184

Faults on `wip/quick-proof-f` in `f0d01cd8a`, each with the test's number less 100. Nothing built or run. Scripts parse with `bash -n`. Times are not measured.

- 129 l11: 16 cases ran in a row; 12 groups now run at once (`9ecc97033`). Fault 29: the drawing loop is off also with a shader of one's own, red at `loop: ok`.
- 132 k57: `sleep 2` in floor.sh (line 8); waits for a file written after `advance 31000` (`39d2ea199`). Fault 32: a key counts for an hour (`core/lead.rs`), red at `late\nnot typed`.
- 133 s09: 11 cases ran in a row; now at once (`dcfb0066b`). Fault 33: lines of another ph count as done (`setup/agents.rs`), red at `updates: ok`.
- 134 d37: 3 rounds, each 1 s for slow.sh; now at once (`c7b8e077d`). The wait for the daemon also ends after 10 s. Fault 34: kill-server does not wait (`client.rs ending`), red at `still there`. The old form may then start one more daemon on its own socket, so look that none is left.
- 135 k75: `sleep 1` in hears.sh; waits for `waits=1` (`6b6cd4a80`). Fault 35: a try is not told (`core/children.rs`), red at `tried by B`.
- 139 pl09 and 147 w15: ph's own words stand 2 s (`core.rs NOTICE`); `advance 2000` (`20173a618`, `7cdfb0289`). Faults 39 and 47: they stand an hour.
- 149 b01: a notification waits 2 s (`wait=2`); `advance 2000` (`316d86036`). Fault 49: 100 times as long (`notify.rs`).
- 150 d33: `sleep 0.6` and `sleep 1`; both end when the second daemon has ended (`4ee30465f`). Fault 50: it does not say "leaving it alone". The fault that would let it take over ends near a kill, so it is not planted, and this one does not prove the second wait.
- 165 s93: 4 daemons in a row, now at once, each with its own home (`40baf410a`, quotes mended in 718a6c730). Fault 65: the real ph heeds PH_SHIPPED (`proc.rs`), red at `a: not taken`.

Stay: 128 (the wait is for a new agent to start in a pane, and I found no timer of ph to move), 153 and 174 (the time is the clock going through every timer), 155 (the flood is the test), 160 (nothing must start, and no state shows a start), 169 (no sleep or timer of its own that I found), 172 (32 starts of ph; what each costs only a run shows), 184 (I found no state for what its slow row waits for).

## After the second read

- l11: the first row now waits up to 90 s for `end`, then the 16 rows (`6f43587e1`).
- at01: `sleep 1` after `detached` in both scripts (`10160da7a`).
- d36: `sleep 2` before `touch enough` (`85eed3d7f`).
- Not run. This undoes about 1 to 2 s of the gain in at01 and d36 (worked out, not measured).

## After the third run

- s93: `n` is set before the brackets (`e3f4f9e10`). l11, s09, s10 and d37 name their parts right, by reading.
- d37: each round keeps the daemon's pid and asks `kill -0` right after kill-server (`debdfcdf9`). Fault 134 should now turn the new form red at `still there`. The old form stays green with it.
- Not run.
