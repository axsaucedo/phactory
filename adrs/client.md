# Client and look



## The client is a thin pipe; the daemon composes every frame

`client::attach` puts the owner's terminal in raw mode on the alternate screen with bracketed paste, SGR mouse reports and focus events, asks for the kitty keyboard protocol (flag 1) where the terminal has it and xterm's modifyOtherKeys otherwise, sends the daemon a `ui` request with its size, and from then on only forwards typed bytes (`I` frames) and window sizes, and writes what the daemon sends. It puts the terminal back as it found it on exit, on a panic and on a signal. All drawing happens in the daemon: `Core::compose` builds a grid of cells for the window from each pane's terminal plus the chrome, the way tmux does.

Why: drawing in the daemon keeps it where workflows reach it through the socket, keeps animation state in the daemon as ADR-002 asks, and leaves the client nothing to get wrong.

## Frames are row diffs inside synchronised output



## "Attach to one pane" exists alongside the full screen

`ph attach <pane>` is a `ui` connection with a pane: that pane's redraw bytes, then its raw output, passed straight through with no chrome. Only `C-a d` and `C-a C-a` are bound there. The client ends when its pane closes (`Core::close_pane`), as a whole-screen client does when the last pane closes.

Why: it is the hook for the terminal's own tabs or a native window later, without changing the daemon.




## Input is decoded once and encoded again for the pane that gets it


Why: shift-enter and pastes must reach Claude Code in a split exactly as they would in a bare terminal, and each program in a split may want a different encoding.




## Focus follows the owner, and programs hear about it

A click focuses the pane under it or picks the tab. Programs that asked for focus events get them when the owner's keys move to or away from their pane, and when his terminal window gains or loses focus. Whether he is looking (a client attached, its window focused, the pane focused) decides when a done or error mark counts as seen (`Core::visible`).

Why: as in tmux, editors and agents can react to focus, and "seen" must mean he actually saw it.

## A scrolled-back view is held on a tracked cell





Why: OSC 52 puts the text on the clipboard of the machine the owner sits at, over ssh too, and Ghostty allows it by default; matching tmux key for key keeps his habits.

## The mouse selects inside one pane and moves dividers





