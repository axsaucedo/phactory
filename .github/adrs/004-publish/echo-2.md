# The echo of one pane, part 2: why the bench missed again

1. **The bench was run at low priority, and ph did not get slower.** All 6 failing readings of today came from `heavy make bench`. `heavy` starts a command with `taskpolicy -c utility`, and macOS then stretches ph's 8 ms wait between two frames to about 40 ms.
2. The bench types a key while such a stretched wait is still running, so 6 keys of 10 have to sit one out: a typical echo of 20 to 35 ms. tmux has no such wait and stays at 0.13 ms. The owner's ph runs at normal priority, so he does not have this.
3. The same binary at normal priority: 0.2 ms, 1.60 to 1.77 times tmux, 15 of 15 in 3 whole benches of 3. Nothing merged today changed the echo.


## The 6 failing readings


The 15 of 15 in the morning were taken at normal priority (`echo.md`). So the two were never the same measurement.

## Measured: the same binary, with and without `heavy`


| run | UTC | load | ratio judged | ph judged ms | ph typical ms | tmux typical ms | slow |
|---|---|---|---|---|---|---|---|
| main | 12:17 | 8.9 8.9 9.0 | 1.88 1.95 1.72 | 0.178 0.190 0.156 | 0.238 0.251 0.200 | 0.124 0.140 0.109 | 0 0 0 |
| **main under `heavy`** | 12:17 | 7.9 7.8 7.4 | 2.19 1.85 2.35 | 0.207 0.181 0.240 | **23.8 22.3 24.3** | 0.125 0.137 0.155 | 58 63 59 |
| main, only `nice -n 10` | 12:18 | 8.9 9.6 8.9 | 1.79 1.73 1.81 | 0.168 0.164 0.126 | 0.199 0.208 0.159 | 0.112 0.122 0.090 | 0 1 0 |
| **main, only `taskpolicy -c utility`** | 12:19 | 8.5 12.7 11.5 | 1.81 1.98 2.29 | 0.149 0.192 0.211 | **26.5 20.1 28.7** | 0.105 0.126 0.121 | 64 56 68 |
| main | 12:23 | 9.8 10.0 10.0 | 1.78 1.87 1.74 | 0.166 0.158 0.160 | 0.316 0.186 0.211 | 0.179 0.102 0.118 | 1 0 0 |
| **main under `heavy`, 100 ms more quiet before each key** | 12:23 | 9.3 7.3 | 1.71 1.78 | 0.158 0.188 | 0.219 0.239 | 0.131 0.139 | 1 1 |
| **main under `heavy`** | 12:24 | 7.8 7.2 | 2.07 2.02 | 0.207 0.213 | **25.2 28.2** | 0.128 0.132 | 61 65 |
| main | 12:25 | 8.1 8.1 11.7 | 1.97 1.85 1.75 | 0.170 0.153 0.156 | 0.190 0.177 0.186 | 0.100 0.100 0.102 | 0 0 0 |
| main | 12:31 | 6.4 6.5 6.5 | 1.77 1.67 1.49 | 0.289 0.171 0.395 | 0.742 0.479 0.828 | 0.460 0.273 0.484 | 8 5 14 |

From 12:30 on both programs were slower, for a reason not looked into.

The whole bench, main, the same binary. The first 3 at normal priority, the last one through `heavy`:

| run | UTC | load after | echo, 1 pane: ph / tmux ms, ratio | typical, ph / tmux ms | result |
|---|---|---|---|---|---|
| 1 | 12:25 | 7.2 | 0.20 / 0.11, 1.76 | 0.23 / 0.13 | 15 of 15 |
| 2 | 12:29 | 10.3 | 0.21 / 0.12, 1.77 | 0.22 / 0.13 | 15 of 15 |
| 3 | 12:34 | 3.8 | 0.21 / 0.13, 1.60 | 0.42 / 0.29 | 15 of 15 |
| through `heavy` | 12:36 | 5.9 | 0.64 / 0.32, 2.02 | **35.19** / 0.67 | 11 of 15: both echo lines, 22 over 1, the wheel |

"echo, 1 pane" passed at the first try each time. Run 2 measured the wheel again, run 3 the wheel and switch tab.

## The 3 questions


The number does come from a wait in ph, not from the bench's loop. After a frame ph sends the next one 8 ms later at the earliest (`FRAME` in `src/core/render.rs`). It waits for that with `recv_timeout`, which on macOS is a semaphore with a time limit. Measured in a small C program, 100 waits each:

| asked for | normal: p10, p50, p95 | `nice -n 10` | `taskpolicy -c utility` |
|---|---|---|---|
| semaphore, 8 ms | 8.6, 10.0, 10.0 | 8.5, 9.7, 10.0 | **16.3, 36.9, 40.0** |
| `poll`, 5 ms | 5.2, 5.6, 5.7 | 5.3, 5.6, 5.6 | 5.3, 5.6, 5.6 |
| `poll`, 20 ms | 20.5, 21.0, 21.0 | 20.3, 21.0, 21.0 | 20.4, 21.0, 21.0 |

Reasoned from the code: the bench rubs out each `%` right after it shows, less than 8 ms after the last frame, so that frame has to wait. Stretched, the wait is not over when the next key is typed about 30 ms later. That key wakes ph up, which now draws the rubbing out, and so the echo that comes a moment later has to wait again. The run with 100 ms more quiet before each key confirms it: still under `heavy`, and the slow keys go from 61 and 65 of 100 to 1.

At normal priority the same rule can hold back an echo by up to about 10 ms, when a frame went out just before the key's echo, for example while an agent prints beside it. This is reasoned and not measured. It is under what is felt.


**Is the ratio a poor measure?** For what a person feels, yes. The limit of 2 is 0.1 ms away from tmux, and a person does not feel anything under about 20 ms (a rule of thumb from the task, not measured here). It is still good at finding a change in ph. And what is judged is the fast tenth: under `heavy` that said 0.2 ms while the typical key took 24, 100 times more. The typical echo is what he feels, and it only counts today through its ratio to the baseline.

## Proposed, for the owner to decide

1. **Run `make bench` at normal priority, never through `heavy`,** alone and at a load under 10. The rule that sends every bench through `heavy` caused this, so the rule needs the exception, also in the briefs for workers. This is the one that matters.
2. **The bench says so itself.** Before it starts it could time a few waits of 8 ms and stop with a clear message when they take over 20. About 10 lines. Not done, since the bench was not to be changed.
3. **Judge the typical echo in ms.** For example at most 2 ms for the median, a tenth of what is felt. Keep the ratio only against the baseline (at most 1.5 times 1.66, so 2.49), as the alarm for a change that made ph slower, and only print "2 times tmux". Against it: ph could then drift from 1.8 to 2.4 times tmux before anything fails. At normal priority the present limit holds, with little room, so this can wait.

## What was not done

`make test-all` was not run, since no code changed. The scratch runner and the timing programs were in `./tmp` and are not committed. Earlier readings, at loads of 26 to 80 while other projects ran, are left out: there both programs wait for a processor, and typical echoes were 0.2 to 2.3 ms for ph and 0.1 to 0.8 for tmux.
