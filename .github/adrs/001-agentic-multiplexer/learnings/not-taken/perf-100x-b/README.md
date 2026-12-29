# How much faster drawing can get, second exploration (findings, not taken)

**What it was.** The other of two independent answers (this one by Fable 5.2) to the same question. Its report, clips of the working light at four paces, a "gate" shader and a scratch daemon with paces to try are in `research/spikes/perf-100x-b/`.

**Why it is not in the code.** As for the first: findings for the owner's card 59. One file of measurements was left out of this branch's record.

**What it found.**
- A picture can get at most 2.9 times cheaper, and the gate got 1.36 with identical pictures.
- Rest went from 12.8% of the GPU to 1.0% at 3 pictures a second with a colour turn of 90 s instead of 9 s.
- ph sends its slow lights at the pace of its fast ones: a blocked agent's 6 s breath was 675 pictures at 43.5% of the GPU.
- A tab or pane switch stays about where it is: 30 pictures in 266 ms.
- GPU share is not a steady unit: the same build at rest read 7.8% to 14.1% across runs, so only ratios taken in turns within one run are trusted.

**What both explorations agree on.** The floor of a picture is set by Ghostty, so the rest must come from fewer pictures; the pace fix and a leaner shader change nothing he sees; a calmer rest is a matter of taste that he has to see move.

## Its commits

Branch `spike/perf-100x-b`, from `6d2afc0`. They are in main's history through the merge of this folder.

- `3704caf` test: scenes at a large window size and a GPU timing of shader chains, off screen
- `1be5982` test: a real window measured, and a scratch daemon with paces and a gate to try
- `58f3a0f` test: paces and the gate measured in a window; what the daemon sends after each event
- `4e38a0a` docs: the report of the perf-100x-b spike, its third run, the clips and the learnings
- `554c179` docs: the perf-100x-b report says what was checked

## The code

`code.patch` is everything the branch changed outside its own spike folder, against `6d2afc0`: 115 lines. Read it, or try `git apply --3way code.patch` on a branch from that commit.
