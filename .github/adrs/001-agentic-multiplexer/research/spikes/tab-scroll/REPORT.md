# Spike: scroll the tab row, as in a browser

2026-12-25, branch `spike/tab-scroll`, Claude Opus 5.6. The question, in the owner's words: "run a spike to see how doable it would be to make it similar to chrome/firefox on tabs where if i scroll horiz on the tabs i would scroll back and forth."

## Recommendation

Build it as sketched, with one small change of the shader. It is about 105 lines in `src/`, it runs, and Ghostty already sends what it needs. It replaces names of two letters (`ph…`, five times over) with whole names, at the price that 4 of 15 tabs are out of view, counted at the end of the row. It also closes a hole that is there today: from the 16th or 17th tab on, tabs fall off the end without a sign, also one that waits for you. Scroll by whole tabs, for sideways and up and down alike, and let the wheel step and not glide.

It undoes a rule that the owner set today (every tab's number in view), so it is his to say.

## 1. Does ph get what it needs?

Yes. "Read" is Ghostty's source at tag v1.4.0, the version installed. "Seen" is what ran.

- **Read:** sideways movement is sent as button 66 (fingers to the right, with natural scrolling: earlier tabs) and 67 (later tabs), as soon as a program has the mouse. No modifier is needed. On a trackpad it is one report for each column of a cell that the fingers go, at double speed (`scrollCallback` in `src/Surface.zig`, `scrollWheel` in `SurfaceView_AppKit.swift`). Momentum is more of the same.
- **Read:** shift does not stop it. It only adds 4 to the button (70, 71).
- **Read, a trap:** a mouse without a trackpad's precision has its sideways ticks rounded to whole ones and not multiplied by 3 as up and down is. Ghostty's own comment says that a slow click on a Mac is 0.1 tick, so a slow shift+wheel would send nothing. That macOS turns shift+wheel sideways is general knowledge, not checked here.
- **Seen earlier:** our notes of 2026-12-22 have 66 and 67 from a real Ghostty 1.4.0 window, with a scripted swipe (`kb/concepts/input.md`).
- **Seen now:** ph's parser keeps 66 and 67. Today `Core::mouse` drops every wheel report over the tab row. With the sketch the same bytes through the real client scroll the row (`o30-tab-row-scrolls.wf`).
- **Not seen:** his fingers on his trackpad over the row.

### The one-minute check

In any pane of ph, or in a plain Ghostty window. It prints what a program with the mouse is sent. Swipe sideways over it, then up and down. `ctrl+c` ends it.

```sh
sh -c 'trap : INT; s=$(stty -g); stty -icanon -echo; printf "\033[?1000h\033[?1006h"; cat -uv; printf "\033[?1000l\033[?1006l"; stty "$s"; echo'
```

`^[[<66;…M` and `^[[<67;…M` are sideways, `<64` and `<65` are up and down. The row gets the same reports, since ph asks Ghostty for the mouse in the same way. The command was tried in a terminal of our own with made-up reports, and it put the mouse and the terminal back.

## 2. What the row does

At 169 columns with 15 tabs, one agent each (`>` stands for its logo). Copied from a run, blanks shortened.

```
at its end φ  ‹4    5 phactory >   6 phactory > ...   14 deploy >   15 phactory >
```

`row.png` is the same through the shader, off screen: from the top today, at rest, a blocked tab out of view at the right, scrolled by two, half way through a glide, and at its end. The left and right ends of the row are side by side.

- **By whole tabs, not by cells.** A click, the icon of a number and the shader all need a tab to be whole. The shader gives up on the whole row if a tab goes past the window, and a place left of 0 cannot be told to it.
- **Six columns of the fingers' way are one tab**, and a row up or down counts as two. So one notch of a wheel, three reports, is one tab. One tab for each report would run through 15 tabs with a flick. Six is a guess to feel and change (`TAB_TURN`).
- **The tab in front stays**, as in a browser. It comes into view whenever another one is in front (key, click, sidebar, `ph focus`), a tab opens or closes, or the window changes.
- **Marks.** `‹3` and `4›` say how many are further on, in the colour of the one there that needs him most. The φ stays. A click on a mark does nothing. It could go one tab further; not built.

Rejected, though simpler: the wheel over the row changes the tab in front, as in tmux. It is five lines and no state, but it is not what he asked for, and a swipe would run through his agents and mark them as seen.

## 3. What else moves

The shader gets, for each of the first 16 tabs, its first column and width now and before, its state and its marks, and the same place for the tab in front.

- **Only other numbers, for most of it.** Tabs in view are sent as today. One out of view is sent with the place of the mark at its side and no logos. Then the line rises over the mark when the tab in front is there, and the mark has its light in the state's colour.
- **One thing needs the shader.** It draws the icon of number N on the Nth tab, so also in the mark. At the left that is right by luck, since the last hidden tab's number is the count, up to 9. With 10 or more hidden at the left, or when one of tabs 1 to 9 is hidden at the right (a narrow window), it draws a wrong number over the count. The fix is a bit that says "this is a mark": bit 7 of a tab's third entry is free. No icon there, and `digit` back to 0 when a later tab covers the cell. About three lines, a new version, and a line in `docs/protocol.md`. Not made here, since another worker is in those files.
- **Prefix and sparks.** The lit numbers go with the tabs, and hidden ones are not lit. Sparks start at the tab he clicked, which is in view.
- **More than 16 tabs.** Those past the 16th are drawn in cells as today, scrolled as well. Not run with the shader.
- **Glide or step.** The sketch glides, because `fx` slides any tab whose place changed. Counted at his width: one tab further is 24 pictures with the glide and 1 without; a swipe of 24 reports in 0.4 s is 69 against 4. At rest it is 0 either way. In the middle of a glide a tab that comes out of a mark shows its number twice (`row.png`, the fifth row). So the wheel should step: the row then follows the fingers, and it costs next to nothing. That needs one more field in `fx::Scene`, as `dragging` has it for a divider.

## 4. Is it the right fix?


| Tabs | Today | Scrolling |
|---|---|---|
| to 11 | whole names | the same |
| 12 | 7 letters: `phacto…` | 11 in view |
| 13 | 5: `phac…` | 11 |
| 14 | 4: `pha…` | 11 |
| 16 | does not fit: the last one is cut | 11 |
| 17 | the 17th is not there, and nothing says so, also when it is blocked | 11 |

So names go bad at 13 and are gone at 15. More agents in a tab, or longer names, bring that forward.

- **What scrolling buys:** whole names, a sign for what is out of view, and a click on any tab. Up to 15 tabs today's row has one thing that this one has not: every number at a glance.
- **What it does not buy:** a faster way to tab 12. For that the sidebar (every tab, always), `C-a w` with a number, `C-a /` and ctrl+Tab are there, and better. Someone who has the sidebar open loses little with either row.
- **Up and down too? Yes, both.** It is the same code. Every mouse has it, and shift+wheel may send nothing (above). Over the row a wheel does nothing today, so nothing is taken away.
- **The smaller form**, if he wants all numbers in view: keep names down to 3 letters and scroll only past that. It is the same code with `NAME_LEAST` at 3. It only fixes the 16th tab and up.

## 5. Size and risk

`src/`: 105 lines added and 15 removed in `draw.rs`, `core/render.rs`, `core/keys.rs` and `core.rs`. To finish: about 3 lines of shader, the step in `fx.rs`, `adrs/client.md`, `adrs/features.md`, `docs/protocol.md`.

**Rules that would be restated, all his to say:**

- `l19-logo-flow.wf`: names down to 3 letters at 25 and 23 columns, and with 15 tabs at 160 columns the first and the 15th in view. It fails on this branch and is left as it is.
- The runner checks after every step that row 0 begins with tab 1. Scrolled it begins with `‹3` and tab 4. `runner-invariant.patch` is the stricter form that knows both: after `‹N` has to come tab N+1. It is not applied. **Without it `o30` fails on this branch**, and so would any workflow with a scrolled row.

`d12` and `o10` pass as they are.

**What ran:** all 246 workflows with a runner that has the patch: 244 pass. `l19` fails as above. `g01` failed once and passed 3 of 3 alone; it is the one of card 66 that fails now and then. Clippy and the module graph pass. No battery, no bench.

**What could go wrong:**

- A click on the wrong tab after a scroll. Clicks use the places of the row as it was last drawn, and a tab out of view has none. `o30` scrolls, clicks three tabs by the columns they are drawn in, checks which is in front each time, and clicks both marks to see that nothing happens. A click in the few ms between a report and its picture can still land on the tab that was there before.
- A swipe that ends over the row goes on there with its momentum. It only scrolls the row.
- A very narrow window has room for one tab and its marks.

## Review card, as text

```
<review-card id="dec-tab-scroll">

### 71. Scroll the tabs, as in a browser

> Pick one. First swipe over a pane for a minute, so we know what your trackpad sends.


With scrolling the names stay whole and 11 tabs are in view. `‹2` and `4›` at the ends say how many are further on, in amber if one of them waits. A swipe sideways or the wheel over the row moves it, and the tab you're in stays. The price: you no longer see all the numbers at once, which you asked for on 25 December.

#### How to check your trackpad

1. In a pane, run this, swipe sideways over it, and end it with ctrl+c:
   ```sh
   sh -c 'trap : INT; s=$(stty -g); stty -icanon -echo; printf "\033[?1000h\033[?1006h"; cat -uv; printf "\033[?1000l\033[?1006l"; stty "$s"; echo'
   ```
2. You should see `<66;` one way and `<67;` the other.

#### Your pick

- [scroll] Names stay whole and the row scrolls (Recommended). Two tests that state today's rule change with it
- [late] Names get as short as today, and the row scrolls only from about 16 tabs on
- [leave] Leave it. The sidebar shows every tab

</review-card>
```

## Files

