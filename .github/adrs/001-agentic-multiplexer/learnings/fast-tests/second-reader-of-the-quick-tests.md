# Second read of test/quick-all against 71ee8dd04

I only read the diff and the sources. I ran no test and changed nothing in the worktree. Line numbers are those of test/quick-all.

## Must be mended (1)

- `l11-ghostty-config`, lines 39-41: it can be red on a busy Mac although ph is right.
  - Why: `all.sh` prints nothing until all 12 groups have ended (`wait; cat`), so the first `expect@20 ... "none: ok"` has 20 s for all 16 cases. Before, the output came case by case and each case got its own 20 s. The comment on line 40 still says that all 16 may take longer than one wait.
  - How: put `expect@90 S.text~="\nend"` first and keep the 16 expects behind it, as `s09` to `s11` do, and drop the comment.

## Doubtful (7)

- `at07-a-yes-after-the-question`, line 60 and the 6 places like it: can be red on a busy Mac.
  - Why: the stand-in writes `told-list-A` right after it draws, which doesn't show that ph has read the last row. If `advance 1400` comes first, ph sees the row before unchanged for 0.6 s and says it could not read the whole list.
  - How: after `told-list-A`, also expect the marked last row in `A.text`. It shows that ph's daemon has it.
- `at01-only-the-keyboard-answers`, lines 49 and 53: weaker. Mended since.
  - Why: a wrong ph that lets the forged `y` through now has about 0.3 s of real time for the fake to print `approved` before the NOT check. It had 1 to 2 s.
  - How: keep `sleep 1` after `detached`, or find a positive sign that ph refused the key.
- `at10-whose-window-it-is`, line 13 (`look.sh`, used for `first`): weaker in the same way. The last `y` and `C-a d` are typed as one and the check follows 0.3 s later, with no sign that ph refused. Mended since.
- `d36-a-start-keeps-the-settings`, line 16: weaker.
  - Why: `touch enough` ends the watch right after the start. It used to watch for 6 s, so a ph that writes the settings wrongly a few seconds after its start is no longer seen.
  - How: `sleep 2` before `touch enough`, or wait for something ph does last at a start.
- `f1g-program-does-not-end`, line 20: can be red on a busy Mac. The new `W.text!~="does not end"` must be seen within the 7 s of real time left after `ahead 4000`. A smaller first step (1500) gives 9.5 s and `early:0` still means the same.
- `j45-arrived-is-not-lost`, lines 12-19: can be red on a busy Mac.
  - Why: `expect A.state=idle` after `advance 5000` has to be seen within the 3000 ms of real time that the fake waits before it says `working`. Before, there was no such limit after the first look.
  - How: `echo 5000 > late` again, as before. It costs 2 s.
- `k38-phantom-way-back`, lines 14-16: can pass before ph has seen the command end. There are 500 ms and no sign. How: let `slow.sh` write `over.txt` at its end, `expect over.txt~="over"`, then the `sleep 500`.

## Good

61 of the 69 workflows are good. All old checks stand (those that are gone as lines moved to another pane or another word with the same strictness, and `at17` checks with `n Enter` what it checked with Escape). The changes to `wf.rs` and `phfake` are sound, and I found nothing that reaches a real shell, a file of the host user or a process of others.
