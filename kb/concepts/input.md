# Input: keys, pastes and mouse through a multiplexer

Last read: 2026-12-22.

Input is the largest group of bugs in every tool we read. A multiplexer decodes what the outer terminal sends and encodes it again for the program in the pane. Things go wrong at the seams: a sequence that arrives in two reads, a paste that pauses, a reply that nobody waits for.

## Sequences that arrive in pieces

A lone ESC is the Escape key, and it is also the start of every sequence. So each tool waits a little before deciding. Two rules came out of their bugs:

- **Wait short for a lone ESC and long for a sequence that has clearly started.** herdr uses 10 ms and up to 500 ms. tmux waits 500 ms when it expects a reply. `[src]`
- **Never type the rest of a broken sequence into the pane.** Drop it. `[issue]`

**In phactory** there is one wait, `ESC_TIMEOUT`, 50 ms. After it, the ESC becomes a key and the rest is typed. We sent a mouse report in two parts, 150 ms apart, and `[<35;111;25M` was typed into the pane. This matters most over ssh or on a busy machine. `[run]`

## Pastes that pause

A paste arrives between two markers so that a newline inside it does not press Enter. The end marker can get lost, so there must be a way out. tmux gives up after 5 seconds. `[src]`

**In phactory** a paste ends after 200 ms without input (`PASTE_GAP`). We sent a paste with a 350 ms pause in the middle. The second half came through as typed keys, outside the markers. In an agent, the first newline in that half would submit an unfinished prompt. `[run]`

## The wheel and the trackpad

- **Ghostty has already turned the movement into rows.** On a trackpad it adds up the pixels and sends one report for every row (`scrollCallback` in `src/Surface.zig`, 1.4.0). A wheel notch is multiplied by 3 by default, so it sends about three. `mouse-scroll-multiplier` changes both. `[src]`
- **Scrolling several rows a report multiplies the speed again.** tmux scrolls 5, Zellij 3, herdr 3 (a setting). On a trackpad the text then moves in jumps, and a finger that wobbles back by one row moves it back by 3 or 5. `[src]`
- **A swipe is not straight.** Sideways movement comes as buttons 66 and 67. Reading only the lowest bit of the button takes them for up and down, and the view jumps back in the middle of a swipe. `[run]`
- Momentum comes as more of the same reports, and nothing in them marks it. `[src]`

**In phactory** one report is one row, or one arrow key for a full-screen program without mouse support, and sideways reports go only to programs that asked for the mouse. A swipe of 21 rows used to move the view 105. `[run]`

To send a real swipe to a Ghostty window by script: posting system scroll events to its process did nothing, but Ghostty's own scripting commands `send mouse position` and `send mouse scroll` (with `precision` and `momentum`) go through the same path as a trackpad. With several Ghostty instances, address the Apple event by process id. AppleScript and JXA pick an instance themselves, even when given a process id. `[run]`

## Replies that nobody waits for

A program asks for a colour and exits. The answer reaches the next prompt as text. Zellij, herdr, tmux and cmux all had this. `[issue]` The rules:

- One answerer only. In phactory that is the daemon.
- Ask the outer terminal for as little as possible at attach.

## Keys

- **Each program chooses its own encoding,** so keep one encoder per pane and read its current modes. Ghostty's encoder does this for us and for herdr. `[study]`
- **tmux never offers the kitty keyboard protocol** to programs, only modifyOtherKeys. `[study]`
- **Other keyboard layouts and input methods** break a prefix key. With a Chinese or Russian layout the letter after the prefix comes as plain text or as another letter ([herdr #1079](https://github.com/herdrdev/herdr/issues/1079)). We have not tried this. `[issue]`
- **Restore the terminal's key mode on every way out,** or the shell gets codes instead of keys. `[issue]`

## The clipboard

- Copying by OSC 52 works over ssh, but the terminal may ignore it and nothing tells you ([herdr #2399](https://github.com/herdrdev/herdr/issues/2399)). `[issue]`
- **In phactory** our own copy mode uses it. A program in a pane that writes to the clipboard with OSC 52 gets nothing: we sent one and it never reached the client. The library has a callback for it (`GHOSTTY_TERMINAL_OPT_CLIPBOARD_WRITE`) that we do not set. `[run]`

What we decided is in [adrs/client.md](../../adrs/client.md).
