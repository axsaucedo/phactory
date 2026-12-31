# Quick tests, writer C (odd numbers 11 to 49)

Nothing was built or run. All savings are worked out from the source and the times in the brief.

## 11. a11-notify-turn-end (7fbe822b2), about 6 s less expected

Waited for: the 2 s that ph gives a finished turn before its notification (`SETTLE`, `src/notify.rs:18`), 3 times in real time.
Changed: before each of those 3 rows, wait for the end of the turn (`A.state=done A.msg=`, `C.state=done`, `C.shown=done`), then `advance 2000`. All old rows are word for word.
Fault 11, `src/notify.rs:224`: each new turn starts the worked time anew, also while something runs behind it. Red at `banners.last!~="finished after 1 s"`.

## 13. at17-the-screen-before-each-key (b8b13f26f), about 5.8 s less expected

Waited for: 8 times `sleep 600` and once `sleep 1000`, to give a key that ph should not type (`src/core/recent.rs:295`) time to show.
Changed: the 600s are gone and the 1000 is `advance 1000`. The host user's keys at the question are `n Enter` and not Escape, so the 5 rows `pressed "\x1b"` are now `pressed "n\r"`: the pty keeps the order, so these say that no key came before.
Fault 13, `src/core/recent.rs:298`: ph presses Escape where something else asks. Red at the first block, at the `touch other` or `pressed` rows.

## 15. k40-phantom-looks-at-what-ended (aeec932c2), about 5 s less expected

Waited for: 4 times `sleep 1900`, for a loop of `ph phantom-wait` (`src/lead/wait.rs:259`; its look of 1250 ms is a timeout in the daemon).
Changed: `advance 2000` with `waits>=1` on both sides, and `phantom/.wake` to see that the waiter has the ends of turns. 1 more `advance 2000` before `expect@15 W.code=2`. All old rows are word for word. The runner's list of files got `phantom/.wake` (`tools/runner/src/bin/runner/wf.rs:766`), which no other workflow names.
Fault 15, `src/lead/wait.rs:261` and `:319`: `check=off` does not keep it from looking. Red at `expect W.code=` (old) and at `phantom/.wake~="shop\\\" done"` (new).

## Only a run shows (11 to 15)

- 13: that the question takes `n` and Enter as `pressed "n\r"`.
- 15: that `waits>=1` after `advance 2000` is the waiter's new wait, also on a busy Mac.
- 15: the 2 waits of 1 s (`SETTLE`, `src/lead/wait.rs:23`, a sleep in `ph phantom-wait` itself) stay.
- 11: line 72 (`say B task 0 0 0 gap=2800`, 2.1 s) stays, since its time is in phfake.

## 17. mac9-heavy-order (b6f56515a), about 5 s less expected

Waited for: the looks of `ph heavy` (`src/heavy.rs:71`, 8 s and 2 s divided by `PH_PACE`), 2 `sleep 1.1` for a place in the row by the second (`src/heavy.rs:150`) and a `sleep 1`.
Changed: `PH_PACE=20` for `ph heavy` alone, a wait for the next second, and a wait until the suite and the calm one say that they wait. All rows are word for word.
Fault 17, `src/heavy.rs:150`: a ticket's time is turned round, so who came last goes first. Red at the `others came before it` or `order:` row.

## 19. r18-forced-to-the-disk, stays

It times a thread of the daemon that sleeps 1 s of real time and forces at most once a second (`src/disk.rs:35`). A shorter window would let a wrong ph pass.

## 21. s02-setup (6f7a187ca), about half of 12 s expected

Waited for: some 25 cases, one after the other (old line 47, `expect@120 S.text~="\nend"`).
Changed: 4 rows side by side in folders of their own. All old rows are word for word. Nobody measured the cases, so the rows may be uneven.
Fault 21, `src/setup/zshrc.rs:104`: a comment counts as a line of theirs. Red at `spelled: ok`.

## 23. k58-messages-past-a-draft (7a9edb211), about 5 s less expected

Waited for: the looks of `ph phantom-wait` (`src/lead/wait.rs`, 1250 ms timeout in the daemon), with `sleep 2300` and `sleep 1900`.
Changed: `advance 2000` with `waits` before or after. All old rows are word for word.
Fault 23, `presses` in `src/lead/wait.rs`: a progress message with "built" wakes it. Red at `waits>=1` (new) and at `S.text!~="code"` (old).

## 25. s11-setup-stranger (2f2dfcfb7), about 1.5 s less expected

Waited for: 11 cases one after the other (`expect@90 S.text~="\nend"`).
Changed: once, edited, link and nocopy run beside the rest and do not set the daemon's notifications. All rows are word for word. The other 7 share the daemon's settings and stay in one row.
Fault 25, `src/setup.rs:606`: "Nothing was changed" is said also to who has a `setup.conf`. Red at `owner: ok`.

## Only a run shows (17 to 25)

- 21 and 25: that no case in one row disturbs one in another. I went by the source of `ph setup`.
- 25: that the 4 cases pass without `ph set mode=log hook=send`.
- 23: that `waits>=2` holds while both waiters wait.

