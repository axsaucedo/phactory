# Why this and not that: the engine options

Round 1 desk research, written 2026-12-20. Nothing here was benchmarked; the emulators spike fills in the measured section. Every claim is graded: **measured** (I ran it, command given), **read** (I opened the primary page this session, URL given), **reported** (a search summary, a sub-worker's report or a secondary source).

## Summary

- A multiplexer is a terminal inside a terminal. Every pane needs a full terminal emulator in the server, because the server must redraw the screen for a client that attaches later. The choice of that emulator decides how faithful reattach is and which modern features (kitty keyboard, images, notifications) survive.
- There are two very different ways to show panes. **Compose**: the server paints every pane into one outer terminal, as tmux does; features the outer terminal has are lost unless the server re-implements them. **Pass through**: each session has its own real terminal surface (its own window, tab or view), and bytes flow to it untouched while attached; the emulator is only used on reattach and while nobody is watching. Splits then belong to the client, not the server. Boo and zmx do the second on the command line; cmux and the native agent terminals do it in a Mac window.
- libghostty-vt has become the default engine of the agent-era tools: 44 agent tools and 53 terminal apps in the awesome-libghostty list, plus Neovim, JetBrains and KDE (**read**). It ships what a multiplexer server needs and others leave to you: a VT formatter written for "recreate the screen in another terminal", a versioned binary snapshot to save and restore a whole terminal, callbacks for desktop notifications, progress, clipboard and the working directory, key and mouse encoders, and dirty-row render state.
- The main costs of libghostty-vt are a young 1.x C ABI (1.0 on 2026-11-06, 1.1 on 2026-12-10), a build that needs Zig 0.17 when 0.15.2 is installed here, and a dependency on one project's maintainers. All three are manageable; none is a reason to write our own.
- Writing our own emulator is the most expensive path and buys nothing the product needs. The engine is the well-understood part; the product is not.

## Part 1: how it works

### 1.1 The pty: a fake serial line

A program like a shell or Claude Code does not draw pixels. It writes bytes to a file descriptor and reads key presses from it, as if it were talking to a 1970s terminal at the end of a serial cable. A **pty** (pseudo-terminal) is the kernel's fake cable. It has two ends:

```
   your program (Claude Code)              whoever plays "the terminal"
   ┌──────────────────────┐                ┌──────────────────────────┐
   │ writes "\e[1mHi"     │ ──► pty ──►    │ reads bytes, draws them  │
   │ reads keys           │ ◄── pty ◄──    │ sends key presses        │
   └──────────────────────┘   (kernel)     └──────────────────────────┘
        "slave" side                              "master" side
```

The kernel adds a little behaviour in between (line editing, Ctrl-C becomes a signal, the window size is stored there and a resize sends SIGWINCH). Everything else is a byte stream. Whoever holds the master side decides what the program "sees" as its terminal. In iTerm that is iTerm. Under tmux it is the tmux server.

### 1.2 What a terminal emulator does

A terminal emulator turns that byte stream into a grid of cells, and turns key presses back into bytes.

```
bytes in ─► parser ─► actions ─► screen state ─► (renderer draws it)
"\e[31mok"   (state     "set fg red"   grid of cells: char, colour,
             machine)   "print o,k"    bold, width; cursor; modes;
                                       scrollback; title; cwd ...
keys out ◄─ key encoder ◄─ "Ctrl+Shift+Enter" from the keyboard
```

The parts, in plain terms:

- **Parser.** A state machine (most follow Paul Williams' DEC parser diagram) that splits the stream into printable text and escape sequences. Sequences start with ESC: `ESC [ ... m` sets colours (SGR), `ESC [ H` moves the cursor, `ESC ] ... BEL` is an OSC (operating system command) carrying text such as a title.
- **Screen state.** The grid of cells. Each cell holds a character (or a cluster of code points, for emoji), its display width (1 or 2 columns), colours and attributes, and sometimes a hyperlink. Plus a cursor, tab stops, a scroll region, character sets.
- **Modes.** Dozens of switches programs flip: is the cursor visible, is the mouse reported, is bracketed paste on, which keyboard protocol is active, is synchronised output on.
- **Scrollback.** Lines that scrolled off the top. Only the primary screen has it.
- **Alternate screen.** A second grid with no scrollback that full-screen programs switch to (`ESC [ ?1049 h`). Neovim and less use it; when they exit you get your shell back untouched. Claude Code does not use it by default (it draws inline in the main screen), which is one cause of its scrollback trouble under tmux (see 1.7).
- **Reflow.** When the width changes, soft-wrapped lines are re-wrapped instead of being cut. Neovim's 10-year-old issue "terminal text clipped after resize" was only fixed by moving to libghostty-vt (**read**, https://github.com/neovim/neovim/pull/43184).
- **Mouse.** Clicks and scrolls are encoded back into bytes in one of several formats (SGR 1006 is the modern one).
- **Keyboard protocols.** Legacy encoding cannot tell Ctrl-I from Tab, or report Shift+Enter. The **kitty keyboard protocol** (`CSI > flags u`) fixes that with unambiguous codes; xterm's `modifyOtherKeys` is an older partial fix. Shift+Enter for a newline in Claude Code depends on this.
- **OSC sequences** that matter here: OSC 52 (a program writes to the system clipboard, even over ssh), OSC 8 (clickable hyperlinks), OSC 133 (shell prompt marks: "a prompt starts here, a command runs here, it exited with 1"), OSC 7 (the current directory), OSC 9 and OSC 777 (desktop notifications), OSC 9;4 (a progress bar). For an agent multiplexer, OSC 9/777 and OSC 9;4 are free status signals: the agent tells the terminal "I need you" or "I am 40% done".
- **Images.** Three protocols: sixel (old, bitmaps), iTerm2's inline images (OSC 1337), and the kitty graphics protocol (the richest, images placed in cells and managed by id).
- **Queries.** Programs ask the terminal questions and wait for answers: "where is the cursor" (DSR), "what are you" (DA), "what is your background colour" (OSC 11). If nobody answers, some programs hang or guess. A detached multiplexer must answer on the terminal's behalf.

### 1.3 Why a multiplexer needs an emulator in every pane

tmux sits between the program and your real terminal. The program writes to tmux's pty, not to iTerm. If tmux just forwarded the bytes, two panes would scribble over each other, and nothing would be left to show when you reattach. So tmux parses every pane's output into its own screen state, and then draws all panes into your real terminal itself.

```mermaid
flowchart LR
  A[Claude Code] -- bytes --> P1[pty 1]
  B[shell] -- bytes --> P2[pty 2]
  P1 --> E1[emulator 1: grid]
  P2 --> E2[emulator 2: grid]
  subgraph server [multiplexer server]
    E1 --> C[compositor: lay out panes, borders, status bar]
    E2 --> C
  end
  C -- new escape sequences --> T[outer terminal: iTerm]
```

This is the whole engine question in one picture. The quality of the emulators decides whether the server understands what the programs asked for. The compositor decides what reaches the outer terminal. Anything the server's emulator does not understand is dropped, and anything the compositor does not re-emit never reaches iTerm.

### 1.4 Detach and reattach

When you detach, the programs keep running and keep writing. The server keeps feeding their bytes to its emulators. When a client attaches (a new iTerm window, after a reboot of iTerm, over ssh), it starts from a blank screen. The server must make that screen look exactly like the current state: clear, then draw every visible cell with its style, put the cursor back, and re-send every mode the program had switched on (mouse reporting, bracketed paste, keyboard protocol, cursor shape). If it forgets a mode, the program still thinks it is on and the client does not: for example the mouse stops working in Neovim, or Shift+Enter submits instead of adding a line.

```mermaid
sequenceDiagram
  participant P as program
  participant S as server (emulator)
  participant C as new client
  P->>S: output while nobody is attached
  S->>S: keeps the grid, modes, title, cwd up to date
  S-->>P: answers queries (cursor position, colours)
  C->>S: attach (size 200x50)
  S->>P: resize pty, SIGWINCH
  S->>C: clear + redraw grid + restore modes + cursor
  P->>S: new output
  S->>C: forwarded or re-composed output
```


### 1.5 Client and server

Every serious multiplexer is split in two. The **server** is a long-lived process (a daemon) that owns the ptys and the emulators; it survives when your terminal app quits. The **client** is what you run in a terminal window: it puts your terminal into raw mode, sends your keys to the server over a Unix socket, and draws what the server sends back. tmux, Zellij, WezTerm's mux, Boo and zmx all work this way; they differ in what goes over the socket (section 3.5).

A crash of the server loses every pane. That is why persistence must come first, and why a snapshot format (save a terminal to disk, bring it back) is worth a lot in the emulator choice.

### 1.6 What gets lost in a nested setup

With tmux in iTerm there are two emulators in series: tmux's and iTerm's. A feature works only if the program can ask for it, tmux understands it, tmux re-emits it in a form iTerm understands, and iTerm supports it. Every link can break.

| Feature | What happens through tmux 3.4 (the version installed) |
|---|---|
| True colour | Works only if tmux is told the outer terminal supports it (`terminal-features ... RGB` or `Tc`). A classic setup bug. |
| Kitty keyboard protocol | tmux does not speak it to the inner program, even in 3.8a; it offers its own `extended-keys` (xterm `modifyOtherKeys`/CSI u, reworked in 3.5). PRs for kitty keyboard were closed unmerged; one is "potentially for 3.9". Shift+Enter and similar chords need tmux options on both sides. |
| Images | Kitty graphics: not in any released tmux; landed on master for the unreleased 3.9 behind a build flag. Sixel: only if tmux was built with it (3.4 added it). Otherwise only through `allow-passthrough`, which bypasses tmux and breaks as soon as you switch pane or scroll. |
| OSC 52 clipboard | Works with `set-clipboard on` and an outer terminal that accepts it. |
| OSC 8 hyperlinks | Supported since tmux 3.4 if the outer terminal declares it (`hyperlinks` feature). |
| OSC 9 / 777 notifications | Swallowed unless wrapped in tmux's passthrough (`ESC Ptmux; ...`) and `allow-passthrough on`. A program has to know it runs under tmux. |
| Synchronised output (mode 2026) | Not implemented for inner programs before tmux 3.7 (3.8a is the latest release, from 2026-12-09). tmux 3.4 wraps its own redraws in it, but a pane's begin/end frames are not passed on, so a full agent redraw can tear. |
| Scrollback | tmux keeps its own; the outer terminal's native scrollback and search see only tmux's drawing. Mouse selection crosses pane borders. |
| Focus events | Off by default (`focus-events on` needed), matters to Neovim's autoread. |

The table rows are **reported**: a sub-worker read tmux's CHANGES file and man page (https://github.com/tmux/tmux/blob/master/CHANGES) and the tmux roadmap issue #5406.

**A tiny experiment confirms the notification and image rows** (**measured**, 2026-12-20, tmux 3.4 on a private server `tmux -L eo-exp -f <conf>`; a Python `pty.fork` captured every byte the tmux client wrote to its "outer terminal" while a pane printed OSC 9, OSC 777, OSC 8, OSC 52, a mode 2026 frame and a kitty graphics APC; scripts in this worktree's `tmp/exp/`, `cap.py` and `emit.sh`). With `terminal-features` declaring hyperlinks, sync and clipboard: OSC 8 and OSC 52 reached the outer terminal; OSC 9, OSC 777 and the kitty image did not, with `allow-passthrough` on or off; a pane's `?2026h` was not forwarded as such, but tmux wrapped its own redraws in it. An OSC 9 wrapped in tmux's `ESC Ptmux;` envelope got through only with `allow-passthrough on`. So today an agent's "I need you" notification dies inside tmux unless the agent knows it is under tmux and wraps it.

The direction is clear either way: **every feature the outer terminal has must be re-implemented by a composing multiplexer**, and tmux is perpetually catching up. zmx's author puts it as "native scrollback, terminal notifications, and terminal titles now just work" after leaving tmux (**read**, https://bower.sh/you-might-not-need-tmux), and quotes kitty's author that multiplexers "act as a drag on the ecosystem as a whole".

### 1.7 What agent TUIs ask of an emulator


- **Heavy redraw.** Claude Code has two renderers. "Classic" draws on the main screen and leaves the conversation in the terminal's native scrollback, which is what makes resize and Ctrl-L duplicate or flood scrollback. "Fullscreen" (once called no-flicker mode) uses the alternate screen like Neovim, sends only changed cells, captures the mouse and scrolls in-app; it is the default for new users since 2026 and is turned off under iTerm's tmux `-CC` mode, which the docs call incompatible (**reported**, same sources). Codex's TUI (Rust, ratatui and crossterm) uses an inline viewport with history in normal scrollback, wraps frames in synchronised updates, and has an `alternate_screen = always | never | auto` setting whose auto mode looks for multiplexers (**reported**, sub-worker reading of `codex-rs/tui` in openai/codex). So the emulator has to be good at both styles: a flood of main-screen redraws feeding scrollback, and an alternate-screen app with the mouse.
- **Wide and emoji characters.** Spinners, emoji and box drawing. If the multiplexer and the outer terminal disagree on a character's width (1 or 2 columns), every later cell on the line shifts and the screen garbles. Mode 2027 (grapheme clustering) lets program and terminal agree; herdr configures it through libghostty-vt (**read**, `vendor/libghostty-vt.patches.md` in https://github.com/herdrdev/herdr).
- **Bracketed paste.** Pasted text arrives wrapped in markers so the agent does not treat a pasted newline as "submit". A multiplexer that loses the mode on reattach turns a paste into a burst of submitted prompts. Codex has a tmux issue where paste plus Enter wedges the composer (#28167, **reported**).
- **Focus events.** The terminal tells the program when its pane gains or loses focus (mode 1004). Agents can use it to decide when to notify; tmux needs `focus-events on`.
- **Keyboard protocol.** Shift+Enter for a newline needs the kitty protocol or modifyOtherKeys. `/terminal-setup` failing inside tmux is one of Claude Code's most commented tmux issues (#6072, **reported**).
- **Notifications and titles.** Agents emit OSC 9/777 for "needs you" and set the title to their task. In tmux these are swallowed (measured in 1.6); Claude Code's changelog says notifications reach the outer terminal only with `allow-passthrough on` (**reported**).

The size of the pain, by issue counts (**reported**, a sub-worker ran the GitHub search API on 2026-12-20): anthropics/claude-code has 332 issues with "tmux" in the title, 38 open, and 3,113 mentioning it anywhere. Rough themes in the titles: agent teams spawning tmux panes (about 144), rendering, flicker and scroll (about 92), keys, paste, mouse and focus (about 88), notifications and titles (about 47), images and colour (about 25). The most commented, "screen flicker" (#769), has 308 comments. openai/codex has 55 tmux-titled issues, mostly scroll, colour, paste and hangs.

What this means for the emulator: it must implement modes 2026, 2027, 2004 (bracketed paste), 1004 (focus), the kitty keyboard protocol and the notification OSCs, and the server must re-send all of these modes on reattach. A composing server must also forward them to the outer terminal, which is exactly where tmux keeps falling behind.
