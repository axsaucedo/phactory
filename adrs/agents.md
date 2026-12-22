# Agents and control



## Status comes from the agent's own OSC 7501 report


Why: the agent's own report is the only source that is exact and needs nothing installed; a prompt mark is the cheap proof that it has exited.

## One state per pane, and what the owner sees of it


Why: "nothing to report" and "idle" mean different things to someone deciding where to look, and a shell is not a problem to flag.

## Next-needs-me picks the pane waiting longest














**Not built: reaching him away from the desk.** The one place for it is in `Notify::send`, marked by a comment, where a decision has become a title and a text: another program would be run with the same words. It would need a rule for "away" (his keyboard idle, or the screen locked), which focus events do not tell, a service with its secret in a file of his, and a setting. For Claude Code its own push to the phone exists already.

## A known agent is a process name in the pane's foreground job


Why: the owner starts agents through shell functions and wrappers, so the leader of the job is often not the agent; macOS names a process after the binary, not the command typed.

## The daemon finds each agent's session from the agent's own files


Why: the owner starts agents by hand, with his own profiles, and the session must be found without changing how he starts them; a polling timer would keep an idle daemon awake.

## Agents come back by typing their resume command into a shell


Why: typing the command into the owner's own shell resumes the agent through his functions and profiles, exactly as if he had typed it.

## Past sessions are indexed in one plain file




Why: the spike's SQLite with full-text search answers in 5 ms, but at this size nobody can feel the difference, and it costs a dependency, a schema and a binary file. A file of lines can be read by anyone, written whole and renamed, and deleted without harm. If there are ever 50,000 sessions or answers are to be searched too, SQLite is the next step, and only `index.rs` changes.

## Sessions that agents ran by themselves are hidden



## A project is derived, never listed

A folder's project is the repository it is in; a worktree belongs to the repository it was made from, also after the worktree is gone. Without a repository it is the folder itself. `ph find --projects` lists the repositories that sessions and panes were in, and other folders where the owner talked to an agent himself. Folders that are gone and the system's temporary folders are not on it.

Why: his own picker already derived its list, and a list to maintain is one more thing to forget.

## Opening a session goes to it, or resumes it once

`ph open` focuses the pane the session runs in. If it runs nowhere, it opens a shell in the session's folder and types the resume command, as a restore does. That is the command recorded when ph saw it run. For a session ph never saw there is no command line to match, so it is the first `*` rule of `resume.conf`, or the rule that names the agent folder the session is in, or the default with that folder set (`agents::resume_unseen`). A session that Claude Code says is open in another terminal is refused. An `id` with anything but letters, digits, `-` and `_` is refused, because it is typed into a shell. A request from a pane never takes the owner's focus, as for `ph new`.

Why: two agents on one transcript lose messages, and there is one set of rules for how he resumes agents.






Why: one small command set that an agent and the owner share is easier to teach and to test than a tool server, which is not planned.






