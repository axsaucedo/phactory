# Logos for the agent tools, to sit in front of

Date: 2026-12-23. By claude-opus-5-6. Ghostty 1.4.0, MesloLGS NF 13, a cell of 16 by 33 pixels. A spike build on `spike/agent-logos-2`, not for merging as is. It follows `../agent-logos/`. Claims are **measured**, **seen** in a capture, or **reasoned**.

## Play it

In a terminal of your own:

```sh
cd .github/worktrees/logos2
.github/adrs/001-agentic-multiplexer/research/spikes/agent-logos-2/play.sh
```

It opens one Ghostty window in front, with your font and theme and our shader, on a daemon with a home and a socket of its own. The agents in it are fakes named `claude`, `codex` and `copilot`. Your `~/.ph` and your daemon are not touched. `q`, or closing the window, ends it all.

- In the window: `C-a v` goes through own, official and off. `C-a w` is the overview, `C-a g` the sidebar. Cmd + and Cmd - change the font size.
- In the terminal you started it from: `o` own, `f` official, `n` off, `s` the shader on or off, `p` a popup, `q` close.
- `play.sh tmux` shows the same inside a tmux of its own, with characters instead of pictures. `play.sh here` runs in the terminal you are in, for example iTerm2.

| Picture | What |
|---|---|
| `media/contact-sheet.png` | Our own marks, with the shader and in cells, and 4 times as large |
| `tmp/contact-sheet-official.png` in this worktree | The same with the official logos. Not committed; it goes with the worktree |

## The marks

| | Own | Colour | Where there are no pictures |
|---|---|---|---|
| Claude Code | a solid diamond | coral | `◆` |
| Codex | a square in a square | cool white | `▣` |
| Copilot | two chevrons, one over the other | violet | `⇑` |
| Anything else: a shell, an editor | a small prompt | grey | `›` |

None has the shape of a state (ring, triangle, disc, cross), and none is drawn after a company's logo. The coral is still close to Claude's own colour. Nobody has checked them for rights.

The official ones are read at run time from `marks/` in ph's own folder: `~/.ph/marks/claude.pam`, `codex.pam`, `copilot.pam` in a real build. In the spike that is a link to `tmp/agent-logos/official/`. A tool with no file there gets our own mark. `official.sh` makes the files from a public icon set.

`ph look marks=own|official|off` sets it. It is **off** unless you choose.

## What works, place by place

| Place | With the shader | In cells | tmux |
|---|---|---|---|
| Tab bar | Sharp, and the shader leaves it alone, also over a wallpaper. **seen** | Sharp. The line under the tabs goes on under it in one colour. **seen** | Characters. **seen** |
| Sidebar | **seen** | **seen** | **seen** |
| Overview, both halves | **seen** | **seen** | Not looked at |
| Pane titles | **seen** | **seen** | **seen** |
| Out of focus | 55% in a pane or a tab that is not in front. Blurred with its pane under a popup. **seen** | The same, and 30% under a popup. **seen** | 55% **seen** |
| Another font size | The pictures are sent again and stay sharp, from 13 to 19 while open. **seen** | The same code. **reasoned** | Not needed |

- A tab shows the tool of its pane in front, or else the first agent in it. A tab with two tools shows one.
- In the sidebar a row that waits for you, or is in front, has its mark bright. The rest are dimmed.
- **Each tab is 3 cells wider.** With 6 tabs in about 80 columns the logo gave way and the last tab was cut. **seen**
- In the look in cells, the line under a mark on a tab with news is the quiet colour, not the state's.
- The dimming does not fade when you go to another pane. It switches.

## What it costs

- 68 KB when a window attaches at font size 13, 270 KB at twice the size. **measured** It is sent again when the font size, the set or the theme changes. Then a few characters per mark, and nothing per frame.
- With marks off, `make bench` passes, 15 of 15, and typing echo is 0.17 ms with 1 pane and with 22. **measured** With marks on it was not run.

## The change for main

On this branch: `src/marks.rs` is 162 lines, and 10 other files in `src/` and the shader change by about 90 added lines. One workflow of 25 lines, one line in `docs/protocol.md`. No new crate. That is twice the first spike's guess, because of the reader for logo files, the three levels of brightness and the fallback.

`copilot` needed no line: main knows it by its process name since the quick prompt.

## Checks

- `make lint`: clean, module graph included.
- `make test`: 153 of 155 pass, in 411 s. `l06-look-settings` and `l18-tabs-pruned` fail. Both pin that an older setting called `marks`, the style of the state marks, is gone from `ph look`. I left them alone. With only that one word taken out, in a copy in `tmp/`, both pass. **measured**
- `l27-tool-marks` is new.
- The shader check (`tools/shadercheck.py`): 173 checks ok, none failed, with marks off. `make shader-check` itself could not fetch its packages with pip here; I put them in `tmp/venv` with `uv` and ran the same script.

## What I would do differently for the real build

1. **Another name for the setting**, such as `tools` or `logos`. `marks` is what the two workflows say is gone, and an old layout file that has `marks` would be read as this one.
2. Keep only the set you pick. With own marks alone, the file reader (about 30 lines) and `official.sh` go.
3. Send fewer bytes: the third level of brightness only to windows without the shader, and compressed if you use ph over ssh. Compression needs a crate.
4. If official stays, read PNG. PAM needs no crate, but nobody has PAM files lying around.
5. `src/draw.rs` and `src/marks.rs` use each other. Move the cell type out, or pass in what the marks need.
6. One cell and a blank instead of two and a blank where characters stand in for pictures. They look a bit far from the name.

## Two things we learned

- **The colour of an underline is a number too.** In the placeholder characters it names the placement of the picture. So the first spike's idea, to set that colour, only works if the picture is placed under the number of that same colour. ph now does that. **seen**
- **A terminal that has kitty graphics may still not have the placeholder characters.** So ph asks for the terminal's name and sends pictures only to Ghostty and kitty. Inside tmux the name is tmux's, so the characters come by themselves. **reasoned**, tmux **seen**

## Not tried

- iTerm2 and kitty themselves, ssh, a screen that is not Retina, a light theme.
- Our window in front. It was captured in the background, told that it has the focus. Cmd + and Cmd - were not pressed; the size was changed through its config.
- The real agents. One started by a script may show as `node` and gets the neutral mark. **reasoned**
- 10 tabs or more. The shader has a rule for the wider number, which nobody has seen.
- Two windows with different font sizes on one daemon. The code keeps the size per window.
- `make battery`.

## Files

`play.sh` runs it. `shots.py` drives `play.sh` with its window in the background and captures that window by its id; `shots.py sheet` makes the sheets (needs Pillow, and `tmp/winid` built from `../looks-cells/winid.swift`). `official.sh` makes the logo files (needs `rsvg-convert` and `magick`).
