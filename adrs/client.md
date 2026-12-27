# Client and look


This area is everything the owner sees and types: tabs and splits drawn inside his own terminal (Ghostty first, iTerm2 kept working), his tmux keys, scrollback, copy mode, the mouse and zoom. Typing must feel like a plain terminal, frames must never tear, and every program in a pane must get its keys encoded the way it asked. The reasoning is in ADR-002 ("The client", "The look") and the phase learnings in the design record.


## The client is a thin pipe; the daemon composes every frame

`client::attach` puts the owner's terminal in raw mode on the alternate screen with bracketed paste, SGR mouse reports and focus events, asks for the kitty keyboard protocol (flag 1) where the terminal has it and xterm's modifyOtherKeys otherwise, sends the daemon a `ui` request with its size, and from then on only forwards typed bytes (`I` frames) and window sizes, and writes what the daemon sends. It puts the terminal back as it found it on exit, on a panic and on a signal. All drawing happens in the daemon: `Core::compose` builds a grid of cells for the window from each pane's terminal plus the chrome, the way tmux does.

Why: drawing in the daemon keeps it where workflows reach it through the socket, keeps animation state in the daemon as ADR-002 asks, and leaves the client nothing to get wrong.

## Frames are row diffs inside synchronised output

For each whole-screen client `Core::render` sends only the rows that changed since that client's last frame (`draw::diff`), each frame wrapped in synchronised output (`CSI ? 2026 h/l`) with the cursor placed and shaped as the focused program asked.

**A key costs little,** because little is done again: only the rows that the emulator marked as changed are read from a pane's terminal (`vt::Changes`, `draw::read_pane`), rows are shared and not copied between a pane, the frame and what the client has (`draw::Row`), and only rows that changed are drawn over the panes of the last frame. That one is used again only if everything else that went into it is equal (`draw::Panes` holds all of it, and what is drawn over the cells counts too), so there is nothing to remember to throw away; the tab bar and the status line are made each time. A key that only goes to a program makes no frame and no save. A pane whose tab is not in front, and every pane while no client is attached, keeps nothing for drawing. The system is asked what runs in a pane only after it printed (`Pane::fg`) and `FRAME` after the frame has gone out (`Core::look_due`), with another frame if the answer is new, so that the question holds no frame up. It is asked then once more a second later (`Core::learn`): a program often comes to the front just after the output that announced it. A request that only reads never causes a frame.

**A step of the wheel costs most.** It moves every row of a pane and changes the count on its border, so the whole window is read, drawn, compared and sent again, some 10,000 cells. Whatever is added to a cell is paid for there and not in an echo, a field that is always empty too: it is copied, compared and let go with each. So a plain cell in the style of the one before is written at once (`draw::diff`), and only the others are looked at for a link, a logo or a disputed width. A turn of the wheel does not look whether the layout is to be saved either, since no view is kept (`Core::client_input`).

**Nothing half drawn.** A program's own hold (synchronised output) is kept: while it holds its screen, `Pane::drawn` stays the last whole frame with its cursor, whatever causes the draw, and the other panes go on; `HOLD_MAX` (1 s) ends a hold that the program does not. When one read of the pty has the end of a frame and the start of the next, `Pane::output` reads the pane in between.

**How often.** In the window he is in, the first change after a pause is drawn at once; after a frame that sent something the next one waits `FRAME` (8 ms), so a program printing a lot in view is not held up by frames nobody can see. A frame with nothing in it does not start the wait. A client with more than `CLIENT_BEHIND` unread bytes gets no new frames until it catches up, then one fresh frame; one far over its budget is dropped (`engine.md`).


Why: Claude Code holds its screen while it draws, and half a frame flickers. A pane that comes in front in the middle of a hold is drawn as it is, since reading every hidden pane at every hold would cost more than it is worth. Sending a whole row for one changed cell is simple. What is kept between frames must never show anything old: `d28` compares a client that was there all along with one that comes later, for whom everything is read and drawn anew, after a few hundred random changes. A slow client must cost the daemon nothing.

## An emoji never moves what is beside it

A row of the window is one line to the terminal: the sidebar, the borders and the text of every pane beside each other. So one character that the terminal draws wider than we count moves all the rest of the row. Two rules keep that from happening.

**We count as Ghostty does,** in clusters: 🗑️ is a narrow character and a sign that makes it wide, and takes two columns. `Terminal::new` turns that on (mode 2027), so for every pane, and it is what a reset goes back to; the library has it off and Ghostty has it on. What ph writes itself (names, messages, the quick prompt) is measured by the same library (`vt::clusters`).

**What terminals may differ on is put at its own column** (`Cell::disputed`, `draw::diff`): emoji, wide and combined characters, and signs from U+2300 on, but not lines and blocks. In a row that has any, the row is cleared, these are printed first, each at its column and from the right, and then the rest over them. From the right, because a terminal joins what it prints to the cell at its left if the two make one character.

Why: the owner saw a row of his pane one or two columns further right than the others, with the pane's own border in it (2026-12-24). The sidebar had an emoji in that row, which we counted as one column. Counting alike is what he needs in Ghostty; the second rule is for every other terminal, and for the day Ghostty changes its tables. There an emoji may lose a half, and nothing else moves. Rows without such characters cost what they did.

## A link that a program prints stays a link

A cell of a pane carries its link (OSC 8, `Cell::link`) into the frame, and `draw::diff` writes it with the cell. So the folder in Claude Code's status line, and what `ls --hyperlink` and `gh` print, is a link in his terminal as it would be without ph. Which click opens it there is Ghostty's to say: shift+cmd+click, since ph has the mouse (`kb/concepts/links.md`). A plain click on a link to a file is ph's own, and opens the file in the reader (below).

- **What ph draws has no link.** Every cell of its own is made without one, so a border, a title, the sidebar or a popup over a pane ends a link, and each row closes its own. What is still to be seen of a link beside a popup, in a pane that is not in front, scrolled back, in copy mode, in a zoomed pane or in the part of a pane that the overview shows, is still a link.
- **The id is ph's own** (`draw::link`), from the pane and the address: the rows of a wrapped link are one, and two panes that print the same link have two. Two links in one pane to the same address light up together; the library does not say what id the program gave.
- **An address with a control character is dropped,** and the text stays. The emulator keeps bytes from 0x7f on, and to some terminals 0x9b and 0x9c are commands, so a program, or a file name that `ls` prints, could otherwise reach the terminal outside its pane. What is not ASCII is written as `%C3%A9`. `x03` has the cases, and the runner checks after every step of every workflow that nothing but printable ASCII was sent in a link.
- **One over 2000 bytes is dropped** (`MAX_LINK`): Ghostty drops a sequence over 2048 whole, and then the link before it would go on.
- **What it costs.** A row that never had a link costs one question. A window full of links, 294 of them, takes 1.25 ms instead of 0.67 for each row it is scrolled by, and the echo of a key beside them what it did.

`ph attach <pane>` passes a program's bytes on as they are, links too, as all else.

### A click on a link to a file opens it in the reader

A plain left click on a link to a file runs `ph view --split [--line N] FILE` for the pane (`src/core/links.rs`), so which file is shown how is `ph view`'s to say. The owner: "the links from claude dont work, how do we fix this?" Claude Code takes the mouse in fullscreen and shows a file in Finder.

- **What counts.** A `file:` address without a host or with `localhost`, or a path from the folder of the pane's program, `%XX` decoded, that leads to a regular file. `#L10`, `#10` or `:10` at its end is the line, if the whole is not a file's name. A folder, the web, a file that is not there, another host and any other scheme are not ph's.
- **The release decides.** A press on such a link is held (`Core::held`) and nobody hears of it. If the button comes up on the same cell with nothing between, it was a click, and the program hears nothing at all. With any other report of the mouse the press first goes where it would have gone (`Core::point`), and then that report. So a program that has the mouse gets a drag whole and in order, only its press as late as the first move, and in another pane the drag selects.
- **The click that brings him to the pane,** from another pane or from the sidebar, does only that. On a link to a file the program does not hear of it either, since Claude Code answers any click there with Finder. Not ph's is a click with shift, alt or ctrl. cmd cannot be told from none, as the mouse protocol has no bit for it.
- **Two quick clicks open one page** (`CLICK_TIME`), and so do not select the word on such a link.
- **Only links, no paths in plain text:** a path that is broken over rows or has blanks in it would be a guess.

Why: tmux passes them on, he uses them every day, and only the terminal knows what the machine he sits at can open. Not the program's own id with the pane's before it: the library has no call for it.

## The shader is told in numbers, through the palette of a Ghostty that runs it

For a client whose terminal is Ghostty with our shader, the daemon also writes 240 numbers into the palette entries 16 to 255 (`fx::Fx`): the box of every pane now and before, the tabs, the states, the time of each change, the settings. `docs/protocol.md` section 10 is the contract. The shader draws lines, light and motion from them and finds nothing by colour in the picture, but for neon and a program's selection (below). The cells under it are complete.

**One motion for everything.** The state changes at once and what is drawn follows, in 0.2 s and on one curve (`look::MOVE`, `look::ease`, the same two in the shader): fast at first, then settling. Nothing vanishes in one place to appear in another if it can travel: the light round the pane in front flies to the next one, from tab to tab too, the light of a tab slides, a tab that opens pushes the others, a pane that opens slides in from the edge of the one it was cut from, a segment of the status line moves to its new place, and opens from its middle or closes to it. `Fx::update` compares each frame with the last and gives every change its own time, so many move at once and one that is interrupted goes on from where it is. Nothing slides under the pointer or on a window resize. In cells only what reads as smooth there moves: the tile slides sideways and the line fades from pane to pane (`Core::glide`), the light of a copy runs, the logo of a working agent gets darker and lighter; nothing moves up or down by rows. `motion=off` ends all of it.

