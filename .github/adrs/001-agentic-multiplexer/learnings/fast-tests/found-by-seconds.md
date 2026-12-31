# ph: planted faults found in 2, 5 and 10 seconds, the first rough list

30 December, 15:17 UTC. 31 of 59 faults are played: 22 drawn by chance and 9 that ph really had.

- **2 seconds:** 5 of 31 found
- **5 seconds:** 17 of 31
- **10 seconds:** 17 of 31
- **All tests that touch the changed line, at most 40 to 60:** 17 of 31
- **A fixed set of tests in place of the chosen ones:** 2 in 2 seconds, 3 in 5, 5 in 10

The seconds are reckoned: 12 tests side by side, each with the middle of its green times in earlier whole runs. Measured on this Mac, without a fault: the fixed 47 tests for 2 s took 16 s, the fixed 78 tests for 5 s took 35 s.

**So the 2, 5 and 10 seconds aren't reached yet.** These runs went through `ph heavy`, at low priority and with a memory warning of macOS, with a ph that isn't optimized. The green times come from whole runs of the optimized ph. By the help of `ph heavy`, low priority makes short waits 5 times as long. Whether that explains all of it isn't measured.

## What the numbers don't show

- **No whole run:** the faults that were missed haven't been played against all 618 tests. Where many tests touch a line, only 40 to 60 of them were played.
- **Red only counts** if the test is red with the fault a second time and green without it. 4 or more tests are red without a fault in this build (k01, w14, g03, g07) and count for nothing.
- **Left out by reading:** 2, 3 and 6 change nothing, 8, 13 and 57 don't build, 46 needs its own build, and 10 stand near code that deletes, writes or starts something. Those 10 wait for the sandbox.
- **Which tests are chosen** comes from a map of 29 December, 1 day older than this ph.


## Each fault

