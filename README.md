# φactory

φactory (phactory, said with the Greek letter), the phantom factory, is a terminal multiplexer built around agent sessions instead of shells, meant to replace tmux for someone who works with many coding agents at once. A background daemon, `ph`, owns every pane's program and keeps each pane's screen with Ghostty's emulator library, so closing the window loses nothing, and the layout and the agents come back after a crash or a reboot. Agents and people drive it through the same small set of commands.

It has tabs, splits and your tmux keys inside Ghostty, a mark for what each agent is doing, notifications when one needs you, one palette for panes, past sessions, files and commands, quick prompts in a popup, and a command for everything a key does. What it does, feature by feature, is in [`adrs/features.md`](adrs/features.md). macOS only, built for Ghostty and kept working in iTerm2.

## Install

You need Rust (rustup picks the stable toolchain from `rust-toolchain.toml`), `curl`, `shasum` and `unzip`, and `fzf` for the finder (0.57 is the one it was built with).

```sh
make setup      # fetch the pinned libghostty-vt into deps/, checksum verified, and the crates
make build      # target/release/ph
make install    # copy it to ~/.local/bin, if that folder exists and is on your PATH, and its app for notifications and its reader of Markdown to ~/.local/share/ph
make uninstall  # take those out again; "Taking ph out" says what comes before it
make upgrade    # after an upgrade: install, do again what ph setup did, and restart ph; your window stays, tabs and agents come back
```

To try a build without touching the ph you work in, `make dev-reinstall` and then `ph --dev`: a second Ghostty opens with your settings and that build in it, with its own shader, prompt, tabs and settings in `~/.ph-dev`. `ph --dev ls`, and any other command after `--dev`, asks that copy from where you are. After changing the build, `make dev-reinstall` again: an open window of the copy comes back with the new build, and `ph --dev` opens one if there is none.

Then see "Setting up".

After an upgrade, a daemon from the older build keeps running. `ph restart` puts the installed one in its place: your window stays, tabs, splits and folders come back and agents are resumed. `ph kill-server` stops it and forgets the layout.

## Setting up

Everything `ph` needs outside itself is set up by one command. It can ask, or take one word:

```sh
ph setup            # asks for each piece, and shows the exact file and lines before you say yes
ph setup standard   # no questions: a profile, from the table below
ph setup --again    # once more what you chose before: for after an upgrade
ph setup check      # how each piece stands, what it would change and what does it; changes nothing
```

| Profile | What it does |
|---|---|
| `minimal` | only files in ph's own folder: the shader and the prompt's colours. Nothing loads them until you add a line yourself, or go on to `standard` |
| `standard` | `minimal`, the line in your Ghostty config, the lines in your `.zshrc`, the keys for Neovim, and a few lines about ph in what your agents read |
| `full` | `standard`, the app for notifications, signed with your Apple Development identity if you have exactly one, notifications switched on, one line in a Claude Code hook of yours that shows notifications too, and Claude Code's trust |

What you answered, or the last profile you named, is kept as a few flags in `~/.ph/setup.conf`, which is yours to change. `ph setup --again` (or `ph setup mine`) does exactly that once more. A profile never takes the place of answers of your own. When something is missing that ph can see when you attach, the status line says so for 10 seconds.

A profile is only a name for flags. You can use those too, alone or after a profile (`ph setup full --ad-hoc`); the last one wins. A flag does its piece once: run again, it changes nothing.

| Flag | What it does | Where |
|---|---|---|
| `--shader` | writes ph's shader and a small file that loads it | `~/.ph/` |
| `--ghostty` | adds the line that loads that file, after your own shaders; does `--shader` too | your Ghostty config, the last one that Ghostty reads |
| `--prompt` | writes the colours for a powerlevel10k prompt | `~/.ph/prompt.zsh` |
| `--zshrc` | adds the line that loads those colours, after powerlevel10k, which sets its own; adds `cdp`, which goes to a project you pick; and keeps a shell in a pane from attaching to tmux, if your `.zshrc` does that. Does `--prompt` too. One of the three: `--zshrc-prompt`, `--zshrc-cdp`, `--zshrc-tmux` | your `.zshrc` |
| `--neovim` | lets `C-h/j/k/l` leave Neovim at its edge, unless your config does already | `after/plugin/ph.lua` in your Neovim config, a file of its own |
| `--agents` | tells Claude Code, Codex and Copilot CLI, whichever you have, that they are in ph when they are, and how to learn its commands | a marked paragraph at the end of `~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md` and `~/.copilot/copilot-instructions.md` |
| `--notify` | installs the app that shows notifications and has macOS ask you about it. `--sign` signs it with your Apple Development identity, `--ad-hoc` does not, and without either it asks. `--notifications` switches notifications on | `~/.ph/φactory.app` |
| `--hook` | if a Claude Code hook of yours shows notifications too: `--hook=line` keeps it quiet in ph, `--hook=skip` has ph leave Claude's questions and ends to it. Without a choice it asks | your hook's script, or only ph's own setting |
| `--trust` | starts `claude` once in `~/.ph`, where you say that you trust the folder, so that a quick prompt does not ask each time | Claude Code's own record |
| `--all` | all of these; it signs nothing and switches nothing on unless you say so | |

Your own files are only changed by a word or flag that says so or by your yes, and the first time a file of yours is changed, a copy of it as it was is put beside it (`~/.zshrc.before-ph`). Every line goes under a comment that names `ph setup`, a link stays a link (the real path is printed), and your own spelling of a line counts, also in a file that your `.zshrc` sources. In a `.zshrc` with sections, ph's lines are in one section of their own whose header looks like the others. They always come before a last line that starts tmux, or a last section called "Wrap Up". A new `.zshrc` is first tried in a shell of its own and not written if zsh does not get to its end. The line that attaches to tmux is only changed if ph knows its form; else you are shown the line. A `cdp` of your own is only replaced when you say yes to the question, never by a flag.

