# Worker A, first bundle: 1, 3, 5, 7 and 9

**Nothing here was built or run.** The change in `phfake` went through `rustfmt` alone, which parses it. The seconds "before" are from `version-next/tmp/test.json`, a run on a busy Mac. The seconds "after" are worked out, not measured.

5 commits on `test/quick-a`, from `release/evening` (67c64dd3d). The faults are on `wip/quick-proof-a`, each with the number of its test. No test of the 5 stays wholly as it was. No file in `src/` changes.

## 1. mac6-heavy-places (2f5577da8), 40 s before, about 15 after

- **Waited for:** `AGAIN`, 8 s between two looks for a place, and `TURN`, 2 s, in `src/heavy.rs`, both a quarter of that in tests by `PH_PACE=4`. Then `sleep 2.5`, longer than one look, to see that no further one begins.
- **Change:** `PH_PACE=40` for the `ph heavy` of this workflow alone. The script waits until each one that may not begin has its ticket, and then 0.6 s, about 3 looks where it was 1. All rows are word for word the same.
- **Fault 1:** one place too many at each load below 80, where the places are counted in `heavy.rs`. Expected red at "calm: 3".

## 3. pl26-detached-source (90637638e), 25 s before, about 3 after

- **Waited for:** the plugin's own 10 s and its look once a second, `plugins/detached/feed`, the loop at its end. ph's `advance` can't move a clock in Python.
- **Change:** the plugin's program runs unchanged under a small one that adds the seconds in the file `later` to its clock and looks 20 times as often. The 10 s are still checked: nothing has gone at 2.5 s, and all has at 11. All rows are word for word the same; `sleep 2500` became 2.5 s of that clock.
- **Fault 3:** a row that its feed closes stays, `feed_row` in `src/core/feed.rs`. Expected red at the first "1 blocked" after the 10 s.

## 5. at10-whose-window-it-is (f042ee96e and 878f58988), 19 s before, about 4 after

- **Waited for:** sleeps of 1 to 7 s in the scripts between two keys. Nothing in ph.
- **Change:** each key goes in when ph's log has the window, or macOS's answer about it. After each window that must not answer, 0.3 s stay before the look that nothing was approved. It was 1 to 4 s, so an approval that comes later than that is seen by the next part and no longer by this row. The stand-in for the terminal is copied once, not 3 times.
- **1 row is another one, and stricter:** `expect S.text~="3"`, for 3 questions to codesign, was passed by the prompt `sh-3.2$`, so it checked nothing. It's now `asked-3-times`, exactly 3, counted before C-a d is typed: that is a key too, and asks once more while macOS could not say. In that part each key now comes after the answer to the one before.
- **Fault 5:** "macOS could not say" counts as a yes, `window_is` in `src/core.rs`. Expected red at `A.state=blocked` after "second-2".

## 7. f1g-program-does-not-end (d68d631e5), 17.5 s before, about 3 after

- **Waited for:** `KILL_GRACE` 1 s and `MUST_END` 10 s, `src/core.rs:97` and `:101`, and `NOTICE` 2 s, in a ph that the script starts itself. Also `nap 2` and `sleep 1` in the script.
- **Change:** a number typed into the script sends that ph's clock ahead. It waits until that ph answers, and at the end until it has ended. All rows are word for word the same. One is new: the window doesn't say it yet before the 10 s are over.
- **Fault 7:** 10 minutes in place of 10 s before it is said, `tick` in `src/core.rs`. Expected red at "a program of a closed pane does not end".

## 9. at07-a-yes-after-the-question (880b2354f), 17 s before, about 9 after

- **Waited for:** `STAYS` 0.6 s, `PAUSE` 0.3 s and `LOOK` 0.1 s, at the top of `src/core/recent.rs`, at 7 yeses. Sending the clock over `STAYS` before the list is drawn would make ph take it for the end.
- **Change:** `phfake` writes `told-list-PANE` once it has drawn the list with its last call marked, and only then comes `advance 1400`. All rows are word for word the same. The 2 `sleep 300` and the 1.5 s of `slowly` stay: they are about a session that draws late in real time.
- **Fault 9:** each call in the list counts as the one on the card, `visit` in `recent.rs`. Expected red at the first "A may try it again, once".

## What else uses the change in the tools

The list in `phfake` is also in at15, at17, at19 and other workflows that open `/permissions` with a file `recent`. They get the same drawing, now before the line end of the Enter and not after, and 1 more file in their folder. They have to be played once too.

## The proof

`quick-proof-a/tmp/run-a.sh` does it in 1 go, in `quick-proof-a`: it builds ph and the tools, then plays each of the 5 as it was and as it is, clean (the new one 3 times) and with its fault. It fetches nothing and links `deps` to that of `release-evening`. It makes a new target folder there, unless all faults are built at one place. I'd guess 10 minutes with the build. The script went through `sh -n` alone.
