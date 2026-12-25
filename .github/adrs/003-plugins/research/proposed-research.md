# Proposed research: plugins for ph


## The question

The owner wants ph to be extensible: anyone can write a plugin and install it, for commands and for what is on the screen, and the integrations with agents could be plugins too. In-process plugins are out. An agent is the main author and user. What is the simplest design that does this, and what does ph lack for it today?

## What exists already

- **It missed herdr**, ph's closest relative. herdr has shipped almost that design: a manifest with actions, events, panes, startup commands and link handlers, install from GitHub with a preview, and a directory of plugins by GitHub topic. I read the documentation of its next version today; the spike shows what the released one does.
- **ph today:** any program can open panes and popups, report an agent's state and show pictures. Commands, keys, sidebar entries and agents are compiled in, and the daemon refuses every protocol version but its own. The desk research read ph's source 56 commits ago, so spikes 5 and 6 check its claims again on today's `main`.
- **Nine reported gaps** of ph as a host for programs that run agents are in `TODO.md`, not yet checked. A plugin would hit several: `ph new` takes the focus, and a reported state is lost when a child program leaves.

## Spikes, round 1


| # | Spike | What it tests |
|---|---|---|
| 1 | herdr | Its design is enough for all we want except the sidebar and new agents. |
| 2 | tmux with tpm and tpack, `gh`, `git-NAME` | A plain program and a naming rule go a long way. What hurts is updates, hidden errors and name clashes. |
| 3 | DuckDB, in C, once on the stable interface and once on the new one | An extension on the stable interface survives 1.5.5 to 2.0.1, and the other is refused even from 2.0.1 to 2.0.0. If the stable one breaks too, a promise to keep old calls is not enough, and ph must serve two versions of its interface at once. |
| 4 | Claude Code and Codex, one plugin in the Agent Plugins format | One folder installs in both, and approval by hash notices a change. This answers whether to use their format. |
| 7 | A fresh agent writes a plugin for ph | Given one page and nothing else, it produces a working plugin. Each question or wrong guess is a fault of the page. |





One worker runs at a time until the phactory creation session says the machine is free, and it is told before anything is built from source: ph, tmux and the DuckDB extension. A spike that is stuck after 45 minutes is written down as it is.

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
- `gh`, Claude Code and Codex are tried without his login. What they refuse without one is reported as not run. Only spike 7 calls a model.

## What this round ends with

`research/round-1-findings.md`: what held, what broke, what ph lacks at each level, and a recommendation on the three open questions. They are his to decide at the ADRs, not now: the Agent Plugins format or our own, how much checking of trust in the first version, and which plugins come first. It also says which of the four shapes of the global session (`.github/adrs/002-global-session/research/round-2-reading.md`) a plugin could carry, as a program that ph starts, that reports its state and talks back over the socket, and which it could not. A yes to plugins would also change three things on record: "no plugin system" in `TODO.md`, which still waits for his answer, and in `adrs/client.md` that keys are code and that views are not programs in panes.