## 27. j10-state-of-the-reporter (af8c7cd77), about 6 s less expected

Waited for: ph's look at what runs, 1 s after something is printed (`LEARN_AFTER`, `src/core/pane.rs:40`), `sleep 2500` and a `sleep 1` in `boss.sh`.
Changed: `advance` after each output, and `boss.sh` waits for the workflow before the agent begins. All old rows are word for word.
Fault 27, `src/core/pane.rs:888`: the agent that leaves takes the state with it. Red at `S.state=working S.shown=working`.

## 29. j45-arrived-is-not-lost (772404be4), about 3.5 s less expected

Waited for: `sleep 4000` for an agent that says its turn has begun after 5 s, while ph gives it 15 (`SLOW`, `src/core/tell.rs:38`), and `sleep 500`.
Changed: the agent says it after 2 s, and `advance 5000` with `A.state=idle` comes before. `advance 500` and a line to B replace the sleep. All old rows are word for word.
Fault 29, `src/core/tell.rs:483`: ph gives it 3 s, as before. Red at `B.text!~="did not arrive"` or at `B.text!~="your message"`.

## 31. r33-slow-to-stop, stays

It holds an old ph with a stop signal and needs a window to wait longer than its 2 s of patience, both in real time and in programs that no clock of the daemon moves.

## 33. at16-what-only-looks-like-an-effect, stays

Its time is in `advance` itself (`advance 660000` took 3.7 s): ph works through every timer of that time. No sleep and no timer is left for a workflow to skip. Bigger slices in the runner might help, and they would touch every workflow.

## 35. j36-the-daemon-knows-who-asks (d041ca8ad), about 4 s less expected

Waited for: 4 times `sleep 1`, so that the parent of a command had ended.
Changed: each goes on once its parent is pid 1 (`orphan.sh`, `loose.pl`). All rows are word for word.
Fault 35, `src/core/tell.rs:121`: what a program says of itself counts as proven. Red at `From a program that says it is sh`.

## Only a run shows (27 to 35)

- 27: that ph's look has happened when `advance` returns.
- 29: that the agent does not report before `advance 5000` is over. On a slow machine `A.state=idle` turns red, not quiet.
- 35: that an orphan has pid 1 as parent from a pane of the runner. If not, the command waits and the row turns red.

## 2 changes asked for after 27 to 35

9eeb9ddcd: the waits for an orphan in j36 end after some 10 s and then run nothing. e7d89abf8: the same end for my new loops in j10 and mac9. 555a04a0c: j45 has `late` at 3000, so about 1 s less is saved.

## 37. at12-keys-in-a-server-of-windows (dc3999700), about 4 s less expected

Waited for: `sleep 1` before and after `C-a d` in `look.sh`, run twice.
Changed: the 4 sleeps are gone, since the pipe keeps the order. All rows are word for word.
Fault 37, `src/core.rs` `client_input`: keys from a server of windows count as the host user's own. Red at `A.state=blocked A.text!~="approved"`.

## 39. j19-stalled-commit, stays

A commit has a real time only. `advance` would make ph's time since the work began longer than the age of the old commits, and they would then count as steps.

## 41. pl33-update, stays

Its time is git and ph's own programs. There is no sleep and no timer to skip.

## 43. pl17-detached (9ad1282ad), about 2 s less expected

Waited for: the feeder's `time.sleep(1)` between looks (`plugins/detached/feed:67`), at each change.
Changed: the copy in the run's folder looks every 0.1 s. All rows are word for word.
Fault 43, `src/core/feed.rs:230`: a feeder is not told that a pane was closed. Red at `unopened~="cart"`.

## 45. at02-asked-on-the-floor, stays

Its time is `advance` itself and programs. There is no sleep in it.

## Only a run shows (37 to 45)

- 37: that ph has the keys when `C-a d` lets the window go, also without the sleeps.
- 43: that `sed -i` leaves the copy of the feeder a program (there is a `chmod +x` after it).

## 47. k74-phantom-restore

Waited for: restores one after another. No sleep in it.
Changed: only the part for four runs beside two and three, in pane T. The part for five is back in its old place and words: run beside the others it was red 3 of 3 (no `cannot write .../tasks/shop.md` in `half`), and reading did not show why.
Fault 47, `src/lead/keep.rs` `restore`: the history that came is not taken over. Red at `- small commits\n- ask first\n2`.

## 49. f7-one-daemon, stays

2 times 2 s of its time are a second daemon's patience for one that does not answer (`LOCK_WAIT`, `src/server.rs:28`), which is what it tests and no clock moves it.

## Only a run shows (47)

- 47: that the 3 parts do not disturb each other, best 3 times.

## Stays slow

19, 31, 33, 39, 41, 45, 49.

## Faults

Branch `wip/quick-proof-c`: ddc4989da (switch, 11, 13, 15) and 80ae8a921 (17, 21, 23, 25) and the commits after it (27, 29, 35, then 37, 43, then 47). Each fault has the number of its test.

