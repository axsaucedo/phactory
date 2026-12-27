# ph goes on after a crash








1. **Nothing starts ph again.** The decision of 27 December ("macOS starts ph again by itself after a crash") is not built, and the architecture page still says that nothing starts ph at login.
2. **ph tells no cut session to go on, on purpose,** except the one that asked for the restart. It leaves that to the phantom. The phantom is woken only if its own wait is connected. If the phantom itself stands at a question after its resume, nobody is told, and the cut ones become rows for a person after 10 minutes. I think that is what cost the night. Sure of the code, not sure it is what happened.
3. **Claude Code's "Resume this conversation?" stops a session before it is back.** ph does not know the dialog. `ph tell` rightly refuses such a session, so it cannot be told anything until a person answers. Five stood there at 14:59 today.
4. **The layout is written but never forced to the disk,** and a file that cannot be read makes ph start empty, though older copies lie beside it. After a power cut that is the likely way to lose everybody.
5. **Four races when the server stops,** see below. One was seen by p8 in the tests, the other three I worked out from the code.


## The four races at a stop

The first is the one p8 noted as "the daemon-stop race" ([its list](.github/adrs/002-global-session/research/round-3/open-follow-ups.md)). The other three are from my reading.

| Race | Can it lose a session? | How to provoke it in a test copy |
|---|---|---|
| **A stopping daemon still answers** (seen: `d10` and `d17` fail now and then under load, `ph ls` answers just after `kill-server`). The socket goes only when the panes have ended or after 0.5 s, and until then requests are taken and served | No session. But what is asked in that half second is answered as done and then gone: a `ph tell`, a `ph new`. And a window that opens then finds the dying daemon, starts no new one, and ends with it. With a ph that comes back by itself that matters more | Panes whose programs ignore the hangup, as in r11, then `kill-server` and a `ph tell` at once |
| **The new daemon gives up.** It waits 2 s for the old one's lock. The old one may take 1.5 s by its own timers, more on a busy Mac. The window then waits 5 s, says the daemon did not answer, and nobody tries again | No session, but ph stays down until somebody types `ph`. At night that is the same | `ph restart` while the old daemon is held with a stop signal for 3 s after its socket is gone, or under a load of 100 |
| **The phantom is not woken.** The wake needs the phantom's wait to be connected, and that starts with its first hook. A phantom at the resume dialog never connects | No session is gone, but none goes on | Restart with a fake phantom that shows the dialog, two fake agents in a turn: no "cut" event arrives |
| **A save between the kills.** Shells that die by a signal are held back from the layout for 10 s. If the daemon dies later than that, the small layout is on disk. The large one is kept as a copy, but ph never takes it by itself, and five normal closes push it out (today the five copies span 31 minutes) | **Yes,** from the layout. Their conversations stay and can be found with `ph find` | Kill 20 shells, wait 11 s, kill the daemon (r12 with a longer wait) |















| Step | What | Its check |
|---|---|---|
| 0 | Spike, 30 minutes, in `ph --dev` with a state folder of its own: what does the resume dialog do to `claude --resume ID "TEXT"`, and does "Don't ask again" then resume in full | Two lines in the learnings. It settles question 1 |
| 1 | Every cut session gets the go-on text | A new workflow r17: two fakes in a turn and one at rest, kill, start. Two got it once, one not. Fails today |
| 2 | The phantom is woken also when it connects late, and a session at a question after 30 s is a row | r18 with a fake at the dialog. Fails today |
| 3 | Forced write, the copy from before, and falling back to it | r19: the layout cut to nothing, start, all panes back. Today ph starts empty |
| 4 | The stamp, and the true time in the text | r20: the text names the time of the kill |
| 5 | The stop: the socket goes first, and what still comes is refused with "ph is stopping". The new daemon waits as long as the old one is still there, and the window tries again | `d10` and `d17` 100 times under load without a failure. r21: the old daemon held for 3 s. Fails today, if my reading is right |
| 6 | The daemon opens a window. The guard against a loop | r22 with the command only printed, as `PH_DEV_DRY` does. r23: three kills at the start, the fourth start is empty and says so |
| 7 | `ph setup` writes the launchd file. `ph kill-server` ends it for good | By hand in `ph --dev` under a label of its own: killed, and back within 15 s |
| 8 | The model from the conversation | r24 |
| 9 | `make crash`, and the fake agent learns the dialog | Three runs in a row on a calm Mac. Then it is in the list before a merge |



