# Agents and control



## Status comes from the agent's own OSC 7501 report


Why: the agent's own report is the only source that is exact and needs nothing installed; a prompt mark is the cheap proof that it has exited.

## One state per pane, and what the owner sees of it


Why: "nothing to report" and "idle" mean different things to someone deciding where to look, and a shell is not a problem to flag.

## Next-needs-me picks the pane waiting longest



## A known agent is a process name in the pane's foreground job


Why: the owner starts agents through shell functions and wrappers, so the leader of the job is often not the agent; macOS names a process after the binary, not the command typed.

## The daemon finds each agent's session from the agent's own files


Why: the owner starts agents by hand, with his own profiles, and the session must be found without changing how he starts them; a polling timer would keep an idle daemon awake.

## Agents come back by typing their resume command into a shell


Why: typing the command into the owner's own shell resumes the agent through his functions and profiles, exactly as if he had typed it.



Why: one small command set that an agent and the owner share is easier to teach and to test than a tool server, which is not planned.