`ph setup --undo` takes everything out again and leaves your files as they were, byte for byte; `ph setup --undo zshrc neovim` only those. The copies go too, except beside a file that you have changed yourself since. What Claude Code trusts is its own to forget.

**Taking ph out.** In this order, since the first two need `ph`:

```sh
ph setup --undo     # your files as they were, and what ph setup wrote is gone
ph kill-server      # ends every pane
make uninstall      # in this repository: ph, its app and its reader of Markdown
rm -rf ~/.ph        # your settings, logs and temporary work; look at ~/.ph/kept and ~/.ph/tmp first
```

## First run

Run `ph` in a Ghostty window (not inside tmux, which eats shift-enter). It starts the daemon in the background if none is running and attaches; `ph attach` does the same. The top row is the tab bar, with the name at its left end, or only its φ where the tabs need the room (with the shader, the strings that swing at its right end are livelier while agents work and warmer while one waits for you), and every pane has its own box; the one in front is lit in the colours of the theme. The bottom row counts, on its right, how many agents are blocked, failed, or done and not looked at yet (`▲ 1 blocked`). When nobody waits it is empty. If it says in red that a program of a closed pane does not end, macOS is stuck with it: save your work and restart before you open more, because new terminals may hang, in ph and elsewhere. `C-a N` goes to the one that has waited longest. A tab is named after the folder it was opened in and keeps that name until you change it with `C-a ,`.

A pane running an agent shows a face, the logo of its tool and a word for what the agent says it is doing. The logo has the colour of the state. A known agent (Claude Code, Codex or Copilot) that has not said anything yet is unknown. A shell, an editor or anything else shows none of that. Each tab shows the logo of every agent in it, each in the colour of its own state; of more than 6, those that need you least are a number (`+2`). A tab you are not on has its name in amber, red or green too while an agent in it is blocked, failed or done and not looked at, the most urgent of them first. The tab in front stands out of the line and has a bright name instead; its logos say the rest.

| State | On the tab | On the pane's title | The pane's line, with the shader |
|---|---|---|---|
| working | its logo in blue; with the shader a light runs over it, without it gets darker and lighter | `(•ᴗ•)`, the logo, `working`, blue | a light with a white head runs round it, once in 5 s; on the pane in front too, over its own colours |
| blocked: it asks you something | amber, and the tab's name too | `(°□°)`, `blocked` and what it asks | amber, breathing for 6 s and then steady |
| done, and you have not looked yet | green, and the tab's name too | `(^ᴗ^)`, `done` | green; the light runs round it once |
| error | red, and the tab's name too | `(×_×)`, `error` | red, after two hard blinks |
| idle | grey | `(-ᴗ-)`, `idle` | the plain line, dimmed |
| unknown: an agent that has not said | violet | `(•_•)?`, `unknown` | the plain line, dimmed |
| no agent | nothing | only the program and the folder | the plain line, dimmed |

Without the shader the line of a pane has the same colours and stands still, and only the logo of a working agent changes. The pane in front always has its line in the turning colours, bright, and a pane that has nothing to say has the same line dimmed: in front the title and the tab say the state.

**The logos.** ph draws plain marks of its own: a diamond for Claude Code, a square in a square for Codex, two chevrons for Copilot. To have the official ones, put `claude.pam`, `codex.pam` and `copilot.pam` in `~/.ph/logos/` and attach again; `ph setup --check` says which are there. ImageMagick makes one from a PNG with a clear ground: `magick logo.png ~/.ph/logos/claude.pam`. They belong to their companies, so ph does not come with them and does not fetch them. Pictures need Ghostty. In iTerm2 and tmux a character has the colour: `✻` Claude Code, `⬢` Codex, `∞` Copilot. Without UTF-8 there is no character for a tool, and a sign says the state: working `*`, blocked `!`, done `+`, idle `o`, error `x`, unknown `?`.

## Keys

Your tmux keys, with `C-a` as the prefix. `ph keys prefix=C-b` makes it another one, or Enter on `prefix` in the settings (`C-a S`) and then the key: ctrl and a letter, but for `h i j k l m`, which are ph's own, Tab or Enter. All that names it in ph then says the new one.

