# Client and look



## The client is a thin pipe; the daemon composes every frame

`client::attach` puts the owner's terminal in raw mode on the alternate screen with bracketed paste, SGR mouse reports and focus events, asks for the kitty keyboard protocol (flag 1) where the terminal has it and xterm's modifyOtherKeys otherwise, sends the daemon a `ui` request with its size, and from then on only forwards typed bytes (`I` frames) and window sizes, and writes what the daemon sends. It puts the terminal back as it found it on exit, on a panic and on a signal. All drawing happens in the daemon: `Core::compose` builds a grid of cells for the window from each pane's terminal plus the chrome, the way tmux does.

Why: drawing in the daemon keeps it where workflows reach it through the socket, keeps animation state in the daemon as ADR-002 asks, and leaves the client nothing to get wrong.

## Frames are row diffs inside synchronised output

For each whole-screen client `Core::render` sends only the rows that changed since that client's last frame (`draw::diff`), each frame wrapped in synchronised output (`CSI ? 2026 h/l`) with the cursor placed and shaped as the focused program asked. A key costs little because little is done again: only the rows that the emulator marked as changed are read from a pane's terminal (`vt::Changes`, `draw::read_pane`), rows are shared and not copied between a pane, the frame and what the client has (`draw::Row`), and only rows that changed are drawn over the panes of the last frame. That one is used again only if everything else that went into it is equal (`draw::Panes` holds all of it, and what is drawn over the cells counts too), so there is nothing to remember to throw away; the tab bar and the status line are made each time. A key that only goes to a program makes no frame and no save. A pane whose tab is not in front, and every pane while no client is attached, keeps nothing for drawing. The system is asked what runs in a pane only after it printed (`Pane::fg`) and after the frame has gone out, with another frame if the answer is new, then once more a second later (`Core::learn`): a program often comes to the front just after the output that announced it. A request that only reads never causes a frame. A program's own hold (synchronised output) is kept: while it holds its screen, `Pane::drawn` stays the last whole frame with its cursor, whatever causes the draw, and the other panes go on; `HOLD_MAX` (1 s) ends a hold that the program does not. When one read of the pty has the end of a frame and the start of the next, `Pane::output` reads the pane in between. The palette of a client is touched only for our shader (next section). The first change after a pause is drawn at once; after a frame that sent something the next one waits `FRAME` (8 ms), so a program printing a lot in view is not held up by frames nobody can see. A frame with nothing in it does not start the wait. A client with more than `CLIENT_BEHIND` unread bytes gets no new frames until it catches up, then one fresh frame; one far over its budget is dropped (`engine.md`). The window title is `ph · <tab in front>`, a bell in any pane rings the client once, and copied text rides along as OSC 52, kept until a client can take it. Text that a program in any pane puts on the clipboard goes the same way (`Effects::clipboard_write`, up to `MAX_CLIP`, 1 MiB), as in a plain terminal; reading the clipboard is refused, because what he copied elsewhere is not a program's to see.

Why: Claude Code holds its screen while it draws, and half a frame flickers. A pane that comes in front in the middle of a hold is drawn as it is, since reading every hidden pane at every hold would cost more than it is worth. Sending a whole row for one changed cell is simple, and where a terminal draws a character wider than we think, the next change puts the row right. What is kept between frames must never show anything old: `d28` compares a client that was there all along with one that comes later, for whom everything is read and drawn anew, after a few hundred random changes. A slow client must cost the daemon nothing.

## The shader is told in numbers, through the palette of a Ghostty that runs it











Why: a setting costs a line in a table and a number to the shader; a style costs a block of shader for as long as it stays.

## "Attach to one pane" exists alongside the full screen

`ph attach <pane>` is a `ui` connection with a pane: that pane's redraw bytes, then its raw output, passed straight through with no chrome. Only `C-a d` and `C-a C-a` are bound there. The client ends when its pane closes (`Core::close_pane`), as a whole-screen client does when the last pane closes.

Why: it is the hook for the terminal's own tabs or a native window later, without changing the daemon.




## Input is decoded once and encoded again for the pane that gets it


Why: shift-enter and pastes must reach Claude Code in a split exactly as they would in a bare terminal, and each program in a split may want a different encoding.




## Focus follows the owner, and programs hear about it

A click focuses the pane under it or picks the tab. Programs that asked for focus events get them when the owner's keys move to or away from their pane, and when his terminal window gains or loses focus. Whether he is looking (a client attached, its window focused, the pane focused) decides when a done or error mark counts as seen (`Core::visible`).

Why: as in tmux, editors and agents can react to focus, and "seen" must mean he actually saw it.

## A scrolled-back view is held on a tracked cell



## Copy mode is for the keyboard, with tmux 3.4's vi keys

Only `C-a [` and `C-a PageUp` enter it. `copy::Copy` is a cursor and selection over the whole history in the library's screen coordinates, rebased as the held view moves. Its keys are tmux 3.4's vi copy-mode keys with the owner's own bindings (`v` begins a selection, `V` whole rows, `y` or Enter copies and leaves), including search on the status line with smart case and wrap. The copied text comes from the library's formatter over the selection, which joins soft-wrapped rows and writes a wide character once; copy mode adds back the newlines the formatter drops at the end of a selection, then drops one trailing newline as his binding does. It goes to the daemon's buffer (`get-buffer`) and to every whole-screen client as an OSC 52 clipboard write. The `c02` workflow checks the keys against tmux itself.

Why: OSC 52 puts the text on the clipboard of the machine the owner sits at, over ssh too, and Ghostty allows it by default; matching tmux key for key keeps his habits.

## The mouse selects inside one pane and moves dividers


Why: the owner wants a selection to copy and nothing else, as in a plain terminal, not tmux's copy mode; and a selection must never run across a pane border into a neighbour. A mark that ends by itself needs no key and cannot be left behind, which is simpler than one that lasts until the next key.



