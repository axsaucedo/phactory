# Fast tests: what we learned

31 December 2026, 08:20 UTC, by `fast-tests`. It grows with each result. "Reckoned" means that nobody has measured it. The Floor's learnings are in its own repository.

**The question:** which tests find a wrong change of ph in seconds, so that a merge doesn't wait for the whole run? We planted faults in a copy of ph, 1 switch for each, and looked which tests turned red.

## What holds

- **Most faults stay hidden because no test looks, and hardly any for lack of time.** Of 59 faults, today's choice of `make fast` finds 28 in 5 seconds and a better choice 32. The long run found 3 of 14 that the choice had missed. In the Floor 5 of the first 12 hidden faults were found, and the other 7 weren't seen by any check in a whole run
- **7 of the 59 can't count.** 6 change nothing that anybody could see, and 1 is a race. So the better choice finds 32 of 52
- **The better choice takes in turns 1 test from the order of `make fast` and 1 whose words fit the changed line.** On the 28 faults that nobody had looked at before, it found 13 where today's choice found 11
- **The seconds, measured with an optimized ph:** the sets for 2, 5 and 10 seconds take 3.2 to 3.4, 8.1 to 10.2 and 15.5 to 17.0 s. As `make fast` builds it: 5.0 to 5.8, 9.9 to 11.3 and 22.4 to 24.1 s. So 2 seconds isn't reached
- **Tests wait more than they work.** The 618 tests of 30 December added up took 1,693 s, about 988 s of it waiting for ph's clock in real time. A test can move that clock with `advance`
- **68 tests are rewritten that way,** 64 in 3 bundles and 5 before them, and 1 was taken back. Each still finds a fault planted for it. The time before and after: 15 tests side by side 61 to 26 s, 28 tests added up 166 to 58 s, 21 tests added up 58 to 33 s
- **Quick tests shorten the long run and hardly help the fast set.** Its 5 seconds were full of short tests already: reckoned 1 or 2 more of the 59
- **Rewriting showed 4 checks that couldn't see what they were written for:** `r09` and `l25` could pass at the wrong moment, `j31` was true with any ph, and `d37` never looked whether the process had ended. All 4 are mended on `test/quick-all`
- **A second reader pays.** By reading alone it found 8 weak spots in 69 tests, before any run. The 10 tests that we played again after it stayed green 3 times on a very busy Mac

## How to make a test quick without making it blind

- Move the clock only after a sign that ph has reached the place. `advance` too early proves nothing
- For "this must not come", send something right behind the place. When that has come, the other would have come before it
- Cases side by side need a folder, a socket and a name each. `s93` was red because the name was set inside the brackets and used outside them
- Several cases that print only at the end need 1 long wait for the end first, and then the checks
- A check that something is NOT there is the usual trap: ask whether it would be true with any ph
- Plant a fault at what the test checks. If the test stays green, then either the test is blind or the fault does nothing: `r39` was the second kind

## What failed or was dropped

- **End-to-end tests as the fast check.** 5 were written. All 5 together find 7 of the 59 faults for certain, and only 1 that the better choice doesn't find. 2 are worth keeping: `e2e1` and `e2e2`
- **A fixed set of tests** in place of a choice by the change: 3 of 31 faults in 5 seconds, against 17
- **Playing the longest tests first:** no gain
- **`k49`:** its quick form was red, since the page draws its words as pictures. Taken back
- **`k57`** (the one on what the phantom hears) saved 0.4 s. Taken back
- **`k55`:** neither form notices a wrong 4th start of the phantom. Its quick form is taken back, and the gap is open
- **Tests that stay slow,** since the time is real or is the test itself: the reasons stand by name in `fast-tests/quick-tests-a.md` to `-e.md`
- **Never built or measured:** ph in 2 and in 3 crates for a quicker build, and tests that start fewer programs. Both are only written

## Open gaps

- A fast check must not be green when it has played nothing. It has to say so
- Whatever a tool keeps by process id is worth nothing after a restart of the Mac, since the same ids come again
- 21 tests sleep and then check that something did not happen. On a full Mac they catch less. They're named in `fast-tests/timed-part-ph.md`
- 60 new faults are drawn, 40 open and 20 closed, and not played. The 20 show at the end whether stronger tests help in general

## The whole run in 2 parts, by reading

- **ph:** 16 tests judge a time and need the Mac alone, reckoned 25 to 30 s, and `make battery` with 5 s. The other 634 could go beside other work, reckoned about 2 minutes: `fast-tests/timed-part-ph.md`
- **The Floor:** 5 to 6 minutes alone, reckoned, more than 4 of them the speed measurement: `fast-tests/timed-part-floor.md`

## Mistakes in measuring that cost us time

- A copied build folder had links into the other copy, so 1 test read the wrong texts
- Times from a busy Mac say nothing: the same tests took 2 to 4 times as long with 3 programs waiting for each processor
- Red counts only if it's red twice with the fault and green without it. `w14` and `k01` were red without a fault too and count for nothing
- A waiting loop that searches for a script by its name finds itself. Wait for the process id
- After each run, look whether a program of it is still going, and end it by its id
- Lists of faults must not reach anybody who writes tests, or the result flatters

## Side branches of ph, none of them in main

**For main:**

- `test/quick-all` b7b2e3e55: all 68 quick tests on 71ee8dd04. It holds `test/quick-a` 0f94451f5, `-b` ae1dca270, `-c` 93e7e3fc0, `-d` debdfcdf9, `-e` 4ae1f2dda and `test/five-quick` 6e006c9c4
- `test/two-long-days` d3cc31fc9: the 5 end-to-end tests. Only `e2e1` and `e2e2` are worth taking
- `test/faults-by-chance` 366bef1bf: `make fast-map` leaves no files behind

**Trials, written and never built:**

- `feat/fewer-starts` 28de4ee9e: tests that start fewer programs
- `feat/ph-in-two` 0959058f2 and `feat/ph-in-two-second` 056098fa2: ph in 2 and 3 crates

**With planted faults, never for main:**

- `scratch/faults-switched` 6bf52c154: 59 faults, with the scripts and results of all measurements until now
- `scratch/real-faults` 013749dd4: drawn faults and faults that ph really had, in 1 program
- `wip/quick-proof-a` 4cff81002, `-b` a85d3f9f6, `-c` 9e7b1a2d6, `-d` 71b8d6b64, `-e` 02bcde316, `-f` f0d01cd8a: the fault for each quick test
- `wip/quick-bundle` e996aed1d: these faults joined, for the 3 bundles
- `wip/faults-open` f0333f919, `wip/faults-closed` 066b3442d and `wip/faults-sixty` 9665b0e19: the 60 new faults. Whoever writes tests must not read the closed ones
