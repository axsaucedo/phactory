# Learnings of the research

- 2026-12-25: The desk research missed that herdr has plugins, and so does our own page `kb/projects/herdr.md`. Its documentation describes nearly the design the desk research recommends. Look at the closest relative first.
- 2026-12-25: herdr needs no plugin for a new agent. A program in a pane reports its own name, state and resume command, and herdr restores it after a restart. Our assumption that new agents are closed to outsiders was wrong for herdr.
- 2026-12-25: 32 hanging commands of one herdr plugin stop the actions of all plugins, and unlinking the bad one does not free them. A limit without a time limit is a way to lock everybody out.
- 2026-12-25: A herdr popup that ignores ctrl+c cannot be closed from the keyboard. The prefix key goes to the program too.
- 2026-12-25: herdr asks again on every update but does not show what changed, and does not notice files that change after the install.
- 2026-12-25: A plugin's own pane fires the focus event that the plugin listens to. Our todo count jumped to the count of the plugin's own folder.
- 2026-12-25: One tmux plugin can stop everything. A key command that prints 1 MB of short lines froze the server for more than 45 seconds on 3.4 and on 3.8a, and a plugin that hangs while loading leaves a blank screen and a server that `kill-server` cannot end.
- 2026-12-25: Removing a tmux plugin leaves its key, hook and status text in the running server, because the plugin set them by commands and nobody noted whose they are. That speaks for declaring them.
- 2026-12-25: Our tmux todo took prefix T, the key tpm's guide suggests, and so hid tpack's window with the load errors. A plugin must not be able to take the way to the error list.
- 2026-12-25: gh refuses even `extension install .` and `extension list` without a login, yet runs an extension that lies in its folder.
- 2026-12-25: git lists, completes and suggests a `git-NAME` with no registration. It also lets it win over the user's alias, silently.
- 2026-12-25: tmux resolves symlinks in `TMUX_TMPDIR`, so a short symlink does not shorten the socket path there. `-S` with the short path works.
- 2026-12-25: `insteadOf` changes what `git remote get-url` answers. A tool that identifies plugins by origin sees the stand-in for GitHub, not GitHub.
- 2026-12-25: DuckDB's stable extension file ran unchanged from 1.5.5 to 2.0.1, because 2.0 serves the old interface beside the new one. Keeping old calls and serving two versions are not alternatives: the first is what the author sees, the second is what the host does.
- 2026-12-25: DuckDB's new interface changed its function table between 2.0.0 and 2.0.1. With the version check switched off, our extension called another function than it asked for. Calls by name, as over ph's socket, do not have this danger.
- 2026-12-25: DuckDB keeps extensions in a folder per DuckDB version. After an upgrade even the ones that would work are "not found", and `UPDATE EXTENSIONS` does not mention them.
- 2026-12-25: DuckDB notices a swapped extension by its version number only. Other code with the same version loads in silence unless signatures are on.
- 2026-12-25: `tmux send-keys` eats a semicolon at the end of the text, also with `-l`. Our first ctrl+c test looked fine because the loop had never started. Check that the bad thing runs before testing how to stop it.
