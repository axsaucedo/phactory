# Features




| What you can do, and why | How | Proof |
|---|---|---|
| Start working with one command, with nothing to set up first. | `ph` | `d10`, `d01`. Real: Ghostty. |

## Tabs and panes

| What you can do, and why | How | Proof |
|---|---|---|
| Leave a shell and have its pane go, whatever status the shell ends with. | `ctrl-d` or `exit` | `f1a`, `f1b`, `f1d` |
| Know which tab is in front from the window title, and hear a bell from any pane. | automatic | `d18` |


| What you can do, and why | How | Proof |
|---|---|---|


| What you can do, and why | How | Proof |
|---|---|---|
| Search the history. | `/`, `?`, `n`, `N` in copy mode | `c02`, `c03` |
| Paste what you copied anywhere on your Mac. | automatic on copy | `c05`. Real: Ghostty and the macOS clipboard. |


| What you can do, and why | How | Proof |
|---|---|---|
| Scroll a full-screen program that has no mouse support. | wheel, one arrow key a row | `h03` |


| What you can do, and why | How | Proof |
|---|---|---|


| What you can do, and why | How | Proof |
|---|---|---|


| What you can do, and why | How | Proof |
|---|---|---|
| Undo that for 24 hours. | `ph tmp restore` | `q06`, `q07`. Real: as above, both resumed. |

## The look

| What you can do, and why | How | Proof |
|---|---|---|

## Speed

| What you can do, and why | How | Proof |
|---|---|---|


| What you can do, and why | How | Proof |
|---|---|---|
| Resume agents through your own profile or function. | `~/.ph/resume.conf` | `r03`. Fakes only. |



| What you or an agent can do, and why | How | Proof |
|---|---|---|
| Learn at once that nothing more will come, because the pane was closed, the agent quit or the program failed. | `ph wait` exits with 1 and says which | `j03` |
| Start a throwaway agent for a side task, and keep or discard it. | `ph quick`, `ph keep`, `ph close` | `q04`, `q05`, `q06` |
| Start ph from anywhere, an agent's pane too, without that shell's variables ending up in every pane. | automatic | `d25` |
| Look back at what was asked and what changed, with nothing you typed in it. | `~/.ph/log.jsonl` | `d14` |