# 101 to 127

Not built and not run. Savings are not measured.

## 103. k47 (556eeaae8)

Waited for: `sleep 2400` for a waking that must not come.
Changed: `advance 2400`, then `expect waits>=1` (a woken phantom-wait waits no more). All old rows word for word.
Fault 103: `cut.rs` `were_working`: an empty list reads as 1 cut session. Red at `waits>=1` or `S.text!~="code"`.

## 106. j20 (77f7c360f)

Waited for: 38 calls one after another, each between 2 `ph ls`.
Changed: The calls from inside and from outside a pane run side by side. All rows word for word.
Fault 106: `client.rs` `pane`: an empty name exits with 2. Red at `S.text!~="BAD"`.

## 107. r39 (37d8d3882)

Waited for: `sleep 1000` for a line that must not come again.
Changed: `advance 1000`, then a line said to A, which what ph typed would stand before.
Fault 107: `cut.rs` `see_to_cut`: the line stays standing after ph has told it, so the next restart tells it again. Red at `A.state=idle` or `A.text!~="You left yourself"` of the second restart. The fault before (line kept in `cuts.all`) does nothing in r39 and counts for nothing: `goes_on` drops the entry when A begins its turn.

## 108. mac5 (c9a8a8622)

Waited for: 4 starts of the runner at low priority, one after another.
Changed: the 4 run side by side, each with files of its own. All rows word for word.
Fault 108, `tools/runner/src/bin/runner/main.rs`: a bench that is refused exits with 1. Red at `bench 2 1 0`. It leaves the measured priority alone, so no bench starts.

## 111. u06 (3d34ed312)

Waited for: The 2 s by which ph takes a run as over (`SETTLE`).
Changed: `expect scan.state=done`, `advance 2000`.
Fault 111: `core/auto.rs`: that time is 60 s. Red at `"outcome":"ok"`.

## 114. r32 (cae63b59c)

Waited for: `sleep 1` after the end of the turn.
Changed: It waits until `working.jsonl` is empty, at most some 4 s. All rows word for word.
Fault 114: `cut.rs`: the message has the time of the start. Red at `stopped at 03:12`.

## 116. k57, stays

`sleep 1500` has to be time of the machine, and 1.1 s would save 0.4 s and lose room. The change is reverted (c1186d83d) and there is no fault.

## 118. k38 (419c930f2, 7b9c3fa4a)

Waited for: `sleep 1` twice in the command and `sleep 1500`.
Changed: The command ends on a file that the test writes after it has seen the step before. `sleep 500` follows.
Fault 118: `core/lead.rs`: the end of the command brings them to the phantom also after they were there. Red at `focus=A`.

## 124. k55 (439566859, ce7919328)

Waited for: `sleep 1` after a kill in `kill.sh`, and `sleep 1500` after ph gave up.
Changed: `kill.sh` waits until the phantom has a new program. The `sleep 1500` is back.
Fault 124, `src/core/lead.rs` `fell`: after it gave up, ph starts the program once more 1 s later, by its own clock. By reading, neither the sleep nor `advance 1500` would see it: the 4th program fails too, and `expect phantom.exit=1` is tried until it is true. So the k55 run with this fault is expected green, before and after, and the fault does not test the `kill.sh` change.

## 127. k77 (be34e37bc)

Waited for: 7 runs of `make names-check` one after another.
Changed: clean, mac and again stay in this order, the other 4 run beside them in folders of their own. All rows word for word.
Fault 127, `tools/names-check.sh`: a folder under `/home/` is not looked for. Red at `linux: code 2 1`.

## Stay

- 104 j07: its 10 parts run side by side already, and its time is some hundred starts of ph.
- 113 wl04: its time is in `advance` itself, as for 33.
- 119 at22: its time is in `advance` with shader windows, and there is no sleep.
- 122 k64: `sleep 1500` waits that no phantom comes after a restart. A wrong one would come by a program of its own, and nothing says when it would have.

## Not read, since no line waits 1.5 s and no sleep of 1 s stands in the list

101, 102, 105, 109, 110, 112, 115, 117, 120, 121, 123, 125, 126.

## What is only right by chance, and only a run shows

- 124: the check of `phantom.exit=1` is tried again and again, so it passes also if ph starts the program once more and it ends once more, with the sleep too.
- 116 (stays): the `sleep` can only catch a count of seconds, not a count of minutes.
- 103: that `waits` is not seen as 1 in the moment in which a woken phantom-wait asks ph once more.
- 106, 108, 127: that the commands side by side do not disturb each other. Best 3 times each.
- 111: that no state of `scan` says done before ph has begun its 2 s.
- 118: that 500 ms are enough for ph to see the end of the command.


## After the second reader

j45: `late` is 5000 again, since 3000 left too little time to see `A.state=idle` on a busy Mac. It saves about 1 s instead of 3.5 s. k38: the command writes `over.txt` as its last step and the test waits for it before the `sleep 500`. Neither is run.
