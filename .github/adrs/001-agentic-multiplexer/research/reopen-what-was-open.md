# Reopen what was open


## What he would type and see

```
$ ph reopen
  lantern          ~/Programming/lantern    claude  "Voice rules"
  p1               ~/notes                  a shell
  ...
ph reopen --all opens them, ph reopen NAME... only some.
$ ph reopen --all
```

The words are an example. Panes that are open now stay as they are, and a session that is open in any pane is left out, so it can be typed twice.

## What ph already records

- **`log.jsonl`**: the names of the panes in each tab after every request, and when each pane ended and how. No folders and no sessions.
- **The index** (`ph find`): each session's id, title and folder, and when it last changed. Not which were open, in which pane or tab, or under which name. So the index alone cannot answer "what was open", and the command should read the kept layouts.
- **`ph open ID`** already resumes one session of the index in a new tab.

## What it takes

About 80 to 120 lines of `src`, a guess from the code and not tried:

- The command: read the newest kept layout, take away what is open, print or ask for the rest. About 40 lines.
- `Core::restore` starts panes from a saved layout into an empty ph. The part that starts one pane (which program, which folder, the session's command) has to come out of it, so that both use it. Mostly moved lines.
- A request that puts them back into their tabs, or into new ones when the tab is gone. About 40 lines, and most of the risk: the tab may have been split in another way since.

If ph gets one document that says tabs, panes, folders and sessions and is applied in one call (the work on driving ph from a program), then this command is that document made from `layout.json.1`, and should not be built on its own.

## The simpler option


**Recommendation:** leave it at that until the document above is decided, then build `ph reopen` on it.

## Restoring the larger layout by itself, at the start

Also asked for, and not built. The rule was: if the layout has far fewer panes than the newest kept one and the daemon did not end cleanly, restore the larger one.

- A limit on time makes that rarer, but nothing writes down when the daemon died, and a layout that does not change is not written.




