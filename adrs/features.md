# Features

What you can do with ph today, why it is there, how, and what proves it. The other files in `adrs/` say how it is built. A change that adds, removes or changes a feature updates this file in the same change.

**Keys.** `C-a s` means ctrl+a, then s. `C-` is ctrl, `M-` is alt. `C-a ?` lists every key in ph itself.

**Proof.** Names like `d02` are workflows in `tests/workflows/`. A workflow runs the real `ph`, with stand-ins for the terminal, the agents and the editor around it.

- "Real:" says what was also tried with real Ghostty, Claude Code, Codex, Copilot or Neovim.
- "Fakes only" means a real agent, editor or terminal matters here, and no try with one is recorded.
- `make shader-check` runs the Ghostty shader off screen and measures the picture. How it looks is still judged by eye.


## Start, leave and come back

| What you can do, and why | How | Proof |
|---|---|---|
| Start working with one command, with nothing to set up first. | `ph` | `d10`, `d01`. Real: Ghostty. |
| Get each agent back in its own conversation, or begun again if nothing was said in it yet. | automatic | `r01`, `r02`, `r04`, `r06`, `r07`, `w07`. Real: Claude Code and Copilot. Codex was resumed for real, but not again since a fix for its second restore. |
| Get a shell in the right folder where anything else ran. An editor or a build doesn't come back. | automatic | `r01`, `r02`, `r03` |
| Resume agents through your own profile or function. | `~/.ph/resume.conf` | `r03`. Fakes only. |
| Show one pane alone with no chrome, for the terminal's own tabs. It ends when the pane closes. | `ph attach <pane>` | `d15`, `d20`, `f4b`, `f4c` |
| Get your terminal back as it was, however the client ends. | automatic | `d11`, `l03` |
| Start afresh on purpose. Your settings and automations stay, and a run that was going on ends for good. | `ph kill-server` | `d17`, `v02`, `u09` |
| Read the chrome without UTF-8. A sign says each state there. | `PH_ASCII=1`, or a locale that isn't UTF-8 | `d06` |

## Tabs and panes

| What you can do, and why | How | Proof |
|---|---|---|
| Split to the right or below, in the folder you are in now. | `C-a s`, `C-a i` | `d02`, `d12`, `w02`, `k05`. Real: Ghostty. |
| Open a tab, in the folder you are in now. | `C-a c` | `d12` |
| Close a pane and give its space to its neighbour, even if the program won't quit. | `C-a x` | `w05`, `d12`, `f1c` |
| Leave a shell and have its pane go, whatever status the shell ends with. | `ctrl-d` or `exit` | `f1a`, `f1b`, `f1d` |
| See why a program you started by name failed. Its pane stays, marked with an error, and says how it ended. A clean exit closes it. | `ph new <program>` | `f1a`, `f1b`, `f1d` |
| Stop a program, and leave nothing running when you stop the server. | `ctrl-c`, `ph kill-server` | `f1e` |
| Resize a pane. | `C-a` and an arrow or `h/j/k/l`, which then repeats without `C-a`; drag the border; `ph resize` | `d12` (left only), `m02`, `j05`. Test terminal only. |
| Move a pane, with its program, to a tab of its own or into another tab. | `C-a !`, `ph move-pane <pane> [<tab>]` | `f2a`, `f2c`, `j05` |
| A pane changes places with the next pane of its tab, or the one before, going round at the ends, as in tmux. It keeps its program and the focus. | `C-a }`, `C-a {`, `ph swap-pane <pane> [--back]` | `f2d` |
| See which program is in front in each pane, on its border. | automatic | `d19` |
| Know which tab is in front from the window title, and hear a bell from any pane. | automatic | `d18` |
| Resize the window and have every pane and program follow, down to a tiny one. | resize it | `d05`, `w02`, `m03` |

## Move around

