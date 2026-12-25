# Proposed research: plugins for ph


## The question

The owner wants ph to be extensible: anyone can write a plugin and install it, for commands and for what is on the screen, and the integrations with agents could be plugins too. In-process plugins are out. An agent is the main author and user. What is the simplest design that does this, and what does ph lack for it today?

## What exists already

- **It missed herdr**, ph's closest relative. herdr has shipped almost that design: a manifest with actions, events, panes, startup commands and link handlers, install from GitHub with a preview, and a directory of plugins by GitHub topic. I read the documentation of its next version today; the spike shows what the released one does.

## Spikes, round 1


| # | Spike | What it tests |
|---|---|---|
| 1 | herdr | Its design is enough for all we want except the sidebar and new agents. |
| 2 | tmux with tpm and tpack, `gh`, `git-NAME` | A plain program and a naming rule go a long way. What hurts is updates, hidden errors and name clashes. |



## Downloads to approve


| What | Version | Source | Size |
|---|---|---|---|
| herdr | 0.9.3 and 0.9.5 | github.com/herdrdev/herdr, releases | 21 MB each |
| herdr example plugins | commit `18709cdc851d` | github.com/ogulcancelik/herdr-plugin-examples | under 1 MB |
| tmux source, for the upgrade | 3.8a | github.com/tmux/tmux, releases | 1 MB |
| tpm | commit `e261deb1b476` | github.com/tmux-plugins/tpm | under 1 MB |
| tpack, which tpm's own page now points to | 2.0.7 | github.com/tmuxpack/tpack, releases | 4 MB |
| DuckDB command line | 2.0.0 and 2.0.1 | github.com/duckdb/duckdb, releases | 18 MB each |
| DuckDB's two C headers for the new interface | tag v2.0.1 | github.com/duckdb/duckdb | 1 MB |
| DuckDB's C extension template | commit `e1a633c74501` | github.com/duckdb/extension-template-c | under 1 MB |
| The script that marks a DuckDB extension | commit `7121a8bdaa56` | github.com/duckdb/extension-ci-tools | under 1 MB |


## Limits

- Nothing is published. Installing and updating "from GitHub" is tried against a git repository on this disk that stands in for it. So publishing itself, review by DuckDB's maintainers and herdr's directory stay desk research.

## What this round ends with



