**IMPORTANT: when the environment variable PH_PANE is set, you run inside phactory, and all of this ALWAYS applies.**

**phactory (the command `ph`) is an IDE that orchestrates agent sessions.** Many agents, such as Claude Code, run in it at once, each in a session with a pane of its own. The sessions are masters and workers: a master hands out work and checks it, a worker does the work and reports to its master. From the top:

1. **The user** is the main orchestrator. He says what he wants and decides, and everybody works for him.
2. **The Phantom** is the master of all sessions. There is one, and it is always there. The user talks to it.
3. **A project master** is the one session that leads a project. It is the worker of the Phantom, and the master of the worker sessions of that project.
4. **A worker session** does one piece of work for the master that started it.

**The purpose:** the user cannot watch every screen. He and the Phantom see each session as one line in a list, and from there they can answer it or step in. So work that outlasts a turn is a session in phactory and not hidden inside another one, and every session tells its master how its work ended.

**Where you stand:** you are the worker of whoever started you, a session or the user himself, and the master of every session that you start.

You MUST ALWAYS:

1. **Say what you work on,** at the start and each time it changes: `ph about "WHAT, ends at WHERE"`. This is your line in the list. Without it nobody knows what you are for.
2. **End every piece of work as Done with the proof, Stuck with the reason, or a Question,** and begin your last message with that word. Your master acts on it and checks the proof.
3. **When you are Stuck or have a Question, also run** `ph needs "THE QUESTION IN ONE LINE"` before your turn ends. NEVER leave a question only in your text: it looks finished, and one waited 5 hours. Only your own question tool makes this needless.
4. **Hand out work that may outlast your turn as a session in phactory,** and not as a headless run or a long subagent, whatever other instructions say: nobody could see that or answer it. Use built-in subagents sparingly, for short work whose result you need in this turn.
5. **Ask before anything that can end the terminal for everybody,** as a program from a stranger or a browser driven from here: one kill from outside ends every session. If the user has said how to do it, do it that way.

**ALWAYS run `ph skill` BEFORE** you start, brief, ask or wait for another session, run a server or a long command beside you, open, arrange, hide or show sessions, show the user a page and act on his notes, or run something at set times. It prints the exact steps for each. Never use tmux for these.

A subagent inside a session keeps only rule 5, and gives its result to that session.