Who gets them: the client says so in its `ui` request, if `PH_SHADER` names the shader this `ph` ships and the terminal answers to the name Ghostty. The same file loads the shader and sets the variable, so one never comes without the other, and the question rules out tmux and every other terminal started from there. The name is made from the shader's contents (`fx::shader_id`), so a changed shader cannot keep the old one by mistake. The numbers have a version of their own (`fx::VERSION`), and a shader that does not know it draws nothing. A window with the shader of another `ph` is drawn in cells, the status line says so when it attaches (what is not set up outside ph comes in the `hint` of its `ui` request) and so does a small popup that the first key closes (`Core::shader_note`), because the line alone is easy to miss, and `ph look` says what to do. Everyone else's palette is never touched. The client gives the palette back whenever it leaves (`fx::RESET` in `client::restore`: a detach, a signal, a panic, the daemon gone); only `kill -9` leaves it changed, so a client and `ph look` give it back first when they start in a window that has `PH_SHADER` (`client::mend_palette`), without asking whether it was changed: giving back an unchanged palette does nothing.

The numbers have room for 16 tabs, 20 panes in a tab and 10 segments of the status line (`fx.rs`). What is past them is drawn in cells for this client too.


The clock is sent only while something moves, and each light asks for the pace that it needs (`Fx::due`): a pane that flies every 8 ms, a breath 33, a working agent and the colours 50. An agent that asks was 684 pictures in its 6 s and is 226, and each is the same as before (`research/spikes/fewer-pictures/same_news.py`). A tick never counts as a frame, or the echo of a key would wait for it. 

**When he is idle everything rests, and then ph sends no pictures at all** (`Fx::idle`): a minute after his last act on mains power, 5 s after it on battery (`colours=auto`, the default). The owner, 2026-12-25, of this in place of colours that rested on battery alone: "an enhanced version (ie what should've been) of the battery only feature". A minute on mains, since there he may watch an agent without touching a key. An act is a key, the mouse, coming to the window or moving the focus; a program's output is none, or nothing would rest beside a working agent. The colours sink and stand, the light of a working agent stops where it is, and so does the working mark in cells. What waits for him stays lit in the colour of its state, without a breath. News still flashes, in the window he is in: a question ripples and breathes once (1.5 s, `fx::state_ms`), which ends as bright as it stays, and then all stands again. The clock stands with it, or each line that a program prints would move the lights on. A move is drawn at full pace from its first frame, resting or not (`l42`; `pace.py`: 1.7 ms to the first picture and 205 to the last, both ways).


`Core::check_power` asks macOS (one call, `proc::mains`) when a window attaches, when he comes back to one, for `ph look`, and every 30 s while he is in one, never for a frame or a key. A small mark at the right end of the status line shows which it is, and with `auto` a change is said there in words for 2 s.

Why: the palette is the only channel into a stock Ghostty's shader that is exact, wide enough and invisible (`research/spikes/looks-shader/REPORT.md` in the design record lists the others), and the daemon already knows everything the shader needs.

## A state is the colour of its tool's logo

Each agent has the logo of its tool where its mark was: on the tab, in the title of its pane, in the overview and the sidebar, and in the palette, where it also takes the place of the character that named the tool. The logo has the colour of the state (`draw::logo_ink`): idle grey, working blue, waiting amber, done green until he has seen it, failed red, unknown violet. A tab has one for each agent in the order of the panes; of more than 6 (`draw::few`) those that need him least become a number. A shell has none.

**In the tab bar a state is a colour only.** The owner has several tools in one tab and wants to see which they are and how each one is at a glance, and he chose this knowing what it costs: who cannot tell green from red cannot tell done from failed on a tab, but for the light that runs over a working one. The titles and the overview's right side keep the word, titles the face too, and the status line counts by mark and word. There is no second look to choose: `ph set tools=off`, which had a shape for each state on tabs, in titles and in lists, is gone (his pick, 25 December 2026: "Take out ph set tools=off and the old state marks, as we said we would when you liked the logos"). What a terminal cannot show still has something in its place, by itself: the character of the tool where there are no pictures (iTerm2, tmux), and a sign for the state (`* ! + o x ?`) without UTF-8, which has no characters for the tools. The shapes `▲ ● ✕` stay where no tool stands beside them: the counts of the status line, a closed heading that waits, how a run went, a notification.

**Which picture** (`src/marks.rs`), for each tool by itself: the official logo if `~/.ph/logos/<tool>.pam` is there, else a mark of our own, else, where the terminal shows no pictures, a character. Only how much of a pixel the logo covers is used of the file. The official logos belong to their companies, so they are not in the repository, and ph neither ships nor fetches them: `ph setup` says where they go. PAM and not PNG, because reading PNG takes a crate. The files are read when a window attaches and kept, never while a frame is drawn.

**How it gets there.** The kitty graphics protocol: a picture is sent once, before the first frame that shows it, and two placeholder characters in the row stand for it, or one where the tabs leave no room. What it shows (tool, state, how bright) is its number, and the number is the colour of those characters, so to all else a logo is text: scrolling, popups, tabs that move and the diff of rows need nothing of their own. It is made for the exact size of a cell, which makes it as sharp as the letters, and sent again when that size changes. The client says whether its terminal shows pictures (`pictures`: it answers to the name Ghostty); in all others `draw::diff` writes the character. The shader is told that there are logos and leaves them as they are, but for the light over a working one. In a pane that is not in front, and under a popup, the logo is a dimmer picture.

Why not the shader, which could draw the same shapes: every tool would need its shape in shader code, and there would be nothing without it. Why not the font: it has a logo only for Copilot. `research/spikes/agent-logos/` in the design record has the measurements.

## The signs of the sidebar and the numbers of the tabs are icons, drawn by the shader

The owner: "I want to have a rendered icon for these". Of the eight forms in the gallery (`research/spikes/keycap-icons/` in the design record) he tried six in the staging copy, and chose: "let's go for frosted", a soft tile that the sign is a hole in, with "a folder icon for next to the folders / tabs on the side menu".

- **What stays a character:** the number of a tab from the 10th on in the tab bar, since its second digit has the blank cell; the `←` of who opened a pane, which has text on both sides and is to be a dim mark; how many panes a closed heading has.
- **Every sign is in the middle of its tile,** within 0.1 pixel at 23 (`sheet.py` in the spike measures it on the shader).
- **How the shader knows.** 12 bits for each row of the window (`fx::Icon`). The tabs it has already. All 240 entries are taken, so the rows have the places of the 12th pane to the 19th (`fx::ICON`), and in a tab with more than 10 panes beside the sidebar the characters are back. They change only with a row, so at rest nothing is sent.
- **Drawn in the second file of the shader,** over what the first one drew, also under a popup, where they are softened and darkened as all else. In the first file their code alone made every picture a fifth dearer, 0.2 ms of 1.0, also where there were no icons.

Why not pictures, as the logos are: the colour is in a picture, so it could not turn with the lines. Why not a private colour in the cells: his Ghostty may hand the picture over in Display P3 or after another shader, and only the numbers are exact.

**After `C-a` the icons are keys.** The owner: "when i hit ctrl+a as the follower key, I actually have all the icons in the screen which are glyphs to convert to their respective shortcuts". While ph waits for the next key, each entry of the sidebar whose row in `rows::KEYS` has a key after `C-a` has that key for its sign (`rows::after_prefix`), lit, and in cells as well; what has none keeps its sign. He added the search ("you need to also add slash into it"), and that it has to be plain to see:

- **No line lights up,** neither round the window nor under the tabs in cells. A line round the whole window was built and taken back on the day he saw it (2026-12-25): "i can see that c-a lights everything; however i dont want it to also light all the borders of the window. that's too distracting". The thicker ring round the pane in front that it had replaced did not come back either. `C-a` on the status line says it when the sidebar is closed, with the numbers of the tabs.
- **In cells** the signs are the keys as well, and the numbers are bright.
- **It costs nothing at rest:** one bit that the shader had already (`hdr & 4`).

It is a state and no motion, there and gone with the frame of the key, so `motion=off` changes nothing in it. The letter is the terminal's own, moved to the middle of the tile by the shader, so any key that the table gets later needs nothing; only the space bar is drawn, since its character stands at the foot of its cell. Letters drawn as the signs are were tried and are smaller and harder to read (`built/prefix.png`).


- **ph says once which icon and when** (`Core::pressed`, `Fx::press`), the shader moves them from the time alone, and after 0.45 s that is taken back and nothing is drawn any more. It is said with the first frame after, where the icon stands then, so also for a heading that moved as it closed.
- **They are drawn over the popup that most entries open.** The icon stands beside the popup and is dimmed in 0.2 s, the sparks are not, so they are seen for as long as elsewhere.
- **`motion=off` ends them.** Where characters stand in place of icons, there is nothing for them to come from.
- **While text is selected there are none,** nor in the 0.2 s after: they have the numbers of the selection.
- **The cursor's light waits for them,** since the shader has one light with sparks and is told where it is (`lightFrom`). A second piece of code for them made every picture dearer, 0.04 ms, also while nobody pressed anything. As it is, a picture at rest costs what it did.

