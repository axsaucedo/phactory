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