| What you can do, and why | How | Proof |
|---|---|---|
| Go back to the pane you were in, in the same tab. | `C-\` | `e01` |
| Put the panes of a tab in order again: columns, rows, one large, tiled, and back to how you had them. | `C-a =`, `ph layout 2 tiled` | `f2e`. Fakes only. |
| Pick a tab. | `M-1`..`M-9`, `C-a 1`..`9`, `C-a n`, ctrl+tab, ctrl+shift+tab (Ghostty gives them to ph after `ph setup --shader`), or click it | `d12`, `w12`; a click in `p03`, with a popup open. |
| Look up any key by what it does, and press it from there. | `C-a ?` | `k02`, `k04`, `k06` |
| Keep every key for your programs but the ones that move. | only `C-h/j/k/l`, `C-\`, `M-1..9`, `M-0`, `C-Tab` and `C-S-Tab` work without `C-a` | `k05`, `k06` |

## Popups and zoom

| What you can do, and why | How | Proof |
|---|---|---|

An editor or fzf in a popup has its own use for Escape, so there Escape goes to the program.

## Type and paste

| What you can do, and why | How | Proof |
|---|---|---|
| Paste over a slow connection, or something very long, without half of it being typed as keys. | paste | `i01`, `i02`, `i03`. Real: Claude Code and Codex, up to 2.3 MB with pauses up to 3 s. After a pause of more than 5 s the rest is still typed as keys. |
| Keep typing while a program isn't reading, and lose nothing. | type | `i04` |
| Send ph's own keys to a program. | `C-a C-a` for `C-a` | `d12` |
| Have programs pick colours that match your terminal, and get one answer to each question they ask it. | automatic | `c01`, `w11`. Test terminal only. |
| See a program's colours as in a plain terminal, in empty space too. | automatic | `d23`. Real: Neovim, the same as in Ghostty and tmux cell for cell. |
| Print a lot in view, or have a client that is stuck, without anything else slowing down. | automatic | `w14`, `w10`, `w13`, `f4a` |

## Scroll, select and copy

| What you can do, and why | How | Proof |
|---|---|---|
| Read a pane's history while new output arrives, without losing your place. | wheel; Escape, the bottom, or just typing goes back to live | `h01`, `h02`, `c04`, `m04` |
| Scroll a full-screen program that has no mouse support. | wheel, one arrow key a row | `h03` |
| Keep a long history per pane without the daemon growing for ever. | automatic, 48 MiB a pane; `PH_SCROLLBACK_BYTES` | `f3b` |
| Copy from the history and stay where you were reading. Drag past the edge to select more. | scroll up, then drag | `m04` (past the top only). Real: as above. |
| Search the history. | `/`, `?`, `n`, `N` in copy mode | `c02`, `c03` |
| Paste what you copied anywhere on your Mac. | automatic on copy | `c05`. Real: Ghostty and the macOS clipboard. |

## See what your agents do

ph takes an agent's state from the agent itself and never guesses it from the screen. There are 6: idle, working, blocked (it asks you something), done, error and unknown.

| What you can do, and why | How | Proof |
|---|---|---|
| See the ones that need you most when a tab has more than 6. The rest are a number. | automatic | `l29` |
| Read what a blocked agent asks without going there. | the pane's title, or `ph ls` | `d06`. Fakes only. |
| Tell states apart by more than colour. On the tabs the colour is all there is. | the title of a pane has a face and the word, the counts at the bottom right a shape and the word | `d06` |
| Not miss a finished agent. Done stays marked until you have really looked. | automatic | `d07`, `w01` |
| See that a session needs you, and for what ("3 decisions wait for you"), until you have answered: looking at it does not end it. Also from one that goes on working. | automatic: the session runs `ph needs REASON`, which the skill tells it to | `a12`, `a13`. Fakes only. |
| Be told of a prompt that Claude Code's own report leaves out, as that of its sandbox about a host. | automatic after `ph setup --notify` (`ph setup --again` if you had it) | `a14`. Fakes only. |
| See how many subagents work behind a Claude Code session, and be told when one of them waits for a permission, and which. | `+3` on its row; the rest is automatic after `ph setup --notify` (`ph setup --again` if you had it) | `b01`, `b02`, `b03`. Fakes only, with the records of a real one. |
| Let an agent see the subagents of another one: name, state, question, since when. | `children` in `ph ls --json`; `ph wait` ends when one asks | `b01`, `b02`. Fakes only. |
| Know how many agents are blocked, failed, or done and not looked at, across all tabs. | the right of the bottom row | `l13`, `d06` |
| Press `C-a` and see that ph waits and which key leads where, on the icons and the numbers of the tabs, which light up. | `C-a` | `o17`, and `make shader-check` |
| Close what an entry of the sidebar opened and be on that entry again. | Escape, or `q` in a view | `o12`. Fakes only. |
| See that a list goes on, and how far. | `↓ 4 more below` at its edge, in the sidebar and the overview; `j`, the wheel, or a click on it | `o22`, `o06`. Fakes only. |
| Find a tab past the ninth by its number. | a number in the overview or the sidebar, then Enter: `C-a w 1 2` | `o19`. Fakes only. |
| Close a project or a tab to its heading. It says how many panes it has and shows the mark of one that waits. | Enter or a click on the heading | `o09`. Fakes only. |
| Know an agent by the name you gave it with its own `/rename`, a second later. | automatic, in every list | `k01`, `k03`. Real: Claude Code, Codex and Copilot, renamed while they ran, and after a restart. |
| Have the official logos in place of ph's own marks. | your files in `~/.ph/logos/`; `ph setup` says which | `l28`, `s08` |

## Notifications

A macOS notification when an agent waits for you, failed or finished. ph starts with only writing down what it would send, and sends nothing until you switch it on.

| What you can do, and why | How | Proof |
|---|---|---|
| Not be flooded. There is one per pane, the ones after 3 in a minute share one, and none is for old news after a restart. | automatic | `a03`, `a04` |
| See what was sent or would have been, and why the rest was not. | `ph notify log` | `a01` |
| Get one notification and not two when a Claude Code hook of your own shows them too. | `ph setup --hook` | `s06`, with a throwaway `~/.claude` |

## The palette and past sessions

One box finds everything. The first character you type says what it lists: nothing for panes and past sessions, `@` for agents, `/` for files, `>` for commands, `?` for keys.

| What you can do, and why | How | Proof |
|---|---|---|
| Do something to the pane in front without knowing its key, and learn the key by it. | then `>` | `k02`, `k04` |
| Open a file near the pane you are in with your editor, or put its name into what you type to an agent. | then `/`; Enter, or `C-o` for the name | `k01` |
| Leave only the agents of one project or one tool, in any list. | `@project=shop`, `@harness=codex` | `k01`, `k03` |
| Find a past session of Claude Code or Codex by words you typed in it, its title or its project. | the palette, or `ph find <words>` | `n01`, `n05`. Real: the index was made and timed on the real sessions. Copilot's past sessions are not in it. |
| See what a session was about before you open it, where it was started from and what came out of it. | the preview, or `ph show <id>` | `n01`, `n05`, `q08` |
| Go on with a session, in its folder, in a new tab, beside or below your pane, or in its shell. | Enter, `C-s`, `C-i`, `C-o`; `ph open <id>` | `n04`, `n05`. Fakes only. |
| Go to a session that already runs in a pane, and be told when it is open outside ph, so that it never runs twice. | the same | `n03`. Fakes only. |
| Search only this project, or also what agents ran by themselves. | `C-r`, `C-e`; `--project`, `--all` | `n01`, `n05` |
| Go to a project, from a list that nobody keeps. The folder that holds them all is first. It comes up at once with what was known, and a new project appears in the same picker a moment later. | `C-a p` opens a shell there in a new tab, and so does `C-t` in the palette; `cdp`, after `ph setup --zshrc`, goes there in the shell you are in | `n01`, `n05`, `n06`, `n07`, `n08`, `s02`, `o16` |
| Have new sessions found at once. | automatic | `n02` |
| Keep what you typed private. Only you can read the index, and you can delete it. | `~/.ph/index/` | `n02` |

## Quick prompts and temporary work

| What you can do, and why | How | Proof |
|---|---|---|
| Take it out of the popup once it is worth a place. Nothing is restarted. | `C-a s`, `C-a i`, `C-a c`, `C-a !` | `q02`, `q11`. Fakes only. |
| Run it in another folder: an agent in a real one in place of a temporary one, a shell in any other than the one you came from. | `C-o` in the box | `q10`, `q11` |
| Have your prompt reach the agent as you wrote it, whatever quotes, dollars and lines it has. Your own `claude` function picks the profile. | automatic | `q01`. Real: Claude Code and Codex, against a stand-in for their servers. Copilot: fakes only. |
| See which sessions are throwaways, also after a restart. | the pane's border, `ph ls`, `ph find --temporary` | `q04` |
| Throw one away by closing it. It is in no list any more, ours or the agent's. | `C-a x`, a click outside the popup, `ph close` | `q06`. Real: Claude Code and Codex, in folders of their own. |
| Undo that for 24 hours. | `ph tmp restore` | `q06`, `q07`. Real: as above, both resumed. |
| Keep a good one: it gets a name and a folder while it works, and you find it later. | `C-o` in the popup, `C-a K` in a pane, `ph keep` | `q05`. Real: the folder of a running Claude Code and of a running Codex moved, and both went on. |
| See what is temporary, left behind or still held, and clean up. | `ph tmp list`, `ph tmp clean` | `q07` |

## Automations

An agent or a command that ph starts by itself, at set times. ph is the clock; what a run may do is up to the agent's own settings. All of it is fakes only: no real agent, no real night's sleep and no run of hours has been tried.

| What you can do, and why | How | Proof |
|---|---|---|
| Have an agent do something every Saturday at 9, and be told in words when that is, so that a wrong time is seen at once. | `ph auto add deps-check --when "weekly sat 09:00" -c DIR PROMPT`, or ask any agent for it | `u01` |
| Watch a run and type in it, or not notice it at all: it takes neither your keys nor your screen. | the tab `auto` | `u02`, `u08`. Fakes only. |
| See at a glance what ran, how it went, what is next and what is overdue. | `ph auto`, `ph auto log NAME` | `u02`, `u03`, `u04` |
| Look through them all in one place: run, pause and remove with a key, go to a run that goes on, read what one did, and go on where its agent stopped. | `C-a a`, or `>automations` in the palette | `y01`, `y02`. Fakes only. |
| Tell "nothing to do" from "failed", and wake no agent for nothing. | the job writes `$PH_RUN_DIR/outcome`; `--skip-if CMD` | `u03`, `u04` |
| Close the Mac when you like. What was due meanwhile runs once when it is awake, and you are told. | automatic | `u05`, with a clock that jumps. |
| Restart ph in the middle of a run. The agent goes on where it was. | automatic; `--resume no` | `u06`. Fakes only. |
| Keep an automation in a repository, beside the skill it runs. A commit changes it. | `ph auto add PATH/NAME.conf` | `u07` |
| Type a new one, or change one, and see what ph makes of the time while you type it. | `n` and `e` in `C-a a`; `ph auto add`, `ph auto edit NAME` | `y03` |
| Run it now, stop it for a while, change it, forget it. | `ph auto run`, `pause`, `resume`, `edit`, `rm` | `u01`, `u04`, `u07` |
| Let a long run finish: the Mac does not go to sleep by itself under it. | automatic | `u02` that it is asked for. Real: `caffeinate` came with a run and went with it. |

## Read files and see pictures

| What you can do, and why | How | Proof |
|---|---|---|
| See pictures that a program shows in its pane, and scroll them with the rest. Only from programs that place them by characters (the kitty protocol with `U=1`). | automatic, in Ghostty | `g01`, `g02`, `g03`. Real: Ghostty, with our own reader only. |
| Print a page into the output, as `cat` would. It scrolls away and comes back, and what you copy from it is its text. | `ph view --print FILE`, or into it from a pipe | `g07`. Real: Ghostty. |

## The look


| What you can do, and why | How | Proof |
|---|---|---|
| See that an agent is at work: a light runs round its pane's line and over its logo. | automatic | `make shader-check`, `z03` |
| See everything you can set in one list, change it with a key and see what changes, and learn the command for it. | `C-a S`, or `>settings` in the palette | `y04`, `y05` |
| Get the new shader after an upgrade in the windows you have, with no key to press. | `ph restart`, or `ph` in the window; Ghostty 1.2 or later | `l33`. Real: Ghostty 1.4.0, twice. |
| Have your terminal's own colours back however ph ends. After `kill -9` the next `ph` in that window does it. | automatic | `l03`, `l14` |

## Set up ph

`ph setup` does everything ph needs outside itself. It says what it changes, and it can take all of it out again.

| What you can do, and why | How | Proof |
|---|---|---|
| Take ph out altogether. | `ph setup --undo`, `ph kill-server`, `make uninstall`, `rm -rf ~/.ph` | `s11`, with a throwaway home |
| Do the same again after an upgrade, without a question. | `ph setup --again` | `s05` |
| See what is set up, or take a piece out and have your file back as it was. | `ph setup --check`, `ph setup --undo [PIECE]` | `s02`, `s09`, `s10`, `s11` |
| Be told what is missing: a window with the shader of an older ph, a prompt that nothing loads, notifications without their app. | a popup or the bottom row when you attach | `l16`, `l26`, `s04` |

## Commands, for you and for agents


| What you or an agent can do, and why | How | Proof |
|---|---|---|
| See the session as tabs that hold panes, or as a flat list for an agent, which also says what each pane was opened with and how a program that failed ended. | `ph ls`, `ph ls --json` | `d22`, `d09`, `f1a` |
| Start something in a new tab, or right of or below any pane. From inside a pane it doesn't take your focus or your zoom, nor from a script anywhere else with `--no-focus`. | `ph new [--right [PANE] \| --below [PANE]] [--no-focus] [CMD]` | `d09`, `d17`, `d26`, `j01`, `s01` |
| Give a program variables that it has again after a restart. They are saved in plain text. | `ph new --env NAME=VALUE CMD`, `ph popup` too | `pl02` |
| Wait for an agent, or for a text on the screen, on several panes at once. | `ph wait <pane>... [--all]` | `d09`, `d27`, `j02`, `s01` |
| Learn at once that nothing more will come, because the pane was closed, the agent quit or the program failed. | `ph wait` exits with 1 and says which | `j03` |
| Ask an agent something and get that answer, and not the one from before. | `ph send`, then `ph wait` | `j09`. Fakes only. |
| Bring a pane or a tab to the front, move, zoom, resize or close it. | `ph focus`, `move`, `zoom`, `resize`, `close` | `j05`, `e01`, `s01` |
| Press any key of ph's own. | `ph press C-a w` | `j05` |
| Run a command in your shell beside the work, and leave the shell open for whoever goes on in it. | `ph quick --shell "make test"` | `q11` |
| Start a throwaway agent for a side task, and keep or discard it. | `ph quick`, `ph keep`, `ph close` | `q04`, `q05`, `q06` |
| Find and reopen past sessions. | `ph find --json`, `ph show`, `ph open` | `n01`, `n03`, `n04` |
| Start ph from anywhere, an agent's pane too, without that shell's variables ending up in every pane. | automatic | `d25` |
| Let a program know it is in ph, and in which pane. | `PH_PANE`, `PH_SOCK` | `d13` |
| Look back at what was asked and what changed, with nothing you typed in it. | `~/.ph/log.jsonl` | `d14` |

## Plugins


| What you can do, and why | How | Proof |
|---|---|---|
| Open a kind of file with a program of your choice, in place of ph's own way too. | `opens`, then `ph view FILE` | `pl06`. Real: models, whose picture reached a stand-in for Ghostty. |
| See what each plugin has, and what is wrong with one, in words that say what to do. | `ph plugins`, `--json` | `pl07`, `pl14`, `pl18` |
| Have a plugin show something all the time: a line in the sidebar, or words in the status line. | `feed`, then `entry` and `status` | `pl08`, `pl09`. Real: free space, and how many worktrees are finished. |
| See an agent that ph does not know by the name it gives itself. | OSC 7501, `app` | `pl15` |
| Not be caught by a plugin that opens its popup again and again: it may move you once each time you typed in it. | automatic | `pl05` |

## Speed

| What you can do, and why | How | Proof |
|---|---|---|

## Not built

Decided or wanted, and not there.

- A key that moves a tab along the row. The command is there, `ph move-tab`.
- Usage across all providers.
- HTML as a page inside ph, and every program's Markdown drawn by itself. Tried or thought about, not decided.
- An agent that helps when the palette finds nothing.
- Runs that follow another run or are tried again, deleting old runs, and starting ph when you log in.
- Reaching you away from the desk, on your phone for example.
- A record of what goes wrong in ph itself, kept on your Mac only.
- Other machines.
- An event stream for agents, and exporting a session as a workflow: not for now.