Rejected: the icon going down by 2 pixels as it is pressed. It is 6 lines, and under the flare it can't be seen (`built/press-entry.png` in the spike).

## A program can show pictures, if characters stand for them

What a program in a pane sends with the kitty graphics protocol (`kb/concepts/kitty-graphics.md`) goes to the windows that show pictures, as long as placeholder characters say where it is. To ph such a picture is text: it scrolls, is covered, moves with its pane and comes back from the scrollback with nothing of our own. A picture placed at the cursor would land at the cursor of the whole window, so it is refused.

- **ph keeps the commands, not the pixels** (`pictures::Pictures`, one for each pane), at most 32 MB a pane, the oldest going first. What such a one says stays and is shown in its place. So a window that attaches later gets them too. A picture in a file counts as its name, and the file has to stay.
- **Numbers are ph's own** (`Picture::ours`), so two programs with the same one do not meet, nor a program and a logo. `Pictures::place` puts ours into the cells as a pane is read, and gives each its own row and column, so that what covers a part of the row does not shift the rest. A character that names no picture of its pane is blank.
- **A window gets what it shows** (`Client::pictures`), before the first frame with it. It is told to forget a picture that its program took back, whose pane closed, or that has been off the screen longest once it holds more than 48 MB. When that one is scrolled back to, it is sent again.
- **The program is told.** ph answers for the terminal: `OK`, or an error in words: no window shows pictures, not placed by characters, a file that is gone after one window (`t=t`, `t=s`), too large. `a=q,U=1` asks whether it would work. The library's own store is off (`Terminal::no_pictures`), since it said yes for ph.
- **What a picture says.** A program can tell ph the text of each of its rows (`ESC _ ph;NUMBER;TEXT`, `docs/protocol.md` section 6). Copy mode, the mouse, `ph read` and `ph wait` have that text in place of the characters, whole rows of it. What is selected shows by its ground, so a picture without one of its own shows it best.
- **In a pane narrower than the picture** its rows are broken like those of any long line, and it would show in slices. If its program said what the rows say, that is shown until there is room again.
- A picture keeps its brightness under a popup and in a pane that is not in front: another colour is another picture.

Why: a page, a plot or a preview belongs in the pane that made it, and this is the one way that lands in the right place. It costs a pane that sends none one look for ESC in what it prints.

Not done: turning a picture placed at the cursor into characters, which would make `icat` work as it is. Such programs get the error.

## `ph view` reads a file for him, and the page is drawn by a program of its own

`ph view FILE` (`src/view.rs`) opens a file over the pane it is run in (below), with `--full` in a popup over the whole tab, or with `--split` beside the pane and with `--tab` in a tab of its own. `ph edit FILE` opens a Markdown file in the same places to be edited. Markdown, code, other text and diffs go to `md-editor`, HTML and pictures to `open`. If no window shows pictures, and for a file over 1 MB or in no UTF-8, it is `bat` or `less`. A plugin that opens the kind of file goes before all of these (below).

