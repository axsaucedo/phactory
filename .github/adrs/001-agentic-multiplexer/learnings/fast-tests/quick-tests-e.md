# Worker E, numbers 51 to 100

**Nothing was built or run.** Seconds are worked out from the waits in the source and the times in the brief. Branch `test/quick-e`. Faults: `wip/quick-proof-e`, 7d6cb9441.

## 51 at30-the-question-has-changed (662874c6a)

- Waited for: the 300 ms between a typed yes and its Enter, `PAUSE` in `src/core/tell.rs:27`, 8 times. About 2.4 s less, worked out.
- Changed: after each of the 8 answers that go in, `expect mandate-ledger.md.lines=N` and `advance 300`. No row changed. It rests on ph typing in the same request that wrote the ledger, so the `advance` comes after.
- Fault 51: in `still_asks` (`src/core/inbox.rs:413`) any need matches whatever the card says. Red at the `expect` for "it asks something else by now".

## 52 g28-comments-reach-the-session (dc094947b)

- Waited for: `sleep 1500`, to see that a session which waits for the page is not also sent the comments. About 1 s less, worked out.
- Changed: `advance 1500`, `phrun F0 send A hello --enter`, and the old row got `A.text~="said: hello"` in front.
- Fault 52: in `end_notes` (`src/core/comments.rs:133`) ph does not see that the session waits, and sends to it too. Red at `A.text!~="doc-3.txt"`. The other 3 to 4 s of waiting are at pages that open and take keys, and I found no wait there that a test can end.

## 53 at19-they-type-while-ph-is-at-the-list (b6b647bbc)

- Waited for: `sleep 1000` after the hung program goes on. About 1 s less, worked out. The 2 s at `let go: [` stay: ph's visit of the list runs on its own clock, but the program has to draw between 2 keys, so `advance` could run ahead of it.
- Changed: new before the old row `expect@5 A.text~="❯ 2. ✘ Push the three lines"` and `advance 1000`. The old row is word for word. New behind it `termkeys T x` and `expect@5 A.text~="odd key in the list \"x\""`, which shows that the list was still open.
- Fault 53: in `leave` (`src/core/recent.rs:278`) what the host user typed is not dropped. Red at the mark that doesn't move, or at the old row.

## 57 b02-child-waits (4db6fdbc6)

