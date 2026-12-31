# ph: the timed tests as 1 short part

A proposal by reading of `quick-all` at b7b2e3e55. I ran nothing of ph. Seconds are from `switch/green2.json` (622 of the 650 tests, each measured with 12 side by side), and every total is reckoned.

## What a merge needs

A merge needs `make test-all`, `make lint`, and for a change to `src` also `make battery` and `make bench-quick`. `bench-quick` judges instructions, bytes and memory, and a busy Mac doesn't matter to it, apart from a floor of 3 times its number and 1 ms for the fastest try. `bench`, `bench-drive` and `answers` measure time, and a merge needs none of them. So the only part of a merge that has to be alone is a part of `test-all`.

- `make battery` does judge times, in `battery.rs`: a request gets a reply in 2 s, a connection that sent half a request is closed within 0.6 s (ph waits 0.3 s there), a soak round ends in 60 s, and a closed pane's program ends in 10 s. The 0.6 s is the tight one, so I'd run it beside test step 1 only after it has been green there a few times, and alone until then.
- It takes 3 to 5 s for each of its 7 parts side by side, so about 5 s after the build (`tmp/battery.json` of the main checkout, 30 December 05:48).
- `make lint` judges no time and can go beside other work. I found no written figure for it alone: the run list of 30 December has 1 "build + lint" of about 7 minutes, guessed from message times, and in old logs its release build took 1 to 4 minutes.

## The part that goes alone: 16 tests

- A promise of a real time (11): `responsive` in `b03 f4a i04 m07 pl01`, `within@` in `l32 l41 n07 n08 pl16 rc04`.
- Judge a duration (5): `l42` and `l43` (first output at most 250 ms after a key, the light's flight 150 to 600 ms), `w14` (output out of view at most 1.5 times as long as in view), `r36` (ends in under 20 s), `pl36` (under 8 s).

15 of them add up to 60.7 s, of which `r36` is 22.5 s. `rc04` isn't in the json and sleeps 6 s. They run 10 at once today, so running these 16 at 10 at once is no more load than they see now: I reckon 25 to 30 s. One at a time it would be about 67 s, and the start of each comes on top.

## The part that goes beside others: 634 tests

About 1,357 s for those in the json, which is about 115 s at 12 at once, and about 70 s more work for the tests that aren't in it.

The other tests with a clock stay here. `j15 k58 k63 s10 mac11` only write or compare a date. `mac7 mac9` wait for the next second to get an order. `pl26` has a clock of its own, `l32` runs a program for 6 s, and `r30` waits until a file was quiet for 3.1 s. `r32` (age under 20 s), `d43` (30 to under 90 s) and `r54` (writes its seconds to a file) have wide margins.

## The reds on a full Mac

Of about 35 whole runs of 30 December, 7 were red by a full Mac, over all projects. That count names no test. ph's commits of 29 and 30 December name these, and most were then mended: `at06 at07 at10 at12 at16 at19 g38 hd05 i09 i11 j10 j45 k55 k56 k82 k83 l11 m01 m07 mac3 n13 pl12 q07 r45 r50 w14`. Only `m07` and `w14` of them are in the timed part. The others were mostly a wait for a time in place of a state, which the mend replaced.

A red beside others is played again alone, by hand: `make test-quick` with `ONLY=` and the names, or better the same with the built ph. A green second play doesn't make the run green. `adrs/verification.md` says that a test which fails only beside others has found something, so somebody reads the line of the first red, and names the cause or mends the test. The rule I'd add: the first red is written into the report with its line, whatever the second play says.

## `make test-all` in 2 steps

In the `Makefile` alone, with `--only`, and no change to the runner:

- `TIMED := b03 f4a i04 m07 pl01 l32 l41 n07 n08 pl16 rc04 l42 l43 w14 r36 pl36`
- The names of all workflows come from `$(wildcard tests/workflows/*.wf)`, split by `$(filter)` into the timed ones and the rest, and each list is given to `--only` with commas. 650 names are about 17 KB, which is far below the limit for a command.
- `test` runs the rest first and then the timed ones, in 1 recipe, and is red when either is red. Both write `tmp/test.json`, which keeps the times of the other.
- 1 more line fails the run when a workflow has `within@`, `responsive` or `since.first` and isn't in `TIMED`. It can't see a duration that a script judges, such as those of `w14`, `r36` and `pl36`.

That is about 6 lines. Nobody can forget step 2, since it is part of the same recipe. To run step 1 beside other work and step 2 alone, the 2 steps also need names of their own (`test-beside`, `test-alone`) that `test-all` calls in turn. `ph heavy` has no turn that is alone, so the one who gives the turns has to do that.

## For the host user to decide

- Whether step 1 may run beside other work at all, knowing the next point.
- 21 tests sleep and then check that something did NOT happen (`a11 at01 at07 at09 at28 at40 at45 at46 i08 j11 k43 k60 k82 pl23 r07 r33 r35 r52 r55 v05 wl12`, 18 of them 87.6 s). On a fuller Mac ph may not have done the wrong thing yet when the check looks, so they pass and catch less. Choose: leave them beside and accept that, or send each something behind the place where nothing may come, one by one, which makes them sure at any load. I'd do the second and leave them out of the timed part.
- Whether a red that is green alone may ever count as green.

## What I'm not sure of

- I found the clocks and the sleeps by search, and read the matching lines, not all 650 tests.
- `l20 l30 l32 l41` ask that the window drew in the last 300 ms. `expect` looks again until it did, so I left `l20` and `l30` beside, and they could turn red on a very full Mac.
- `i11 f1g d36 k82` give a program or ph a fixed time. They stay beside, mended as they are.
- Whether `r36` is safe at 10 at once: it wants under 20 s for something that takes 15 s.
- The reds come from commit messages, so a red that nobody mended isn't in the list.
