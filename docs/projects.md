# The projects around ph

ph is built from several smaller projects, and others work beside it. Each is public, has its own repository and can be used without ph, unless its line says otherwise. You don't have to install any of them first: `make install` of ph fetches what ph is built from.

```mermaid
flowchart TB
  subgraph E["Engines"]
    mm["micro-mermaid"]
    rv["rustvim"]
    eng["phantom-engine"]
    ch["phantom-charts"]
  end
  subgraph C["The core"]
    md["md-editor"]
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

- [phantom-factory](https://github.com/axsaucedo/phantom-factory): ph itself, with the tabs and panes for your agents and the phantom that leads them.
- [phantom-floor](https://github.com/axsaucedo/phantom-floor): the cards beside the phantom, where you read, answer and allow what your agents bring you. It's made for ph.
- [md-editor](https://github.com/axsaucedo/md-editor): shows and edits Markdown as a finished page. `ph view` opens it.
- [phantom-metrics](https://github.com/axsaucedo/phantom-metrics): how your agents do now, against your target. Its screen needs phantom-engine.

## What they're built from or draw with

- [rustvim](https://github.com/axsaucedo/rustvim): Vim's editing as a Rust library.
- [micro-mermaid](https://github.com/axsaucedo/micro-mermaid): places the parts of a Mermaid diagram.
- [phantom-engine](https://github.com/axsaucedo/phantom-engine): draws moving scenes, text and shapes in a pane.
- [phantom-charts](https://github.com/axsaucedo/phantom-charts): draws charts in a terminal.

## Plugins

Each one's README says what it needs, and how to turn one on is in [plugins.md](plugins.md#see-them-and-turn-one-on-or-off).

- [phtop](https://github.com/axsaucedo/phtop): what runs on your Mac, and which agent started it.
- [phamiliar](https://github.com/axsaucedo/phamiliar): a small ghost that flies over the panes and rarely tells a joke. It's made for ph.
- [phootprint](https://github.com/axsaucedo/phootprint): what fills your disk.
- [terminal-page-engine](https://github.com/axsaucedo/terminal-page-engine): shows an HTML page in a pane.
- [phorest](https://github.com/axsaucedo/phorest): all your git worktrees in one list.
- [phossil](https://github.com/axsaucedo/phossil): search and read what your agents did in past sessions.
- [phantom-3d-render](https://github.com/axsaucedo/phantom-3d-render): shows 3D models in a pane.

## For any project, with or without ph

- [chaos-ghost](https://github.com/axsaucedo/chaos-ghost): plants small faults in a copy of your project and counts how many your tests catch.
- [intent-check](https://github.com/axsaucedo/intent-check): checks whether a project still does what it promises.
- [phactbook](https://github.com/axsaucedo/phactbook): reads and searches folders of Markdown notes.