- Waited for: the 2 s before a notification (`set wait=2`, ph's clock, `src/notify.rs:209` on) and `sleep 2500` for a second one. About 3.8 s less, worked out.
- Changed: `advance 2000` before the first `expect`, and `advance 2500` with `sleep 500` in place of the sleep, since the helper writes the banner file. No row changed.
- Fault 57: in `judge` a blocked agent gets a second notification 2 s after the first. Red at `banners.lines=1`.

## 63 r10-daemon-gone-silent (aff8e8ea2)

- Waited for: 2 s of real time that a window gives a gone daemon (`src/client.rs:686`), twice in a row. About 2 s less, worked out.
- Changed: both cases side by side, each with its own daemon and folder. Panes T and M stand for S and N in the second case. Its ph is a first start now, not a restore of the first one's layout.
- Fault 63: a window whose daemon has died says only that it detached. Red at the first `expect` on S.

## Left as they are (54 to 62)

- 54 `l32`: ph holds back frames over 6 real seconds of a program's output, and fewer seconds would make `G.frames<=45` weaker.
- 55 `pl31`, 60 `pl35`: the time goes into git, shell and ph programs, and I found no wait on ph's clock.
- 56 `k82`: the 3 `sleep 200` give under 1 s, and I didn't find what the 1.4 s at the yes waits for.
- 58 `r34`: 1 script with its own daemon, 4 starts and 3 agents. Real processes, not looked into further.
- 59 `at06`: its waits are 9 times `advance 1500` and the runner's own requests, and no single one gives 1 s.
- 61 `at04`: spread over about 50 short steps.
- 62 `r54`: 1 script with its own daemon and 16 agents. A run would have to show which `until_` waits (`own/times`).

## Many short steps, not read (no line of 1.5 s and no sleep of 1 s in the list)

64, 67, 70, 71, 73, 75, 76, 81, 84, 85, 86, 87, 88, 90, 91, 93, 94, 95, 96, 100.

## 65 k41-phantom-asked-once (840d137a3)

- Waited for: `sleep 0.5` between looks for the new Claude Code and `sleep 1` for a question that must not come, and 1 s that `phantom-wait` collects (`SETTLE`, `src/lead/wait.rs:18`). About 2.3 s less, worked out.
- Changed: the script waits for `told-args-phantom`, which the new start writes. New row: no question in what it was started with. `PH_PACE=40` for `phantom-wait`. The old rows are word for word.
- Fault 65: a killed Claude Code is asked the first question again. Red at the new row or at `asked 1 times`, after the kill.

## 66 u12-auto-cut-twice (7ba6a465f, 9927477e3)

- Waited for: 2 s to the notification (`set wait=2`). About 2 s less, worked out.
- Changed: after the second `crash runs` a script waits until `ph waiting` lists the row, then `advance 2000`. No row changed.
- Fault 66: a run cut off twice is started again (`src/core/auto.rs`, `begin_auto`). Red at `auto/runs.jsonl.lines=2`.

## 68 n08-project-reload (2834c1b55)

- Waited for: `sleep 4` of the program that holds the lock of the index. About 3.5 s less, worked out.
- Changed: it holds the lock until the workflow writes `go`, behind the checks on the old list. No row changed.
- Fault 68: the picker never gets the new list (`src/find.rs`). Red at `~/Code/zebra`.

## 69 y07-plugins-in-the-settings: left

The long lines are git and `ph plugins` at work, with no wait on ph's clock.

## 72 mac3-heavy (219cb2be8)

- Waited for: the 2 s between 2 looks of a waiting `ph heavy` (`AGAIN`, `src/heavy.rs:26`, divided by `PH_PACE`). About 1.8 s less, worked out.
- Changed: `PH_PACE=40` for the 2 commands that wait. No row changed. The order in which they get places rests on tickets and not on the pace.
- Fault 72: `ph heavy` takes it for its turn whoever came before. Red at `others came before it`, before the line that got quicker.

## 92 j49-the-texts-arrive (a13868479)

- Waited for: `sleep 1` in `go.sh`, until Claude Code is back in its pane. About 0.8 s less, worked out. The 1.5 s of `remind.sh` are real programs.
- Changed: `go.sh` waits until `ph ls --json` says that M is idle. No row changed.
- Fault 92: a Claude Code with settings of its own gets ph's too (`src/told.rs`, `with_text`). Red at `told-args-O!~="UserPromptSubmit"`.

## 97 j31-what-an-agent-is-told (4bc079349)

- Waited for: `sleep 1` in `go.sh` and `sleep 1` before `ls told-V`. About 1.8 s less, worked out.
- Changed: `go.sh` as in 92. The last check comes after `expect@5 V.text~="ready"`, so it can't be true before Codex has started. No row changed.
- Fault 97: Codex gets ph's text also where its config has one (`src/told.rs`, `with_text`). Red at `told-V: No such file`.

## Left as they are (74 to 99)

- 74 `y09`: the long lines are git and `ph plugins` at work.
- 77 `wl01`: the time is `advance` over 5.7 hours of ph's clock, in which ph does its timers and draws a window. It is work and not a wait.
- 78 `d19`: the program has to start later than ph looks again after output, and the window has to draw with no request in between.
- 79 `u03`: a run is 3 program starts, and I found no wait on ph's clock behind the 1.7 s.
- 80 `w13`: a window that stands still for real seconds is what is tested.
- 82 `l25`: not changed, but see below.
- 83 `d40`: a window that answers after 1.5 s is what is tested, at 2 starts one after the other.
- 89 `a02`: the `sleep 1` in the popup gives under 1 s.
- 98 `v03`: 1 script of real programs. Its `sleep 1` is before `rm -rf`, so I left it.
- 99 `pl12`: 101 rows go through ph, which is work.

## Found, not changed

- `l25`, `expect G.fx.cursor.typed=0 G.fx.cursor.moves=0` behind `sleep 2300`: by reading, it may be true by chance. A light lasts 0.45 s and `expect` looks again until all holds, so a wrong light would be over in time. A run with a fault would show it.

## Summary

- Quicker: 51, 52, 53, 57, 63, 65, 66, 68, 72, 92, 97. About 22 s of test time less, worked out. None built or run.
- Faults: `wip/quick-proof-e`, tip 9b59cb49f, one for each of the 11.
- To get to main: a GO that plays the 11 tests green, then each with its fault red, and `make test-all` after the merge.

## 82 l25-cursor-light

- Found by reading: the row behind `sleep 2300` could pass with a wrong `ph`. `expect` looks again until all holds, and the light lasts 250 to 450 ms (`SMEAR` and `FLARE`, `src/fx.rs:43`). This replaces the line about `l25` above.
- Changed: the 2 rows about the program ask `fx.since` too, which keeps whether a light came at all. `advance 2000` passes the second in which a key still lights (`HIS`), and files in place of `sleep 2` and `sleep 1` let the program print. About 3 s less, worked out.
- Fault 82: a program that moves the cursor lights it long after the last key (`cursor_moved`). To show the finding, a GO has to play the old test with it, expected green, and the new one, expected red at `G.fx.since.moves=0`.

## 97 again: the last check could not fail

- Found: fault 97 was caught by neither form. `V` was started from a plain shell, so it had no level, and `text` returns nothing for that (`src/told.rs`), before `codex_has_his` is asked. `told-V: No such file` was true with any `ph`, before my change too.
- Changed: the phantom starts `V`. New row: `told-args-V` has the `UserPromptSubmit` hook, so it has a level, and no `developer_instructions`. Fault 97 stays as it is, and should now turn `told-V: No such file` red. Not run here.