- **A page stands over one pane** (`Over`, `src/core/popup.rs`). It is an ordinary pane in no tree, with one more fact: the pane it stands on. The tree, the sidebar, the marks of the tab, the saved layout and `C-a n` have the pane under it, as if nothing had happened (`Core::under`, `Core::front`). What is drawn, clicked and typed into in that place is the page (`Core::top`, `Core::focus`). Both have the same size, so closing the page only shows the pane again, whose program ran on. If the pane under it closes, the page takes its place in the tree and he reads on, or it goes on waiting there if he has not come yet. One page to a pane: a second is refused, with the name of the first. The split and tab keys and `ph move-pane` take it out beside the pane it stood on (`Core::take_out`). It does not come back after a restart, as a popup does not. Its title is the file's, with the keys that take it out at the right, and `over A` there while he is elsewhere. It is not dimmed round it, since the others are in use, and nothing slides: to the shader the page has been in that place all along (`Fx::update_panes`), or it would come as a new split does. The owner, 26 December 2026: "the ph show on popup is quite jarring and interrupting [...] is there a way in which we could have it that the popup opens not for the full screen but it opens as a popup on the current pane", since "often i've wanted to do other stuff". Not done: a popup with a box and a pane, since there is one popup and two agents can each have a page; and a page in the pane's leaf with the pane hidden, since the agent would be in no tab (`research/page-over-a-pane-plan.md`).
- **A page never comes in front of him** (`Core::request_page`). If the pane that asks is the one he is in, the page has the focus. If not, nothing moves: the page waits over that pane, and the pane needs him with `read plan.md` as the reason (`Pane::page`, beside `Pane::needs` in `Core::settle`), until the page is closed or taken out. So its row, the count of the status line, `C-a n` and the notification are those of `ph needs`, with no code of their own, and his answer to such a need does not end it. The owner, 26 December 2026, to over the agent's own pane and never in front of him: "yes". Chosen for him: the mark stays until the page closes and not only until he has seen it, as a need stays until it is answered. What the agent under a page he reads has to say is still notified, since he does not see it.
- **One program shows and edits all pages, and it knows nothing of ph:** `md-editor`, a project of its own (https://github.com/axsaucedo/md-editor). ph starts it with a file, a line, the theme's colours and where to keep the comments: `-M` for `ph view`, which never changes the page, and nothing for `ph edit`. So neither ph nor its daemon has a layout of text in it. The owner, 27 December 2026, to one program for reading, editing and the board, in place of a reader of ph's own: "yes", as soon as it can do all that `ph view` does.
- **It is pinned by commit, as Ghostty's library is.** The top of the `Makefile` names the commits of the editor and of the two engines that it is built from, `make setup` and `make editor` fetch them into `deps/`, and ph's `Makefile` builds it. So a commit of ph says which editor it was tested with, and moving it is one line, a build and a run of the workflows. `make install` puts it in `~/.local/share/ph`, and `make dev-reinstall` into the staging copy's own folder. Rejected: its source in ph's tree, which the board needs too and which would then be changed in two places; and one that is installed beside ph from a checkout, of which no commit of ph says what it was.
- **How a page looks, moves and is edited is decided in md-editor,** and tested there, with pictures. `g04` to `g25` test what ph does with it: the place, the keys and the mouse that reach it, the comments, and what is left when it closes.
- **A page always follows its file,** by a look at it twice a second. The place he reads at and the comment he writes stay.
- **Notes always work, and their file is the signal that he is done** (`src/notes.rs`). `ph view` prints the pane's name and a path, `~/.ph/notes/plan-1.txt`, and does not wait. That file is not there while the page is open. When the page closes it is, with his comments, or with the one line `no notes`. If it was not he who closed it (`ph close`, an editor that was killed, ph stopped), its last line is `closed early: ` and why. So an agent waits with `ph wait PANE --state closed` or looks for the file, and nobody waits for ever.
- **The daemon makes that file, not the editor.** The editor keeps a draft in `~/.ph/notes/open/`, whole and in the order of the page, at every letter, since it knows nothing of ph. `Core::end_notes` ends the draft and renames it, so nobody reads half of it, and always before the pane counts as closed, so that who waits for the pane never reads too early (`g11`). Drafts that a daemon left behind when it died are ended when the next one starts.
- **What he wrote is not lost by a slip.** Escape keeps a comment as Enter does. At each letter the comment is in the draft as `(unfinished)`, so it is in the file if the page closes in the middle of one. Words of a page that he edited and did not save are kept by the editor, which asks about them the next time.
- **Code and diffs take comments too.** For `--diff REF` ph writes what git says into `~/.ph/notes/diff/` and opens that, with the prefixes `a/` and `b/` said, since the editor finds the file and line of a comment by them. It is deleted with the page.
- **The comments go to the session that opened the page, and he sees that they do** (`src/core/comments.rs`). When the page ends, however that is, ph tells that session how many there are and where, by the way of `ph tell` with its guards: held behind a line that he has not sent, queued while it works. It is not told if it waits for that pane, since the wait's end says it. The status line says `3 comments sent to shop`, or that they are held, or that they did not arrive and where they are, and then a row in his list says so too. Whose they are is on disk while it is owed, so a restart or a crash loses nothing. For a page that he opened himself by a click on a link, that pane's session hears only of comments, and not that he has looked at a file. From a shell there is nobody to tell. The owner, 27 December 2026, had closed a page that was opened with `ph new` and a wait by hand, and asked in the tab he landed in where his comments were.
- **A page that closes leaves him in the pane that he came to it from** (`Core::back_from`), the first time if he was there more than once, also if that is another tab, and with the session that opened it if that pane is gone. If he is elsewhere when it closes, nothing moves. Until 27 December 2026 he landed in the pane or the tab next to it.
- **What he said of a page before is on it when it is opened again** (`notes::remember`), as comments that were sent. Each answer has a file of the same name in `~/.ph/notes/of/` with the folder that the names in it are in, so a comment belongs to one page by its whole path, also one that he made on a page behind a link, and two pages of one name do not mix. ph gathers them anew at each opening into `~/.ph/notes/sent/`, which goes with the page: the answers stay the only place where a comment is kept, and a session finds in its file only what is new. Not for a diff, which is another page each time. The owner, 27 December 2026, missed them.
- **One file for each opening**, named after the document and a number that is free. Not beside the document, whose repository must not gain files. An answer is deleted after 30 days (`notes::KEPT`), when the daemon starts or in its hourly look: long enough for an agent that is resumed weeks later.
- **Printed** (`--print`) the page is part of the output: pictures as data and not as files, since the program ends, and a long page only in part unless `--all`. It tells ph what each row says, which is what copying gives, what an agent reads, and what shows where the picture can't.

Why `bat` or `less` still: a terminal without pictures needs something, they are there at once with a log of any length, and neither can change the file.

## Two colours of a program mean neon


Why: he wants his prompt to be part of the look, and to differ in the pane he is in. The shader has to find the letters by colour: the numbers have no room for the place of every prompt on the screen, and the palette entries that a program could name are taken by the numbers. Exact colours in 24 bits instead of palette numbers, because a number from 16 on is a colour that programs use. A hue and not one colour, because the edges of letters are darker shades of it. If something tints the picture first, bright letters fall back to the plain purple they have; a deep ground is found by the sides of its cell instead, so that a shader that lights up dark pixels near letters does not turn it into a dark aura. A resting deep ground is a pale tint, not a dim colour, so it is never darker than a wallpaper beside it.

## A selection has one look, whoever drew it

The owner, 2026-12-25: "the select from the popup as well as from claude is still not in the same rainbow form. And it also can be more neon-rainbow-colour-shader-y." So all of it is a dark band in the colour of its place (`field`), with a neon line round the whole run and white letters (`chosen` in the shader). `docs/look.md` has the numbers.

- **ph's own,** with the mouse or in copy mode, is told in numbers as before.
- **A program's own** is found by its ground, `#32224d` (`draw::PICKED`), in exactly that colour. That is the convention: a program whose theme selects on it matches. `docs/guide.md` says so, and not `ph look`, whose list fills a window of 30 rows already (`l14`). One with another colour keeps that. A program that paints this very colour for something else gets a neon box there, which we accept: it is one colour of 16 million, and nothing of the text is lost.
- **A page of `ph view`** has its selection in a picture. `md-editor` draws the same colour under its letters, and gives the cells behind the picture that ground too, where nobody sees it. From those the daemon knows the rows. The band of a page is at any pixel, which cells could not say. Neither program knows more of the other than the colour.
- **What the shader is told** is whether there is such a selection and in which rows (`draw::sought`), so nothing is looked for anywhere else.
- **Letters are white,** as in ph's own: the shader tells a letter from the ground by how bright it is, and a dim grey one could not be read on the band. So a selection loses the colours of its text. Without the shader it keeps them, on the flat purple.
- **It is a state and no motion.** Its colours turn as those of all lines do, with `colours`, `motion=off` and rest as there. It asks for no picture of its own.
- **In a pane that is not in front** its line is at half. While a tab comes in, and under a popup, a program's is the flat purple, since its colour is not exact there.
- **What has other means keeps them:** the lit row of a list, and fzf's in the palette.

Why this form: of three on the same text (`research/spikes/neon-selection/three-forms.jpg` in the design record), a brighter band that glows inwards has less contrast and hides where it ends in text, and letters in the turning colours on a dark ground, which is what ph had, are the hardest to read, and in the pink look like an error.

What it costs, one picture at the owner's size in Metal: with one line of ph's own 0.80 ms, for 1.50 before, since all other rows take the short way now; a whole pane of it 1.2 for 1.5; one line of a program 0.76, for 0.66 as flat purple, and a whole pane of one 1.7, for 0.67. At rest 0.03 to 0.05 more, of 0.68, and with a prompt in neon in view nothing. It is in the second file, since in the first it made every picture dearer.

## Blank cells between things, as one setting

The letters are the terminal's, so ph cannot make its own smaller. `pad` puts blank cells inside the panes instead: at 0, the default, none; at 1 a row under each pane's title and a column inside its left and right line; at 2 a row above its bottom line too. `layout::inner` takes it, so everything that asks where a pane is (drawing, the mouse, a split, a restore) has the padded place, and the program is told that size. There is none under the tab bar nor above the status line, where a whole row is too much: the shader makes that room inside the cells, with the title of the first panes a little lower in its blank row. A pane under 20 columns or 8 rows keeps its cells. What each level costs and the space it gives in pixels is in `docs/look.md`.

Why: moving lines inside their cells is not enough to give text room, since what the text gains, the space between two panes loses. The title sitting right on the first row of text is the worst of it, so that row is in level 1. The owner lived with each level and chose 0, which gives his programs every row.

## A few settings

What the owner can set of the look is one table (`look::SETTINGS`), which `ph set` lists with all other settings, and a change shows at once in every window. The daemon keeps it in `settings.json`, which outlives `ph kill-server` (`engine.md`). It is changed with the command, or in the list of `C-a S`, and not in a file.

| Setting | Choices, the default first | What it is |
|---|---|---|
| `shader` | `on`, `off` | Ghostty's shader draws the light, or plain cells do. |
| `glow` | `medium`, `off`, `low`, `high` | The light round a line. |
| `colours` | `auto`, `active`, `always`, `off` | When the lights rest: `auto` a minute after his last act, on battery 5 s; `active` 5 s always; `always` never. `off`: the colours do not turn, and the rest is as with `auto`. |
| `motion` | `on`, `off` | Whether anything moves by itself. |
| `pad` | `0`, `1`, `2` | Blank cells between things. |
| `sidebar`, `width` | `off`, `on`; `34`, from 20 to 64 | The sidebar and its columns. |
| `group` | `projects`, `tabs` | What the overview's panes are under. |
| `side` | `waiting`, `tabs` | Which of its two lists the sidebar has. |

The default theme is a purple neon made for him: purple, blue and hot pink, on tiles and caps of very dark purple. `three` is his blue, pink and purple, and `ice` is pale blues. Amber, green and red are not used, because they mean blocked, done and error; those glow and drift as well, each within its own range (`stateHue` in the shader, `draw::state_hue`).

**The chrome is to look like a good web page.** That is the owner's bar for it, in his words "the quality of a html dashboard". So the shader draws shapes over the cells and does not colour characters: hairlines of two whole pixels, one radius for corners, one centre line for logo and marks, motion that is eased and never jumps. `docs/look.md` ("The tab bar") has the rules, and what a terminal keeps us from.

**The tabs are folders on one line** that rises over the one in front, without a fill. The colour is in the lines and not in a fill, which is what he had asked for. One that needs the owner has its name and its part of the line in its state's colour. In cells the tab in front is a filled tile.

**One line round a pane, and a light that runs round it while its agent works.** The line is whole and thin. The running light is drawn over them, since the agent he watches is mostly the one in front, and one runs over the agent's logo on the tab too.

**A line's colour is its place in the window.** All lines share one field of the theme's three colours, one turn in 56 cells (`look::SPAN`), so blue, pink and purple each show several times over a line, and no line has a seam. The pane in front has it in full, the others at half. Width, period, colours and brightness were measured in a capture of a border that he likes; `docs/look.md` has the numbers.

**Five strings swing at the right of the tab bar**, out of the line under the tabs. He wanted something there that "just moves", so it is no gauge, only livelier while agents work and warmer while one waits. It is the shader's alone and takes no cell from anything.

**The name is a word mark of its own, in white on the turning colours, and the cursor throws sparks** as he types, with a smear behind it when it moves. The daemon gives the clock for the time that light lasts, and only after something the owner did, so it costs nothing at rest.

**One form of each.** The tabs, the pane's line, the marks, the name, the strings and the cursor's light have one shape each, picked by the owner. A second form of any of them has to draw every state, and most need a twin in cells.

`ph setup --ghostty` writes the shader's two files and a small one that loads them to `~/.ph/`, and adds the one line that loads that file to the end of the owner's Ghostty config (see "What ph needs outside itself"). The small file sets `PH_SHADER`, by which the client knows that this window has the shader. The shader's files are named after their contents too, so that Ghostty loads a changed one on a reload, and those of older builds are deleted.

A window that was open before an upgrade has the older `PH_SHADER`, and nothing can change that. So when `ph` starts in such a window and our files are of this build, it has Ghostty read its config again, which gives all its windows the new shader, and notes which Ghostty (pid and start time) was told of which shader in `ghostty.told` (`setup::renew_shader`). That note counts for every window of it. The way is SIGUSR2, which Ghostty handles on macOS from 1.2.0 on; there is no escape sequence for it, and AppleScript would ask him for permission. The signal goes only to the parent of the first process on this very terminal (`proc::terminal`), if that is called `ghostty`, is 1.2 or later (an older one would end by it) and loads our file. Else he is told to press cmd+shift+, and open a window.

The shader falls back to the plain picture whenever its numbers are missing or do not fit the window. `make shader-check` runs it off screen and tests that.

Why: a setting costs a line in a table and a number to the shader; a style costs a block of shader for as long as it stays.

## What ph needs outside itself: `ph setup`





What is missing shows on the status line when he attaches: another ph's shader, a prompt file that no `.zshrc` loads, notifications that are on without their app.


## The staging copy has a Ghostty of its own

`make dev-reinstall` puts a build beside `ph` as `ph-dev`, which knows no folder but `~/.ph-dev`, and has it write its own shader, prompt and Ghostty file there. Then it restarts the staging copy (`ph restart`), so an open window of it comes back with the new build. `ph --dev` with nothing after it (`dev_window` in `src/main.rs`) starts its daemon and runs `open -n -a Ghostty --args --config-file=~/.ph-dev/ghostty.conf`. With arguments it is that command for the staging copy, in the window he is in.


`make dev-reinstall` copies the official logos over, if he has them. The staging copy shares with the real ph the app for notifications, which it uses only after `ph --dev set mode=on`, and what the agents keep themselves, so its finder shows the same past sessions.

Why: he wants to test everything end to end, the look included, without a second command name and without his shell taking the new window to the real ph. A second icon in the Dock is fine with him. The other way, a copy of his config with lines left out, would go stale and break the relative names in it.

## "Attach to one pane" exists alongside the full screen

`ph attach <pane>` is a `ui` connection with a pane: that pane's redraw bytes, then its raw output, passed straight through with no chrome. Only `C-a d` and `C-a C-a` are bound there. The client ends when its pane closes (`Core::close_pane`), as a whole-screen client does when the last pane closes.

Why: it is the hook for the terminal's own tabs or a native window later, without changing the daemon.


**The tab bar** (`draw::tab_bar`) is row 0. At its left end is the name, φactory, with the Greek letter phi (U+03C6) for the "ph": in the theme's leading colour; with the shader it is a drawn word mark over those letters. It is whole where the tabs leave room for that, and else the letter alone, which stays: "I thought that it becomes a phi if smaller, but it completely disappeared. let's make it so that its the former". Where the tabs do not fit beside the letter their names get shorter, all to the same length, down to 8 characters with the ellipsis. Where that does not fit the row scrolls (below). What the last tab leaves of the row, up to 64 cells, the shader fills with something that moves with the colours and rests with them; in cells there is nothing. Then each tab's number, its name (`Tab::name`: the folder it was opened in, or the first words of its quick prompt, until it is renamed), a `Z` when zoomed, and one mark per agent pane in its state's colour, with a blank between them if that leaves room for the whole logo. The tab in front is a tile in the theme's colours with its name bold in the turning colours; any other tab that needs the owner has its name and its part of the line under the tabs in the colour of its most urgent state.


**A pane** has a rounded box (`draw::pane_box`), with a label on the top edge. Round the focused one the line goes from the active blue at the corners to the theme's leading colour, and its name is bold in the turning colours; round another that is blocked, done or failed it has that colour. The label is the face, logo and word for its state, the program, the agent's message and the folder; while the pane is not live, the right of the border says how far back it is or `COPY`. A pane whose program ended badly and stays says so under its last text (`draw::ended`: `ended with status 3, C-a x closes`), drawn over the pane's cells and never written into its terminal; scrolled back, the line is not drawn. 

**The status line** (`draw::status_line`) is the last row, in segments. On the right are the prefix while it is pressed, how many agents need him, by state, and whether the Mac is plugged in. The left is empty, except for a question to him, such as a tab's new name, something said for a moment (2 s, `NOTICE`), or `dev` in the staging copy. One thing stays there until it is over, in the colour of an error: `a program of a closed pane does not end (pid 77986): save your work and restart the Mac before opening more panes` (`rows::stuck`, `engine.md`). It names no agent and lists no keys: he found that both say a lot and tell him nothing.


Why: a tab's name that followed the pane in front would change as he moves, and he could not find a tab by it. The pane's border already says where its program is. ph must read correctly without the shader, so cells are a look of their own: this is what iTerm2, tmux and a plain Ghostty show. For a client with the shader `draw::Brush` leaves out what the shader draws in their place (tiles, the line under the tabs, the dimming under a popup, the wash of a selection), so both looks take the same cells.

## Input is decoded once and encoded again for the pane that gets it


Why: shift-enter and pastes must reach Claude Code in a split exactly as they would in a bare terminal, and each program in a split may want a different encoding.


The bindings are code, not configuration: the prefix keys in `Core::binding` (split, new tab, close, detach, resize with a short repeat window, tab by number, next-needs-me, copy mode, zoom, the quick prompt, moving a temporary session, the overview, the automations, the settings, the sidebar, a literal `C-a`, the palette and the list of keys (`C-a ?`, from `rows::KEYS`), rename the tab (`Core::rename_key`, typed on the status line, where the name it has is only shown until Tab takes it: he mostly types a new one), move the pane to a new tab) and the keys without a prefix in `Core::root_binding_do` (`C-h/j/k/l` to move with wrapping at the window's edge, `C-\` back to the last pane, `M-1..9`, `M-0` for the phantom, `C-Tab` and `C-S-Tab` for tabs). When Vim or Neovim is anywhere in the focused pane's foreground job (`is_vim` over `Core::fg_job`), the five movement keys go to it instead, and at its own edge it calls `ph move` (`agents.md`). Splits and new tabs open in the folder the focused pane's program is in now. `docs/guide.md` lists every key.

**Everything that does something is after `C-a`,** and without it are only the keys that move: `C-h/j/k/l` and `C-\`, as in his tmux, which step through Vim's splits too, `M-1..9`, `M-0`, `C-Tab` and `C-S-Tab` for tabs. Seven more were tried without the prefix from 23 to 25 December 2026 (`C-p` the palette, `C-Space` the quick prompt, and others), with a setting to give them back. The owner: "going back to removing the direct shortcuts and keeping them under the leader ... So we dont have any overlaps", and "completely remove the functionality and refactor so that it's setup clean". A key taken from every program had to be passed on by another key, and each hint had two forms. `C-a C-a` is the one key passed on so.

**`C-a o` goes back to the pane he was in before, and `C-a O` forward again** (`Core::retrace`). The owner: "skip to the previously opened pane. Similar to how in vim you jump to the outer / previous function that you were in. And what is the converse?" `C-a i`, which Vim's `C-i` suggests, is the split below. `Core::note_trail` looks at the pane in front after every message and before every key, so no way of moving has to report itself, and a move by an agent or by ph is in the list too: that is when he most wants to get back. What counts:

- Every pane that he jumps from: by a tab's key, `C-a n`, a list, a click, an agent. "Moving around is not as important as jumping across panes." A pane that he steps out of to its neighbour (`C-h/j/k/l`, `ph move`) counts only if he stayed there for half a second (`STAYED`) or typed. So a jump and 3 quick steps are one press back. With every change kept they were 4, and with only jumps kept, `C-a o` did nothing after a step between two panes he works in.
- Each pane is in the list once, at the last visit, as a line is in Vim's. So each press shows another pane, two panes he goes between do not fill the list, and it needs no limit, since it is never longer than there are panes.
- Going somewhere new drops the way forward. A closed pane is skipped, and when the one he is in closes, that is no move of his and the way forward stays.
- There is one list and not one for each window, since the pane in front is the same in all of them. It is not saved: after a restart it is empty.
- A page over a pane is not a place of its own (`Core::front`), and neither are the popup, the overview and the sidebar: the key closes or leaves them and goes on from the pane under them, as `C-a 2` does.

`C-\` stays as it was: the last pane of the same tab, there and back.

**The prefix is a setting,** `ph set prefix=C-b`: "let's also make the prefix key editable". It is ctrl and a letter (`rows::leader`). Refused are `C-i` and `C-m`, which many terminals send as Tab and Enter, and `C-h` to `C-l`, which move between panes without it. All others are allowed, `C-c` too: pressed twice, the prefix goes to the program. Our own tables and code say `C-a` for it, and one function puts the real one in what he reads (`rows::keyed`): the list of keys, the palette, `ph help`, the status line, the border of a quick prompt. `ph press` takes both, so an agent that learned `ph press C-a w` from the skill is always right. In the settings Enter waits for the key instead of going through 20 letters. Neovim's keys and `ph setup` know nothing of it.


The terminal is still asked to say keys by name (the kitty protocol, or modifyOtherKeys): programs need it for shift-enter and the like, ph for `C-h` and `C-i` against Backspace and Tab, which its own popups use.

What it takes from programs, known and accepted: ctrl+p and ctrl+n for the history in a shell and completion in Neovim, ctrl+i for forward in Neovim's jump list, ctrl+s in Claude Code, ctrl+enter in an agent.

Why: the owner keeps his muscle memory while he migrates; a new key scheme is for later (ADR-001).

## The φ is the way in to the phantom


- **The command opens the pane itself** (`ph new -n phantom ...`) and ends. ph runs it with `/bin/sh -c`, outside of any pane, with the socket in its environment, and its last words are on the status line if it opens no such pane. Simpler to explain would be a command that ph runs in a pane; but the phantom that exists (a script of the owner's) finds out by itself whether its pane is there, chooses its folder and its arguments, and in a pane called `phantom` it would find itself and stop. The end of the command brings him to the phantom only if he has not been there since it began: he may have gone back before (`k38`).
- **The phantom is the pane called `phantom`,** unless it is off, so it needs no mark of its own in the layout file and comes back with a restart like any pane.
- **Its tab is the last one in `Core::tabs`, without a number and not in the row:** the φ is its tab. `Core::order_tabs`, called by `relayout`, puts it behind a tab that is new and behind the hidden ones. Last and not first, since the place of every other tab is its number: so `M-1..9`, `ph focus --tab` and the numbers in the sidebar stay as they are with nothing to subtract. To him and to agents it is tab 0, as in `M-0`.
- **Its tab looks like any other for now,** and only the φ says that it is in front. How it should look is open and owed: the owner wants it to be told at a glance ("i need it to be actually diff"), and refused what was built. That was one tone of the theme over the whole window ("it looks like an overlay"), and then a filled title, a strip down the left edge and a filled last row, by a setting `phantom-look`: "i don't like any ofthese honestly. [...] remove all of them for now. Just revert them. And let's do this still as a task that we need to do" (26 December 2026). So nothing of them is left, neither in cells nor in the shader (`k39`). The drawings are in `docs/mockups/`.
- **The φ shows how the phantom is,** in the colours of the tabs: the theme's while there is none, white once it is open, amber, red or green while it waits for him behind it, amber also while it works on and needs him (`ph needs`), and with the light of the tab in front when it is. The shader draws the φ itself and never looks at its cells, so it is told, in entry 229 (`docs/protocol.md` section 10, version 16): open, a light edge; in front, lighter; waiting, a ground in the state's colour, which does not breathe.

## A hidden session is a tab that is out of the row

`ph hide` and `C-a b` take a session out of the tab row while it runs on (`core/hidden.rs`). The owner, 26 December 2026, of a walk-through that showed each step before it was built: "ok lets try this."

- **It is a field of the tab, `hidden`, and nothing else is different:** same size, same splits, same place in the saved layout. So everything that finds a pane by its tab (focus, the trail of `C-a o`, pages, zoom, restore) works on it without knowing. Rejected: a second list of sessions beside `Core::tabs`, which each of these would have to ask too.
- **It has no number,** as the phantom's tab: `Core::order_tabs` keeps the tabs with a number first, then the hidden ones, then the phantom's, and `Core::number_of` is 0 for the last two. The place of every other tab stays its number.
- **A visit is no state.** The row draws the hidden tab that is in front, and only that. So there is nothing to put away and no way to forget it, whoever moved him. `Core::note_visit` sees after each message that he has left one, and says so. Of a popup for a visit he said "Can be tab can be popup etc."; the tab was built, since the session has the same size hidden and visited.
- **A tab goes whole or a pane goes alone.** `C-a b` hides all of the tab in front. `ph hide` leaves the panes that it was not told of, which would else vanish unasked.
- **After hiding he is in the tab he was in before,** and with the phantom only if no tab is left. For a day it was the pane before, whichever that was, and he had come from the phantom: "when i hit c-a b i dont understand why  it sends me to the phantom c-a 0, if we already have tha shortcut". Hiding the last tab without a phantom is refused: something is always in front.
- **One key does both ways** (`Core::hide_key`): `C-a b` in a hidden session that he visits gives it its tab again. That was `C-a !`, and he: "what is this c-a !; these two do not make sense at all". `C-a !` is about a pane and its tab, and says so where there is nothing to do.
- **In the overview they have one heading and an order that stays:** by project, a session before those that it opened (`Core::as_tree`). He: "ok but may be beneficial to still have some structure, maybe." A wait lifts the heading and moves nothing under it.
- **`C-a x` in a visit says what it ended,** since it is one key from leaving.
- **The key is `C-a b`,** which was free. A plugin that had it needs another.

Not built: the phantom hides nothing by itself, and ph does not know of Claude's own background sessions.

## Focus follows the owner, and programs hear about it

A click focuses the pane under it or picks the tab. Programs that asked for focus events get them when the owner's keys move to or away from their pane, and when his terminal window gains or loses focus. Whether he is looking (a client attached, its window focused, the pane focused) decides when a done or error mark counts as seen (`Core::visible`).

Why: as in tmux, editors and agents can react to focus, and "seen" must mean he actually saw it.

## A tab's panes can be put in order again

`C-a =` and `ph layout` go through tmux's five arrangements (`layout::arranged`): columns, rows, a large pane at the left or on top, tiled. The owner missed `prefix Space` from tmux: "that ctrl+A + space is what resets the rearrangement". That key is the quick prompt here, and `C-a r` "feels more like a refresh".

- **It rebuilds the tab's tree from its list of panes,** a line for each arrangement: programs hear of a new size, as after any resize. The pane in front is the large one, since that is what he looks at.
- **The sixth stop is what he had.** tmux has no way back. `Tab::arranged` keeps the tree from before, and what the last arrangement made, so that a tab he has changed since counts as his own again.
- **An arrangement that changes nothing is left out,** or the key would seem dead: two panes side by side are columns already. So is one that would make a box under 12 by 4 cells; the command says so instead.
- A zoom ends first. The two trees are saved, so all of it holds over a restart.

## A scrolled-back view is held on a tracked cell

The wheel over a pane whose program did not ask for the mouse scrolls its history one row for each report, because Ghostty sends one report for every row the fingers moved; over one that did, the wheel goes to the program, and on an alternate screen with alternate scroll each report becomes one arrow key. Sideways reports, which every swipe has a few of, only go to programs that asked for the mouse. A view that is not live is held on a tracked cell of its first row (`Pane::hold`, `vt::Tracked`), so new output, a trimmed scrollback or a resize do not move what the owner reads. This is a view and not a mode. Wheeling to the bottom returns to live, Escape returns to live without reaching the program, and any other key or a paste goes to the program and returns to live, `q` too; switching to or from the alternate screen ends the hold. The border says how far back the view is and that Escape returns. `C-a PageUp` enters copy mode a page up; plain PageUp goes to the program.

Why: the library's own viewport follows new output once at the bottom, and plain row numbers shift when history is trimmed; a tracked cell follows both. The text has to move with the fingers: with five rows a report, as in tmux, it jumps, and a sideways report read as "down" makes it bounce back.

## Copy mode is for the keyboard, with tmux 3.4's vi keys

Only `C-a [` and `C-a PageUp` enter it. `copy::Copy` is a cursor and selection over the whole history in the library's screen coordinates, rebased as the held view moves. Its keys are tmux 3.4's vi copy-mode keys with the owner's own bindings (`v` begins a selection, `V` whole rows, `y` or Enter copies and leaves), including search on the status line with smart case and wrap. The copied text comes from the library's formatter over the selection, which joins soft-wrapped rows and writes a wide character once; copy mode adds back the newlines the formatter drops at the end of a selection, then drops one trailing newline as his binding does. It goes to the daemon's buffer (`get-buffer`) and to every whole-screen client as an OSC 52 clipboard write. The `c02` workflow checks the keys against tmux itself.

Why: OSC 52 puts the text on the clipboard of the machine the owner sits at, over ssh too, and Ghostty allows it by default; matching tmux key for key keeps his habits.

## The mouse selects inside one pane and moves dividers

A left press on the border between two panes grabs the divider and a drag moves it (`layout::Node::drag`), whatever the programs asked for, unless a popup or a zoomed pane floats over them. In a pane whose program did not ask for the mouse, a drag selects inside that pane only, scrolling a row a move past its top or bottom, and releasing copies. It is not a mode: the selection (`Pane::sel`) is a `copy::Copy` that no key goes to. While the button is down the view is held, so output does not move the text under the pointer. At the release a pane that was live is live again, and one that was scrolled back, or that the drag itself scrolled, stays where it is. In cells selected letters take the turning colours on a dim wash (`draw::picked`), which reads better over a program's own colours than a bright block; with the shader it is the one look of a selection. After the copy a light runs through it from where the drag ended and takes the band along, within `FLASH` (300 ms), so it is plain that it was copied; what copy mode copies does the same. A double click copies a word and a triple click a row, in the same way. In copy mode the mouse copies too and the mode goes on. Programs that asked for the mouse get presses, drags and releases in the encoding they asked for. Shift hands the mouse to the terminal's own selection.

Why: the owner wants a selection to copy and nothing else, as in a plain terminal, not tmux's copy mode; and a selection must never run across a pane border into a neighbour. A mark that ends by itself needs no key and cannot be left behind, which is simpler than one that lasts until the next key.

**In pixels, for a program that asks** (mode 1016). A page with real type needs to know which letter was clicked, and a cell is about one wide. While such a program is in front the terminals that show pictures are asked for pixels (`Client::pixels`), ph divides them by its cells, and the program gets them from the corner of its pane. Not always, so that nothing else depends on it. Elsewhere the program gets the middle of the cell.

## A popup is an ordinary pane that floats

`Core::popup` holds the one pane that is in no tab. `Core::focus` returns it first, and that alone gives it the keys, copy mode, the wheel and the cursor; `Core::front` is the pane in front under it, for whatever is about tabs. Nothing under it is resized or told: no size and no focus event. Its place is a share of the window (`popup::Shape`), 80 by 80 percent in the middle unless said otherwise. `Core::compose` makes it with the same code as any pane and lays it over the finished frame (`draw::Over`), so output under it can never show through. In cells what is under it is dimmed to 45%; the rows are kept dimmed as long as they do not change, so typing in a popup over a full window costs little. The shader is told its box and since when it is open or closed (`fx::PopupAt`) and draws "lift": the panes go out of focus and sink into the background, the popup rises and settles on the one curve. `docs/look.md` has the numbers.

**One at a time,** but for one case: ph's own palette and pickers open over a quick prompt's agent or shell (`Kind::Quick`, `Popup::under`), because they are about that one, and closing it leads back. `ph popup` gets an error while one is open. A stack would need an order, a way through it and a box for each in the numbers, and an agent must not put its popup over the one the owner is typing in.


It does not come back after a restart. The layout keeps the pid of its program, so that a new daemon can end what a dead one left behind (`Core::kill_orphans`), and which temporary session it had, which is then discarded and held for a day as if he had closed it.

Why: as a pane it gets scrollback, copy mode, selection, colours and key encoding for nothing.

## The sidebar is the list of what waits for him


- **A row is a thing of its own, and not a view of the panes' states.** A state is what a pane shows now, so the next one covers the last: a turn that ended, a second need, a permission in between, the end of the program. That is how the question was lost. `Core::waits_now` hears every change of a pane's state and adds a row or takes one away, by what he has done about it. The state still says how the pane is, on its tab, its title and in the overview.
- **It is in a file, `waiting.jsonl`, and not in memory,** because what waits has to be there after a restart, a crash and a kill, and on that day sessions were killed from outside several times. A line is added at the moment a row comes, changes or leaves, so at any moment of a kill the file is right. Not in the layout: that is written as a whole, and `ph kill-server` forgets it. Not a database: the rows that wait are a few, all in memory, and the file is read once, at the start.
- **One source for all counts.** The sidebar, the numbers on the status line, `C-a n`, `ph waiting` and `waiting_since` are made from the same rows (`Core::waiting`), so they cannot disagree. A session with two needs counts as two.
- **The phantom says a question in better words, and it stays the same question** (`Core::edit_row`, `Item::own`). So the answer in its session ends the row, and its session may say it again. A row of the phantom's own, of a session that did not ask, ends with his Enter in that session or with the phantom, and not with what the session reports. Only the phantom's pane may do this, and what it takes out stands in the history with why. It cannot take out a dialog.
- **Nothing is lost between a session and the phantom.** It can be there and not hear: at its plan limit, at a dialog of its own. What it has not seen to in 10 minutes becomes a row by itself, and all of it once it has been gone for a minute, which a restart of ph is not, however long it takes to come back. `ph waiting` in its own pane says what it has. What a restart cut (`core/cut.rs`) is held in the same way since the two came together: one time limit, and the phantom can hold one back. Rejected: to believe that a message was heard because it was sent.
- **What is dealt with is read, and does not leave.** The owner, 27 December 2026: "instead of just disappearing into hsitory, thi is more of a rolling menu, where as soon as i press enter or dismiss in one of those, then it gets marked as red, so it goes dim for example, and then i can do shift+d to undismiss". So a row is unread, snoozed or read. A read one is dim in its place, for good. Only unread ones count anywhere. In the file a read row is one that has left, as before, so the history needed nothing new. That the newest is at the top is his too; `C-a n` still goes to the longest wait first.
- **`s` snoozes for 60 minutes,** one constant and no setting. He, of a group for later: "i dont like later, makes more sense to add a snooze".
- **Enter opens the session, and no key answers in the row.** Keys for yes and for later were drawn. He: "i dont know about this. better if it just opens the session when i go to it." If its pane is gone the session is resumed.
- **What has left is kept, with how it left,** in the same file: `ph waiting --history` and the palette after `!` (`find::palette`). He: "the notification is gone, but at least it will still be there in history. I also want it to be searchable. ANd perhaps it ocudl also be accessible in the popup." It is one more first character of the palette and no second list to learn.
- **The look is that of the rows he had:** the logo of the tool at the left, the name, the age at the right, bold headings, the entries with their icons. What holds up work is amber, what broke off red and what is done green, as on the tabs, headings in the light of that range (`Brush::light`, the colours of the line round a pane that waits). The age has that colour too, but for a question it goes from grey to amber in the first hour (`warmth`). On the first day a question was red, and he: "first they are red and shoul dbe yellow".
- **A row begins with the name of the session, bold, and never with a program** (`Core::row`, `Pane::given`): its `/rename`, the name somebody gave its tab, the one it was opened with, its folder. He saw `phfake, now, finished` of a session that was called `sound`, and could not find it again.
- **Its other list has the tabs, each session in a line that stays where it is** (`Core::tab_lines`), and Tab goes between the two. He: "I think havin the tabs on the left may stil be worth it, but i dont want it to be moving around when something is ready or etc, as that's what we hae thenotifictions for. so that's what the tab can do for toggling." So no question stands in it, since a row that grew would move the others, and it is in no order of who waits. The hidden sessions are last. Which list it is, is a setting (`side`), so it is kept. The project view did not come back.
- **There is no history beside the list.** The owner, 27 December 2026, after his trial: "all notifications are just a notification list, whether they are seen or not seen. [...] The history is just going down. I can then use c-u and c-d to scroll up or down fast." So what is read stays, the list scrolls, and the entry History that stood under it for a day is gone. Its bound is the 500 newest read rows (`inbox::ROLL`), so that a frame never costs more than that; an unread one has no bound. `ph waiting --history` stays, for agents and for what is older, and so does the `!` of the palette, which is a search.
- **`D` takes back what he did last.** A row that he marks is no longer the selected one, because the next unread one is, so that a few in a row go fast. `D` was only about the selected row and so did nothing, which is what he found. The other way, to leave the selection where it is, would have cost a key more for each of them.

**It has three zones** (`Zones` in `list.rs`): the search, New, Automations and Projects at the top, the list, and the sessions, Settings and Keys at the bottom. The owner asked for the entries after the Copilot app: "at the bottom we could have direct access to the settings, and at the top we can have things like automations". An entry earns its row if it has a count that changes by itself or if he asked for it there; New is there because everything starts with it. No entry says its key at rest. They did for half a day, as caps at the right, and he: "the whole point of having the preview of ctrl+a to show all the shortcuts is to not have them displayed like that". The line of the sessions, how many work and are idle, does say `C-a w`, where there is room: it was drawn so, and is the only way there to all panes. An entry names a row of `rows::KEYS` and has what it does from there, and the key it becomes after `C-a`, so Projects, which had no key, has `C-a p`: "I don't like that ctrl+a p is a new tab or something, that's weird, we should make it the one for ... projects". The previous tab, which had that letter from tmux, is `C-S-Tab`. They are lines of the same list with numbers from the end of the panes' (`entry_id`), so the selection, the lit row and the mouse are the same code, and opening one presses its key.

- What an entry opened leads back to that entry when he closes it (`Core::back`, `Core::come_back`), and to the pane in front if it was opened from there. The owner: "i click eg projects, and then esc it goes to the first pane instead of where i was selecting on projects, it should be the latter". It is asked after every input and message, because most of what floats ends by itself. If it led somewhere, he stays there.
- **What is about all panes opens the overview from there:** the search (`/`, a digit, Enter on its row) and `m`, which moves a pane. A search among what waits is of no use, and he wanted one from anywhere.
- Only the list scrolls. The entries and two thin lines cost it 8 rows; in a window so low that it would have hardly any, all of it scrolls.
- `C-j` and `C-k` go from zone to zone.
- The count beside Automations is what `ph auto` calls overdue, failed runs too, so that the two never disagree.
- The sign before each is a character (`+ @ # = ?`, and `/` for the search), over which the shader draws its icon. Projects had the `/` before.


**Not built: the tabs in the sidebar only,** with the top row going to the panes. It needs a place for the logo and what moves beside the tabs, `Core::area` starting at row 0 while the sidebar is open, the shader's tab bar drawn down the side, and another way for the light to fly from tab to tab.

## The overview has every pane

`C-a w` (`Core::list`) opens it in a popup: every pane under its project or its tab, who waits first in each, with the end of the selected pane's screen beside the list, if there are 70 columns for the two. `Core::groups` puts the panes under headings, `list::group_lines` makes the lines, `Core::list_key` has the keys. The first in the round of `C-a n` is selected, so `C-a w` Enter is `C-a n` with a look before the jump. He is in the search at once: "when i press c-a w, itshould autmoatically be on the search, unlike the sidebar" (26 December 2026). The palette has the same rows of panes and the same filter (`src/rows.rs`, `agents.md`), and it is fzf. `docs/protocol.md` section 7 says what is in a row. Usage is not in it: the agent's own status line has that.

A number finds the tab that has it, first of all, and then what else has it somewhere, since no key goes to a tab past the ninth; a digit begins that search by itself. A project is found by its name and not by its path, which has words that all of his folders share.

- **Once an arrow has led from the search into the list, letters move in it and are not typed:** `j` and `k`, `l` into what is selected and `h` out of it, as in a tree of files. `/` or a click on the first row begins a search, `@` first for agents only; Escape ends it. `C-a /` begins one from anywhere (`Core::search_key`). The row is a stop for `k` and `j` too, and there every letter is typed, `j` and `k` as well: "that one is not editable with the selection so i cant just go there and start typing". The owner: "the type to search should be activated with / not just with any key, because shortcuts like lkjh would not activate it, so non intuitive".
- **`e` closes all headings but his own, and opens them all again** (`Core::fold_all`), from anywhere as `C-a e`, which opens the overview for it. He asked for "a fast expand / shrink (or toggle)", and of the ways to do it chose one toggle over a key for each. His own is that of what is selected, or of the pane in front.
- **A list that goes on says so:** its last row in view is `↓ 4 more below`, how many panes and headings are out of view, and its first the same for above (`list::mark_more`), in both groupings, and in the sidebar. `misc` is the last heading, and he: "misc is good, but i dont see it". It was under the edge of a list that looked whole. They are no stops, or `j` would need two presses for each row; it goes on through them, and a click goes on to what was out of view.

**Drawn by ph, and not fzf over `ph ls`.** He prefers fzf unless it cannot do it. It cannot do this: when its list is loaded again its cursor stays on the line number and not on the pane, so Enter could go to the wrong one just when somebody new begins to wait; every line can be selected and is hidden by the filter by itself, so the names of the tabs would have to be on each row. The palette, whose list does not change under him, stays fzf.

## The overview has the panes by project or by tab


- **A project** is the repository of the folder that a pane was started in, for a worktree the one it was made from (`index::repository`), or a folder without one that he has pinned (`Core::project_at`). It is worked out once, when the pane starts, and kept with the layout: `cd` changes the folder that the row says and nothing else. The owner: "I don't like that when you just change the folder of a specific shell it just moves across projects, that's weird". The projects are in the order of the layout, and one that waits does not move, but in its group a pane that waits rises to the top. If two that are listed have one name, the folder each is in stands beside it.
- **`misc`** is the last heading, for all that was started in no project: temporary work, an agent in the home folder, a stray shell. He: "a grouping with agents and chats that indeed do not belong to a project at all", and "let's call it Misc instead, and make it clear that it's temporary or such". So it says `temporary, loose` after its name, all of it or nothing where there is no room. A temporary pane says so on its row, and nothing in it is grouped further. It cannot be pinned.
- **A tab** is a heading in the order of the tab row, with its own panes under it and no other's.
- **Who opened a pane** is a dim mark on its row, `← factory`: an agent's name or, for a shell, its tab's. `parent` in `ph ls --json` says it too. No pane is moved in under another.
- **How many subagents an agent has** is a dim `+3` at the right of its row, before the time. It is there because the right is what a narrow sidebar never cuts: the name gives way. Not `3 agents`, since Claude Code reports its background commands in the same way, and a number is enough to see what goes on. They are no rows of their own: he asked for few things there. One that waits has the row's colour and its name before the question, as for the agent itself (`agents.md`). The palette's rows say it too.
- **A heading is open or closed.** Enter or a click changes it, in both groupings. Closed, it says how many panes it has and has the mark of the one that has waited longest, so that nothing that needs him is hidden, and it stands for the pane in front if that is under it. Which are closed is kept while ph runs and not over a restart. Searching finds panes under closed ones too, and then Enter is for a pane and never for a heading.
- **A pinned project** is at the top, in the order they were pinned, also with nothing open. Enter on one of those opens a shell in it in a new tab, which is what the Projects entry does. `p` pins and unpins the project of what is selected, and so does `*`, the sign of a pinned one; `ph set pin=DIR` and `unpin=DIR` do the same, and the pins are in `settings.json`. By tab there are no pins.
- **Tab flips it from anywhere in the list:** "I want to be able to toggle with tab on the side menu between project and tabs". What is selected and what is in front stay. The sidebar had a line for it too, which went with the lists.
- **Nothing of this is worked out for a picture.** The folder's repository is looked for when a pane starts. The rows themselves are made for each frame to be compared, as before.

Rejected, by the owner: a heading with three states, the third showing sessions of the project that are not open. They are in the finder. Also a third state of the switch for pinned ones only. Not built: domains, a level over projects, which do not exist in ph.

## The automations are a second list in the overview's popup

`C-a a` (`Core::toggle_view`, `src/core/views.rs`) shows them with their schedule, last outcome and next time, and beside the list what is known of the selected one, with the command of each key. Enter goes a level down, to its runs with the end of each one's log, and Escape up again. `List::what` says what the list has; the box, the split, scrolling, the filter and the lit row are the overview's, and a line of a view has a number made from its name (`id_of`) where the overview has a pane's. By its place an automation that comes or goes would move the selection to another under his finger.

- **Letters are keys here,** and `/` begins the filter, unlike in the overview: there is much to do with an automation and few of them to search.
- **The daemon uses its own data,** the same that `ph auto --json` gives, and a key goes through the same `Core::request_auto` as the command. It is read once after each change (`Autos::read`) and not at each frame, since the record of all runs is one file that only grows. A file that he changes himself is seen when the view opens.
- **Nothing to do is not a failure:** a grey ring and grey words, against a red cross and red words. Amber is what was due and did not happen, or waits for him. "Late" is what `ph auto` calls overdue, unless it is paused or a run makes up for it now.
- **A new one is typed in the quick prompt's box** with two lines more, when and name (`quick::automation`), which is what `ph auto add` and `ph auto edit NAME` do when nothing else is said. The box only makes words of `ph auto` from what is typed; what is wrong the daemon says. Afterwards the view is back, with that one selected. Of a change only what is new is sent, so what the box does not show stays.
- **The log opens in a popup of its own** in place of the view, with bat or less, as `ph view` does. There is one popup at a time, so `q` there leads to his panes and not back to the list.

Rejected: a trait or a type for "a view" (there are three, and a `match` on `What` is shorter), a program in a pane of its own (it would have to ask the daemon for everything and draw the logos again), and `ph auto --view` (it is `ph press C-a a`, as for the overview).

## The settings are a list too, and each row is a command


The selected row stands on cells and not on the shader's tile, also with the shader: the number for how wide that is has 6 bits (`fx::RowAt`), and this row is twice as wide. It does not glide then.


## Zoom is a field of the tab, and floats


A popup can open over it. The shader is told of one floating box, so then the zoomed pane is a pane that covers others to it, and is the floating one again when the popup goes.

Why: with a zoom that replaces the layout, as tmux's does, nothing on screen says where the rest went ("float is what we'd expect"). The pane that floats costs 8 columns and 4 rows of a window of 120 by 40.

## A plugin is a folder that is read when it is used

`~/.ph/plugins/NAME/plugin.conf` gives ph a command (`run`), a key that opens a program (`view`, `key`, `place`, `size`) and a program that `ph view` opens a kind of file with (`opens`). `src/plug.rs` is all that knows the file, and `docs/plugins.md` is the page for authors. Nothing is loaded, registered or kept, but for the feeds that run (below): the CLI reads the folder for a command, and the daemon for a key that is not ph's own, so a change counts at once and a broken plugin costs nothing until it is used. A plugin's program is an ordinary program in an ordinary pane, and talks to ph with the `ph` commands. No code of a plugin runs in the daemon.

- **ph's own commands and keys always win,** and of two plugins the first by name. Whoever gets no key is told by `ph plugins`, with what to do. The keys work only after the prefix, for the reason above. They are listed in `C-a ?`.
- **A plugin goes before ph's own way of opening a file,** so `opens = md` replaces `md-editor`. If its program is missing, `ph view` says so and does not fall back: a page that looks different one day would be the harder thing to understand. A plugin that asks for a kind of its own gets ph's own way: one that called `ph view --tab` on its file opened 103 tabs in 2.5 seconds.
- **A view in a tab, or beside or below a pane, is there once** (`Pane::plugin`), and its key goes to it; one in a popup is closed by its key, as ph's own are (`Core::float`). After a restart it runs again, as its `plugin.conf` says then, unlike other programs: it is meant to be there always, and it is known what to run. If that cannot be, it is a shell.
- **`--env` on `ph new` and `ph popup`** is for a program that needs a variable again after a restart, which the shell that started it cannot give a second time. The values are in the layout file, in plain text.

- **A feed is a program that stays connected** (`src/core/feed.rs`, `docs/protocol.md` section 13), so that a plugin can show something without being asked: an entry in the sidebar, words in the status line, rows. It is JSON by lines through `ph feed`, which any language can write, and hears what happens by comparing once in each round of the loop. The other way was each plugin asking `ph ls` every second.
- **A row is a pane whose program has not begun.** So whatever ph does with an agent's pane (the lists, `C-a n`, `wait`, notifications) holds for a row with no code of its own, and to open it is to let the program begin. It costs a waiting shell for each, at most 100. Nothing can answer from a row: ph would type into something it cannot see. The rows of a feed that is gone say `unknown`, since their last state may be wrong. When it is back, those that are not open go away and it says again what there is. Before, a row whose session had ended meanwhile said for good that its feed was gone.
- **ph starts a feed that has ended once more, a minute later,** and then never again by itself (`Core::feeds_again`). One that fell over at night is there in the morning, and a broken one cannot loop. The owner, 2026-12-26: "i dont see why not". Starting it again and again with longer pauses would need a rule for when it is well again. It ends with ph also when ph is killed, by a small shell beside it whose input only the daemon holds. Its entry then says `ended`, and `ph plugins` tells an agent all that a feed shows, which it cannot see.
- **A plugin's test is a program, run against a ph of its own** (`plug::test`). It uses the `ph` commands as a person would, so there is no second language of steps to learn; the other way was to ship the runner of our own workflows. That ph has a folder and a socket of its own, sends no notifications and starts from a copy of the plugin. A small shell beside it ends it and deletes the folder, also when the `ph` that tests is killed. It keeps the person's home folder, since most plugins need their tools from there, so it is no cage.
- **A feed is told who waits as the whole list** when it changes, and not what came and went: the list has an order, and rows of the Mac itself, that no event of a pane tells of.
- **A plugin from somebody else is what he said yes to, or it is off** (`src/added.rs`). `ph plugins add` fetches it with git, shows a page and takes it on `y`. The fingerprint of each file is looked at whenever the plugin is read, so there is no way to start it that forgets to ask, and no program that watches the folder. Hashing a few files costs less than a millisecond, and a plugin is at most 20 MB. One that he or his agent made has no fingerprints and is used as it is. The owner, 2026-12-27, on refusing one that has changed: yes.
- **What is fetched has no links, and git runs nothing of it:** no hooks, no submodules, no address that is a command. The simpler way was `git clone` into `plugins/`, but then the first look would come after ph had read it, and `git pull` would be an update that nobody saw.
- **The list is a folder in ph's repository, built into `ph`** (`plugin-list/`, `build.rs`): a file for each plugin with its commit, the fingerprints of its files and one sentence on what its programs do. `ph plugins check` does the part of a program, an agent reads the plugin and writes the sentence, and the owner says yes to each: without the day of that in the file, ph does not show it. The owner, 2026-12-27, on approving each: "yes". A list that is fetched would be newer than ph, but needs an address, a network and a rule for when it cannot be reached. A test is not asked for, and nothing is signed.
- **Removing keeps the data,** and also files that somebody changed in the folder: they have no other copy.

The reasoning is in the design record of plugins.
