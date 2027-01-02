# The projects around ph

ph is built from several smaller projects, and others work beside it. Each is public, has its own repository and can be used without ph, unless its section says otherwise. You don't have to install any of them first: `make install` of ph fetches what ph is built from.

```mermaid
flowchart TB
  subgraph E["Engines"]
    mm["micro-mermaid"]
    rv["rustvim"]
    eng["phantom-engine"]
    ch["phantom-charts"]
  end
  subgraph C["The core"]
    md["phantom-markdown"]
    met["phantom-metrics"]
    fl["phantom-floor"]
    ph(["phantom-factory,<br/>the command ph"])
  end
  subgraph P["Plugins"]
    top["phtop"]
    fam["phamiliar"]
    foot["phootprint"]
    page["terminal-<br/>page-engine"]
    rest["phorest"]
    sil["phossil"]
    d3["phantom-<br/>3d-render"]
  end
  mm ==> md
  rv ==> md
  md ==> fl
  md ==> ph
  fl ==> ph
  eng -.-> met
  ch -.-> met
  met -.-> fl
  ph --- top
  ph --- fam
  ph --- foot
  ph --- page
  ph --- rest
  ph --- sil
  ph --- d3
```

Thick line: built into it. Dotted line: a part of its screen comes from it. Thin line: a plugin, which you add yourself.

## The core

### [phantom-factory](https://github.com/axsaucedo/phantom-factory)

ph is a program in your terminal that runs many agent sessions side by side.

- You can: work in tabs and panes, have the phantom lead your sessions, and add plugins.
- In ph: it is ph itself, the command `ph`.
- State: made and used on macOS on Apple silicon with Ghostty; Intel Macs and Linux are not tried.

### [phantom-floor](https://github.com/axsaucedo/phantom-floor)

The Floor is the place beside the phantom where your agents' questions wait as cards.

- You can: read a card, comment on any line, answer it, allow what an agent asks for, and see the accepted work.
- In ph: it is built in and comes with `make install`.
- State: made for ph; it needs a Mac with Ghostty.

### [phantom-markdown](https://github.com/axsaucedo/phantom-markdown)

A Markdown editor for the terminal whose page looks finished while you edit it.

- You can: write and comment with Vim's keys, with pictures, tables and diagrams on the page.
- In ph: it is built in, and `ph view` opens it. ph still ships the program as `md-editor` until its next bundle.
- State: it needs a Mac with Ghostty; kitty should work and nobody has tried it.

### [phantom-metrics](https://github.com/axsaucedo/phantom-metrics)

A screen that says how your coding agents do now, against your target.

- You can: see whether the last 60 minutes are on target and what holds your agents up.
- In ph: it counts the sessions from ph's log, and the Floor shows a part of it.
- State: tried on a Mac only; its screen needs phantom-engine.

## What they're built from or draw with

### [rustvim](https://github.com/axsaucedo/rustvim)

Vim's editing, written again in Rust.

- You can: edit files with the `rustvim` program, or put Vim's keys into your own program with its library.
- In ph: phantom-markdown takes its keys from it.
- State: on crates.io; built and tested on macOS only.

### [micro-mermaid](https://github.com/axsaucedo/micro-mermaid)

A small Mermaid renderer in Rust without dependencies.

- You can: turn flowcharts, sequence diagrams and state diagrams into boxes, lines and words that you draw yourself.
- In ph: phantom-markdown places its diagrams with it.
- State: it reads a part of Mermaid; version 0.1.0 on crates.io is behind the repository.

### [phantom-engine](https://github.com/axsaucedo/phantom-engine)

A 2D engine that draws a moving scene in a pane of a terminal.

- You can: write a small application with shapes, text and light that you can click and drag.
- In ph: it draws the screen of phantom-metrics.
- State: only on a Mac with an Apple chip, and tried only in ph inside Ghostty.

### [phantom-charts](https://github.com/axsaucedo/phantom-charts)

Charts for the terminal, painted where it shows pictures and drawn in letters where it doesn't.

- You can: plot a CSV or JSON file and point at a bar to read its numbers.
- In ph: it draws the reports of phantom-metrics.
- State: on crates.io in an older version; pictures need a Mac with Ghostty, and Linux is not tried.

## Plugins

Each one's README says what it needs, and how to turn one on is in [plugins.md](plugins.md#see-them-and-turn-one-on-or-off).

### [phtop](https://github.com/axsaucedo/phtop)

A table like `top` that also says which agent started each program.

- You can: find what makes your Mac slow and which session and piece of work it belongs to.
- In ph: a plugin with the key `C-a T`, which also makes `ph heavy` wait while memory is short.
- State: macOS only.

### [phamiliar](https://github.com/axsaucedo/phamiliar)

A small ghost that flies over the panes of ph and rarely tells a joke.

- You can: watch it pull faces, drag it and drop it.
- In ph: a plugin that ph draws; it's made for ph.
- State: young: nobody has lived with it yet. Tested on macOS in Ghostty only.

### [phootprint](https://github.com/axsaucedo/phootprint)

A fast disk usage explorer for the terminal.

- You can: see what fills your disk and how much a delete frees at least.
- In ph: the plugin `disk` opens it with the key `C-a D`.
- State: on crates.io; macOS only.

### [terminal-page-engine](https://github.com/axsaucedo/terminal-page-engine)

A small browser engine for the terminal, written in Rust without dependencies.

- You can: open an HTML file as a page with links and pictures, and move with Vim's keys.
- In ph: the plugin `html` opens HTML files in a pane.
- State: macOS only; for the page it needs a terminal that shows pictures, such as Ghostty or kitty, and in another you see its text.

### [phorest](https://github.com/axsaucedo/phorest)

A list of every git worktree of every repository.

- You can: see which are finished or blocked, make, enter and land them, and clear away the finished ones.
- In ph: the plugin `worktrees` opens it with the key `C-a W`.
- State: few people have used it; Linux is not tried.

### [phossil](https://github.com/axsaucedo/phossil)

A program that reads the past sessions of Claude Code, Codex and Copilot on your Mac.

- You can: search all that was said and run, read a session folded, and see what the tokens would cost.
- In ph: the plugin `phossil` opens it with the key `C-a F`.
- State: macOS only; an update of an agent can leave calls or tokens missing.

### [phantom-3d-render](https://github.com/axsaucedo/phantom-3d-render)

A renderer for 3D scenes that shows them in your terminal as real pixels.

- You can: turn a `.glb` or `.gltf` model with the arrow keys, and write pictures and films of it.
- In ph: the plugin `models` opens such files in a pane.
- State: on crates.io; built and tested on macOS on Apple silicon only.

## For any project, with or without ph

### [chaos-ghost](https://github.com/axsaucedo/chaos-ghost)

A tool that plants small known faults in a copy of your project and runs your checks on each.

- You can: see how many faults your tests catch, and the file and line of each one they miss.
- In ph: ph is not needed.
- State: macOS only.

### [intent-check](https://github.com/axsaucedo/intent-check)

2 skills for coding agents that write down what your project promises and check it.

- You can: get a report of broken promises, wrong documents and tests that would not notice.
- In ph: ph is not needed.
- State: tried in Claude Code only.

### [phactbook](https://github.com/axsaucedo/phactbook)

A terminal program, `kb`, for folders of Markdown notes in git.

- You can: read, search and edit the notes yourself, and let your agents use the same program.
- In ph: in a pane of ph, `v` opens a note with `ph view`.
- State: built and tested on macOS only; `ph view` was tried only with a stand-in.
