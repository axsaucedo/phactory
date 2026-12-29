# Learnings of the build

Pull request 1, branch `feat/plugins`.

- 2026-12-25. A notice wider than the status line was not drawn at all, so an error with a path in it was silent. It is cut now, and our messages put the reason before the path.
- 2026-12-25. Reading the folder at each use was enough: no list, no reload, no state. The daemon reads it only at a key after the prefix that ph does not have.
- 2026-12-25. Two PATHs count. A command has that of the caller, a key and its view that of the shell which started ph. So `ph plugins` can find a program that the key does not. The page says it; the check does not see it.
- 2026-12-25. `e3d view` without a file ends with an error, so `models` has `opens` and no key. A viewer without a start screen has no use for a key.
- 2026-12-25. At 60x15 a popup of 80 by 80 percent leaves disk-usage 46 columns, and a split leaves wtt 28, where it shows names and little else. All three stay readable, so a plugin needs no place for small windows.
- 2026-12-25. A headless tmux shows the pictures of e3d as half blocks. A small stand-in that calls itself Ghostty got one picture for each view, under ph's own number, so the bytes are proven and the look is not.
- 2026-12-25. Once in a full run a program that failed at once (`ls /no-such-folder`, under load) had its exit code in the pane and none of its text (`pl04`, line 34). 300 tries in a row and 12 runs since did not show it again, and the branch does not change the reader of the terminal. If it returns, look at what macOS keeps of a terminal whose last program has gone.
- 2026-12-26. ph's keys and commands grow under the plugins. Main took `C-a g` for the lead while a workflow here used `g`. That is right by the rule (ph wins), but a person's plugin loses its key silently at an upgrade: only `ph plugins` and `C-a ?` tell. Capital letters are the safer advice; the page for authors does not give it yet.
- 2026-12-26. "Fails before" is only a proof against the commit just before the piece. Against plain main the guard's workflow fails at its first key and says nothing of the guard.
- 2026-12-26. A view that is a script (`view = /bin/sh x.sh`) counts as a shell by its program's name, so without its plugin a restart ran the script again and not a plain shell. Every pane opened with `sh SCRIPT` still does that; for the view of a plugin it is mended.
- 2026-12-26. A workflow that checks a fix in the `ph` commands is only a proof with the old ph as the runner's own too. With only the daemon old, pl06 passed.
- 2026-12-26. Two workflows of main fail now and then in a full run under load. `w14-flood-attached` failed once on the branch and once on plain main, and passes alone. `h14-lead-mandate` failed once on the branch: it waits for "Nothing is running", but the lead can draw before the agent has said that it is idle, and then says "1 has not said how it is". It needs a wait for `A.state=idle` before `ph harness`. Not mended here, since it is main's.

Pull request 2, branch `feat/plugins-feed`.

- 2026-12-26. A row as a pane whose program has not begun gave the lists, `C-a N`, `wait` and notifications with little code of their own. The price is one waiting shell for each row.
- 2026-12-26. A row that he answered stays `blocked` until its source or the program in the pane says otherwise. ph cannot know that the question is over. The real source of `detached` has to be quick here.
- 2026-12-26. A program can ignore the hangup, so a terminal for each feed would not end it. A small shell whose input only the daemon holds does, also after kill -9 of ph.
- 2026-12-26. A map kept from the events was wrong in two ways that no workflow had seen: the numbers of tabs after one closed, and a new name an agent gives itself. Only the comparison with `ph ls --json` showed it. Still untold: a shell whose program changes.
- 2026-12-26. Neither a key's view nor a feed gets the variables of his shell, so `WTT_ROOT` is lost. `/usr/bin/env NAME=VALUE program` in `plugin.conf` is the way.
- 2026-12-26. macOS refuses to set a read timeout on a socket whose other end has closed, and the last words in it were lost with the error. That error is ignored now.
- 2026-12-26. Main put the group in which one waits first in the sidebar, and two workflows of this branch that counted presses of `j` broke. A step that finds a row by its name would not.
- 2026-12-26. A commit here said "all pl passed" while pl13 failed, because the script committed without looking at the result. The next commit says so. A commit step must stop on a failed test by itself.
- 2026-12-26. "wtt list" on many worktrees takes 3 s and 14 s of processor time. A feed that asks once a minute would take a quarter of a core all day for one small number. Time a feed on the real data before choosing how often it looks: on two throwaway repositories it cost nothing.
- 2026-12-26. ph with ten plugins, two feeds and three listeners is as fast as plain main: typing (1,500 keys, twice) and printing 400,000 lines (12 times), both phs side by side and in turn.
- 2026-12-26. Breaking the feed: the states of rows agreed in every list after 840 random changes, and every fault of truth was at an edge that no list covers: a row that ph refused, a row that a feed no longer knows after a restart, a feed that ended before its first line. Test what is not there, not only what is.
- 2026-12-26. A row of a feed is a pane by name, so a name that ph gives a meaning (`lead`) has it for a row too. A new kind of pane needs a look at every name that is special.
- 2026-12-26. The four projects of the 2D engine (map of agents, timeline, disk blocks, build monitor) ran as plugins from four files of five lines each, with nothing changed in ph or the engine: by key, in a popup, a tab and a split, and again after a restart of ph. A stand-in for Ghostty kept the 683 pictures that ph sent on, and those looked at were right.
- 2026-12-26. A view runs again after a restart of ph. For a view that only shows this is right, for one that does something it is not: the monitor started its build a second time. The page must say so.
- 2026-12-26. ph attach on a row that is not open looked harmless, an empty window, but its first Enter began the row's command. Whatever types into a pane has to ask first whether its program has begun: send, tell and key did, the window did not.
- 2026-12-26. A 10 second grace for a file that is being written has to begin when the fault changes, not when the file was last good: otherwise a second fault right after a first has no grace. The workflow found it, reading the code did not.
- 2026-12-26. Three fresh Sonnet agents wrote a file viewer, a listener with a history and jobs as rows from docs/plugins.md alone, in 12 to 14 tool calls and 2 to 3 minutes each, and all three worked when driven by hand. Each asked for the same kind of thing: not how to write a line, but what ph does at the edges (a file that is not there, a row that is open, a name that is taken).
- 2026-12-26. The 2D map of agents and rows from a feed fit together with no code between them: Tab and Enter in the map goes to a session that has no pane yet, opens it there, and it can be answered.
- 2026-12-26. A feed does not get the variables of the shell that ph was started from (WTT_ROOT in our test), so its count was 0 without any fault to see. The page says it; a test must set such things in the script.
- 2026-12-26. Every program that the daemon starts inherits its blocked stop signals, unless that is undone for it. Panes had it undone, feeds and two others did not, and no workflow saw it, since ph itself ends feeds with SIGKILL in the end. The first plugin with a child of its own to end found it. A new place where the daemon starts a person's command needs `pty::take_signals`.
- 2026-12-26. A test of a plugin must not be held back as a plugin. The first try gave it `PH_PLUGIN`, and then it could not press the plugin's own key. It stands for the person.
- 2026-12-26. A ph without any tab cannot open a popup, so the ph for a test gets one tab with a shell.
- 2026-12-26. The workflow clock (`advance`) moves in small steps, and `waiting_since` moved against it by one step each time. A list that is told when it changes was then told 50 times. Times are compared by the daemon's own clock.