| Keys | What they do |
|---|---|
| `C-a s`, `C-a i` | split right, split below, in the folder the pane's program is in now |
| `C-a c` | a new tab there |
| `C-a x` | close the pane, or in the sidebar the one selected there. A temporary one is discarded, and can be brought back for a day |
| `C-a d` | detach; everything keeps running |
| `C-a` and an arrow or `h/j/k/l` | resize; press again quickly to repeat |
| `C-a n`, `C-a 1`..`9` | next or numbered tab |
| `C-a ,` | rename the tab. Its name is shown dimmed: type a new one over it, or press Tab to edit it. Enter accepts (with nothing typed the name stays), Escape cancels, `C-u` and Enter goes back to its first pane's folder |
| `C-a N` | the next pane waiting for you (blocked, failed, or done and not looked at), longest waiting first; press again to go round them all |
| `C-a w` | the overview: every tab and pane, who waits first (below) |
| `C-a a` | your automations: when each runs, how it went, its runs and their logs ([Automations](#automations)) |
| `C-a p` | your projects: pick one, for a new tab in it |
| `C-a S` | the settings: each with its value and what it does, to change on the spot ([The look](#the-look)) |
| `C-a m` | the sidebar: the same list, always in view. Opens it and goes to it; from inside, closes it |
| `m` in that list | move the selected pane to another tab, so for the one you are in it is `C-a m`, then `m`: the list shows the tabs, you pick one with `j` and `k`, its number or the mouse, and Enter moves it. Escape leaves it where it is |
| `C-a /` | search the panes: in the sidebar if it is open, else in the overview |
| `C-a e` | close all headings of the sidebar but the one you are in, and again open them all; with the keys in the list `e` alone |
| `C-a f` | the palette: panes, sessions, files and commands (below), in a popup. Again, or Escape, closes it |
| `C-a ?` | every key and what it does: type to search, Enter presses the one you picked |
| `C-a Space` | the quick prompt: a box to type a prompt in for a throwaway agent, or with Tab a command for a shell, which then runs in the popup (below) |
| `C-a K` | move the temporary session you are in to a folder you pick (`C-o` while it is in the popup) |
| `C-a C-a` | a literal `C-a` |
| `C-a [` | copy mode (below) |
| `C-a PageUp` | copy mode, a page up |
| `C-a !` | move the pane to a tab of its own |
| `C-a }`, `C-a {` | the pane changes places with the next pane, or the one before |
| `C-a =` | rearrange the tab's panes: columns, rows, the one you are in large at the left, or on top, tiled, and then as you had them. `ph layout 2 tiled` goes to one at once |
| `C-a z` | zoom: the pane floats over the tab at nearly its full size, and back. A click beside it ends it too |
| `C-h/j/k/l` | move between panes, wrapping at the edge, through the sidebar if it is open; Neovim splits first, see below |
| `C-\` | back to the pane you moved from, within the same tab. A new split does not count as a move, and after a change of tab it does nothing |
| `M-1`..`M-9` | pick a tab |
| `C-a g`, `M-0`, a click on the φ | the lead, one session that is always a key away: opens it or goes to it, and from it back to where you were. `ph lead cmd=COMMAND` says once what opens it: a command that runs `ph new -n lead ...`. It has no number and no place in the tab row; the φ is white while it is open and has the colour of its state when it waits for you |
| ctrl+tab, ctrl+shift+tab | the next and the previous tab, round at the ends |

Nothing else works without `C-a`, so every other key is your program's. Ghostty has ctrl+tab and ctrl+shift+tab for tabs of its own; `ph setup --shader` gives them to ph, in every window of that Ghostty, and cmd+shift+] and cmd+shift+[ stay for Ghostty's. A terminal without kitty keys can't tell ctrl+tab from Tab, and there it is Tab. For a program that wants ctrl+tab itself: `ph send PANE --key C-Tab`.

Click a pane to focus it, click a tab to switch. Drag the border between two panes to resize them.

## Who is waiting

`C-a w` opens the overview over what you are doing: every pane under its project or its tab, and for each what runs in it, its state, since when, and what it asks. Those that wait for you come first in their group. Beside the list is the end of the selected pane's screen. The one that has waited longest is selected, so Enter goes straight to it. `j` and `k` or the arrows move, `l` goes into what is selected and `h` out of it, `/` searches, from anywhere `C-a /`, and Escape closes it. The row of the search can be selected as well, and then whatever you type goes into it. A number is a search for that tab, which is how you get to one past the ninth: `C-a w 1 2` and Enter.

`C-a m` keeps the same list in view, with the same keys, in a sidebar at the left. Escape leads back to the pane you were in and leaves it open. Over the list are three fixed entries, New (the quick prompt), Automations and Projects (a project in a new tab), and under it a switch, Settings and Keys. They are rows like the others: `k` and `j` get there, `C-k` and `C-j` jump between top, list and bottom, Enter or a click opens one, and so does searching for how it begins, as in `/se` and Enter. What it opened leads back to it when you close it. After `C-a` the icon of each is the key that does the same, and all that can be pressed shines until you press it. Beside Automations is how many are late and how many run now. `C-h` and `C-l` go round through it as if it were one more pane at the left: `C-h` from the leftmost pane or `C-l` from the rightmost goes into it, `C-l` there goes on to the leftmost pane and `C-h` to the rightmost. `C-a m` from anywhere goes into it too, and `C-a m` from inside closes it, so the panes get the room back. Drag its edge to make it wider or narrower, or press `C-a` and an arrow (or `h`, `l`) in it, as for a pane; `ph look width=40` does the same. It stays in a narrow window too, where the panes have at least half.

The sidebar has the panes by project, whichever tab they are in. A project is a repository with its worktrees. A shell belongs to the one it was opened in, also after a `cd`, and an agent to the one it was started in, also if you start it by hand; when it quits the pane is with its shell's project again. What was started in none, temporary work too, is under `misc` at the end. Enter or a click on the switch, `~ projects`, or Tab from anywhere in the sidebar, changes to `~ tabs`, where each tab has its own panes under it. Enter or a click on a heading closes it to one line with the number of its panes and the mark of one that waits, and again opens it. `p` pins the project of what is selected: it stays at the top, also with nothing open in it, and then Enter opens a shell there. A `← factory` after a pane's name says that factory's command opened it.

## Popups

`ph popup` opens your shell in a pane that floats over the tab, and `ph popup make test` runs a command in it. The panes under it are dimmed and keep their size, and nothing in them notices. It has the keys while it is open. It goes when its program ends, with Escape, with `C-a x`, or when you click outside of it, and you are where you were. Escape reaches a program that fills the popup itself, such as an editor or fzf, or that is an agent; close those with `C-a x`. A key that takes you somewhere else, like `C-a c` or `M-2`, closes the popup on the way. There is one at a time, and it does not come back after a restart.

```sh
ph popup --size 60x40 --title "scratch" -c ~/notes   # 60% of the width, 40% of the height, in the middle
ph popup --at 100x0 htop                             # in the top right corner
```

## Reading a file

```sh
ph view notes.md                  # Markdown as a page with real type, in a popup
ph view notes.md --split          # beside this pane (--tab: in a tab), --line 40 starts there
ph view src/main.rs               # code, with bat or less
ph view --diff HEAD               # what has changed; a file after it for only that one
ph view --print notes.md          # printed here, as cat would; also from a pipe
ph view notes.md --json           # the pane, and the file that your notes will be in
```

In a page `Space` and `b` go a page on and back, `d` and `u` half of one, `g` and `G` to the ends, `]` and `[` to the next and previous heading. `/` searches, and `n` and `N` go on from there. A click follows a link, and `Backspace` goes back. What you drag over is copied; two clicks take a word, three a line. `q` closes it.

`c` leaves a note on what you clicked or selected, in any page. `Enter` keeps it, `alt+Enter` begins a new line, and it is edited like any text: `alt+Backspace` or `ctrl+w` takes a word, `alt+Left` and `alt+Right` go by words, `Home` and `End` to the ends. (`ctrl+a` is the prefix of ph, so press it twice.) `Escape` leaves the note, and `c` in the same place has its text again. When you close the page the notes are in a file of their own in `~/.ph/notes`, each with its line, and if you left none it says `no notes`. `ph view` prints which file that will be. It is not there before you close the page, so an agent that you asked to open something for you to review knows from it that you are done. ph deletes these files after 30 days. Code and diffs take no notes.

A printed page scrolls away with the rest and comes back when you scroll. A long one ends after 240 rows and says how many are left; `--all` prints them. Copying from it gives its text, by whole rows. In a pane that becomes narrower than the page you see that text, until there is room again.

Pages need Ghostty. Elsewhere you get the Markdown as it is written. HTML and pictures open outside of ph.

## Temporary work

`C-a Space` opens a box over what you are doing. Type a prompt and press Enter: the agent starts right there, in the popup, in a new empty folder. Under the prompt the box says which agent it goes to and in which folder. Tab makes it a quick shell instead: Enter runs what you typed as a command, in the folder of the pane you came from, and the shell stays open. With nothing typed Enter only opens the shell.

| Key in the box | What it does |
|---|---|
| Enter | start |
| Tab | a shell, or an agent again. What you typed stays. The box always opens on an agent |
| `C-t` | the next agent: Claude Code, Codex, Copilot, as far as they are installed. The box always opens on Claude Code |
| `C-o` | drops down the folders: a temporary one first, then the folder you came from, then those of your open sessions, then all projects. Type to search. What you pick counts for an agent and for a shell |
| shift-enter | a new line. Pasting, the arrows, `M-b`, `M-f`, `C-w`, `C-u`, `C-k` and `C-e` work as in a shell |
| Escape | leave; nothing is left behind |

The agent is started by typing its name into your shell, so your `claude` function and its profile apply. ph asks for no profile.

While the agent or the shell runs in the popup, the keys that make a split or a tab take it out, and it is a pane like any other from then on:

| Key | What it does |
|---|---|
| `C-a s`, `C-a i` | it goes to the right of the pane you came from, or below it |
| `C-a c`, `C-a !` | it goes to a tab of its own |
| `C-o` | move it, with its files, to a folder you pick from the same list, if it is temporary. In a pane this is `C-a K` |
| `C-a x`, or a click outside | close it |
| Escape | close a shell, and with it what still runs there, unless that has a use for Escape itself, as an editor has. In an agent it is the agent's |

A quick shell is not temporary unless you pick the temporary folder: closing it ends the shell and keeps nothing.

A temporary session says `temporary` on its border, and `ph ls`, `ph find` and the finder say so too (type `temporary` in the finder to see only those). It comes back after a restart like any agent, but not in the popup.

**Close it and it is gone from every list.** Its folder and the agent's own record of the conversation go to `~/.ph/held` and are deleted for good after 24 hours. Until then `ph tmp restore` brings back the last one, resumed in a new tab, and `ph tmp restore <name>` another; `ph tmp list` shows them. What you start in a real folder is not temporary: closing it ends the agent, and `ph find` finds the conversation as usual.

**Keep a good one** by moving it: `C-o` or `C-a K`, or `ph keep p5 --name lamp`. The first line of the list is `~/.ph/kept`, for work that belongs to no project; `ph keep p5 --name lamp --to ~/code` moves it to `~/code/lamp`. You can do that while the agent works. A link stays at the old place, so it goes on. Claude Code may then ask once before it writes in the new place; `/cd` with the new folder, typed in it, settles that, and so does closing and opening it again.

If the daemon was stopped with `ph kill-server`, the folders of what was open are left behind. `ph tmp list` shows them, `ph keep <session>` still keeps one, and `ph tmp clean` discards those older than a week (`--older-than 1d`).

**Claude Code asks whether you trust a folder** the first time it runs in one, and a temporary folder is always new. `ph setup --trust` settles that once for every folder below `~/.ph`.

## Automations

ph can start an agent by itself, at set times:

```sh
ph auto add deps-check --when "weekly sat 09:00" -c ~/Programming/shop "Run the weekly dependency check skill"
# deps-check: every Saturday at 09:00, next 2026-12-26 09:00
```

Or ask any agent in ph for it: "scan the jobs every Saturday at 9". The time is `hourly`, `daily 07:00`, `weekly sat 09:00` or five fields of cron. `--agent codex` takes another agent, `--model claude-opus-5-6` a model by its whole id, `--timeout 2h` ends a run that takes longer, and `--cmd "make report"` runs a command in place of an agent.

A run is a pane in the tab `auto`, with the automation's name. It takes neither your keys nor your screen. ph gives it no permissions and takes none away: if the agent asks something, it waits in its pane, and you are told as of any agent. The pane stays until the next run.

```sh
ph auto                    # each one: when, how the last run went, the next, whether it is overdue
ph auto log deps-check     # its runs; with the id of one, what was on its screen
ph auto run deps-check     # now
ph auto pause deps-check   # and ph auto resume deps-check
ph auto edit deps-check --when "daily 07:00"
ph auto rm deps-check
```

**ph has to run,** but the Mac may sleep. What was due meanwhile runs once when it is awake again, however often it was missed. While a run goes on the Mac does not go to sleep by itself; closing the lid still does it. A run that a restart of ph cuts off is started again once, in the same conversation.

**How a run went** is what it writes to `$PH_RUN_DIR/outcome`: first `ok`, `nothing-to-do`, `failed` or `blocked-on-owner`, then what you like, such as the path of a report and numbers as JSON. Tell the agent so in the prompt or in the skill it runs. Without that file a run is `ok` when the agent has finished its turn, or its command ended with 0. `--skip-if "test ! -s queue.txt"` looks first if there is anything to do, and starts no agent if that command succeeds.

**`C-a a`** shows them all in a popup, with what is known of the selected one beside the list. `r` runs it now, `p` pauses it or goes on, `d` removes it after a `y`, and `/` filters. `n` makes a new one in the box of the quick prompt, with a line for when and one for its name (Tab goes to the next line, and what ph makes of the time is said beside it), and `e` opens the same box to change one. `ph auto add` and `ph auto edit NAME` alone do that too. Enter shows its runs, and Enter there goes to the pane of a run that goes on, or opens the log of one that is over. `o` goes on in the session of its agent. Escape leads back. A run that found nothing to do has a grey ring, one that failed a red cross, and amber is what was due and did not happen, or needs you.

**In a repository** an automation is a file beside the skill it runs, and `ph auto add skills/scan.conf` takes it from there. ph reads it at each run, so a commit changes it:

```
when = weekly sat 09:00
folder = ..
model = claude-opus-5-6
prompt = Run the weekly dependency check skill.
    Write the report to reports/.
```

Everything is in `~/.ph/auto/`: a file for each automation, a line for each run in `runs.jsonl`, and a folder for each run in `runs/`, which nothing deletes yet.

## The palette

`C-a f` opens one box for everything. What you type first says what it lists:

| Type | You get |
|---|---|
| words | your panes, those that wait for you first, and then every session of Claude Code and Codex on this machine that you typed in, the latest first. It searches in all your prompts, the titles and the project names |
| `@` | the same, agents only. `@project=shop` leaves those in a folder with `shop` in its path, `@harness=codex` (or `tool=`) those of one agent, and both go with words: `@harness=claude basket` |
| `/` | the files under the folder of the pane you came from (what git would take). Enter opens one in your editor, `C-o` types its name into the pane you came from |
| `>` | commands on the pane you came from, each with its key |
| `?` | all keys, as `C-a ?` |

A line begins with the name: what you called the agent with its `/rename`, else its tab, else its folder. The logo before it says which agent it is and, by its colour, how it is (grey for a past session), and where it runs comes after. On the right (below, in a narrow window) you see the pane's screen, what a session was about, or the file. The overview and the sidebar show the same rows, and after `/` you search in them the same way.

| Key | What it does |
|---|---|
| Enter | go to a pane; open anything else in a new tab |
| `C-s`, `C-i` | open it to the right of the pane you came from, or below it (the letters of `C-a s` and `C-a i`) |
| `C-o` | open it here, in the shell of the pane you came from |
| `C-t` | projects, and back |
| `C-r` | only what is in the project you came from, and back |
| `C-e` | also what agents and scripts ran by themselves (`claude -p`, `codex exec`, subagents), and back |
| Escape | close it; you are where you were |

Opening a session resumes it in a shell in its folder, with the command that a restart would type (`resume.conf`, below). One that runs in a pane is shown there instead. One that is open in a terminal outside ph is not resumed, because two agents on one transcript lose what the other writes. If ph has seen the session run, it knows which of your rules fits. If not, it takes your first `*` rule, or, for a session in an agent folder of its own, the rule that names that folder.

The projects are the repositories that your sessions and panes were in, and other folders where you talked to an agent. A worktree counts as its repository. There is no list to keep.

**`ph project`** picks a project in any shell and prints its folder. To go there with one word, `ph setup --zshrc` adds a function `cdp` to your `.zshrc`:

```sh
unalias cdp 2>/dev/null; function cdp { local d; d=$(ph project) && cd "$d"; }
```

If you write one yourself under a name that is an alias already, say `function name`, as here: `name()` is then a syntax error, and zsh reads no further.

The first line is the folder that most of your projects are in, `~/Programming` for example, and it is there before the rest of the list, so Enter twice goes there. ph works out which one that is, there is nothing to set.

In it, Enter goes there, and `C-t`, `C-s` and `C-i` open the project in a new tab, to the right or below instead.

The index behind all this is in `~/.ph/index/`. It holds your prompts, so only you can read it, and it stays on this machine. You can delete it at any time; the next search makes it again, in about 5 seconds for 7,000 sessions.

## The look

In iTerm2, in tmux and in a plain Ghostty window ph draws itself with cells. In Ghostty it can do much more with a shader: thin glowing lines, colours that turn, light that flies to the pane you go to. To turn it on:

```sh
ph setup --ghostty
```

Then reload the config (cmd+shift+,), open a new window and run `ph` in it. `ph look` says at its end who draws now. After an upgrade you do nothing: when `ph` starts in a window that has the older shader, it has Ghostty read its config again (Ghostty 1.2 or later). If that cannot be, the window is drawn in plain cells and ph says what to do.

**Your prompt in the same colours.** `ph setup --zshrc` loads colours for a powerlevel10k prompt: your segments, in neon that turns and glows in the pane you are in and is dim and still in the others.

Outside a ph pane it does nothing. A clean git branch is neon, one with changes amber, with only new files pink, and an error stays red. In iTerm2, tmux or a Ghostty without the shader the neon is a flat purple. New shells have it; `exec zsh` in an old one.

**Neon for any program.** Text or a ground in exactly `rgb(184, 44, 255)`, or for a dark ground `rgb(55, 13, 77)`, gets the same colours and light in a pane:

```sh
printf '\e[38;2;184;44;255mhello\e[0m\n'
```

**With shaders of your own.** Ghostty runs them in the order it reads them, and it reads a `config-file` after everything else, so ours comes last and draws its lines and tabs over theirs. In the panes yours show as before. Ours needs no animation loop, but if yours do, leave `custom-shader-animation` on; Ghostty then draws all the time, as it does now. Without shaders of your own, `ph setup` writes `custom-shader-animation = false` into its own file, so the window is drawn only when something changes. It leaves that out if your config has a shader, or says anything about `custom-shader-animation` itself; after changing either, run `ph setup --shader` again.

**What you can set.** `ph look` lists it, and `ph look glow=high colours=always` changes it at once in every window. It is kept in `~/.ph/settings.json`, over restarts and `ph kill-server`.

| Setting | Choices |
|---|---|
| `shader` | `on`, `off`: back to cells while everything runs |
| `glow` | `off`, `low`, `medium`, `high` |
| `colours` | when every light rests. `auto`: a minute after your last key, click or move, and on battery 5 s after it; the battery at the right end of the bottom row says which it is now: a bolt over it on mains power, a light in it on battery, which wanes to a moon when the lights rest. `active`: 5 s after, always. `always`: never. `off`: the colours stand still, and the rest is as with `auto` |
| `lights` | how often a second what always moves is drawn, the colours and the light of an agent at work: `20-slow`, where that light also goes a third as fast, `30` or `60` |
| `theme` | `purple` (neon), `three` (blue, pink, purple), `ice` |
| `motion` | `on`, `off`: nothing moves at all |
| `pad` | how much space there is between things. `0`, the default: none. `1`: an empty row under each pane's title, and an empty column inside its left and right line. `2`: an empty row above each pane's bottom line too. The programs get the smaller size. A pane under 20 columns or 8 rows keeps its size |
| `sidebar` | `off`, `on`: the overview always in view (`C-a m`) |
| `width` | the columns of the sidebar, 20 to 64 and at most half of the window; 34 at first |
| `group` | `projects`, `tabs`: what the sidebar's panes are under |
| `icons` | `on`: the sidebar's signs and the numbers of the tabs are icons, and a folder stands before every heading, in Ghostty with the shader. `off`: characters |
| `pin=DIR`, `unpin=DIR` | the project that DIR is in stays at the top of the sidebar, or no more |
| `cursor` | `sparks`: a smear behind the cursor as it moves, and sparks as you type and from an icon you press. `plain`: neither |
| `flow` | `on`: waves at the right end of the tab bar. `off`: nothing there |

Inside tmux there is no shader, because tmux does not let its numbers through. If ph is killed with `kill -9`, the window's colours 16 to 255 stay changed until the next `ph` or `ph look` in it. `printf '\e]104\e\\'` puts them back by hand.

## Commands

The other commands talk to the same daemon and are meant for agents as much as for you. `ph help` lists them, and what returns facts prints JSON with `--json`. `ph COMMAND --help` tells of one:

```sh
ph ls                             # the session: its tabs, and the panes in each
ph ls --json                      # a flat list for agents: tabs and panes: program, folder, state, message, session
ph new -c ~/proj claude           # a new tab in ~/proj running claude; prints the pane name
ph new --right p3                 # a shell right of p3 (--below; without a pane, beside this one)
ph new --no-focus make test       # from a script outside ph: you stay where you are
ph popup make test                # in a pane that floats over the tab, until it is closed
ph send p3 "run the tests" --enter
ph send p3 --key C-c              # press a key; --key again for more
ph wait p3 --timeout 600          # until it is done, blocked or failed; --state for others
ph wait p3 p4                     # the first of them; --all for every one
ph wait p3 --text "__done__"      # until that text is on the pane's screen
ph read p3                        # what the pane shows (--history for scrollback)
ph focus p3                       # to the front; --tab 2, or --waiting for who waits longest
ph zoom p3                        # over its tab; --off back
ph resize p3 right 10             # move its line
ph move-pane p3                   # to a tab of its own; with a number, into that tab
ph swap-pane p3                   # it changes places with the next pane; --back with the one before
ph move-tab 3 1                   # tabs in another order
ph rename-tab 2 "api server"      # name tab 2; without a name, after its first pane's folder
ph close-tab 2                    # all its panes
ph press C-a w                    # any key of ph's
ph copied                         # what was copied last
ph find basket rounding           # sessions and projects with these words; --json for agents
ph find --live                    # what runs in panes now
ph show <id>                      # what that session was about
ph open <id> --right              # resume it (or --tab, --below, --here)
ph project                        # pick a project, print its folder
ph quick "why is it slow"         # a throwaway agent with this prompt, in a new tab
ph quick --right -c . --agent codex "count the tests"   # Codex, in this folder, beside this pane
ph quick --shell "make test"      # a command in your shell, here, which stays open
ph keep p5 --name lamp            # it stays: a name, and its folder in ~/.ph/kept
ph tmp list                       # what is temporary or held; ph tmp restore brings the last one back
ph auto add jobs --when "weekly sat 09:00" -c ~/code/jobs "Run the dependency check"   # an agent at set times (see Automations)
ph auto                           # what runs by itself: last, next, overdue; ph auto log jobs for its runs
ph look                           # how ph looks: what is set, and what there is to choose from
ph look glow=high pad=1           # change some of it at once; it is kept
ph notify                         # notifications: what is set (see Notifications)
ph waiting                        # who waits for you now, the newest first, and why
ph notify log                     # what was sent or would have been, and why the rest was not
ph setup                          # set up what ph needs outside itself (see Setting up)
ph setup --check                  # how that stands
ph close p3
ph attach                         # the same as ph: the whole window, where you left it
ph attach p3                      # that one pane alone, no chrome
ph move left                      # focus the pane to the left (for editors)
ph kill-server                    # stop everything and forget the layout
ph skill                          # the skill that teaches an agent all this
```

There is one session, the daemon's; `ph ls` shows it with its tabs and the panes in each. `*` is the pane in focus, a tab carries its most urgent state, and what a blocked agent asks stands under its pane:

```
session: 2 tabs, 3 panes (attached)
 1 shop                  blocked
   * p1     zsh          none     ~/code/shop
     p2     claude       blocked  ~/code/shop
            permission: edit main.go
 2 notes                 none
     p3     nvim         none     ~/notes
```

`ph new`'s own options come before the program; everything after it is the program's (`ph new -n build /bin/sh -c 'make; exec sh'`), and `--` ends them too. It runs a program, not a shell function, and with a small environment (`PATH`, your locale and little else), not that of the shell you typed it in. To start Claude Code with your profile function, open a pane and type `claude` in it as usual.

Agents may do all of this too: there are no permissions and no limits. `ph setup --agents` (a part of `standard` and `full`) adds a few lines to what Claude Code, Codex and Copilot CLI read at every start (`~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.copilot/copilot-instructions.md`): they are in ph when `PH_PANE` is set, and `ph skill` tells them how to use it. `ph setup --undo agents` takes the lines out. A pane that an agent opened is listed under the agent's in the sidebar and the overview. The same text is a skill folder in `skills/ph/`, if you want it as one.

## Notifications when an agent needs you

ph can show a macOS notification when an agent waits for you, failed, or finished, however short it worked. It makes no difference whether you are in another app or in ph. Only what is in the tab in front of you is not announced, since you see it. It starts by only writing down what it would send, so that you can see a week of it first:

```sh
ph notify log            # the last 7 days: what would have been sent, and why the rest was not
ph notify wait=30        # a question may wait half a minute first; ph notify lists what else there is
```

```
2026-12-22  2 would have been sent: 1 blocked, 0 failed, 1 finished
  10:14  shop · claude: asks for permission: edit main.go
  11:52  api · codex: finished after 14 min
  not sent: 6 blocked, answered in time; 2 done, went on by itself
```

To have them for real, once:

```sh
ph setup --notify --notifications    # or as a part of ph setup, or of ph setup full
ph notify test                 # one notification; click it from another app
```

It installs φactory.app, the small app that shows them, in `~/.ph/`. `make install` puts it beside `ph`, so you do not need the repository; in the repository `ph setup` builds it if it is missing. Three things on the screen need you:

- **Signing.** If your keychain has exactly one Apple Development identity, ph says its name and asks whether to sign the app with it. macOS may then show a window: "codesign wants to sign using key ... in your keychain". Type your Mac's password and click Always Allow. Without an identity, or with `ph setup --notify --ad-hoc`, which does not look in your keychain at all, the app is signed ad hoc, which means by nobody. That is fine on the Mac it was built on, but software that guards a company's Mac may stop it.
- **Permission.** macOS asks at the top right of the screen whether φactory may send notifications. Rest the pointer on the question and click Allow (it may be under Options). Do not close it with the x: that counts as a no. If it happened, switch it on in System Settings, Notifications, φactory, and run the command again. There you can also have the notifications stay until you close them.
- **The first click.** macOS asks once more, whether φactory may control Ghostty. That is how the right window comes to the front.

**What it adds to Claude Code.** Claude Code says that it is working for as long as anything runs behind it, also when it has replied and waits for you. So `ph setup --notify` adds four hooks to `~/.claude/settings.json` that tell ph when a turn begins and ends, which subagent waits for a permission, and that a prompt waits which Claude Code's report leaves out. They do nothing outside ph, and `ph setup --undo notify` takes them out. You get one alert for what you asked, when nothing runs behind it any more; a first reply before that is only in the log.

**If a Claude Code hook of yours shows notifications too,** you get two for one event in ph. `ph setup --hook` finds it and offers two ways out: a line near the top of your script that keeps it quiet in ph's panes, or `ph notify hook=skip`. It refuses the line while ph's own notifications are off, because then nothing would tell you.

A notification has φ as its icon, the tab and the agent as its title (and the folder, if the tab has two of that agent), its state under it as a face, a mark and a word (`(°□°) ▲ blocked`), and what the agent wants. A question has a button, "Go to it", which does what a click does. macOS draws the rest itself: a notification cannot have ph's colours, fonts or glow. You cannot answer an agent from a notification. It shows only a part of the question, which may have changed since.

| Setting | What it does |
|---|---|
| `mode` | `log`: only write down. `on`: send. `off`: neither |
| `sound` | `none`, `blocked`, `all` |
| `hook` | `skip`: if a hook of your own announces when Claude Code waits or has finished, leave those to it. `send`: ph announces them as well |
| `wait` | seconds a blocked agent waits for you first (6) |

A click brings the Ghostty window with ph to the front, with the pane in it. With two of them it is the one you were in last. The first time, macOS asks whether φactory may control Ghostty: click Allow. If you do not, Ghostty comes forward with its windows as they are, and `ph notify` says so; you can change it in System Settings, Privacy & Security, Automation. A notification goes away by itself, after 5 seconds at the least, when you come to the pane, type in it, or the agent starts new work. When many agents want you within a minute, the first 3 have a notification each and the rest share one.

## What comes back after a crash or a reboot

The daemon saves the layout in `~/.ph/layout.json` as it changes. What you have set with `ph look` and `ph notify` is in `~/.ph/settings.json`, and stays when the layout is forgotten. When `ph` starts the daemon again it brings back:

- every tab, split, pane name, the focus and the window size;
- every pane as a shell (yours if the pane was a shell, else your default shell), in the folder it was last in; if that folder is gone, in your home folder with a note in the pane;
- in each pane where Claude Code, Codex or Copilot was running, that agent's own session, resumed by typing its resume command into the shell;
- the colours your terminal reported, so programs that ask get yours.

What does not come back: any other program that was running (an editor, a build, `less`, a server), scrollback, and an agent that had already exited. Agents started with `ph new ... --session-id X` come back as their own program with `--resume X`. `ph kill-server` forgets the layout on purpose. If `ph` cannot read the saved layout, it starts empty and keeps the old file beside it as `layout.json.unreadable-<time>`; `~/.ph/daemon.log` says so.

The daemon notices an agent session a second after its pane's output settles. For Claude Code it reads the session id from Claude's own `~/.claude/sessions/<pid>.json`. For Codex it uses the id in `codex resume <id>` if that is how it was started, else the newest session file in the agent's folder made after it started; two Codex sessions started in one folder at the same moment can be mixed up.

**Your own resume commands.** By default it types `claude --resume <id>` or `codex resume <id>`. If you start agents through a shell function or with a profile, write `~/.ph/resume.conf`, one rule per line: the agent, a match (`*`, or text that appears in the agent's command line), and the command, with `{id}` for the session id. The first matching rule wins:

```
# agent  match                command
claude   my-proxy.example     MY_PROFILE=work claude --resume {id}
claude   *                    MY_PROFILE=home claude --resume {id}
codex    *                    codex resume {id}
```

## Neovim

`C-h/j/k/l` and `C-\` go to Vim or Neovim when it is anywhere in the pane's foreground job, even when another program started it (a notes app, for example), so it moves between its own splits. To leave Neovim at its edge into the next pane, it needs to ask ph to move. vim-tmux-navigator only does that inside tmux. `ph setup --neovim` writes the lines that do (`shell/nvim.lua` in this repository) to `~/.config/nvim/after/plugin/ph.lua`, which is read after plugins, so they win over vim-tmux-navigator's own keys. If your config asks `ph` to move already, it changes nothing.

## Scrolling, copying and zoom

**Scrolling.** The wheel or a swipe over a pane scrolls that pane's history, at the speed of a plain Ghostty window (`mouse-scroll-multiplier` in Ghostty's config changes it). Over a program that asked for the mouse (Claude Code, Neovim, less) the wheel goes to the program instead, as before. It is not a mode: while a pane is scrolled back its border says how far (`30/2957 back · esc returns`) and new output does not move what you are reading. Scroll down to the bottom, or press Escape, and it is live again; the program does not get that Escape. Anything else you type goes to the program and brings the pane back to live too. Plain `PageUp` goes to the program, as in your tmux; `C-a PageUp` enters copy mode a page up. Each pane keeps about 50,000 rows of history at 118 columns (48 MiB; fewer rows when the pane is wider), and the history survives detaching.

**Copy mode**, for selecting with the keyboard. Only `C-a [` and `C-a PageUp` enter it: the border says `COPY` and that `q` leaves, and the cursor is copy mode's own. Your tmux vi keys work: `h j k l`, `w b e`, `0 ^ $`, `g G`, `H M L`, `C-u C-d C-b C-f`, `v` (or Space) to start a selection, `V` for whole lines, `/` and `?` to search (shown on the status line, matches highlighted), `n N`, `y` or Enter to copy and leave, `q` or Escape to leave. They were checked against tmux 3.4 itself. What you copy goes to the system clipboard through Ghostty (OSC 52), with the trailing newline stripped as your tmux binding does. Ghostty allows this by default; nothing to enable. It also works over ssh.

**The mouse.** In a pane whose program did not ask for the mouse, a drag selects inside that pane only and copies when you let go. That is all it does: a live pane stays live, a pane that was scrolled back stays where it is. A light runs through the text so you see what you got. A double click copies a word, a triple click a line. Drag past the top or bottom edge to select more than fits. In Claude Code, Neovim and other programs that take the mouse, the drag goes to the program; hold Shift to use Ghostty's own selection instead, which runs across pane borders. A program's selection looks like ph's if its background is `#32224d`: set that in the program's theme. `ph read <pane> --history` prints a pane's whole text if you want it elsewhere.

**Zoom.** `C-a z` lets the focused pane float over the tab at nearly its full size, and again puts it back. The tab shows a `Z` while zoomed. Moving to another pane (`C-h/j/k/l`, `C-a N`) or splitting unzooms, as in tmux. A zoomed tab stays zoomed after a restart.

## Going back to tmux

Nothing about tmux is changed. Close the Ghostty window or press `C-a d`, open a new window, and your shell attaches to tmux as before. The ph daemon keeps running in the background until `ph kill-server`.

## Not there yet

- Moving panes and tabs with keys (beyond `C-a !`), a key for an empty popup, usage across providers, and picking a word or URL out of a pane (like extrakto).
- An agent that looks when the palette finds nothing, and finding things beyond sessions.
- Reaching you when you are away from the desk.

## For developers

```sh
make test           # every workflow in tests/workflows that has not passed with this very build, one line each and a total
make test-all       # every workflow, whatever passed before
make helper         # φactory.app, which shows the notifications
make view           # ph-view, which draws the pages of ph view
make lint           # clippy with warnings as errors, the module graph in adrs/README.md, and the skill
make battery-quick  # a shortened robustness battery, a couple of minutes
make battery        # the full battery with the 10-minute soak
make bench          # speed against tmux: what the owner expects, and no regression (a minute)
make shader-check   # the Ghostty shader off screen: it compiles and never hides a pane
make run            # a daemon on ~/.ph-dev.sock; Ctrl-C stops it
```

`docs/plugins.md` says how to give ph a command, a key or a viewer of files with a plugin.

`make` lists every target. The architecture as it is now, with a map of the repository, is in `adrs/README.md`, one file per area; read it before changing the code. `docs/protocol.md` is what the daemon speaks and where it keeps things. `.github/adrs/001-agentic-multiplexer/` is the design record of how the decisions were reached.
