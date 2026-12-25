# Learnings of the research

- 2026-12-25: The desk research missed that herdr has plugins, and so does our own page `kb/projects/herdr.md`. Its documentation describes nearly the design the desk research recommends. Look at the closest relative first.
- 2026-12-25: herdr needs no plugin for a new agent. A program in a pane reports its own name, state and resume command, and herdr restores it after a restart. Our assumption that new agents are closed to outsiders was wrong for herdr.
- 2026-12-25: 32 hanging commands of one herdr plugin stop the actions of all plugins, and unlinking the bad one does not free them. A limit without a time limit is a way to lock everybody out.
- 2026-12-25: A herdr popup that ignores ctrl+c cannot be closed from the keyboard. The prefix key goes to the program too.
- 2026-12-25: herdr asks again on every update but does not show what changed, and does not notice files that change after the install.
- 2026-12-25: A plugin's own pane fires the focus event that the plugin listens to. Our todo count jumped to the count of the plugin's own folder.
