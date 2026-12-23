# Client and look



## The client is a thin pipe; the daemon composes every frame

`client::attach` puts the owner's terminal in raw mode on the alternate screen with bracketed paste, SGR mouse reports and focus events, asks for the kitty keyboard protocol (flag 1) where the terminal has it and xterm's modifyOtherKeys otherwise, sends the daemon a `ui` request with its size, and from then on only forwards typed bytes (`I` frames) and window sizes, and writes what the daemon sends. It puts the terminal back as it found it on exit, on a panic and on a signal. All drawing happens in the daemon: `Core::compose` builds a grid of cells for the window from each pane's terminal plus the chrome, the way tmux does.

Why: drawing in the daemon keeps it where workflows reach it through the socket, keeps animation state in the daemon as ADR-002 asks, and leaves the client nothing to get wrong.

## Frames are row diffs inside synchronised output



## The shader is told in numbers, through the palette of a Ghostty that runs it






## Two colours of a program mean neon



## Blank cells between things, as one setting



## A few settings


**The chrome is to look like a good web page.** That is the owner's bar for it, in his words "the quality of a html dashboard". So the shader draws shapes over the cells and does not colour characters: hairlines of two whole pixels, one radius for corners, one centre line for logo and marks, motion that is eased and never jumps. `docs/look.md` ("The tab bar") has the rules, and what a terminal keeps us from.








Why: a setting costs a line in a table and a number to the shader; a style costs a block of shader for as long as it stays.

## What ph needs outside itself: `ph setup`




What is missing shows on the status line when he attaches: another ph's shader, a prompt file that no `.zshrc` loads, notifications that are on without their app.


## "Attach to one pane" exists alongside the full screen

`ph attach <pane>` is a `ui` connection with a pane: that pane's redraw bytes, then its raw output, passed straight through with no chrome. Only `C-a d` and `C-a C-a` are bound there. The client ends when its pane closes (`Core::close_pane`), as a whole-screen client does when the last pane closes.

Why: it is the hook for the terminal's own tabs or a native window later, without changing the daemon.




## Input is decoded once and encoded again for the pane that gets it


Why: shift-enter and pastes must reach Claude Code in a split exactly as they would in a bare terminal, and each program in a split may want a different encoding.


The bindings are code, not configuration: the prefix keys in `Core::binding` (split, new tab, close, detach, resize with a short repeat window, next and previous tab, tab by number, next-needs-me, copy mode, zoom, the quick prompt, moving a temporary session, the keys that go through the forms of the look, a literal `C-a`, rename the tab (`Core::rename_key`, typed on the status line, where the name it has is only shown until Tab takes it: he mostly types a new one), move the pane to a new tab) and the keys without a prefix in `Core::root_binding_do` (`C-h/j/k/l` to move with wrapping at the window's edge, `C-\` back to the last pane, `M-1..9` and `C-PageUp/PageDown` for tabs). When Vim or Neovim is anywhere in the focused pane's foreground job (`is_vim` over `Core::fg_job`), the five movement keys go to it instead, and at its own edge it calls `ph move` (`agents.md`). Splits and new tabs open in the folder the focused pane's program is in now. The README lists every key.


## Focus follows the owner, and programs hear about it

A click focuses the pane under it or picks the tab. Programs that asked for focus events get them when the owner's keys move to or away from their pane, and when his terminal window gains or loses focus. Whether he is looking (a client attached, its window focused, the pane focused) decides when a done or error mark counts as seen (`Core::visible`).

Why: as in tmux, editors and agents can react to focus, and "seen" must mean he actually saw it.

## A scrolled-back view is held on a tracked cell



## Copy mode is for the keyboard, with tmux 3.4's vi keys

Only `C-a [` and `C-a PageUp` enter it. `copy::Copy` is a cursor and selection over the whole history in the library's screen coordinates, rebased as the held view moves. Its keys are tmux 3.4's vi copy-mode keys with the owner's own bindings (`v` begins a selection, `V` whole rows, `y` or Enter copies and leaves), including search on the status line with smart case and wrap. The copied text comes from the library's formatter over the selection, which joins soft-wrapped rows and writes a wide character once; copy mode adds back the newlines the formatter drops at the end of a selection, then drops one trailing newline as his binding does. It goes to the daemon's buffer (`get-buffer`) and to every whole-screen client as an OSC 52 clipboard write. The `c02` workflow checks the keys against tmux itself.

Why: OSC 52 puts the text on the clipboard of the machine the owner sits at, over ssh too, and Ghostty allows it by default; matching tmux key for key keeps his habits.

## The mouse selects inside one pane and moves dividers


Why: the owner wants a selection to copy and nothing else, as in a plain terminal, not tmux's copy mode; and a selection must never run across a pane border into a neighbour. A mark that ends by itself needs no key and cannot be left behind, which is simpler than one that lasts until the next key.

## A popup is an ordinary pane that floats

`Core::popup` holds the one pane that is in no tab. `Core::focus` returns it first, and that alone gives it the keys, copy mode, the wheel and the cursor; `Core::front` is the pane in front under it, for whatever is about tabs. Nothing under it is resized or told: no size and no focus event. Its place is a share of the window (`popup::Shape`), 80 by 80 percent in the middle unless said otherwise. `Core::compose` makes it with the same code as any pane and lays it over the finished frame (`draw::Over`), so output under it can never show through. In cells what is under it is dimmed to 45%; the rows are kept dimmed as long as they do not change, so typing in a popup over a full window costs little. The shader is told its box and since when it is open or closed (`fx::PopupAt`) and draws "lift": the panes go out of focus and sink into the background, the popup rises and settles on the one curve. `docs/look.md` has the numbers.













A popup can open over it. The shader is told of one floating box, so then the zoomed pane is a pane that covers others to it, and is the floating one again when the popup goes.

