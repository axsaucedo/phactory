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
