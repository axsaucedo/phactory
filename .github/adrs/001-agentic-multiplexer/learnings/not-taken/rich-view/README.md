# The rich view spike: four ways to show a rendered page in a popup

**Not taken as a branch; its winner was rebuilt as `ph view`.** The owner asked on 2026-12-24 whether rendered Markdown and HTML could be shown in a ph popup, and whether a picture of a page could still have text selection and links. This spike built and measured four routes on `adrs/features.md`.

| | Text reader (Neovim) | Our own renderer | System WebKit | Headless Firefox |
|---|---|---|---|---|
| First picture | 0.2 to 0.6 s | 0.08 s | 0.4 to 0.5 s | 5 s |
| Select, links, search | yes | yes, by letter | yes | no |
| Notes | on a line | on a block, with its source line | quotes the text only | no |
| Our code | 140 lines and a plugin | 506 lines | 180 lines and 93 of JavaScript | about 80 lines |
| Risk | low | low | middle: runs the page's scripts | high |

## What was decided

The owner chose our own renderer and asked for it in ph ("i like the idea of the renderer ... let's productionise and integrate"). It was rebuilt cleanly on `feat/view` and merged as `ph view`, with the pictures pass-through. So the code in this record is the spike's, not what runs.

## What was not taken, and why it is kept

- **The WebKit route for HTML.** It worked, and his review page could be ticked and typed into in a popup, but each key took about 0.12 s, there is no cursor or hover, and his saved answers are not there. It runs the page's JavaScript without a window, dozens of starts in a quarter of an hour, which is too much for a popup. It waits. `ph view` hands HTML to the browser.
- **Quick Look over ph.** Apple's header describes an ordinary panel with a delegate, so an app of ours should be able to place it over ph. Not tried.



The full write-up and captures are in `research/spikes/rich-view/` (`REPORT.md`).

## Its commits



## The code

