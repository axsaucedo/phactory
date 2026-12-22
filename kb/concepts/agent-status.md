# Agent status: OSC 7501 and OSC 7577

Last read: 2026-12-22 (the tools), 2026-12-20 (the agents, measured with Claude Code 2.1.353 and Codex 0.177.3). Agents change often, so check their version before trusting this page.

## OSC 7501: a program says how it is doing

A program prints `ESC ] 7501 ; state=<state> : kind=<kind> : msg=<base64> : id=<child> ESC \`. The states are idle, working, blocked, done, error and clear. The kinds of blocked are permission, question and auth.

- **Claude Code asks first.** It sends `OSC 7501 ; ?` at start and reports only if the terminal answers. `TERM` makes no difference. `[study]`
- **Codex does not ask.** It reports from the first frame. `[study]`
- **It is as fast as anything else,** usually 0.05 to 0.2 s before the hooks. `[study]`
- **Nothing reports a crash.** After `kill -9` the last state stays. The terminal has to notice that the process is gone. `[study]`

Who reads it: Zellij and tuios in releases, cmux in its source, tmux and herdr on their main branches. `[study]`

## OSC 7577: a program says how to resume it

A program reports the command and folder that bring it back, signed with a token that the terminal put in its environment. A file printed with `cat` cannot fake it, because it does not have the token. herdr-core accepts it since 0.1.23, and the pi agent sends it. In our study neither Claude Code nor Codex did. `[study]` `[issue]`

## What the tools learned

- **Do not read the screen.** Every agent update breaks some rule. herdr has 22 rule files and about 16 open issues of this kind, and dropped the idea in herdr-core. `[study]`
- **When you do not know, say so.** A default of idle hides an agent that waits for you. `[study]`
- **Rank the sources, do not score them.** `[study]`
- **Tie a report to a pane by an id we gave it,** never by title, folder or a reused tty name. `[study]` `[issue]`

## In phactory