```
1 | 3 touch it | 2 s: found (2) 5 s: found (3) 10 s: found (3) 30 s: found (3) | red 2 ['o06-sidebar-long-list', 'wl15-the-list-scrolls'] | unsure []
4 | 2 touch it | 2 s: - (0) 5 s: found (2) 10 s: found (2) 30 s: found (2) | red 1 ['l24-power-mark'] | unsure []
5 | 10 touch it | 2 s: found (9) 5 s: found (10) 10 s: found (10) 30 s: found (10) | red 8 ['l09-select-look', 'l17-pad', 'm01-mouse-select'] | unsure []
7 | 333 touch it | 2 s: found (45) 5 s: found (69) 10 s: found (104) 30 s: found (163) | red 60 ['a01-notify-log', 'a02-banners', 'a07-notify-in-ph'] | unsure []
9 | 1 touch it | 2 s: - (0) 5 s: found (1) 10 s: found (1) 30 s: found (1) | red 1 ['g26-edit-a-page'] | unsure []
10 | 4 touch it | 2 s: - (0) 5 s: found (4) 10 s: found (4) 30 s: found (4) | red 2 ['at09-copilot-at-its-line', 'r31-back-at-a-question'] | unsure []
11 | 333 touch it | 2 s: - (44) 5 s: - (61) 10 s: - (97) 30 s: - (174) | red 0 [] | unsure ['at07-a-yes-after-the-question', 'k01-palette']
14 | 39 touch it | 2 s: - (29) 5 s: - (34) 10 s: - (37) 30 s: - (39) | red 0 [] | unsure []
15 | 206 touch it | 2 s: - (28) 5 s: found (49) 10 s: found (78) 30 s: found (135) | red 2 ['l20-power', 'l41-rest-when-idle'] | unsure []
17 | 333 touch it | 2 s: - (45) 5 s: found (73) 10 s: found (103) 30 s: found (161) | red 1 ['l10-motion-connected'] | unsure []
18 | 9 touch it | 2 s: - (2) 5 s: found (6) 10 s: found (6) 30 s: found (9) | red 3 ['k71-who-has-tried-it', 'k75-tried-and-the-phantom', 'k80-tried-and-wrong'] | unsure []
19 | 5 touch it | 2 s: - (1) 5 s: found (5) 10 s: found (5) 30 s: found (5) | red 1 ['j35-tell-keys-that-type-nothing'] | unsure []
20 | 17 touch it | 2 s: - (5) 5 s: found (10) 10 s: found (16) 30 s: found (17) | red 1 ['pl29-feed-again'] | unsure []
23 | 126 touch it | 2 s: - (26) 5 s: - (48) 10 s: - (70) 30 s: - (125) | red 0 [] | unsure []
24 | 5 touch it | 2 s: - (2) 5 s: - (4) 10 s: - (5) 30 s: - (5) | red 0 [] | unsure []
25 | 435 touch it | 2 s: - (38) 5 s: - (68) 10 s: - (84) 30 s: - (147) | red 0 [] | unsure []
26 | 29 touch it | 2 s: - (22) 5 s: - (28) 10 s: - (29) 30 s: - (29) | red 0 [] | unsure ['g07-view-print', 'g03-pictures-scroll', 'w14-flood-attached']
28 | 126 touch it | 2 s: - (26) 5 s: - (48) 10 s: - (70) 30 s: - (125) | red 0 [] | unsure ['at02-asked-on-the-floor', 'at16-what-only-looks-like-an-effect']
29 | 6 touch it | 2 s: - (2) 5 s: - (3) 10 s: - (4) 30 s: - (6) | red 0 [] | unsure []
33 | 1 touch it | 2 s: - (0) 5 s: found (1) 10 s: found (1) 30 s: found (1) | red 1 ['s03-setup-asks'] | unsure []
35 | 2 touch it | 2 s: - (0) 5 s: found (1) 10 s: found (2) 30 s: found (2) | red 1 ['g29-comments-that-do-not-arrive'] | unsure []
39 | 1 touch it | 2 s: - (1) 5 s: - (1) 10 s: - (1) 30 s: - (1) | red 0 [] | unsure []
101 | 333 touch it | 2 s: - (45) 5 s: - (71) 10 s: - (104) 30 s: - (160) | red 0 [] | unsure []
102 | 6 touch it | 2 s: - (1) 5 s: found (5) 10 s: found (6) 30 s: found (6) | red 1 ['wl11-the-phantom-edits-it'] | unsure []
104 | 93 touch it | 2 s: - (23) 5 s: - (42) 10 s: - (63) 30 s: - (90) | red 0 [] | unsure []
106 | 24 touch it | 2 s: found (5) 5 s: found (14) 10 s: found (20) 30 s: found (24) | red 1 ['j16-wait-since'] | unsure []
107 | 136 touch it | 2 s: - (22) 5 s: - (42) 10 s: - (57) 30 s: - (120) | red 0 [] | unsure ['k01-palette']
108 | 2 touch it | 2 s: found (2) 5 s: found (2) 10 s: found (2) 30 s: found (2) | red 1 ['l27-neon-rests'] | unsure []
110 | 23 touch it | 2 s: - (9) 5 s: found (13) 10 s: found (19) 30 s: found (23) | red 1 ['pl03-key'] | unsure ['k82-c-a-on-the-floor', 'at17-the-screen-before-each-key', 'at16-what-only-looks-like-an-effect']
112 | 2 touch it | 2 s: - (1) 5 s: - (2) 10 s: - (2) 30 s: - (2) | red 0 [] | unsure []
113 | 16 touch it | 2 s: - (9) 5 s: - (16) 10 s: - (16) 30 s: - (16) | red 0 [] | unsure []
by the fixed tests alone {2: 2, 5: 3, 10: 5, 30: 9}
played 31 {2: 5, 5: 17, 10: 17, 30: 17} by all that touch it 17 missed [11, 14, 23, 24, 25, 26, 28, 29, 39, 101, 104, 107, 112, 113]
```
