# Instinct

**Which Instinct:** the "instincts" of the skill continuous-learning-v2 in ECC (Everything Claude Code). Set aside: the personal assistant Instinct of Spear Street Technology (instinct.com), reached by text message, which the press names together with Muse and Grok Bot. If that one was meant, this page is about the wrong thing. Last read: 2026-12-25, [SKILL.md](https://github.com/affaan-m/ECC/blob/main/skills/continuous-learning-v2/SKILL.md) version 2.1.0 at `88e768f59`, and the issues linked below. Tags such as `[docs]` are explained in the [index](../index.md#how-sure-we-are).

## What it is

An add-on to Claude Code, not an agent: hooks watch sessions, a small model looks for habits in what they saw, and each habit is kept as a small file with a number that says how sure it is. The clearest attempt at an agent that learns ways of working by itself, with the most honest report on how that goes.

## 1. The main agent

None. It works behind any Claude Code session. `[docs]`

## 2. Memory

- **Recorded:** every prompt and tool call, by hooks that run before and after each tool, into `observations.jsonl`. Hooks and not a skill, because a skill is used only 50 to 80% of the time, by its own account. `[docs]`
- **Learned:** an observer in the background (Haiku, every 5 minutes, from 20 observations on; **off by default**) writes one file per habit: when it applies, what to do, the evidence, and a confidence from 0.3 to 0.9. `[docs]`
- **Where:** plain files under `~/.local/share/ecc-homunculus/`, one folder per project, known by its git remote, and one for all. A habit seen in two projects with 0.8 or more on average moves to the one for all. `[docs]`
- **Used:** those above a threshold are put into the session at its start. `[issue]` [#2371](https://github.com/affaan-m/ECC/issues/2371)
- **Forgets:** confidence falls when he corrects it, when it is not seen for long, or when something speaks against it. `[docs]`
- **He can** list them (`/instinct-status`), export, import and edit the files. `[docs]`

## 3. Profile of the user

`identity.json`, with his technical level; more is not stated. The habits themselves are the profile. `[docs]`

## 4. Knowledge it builds

`/evolve` groups habits into skills, commands or agents. He runs it; it does not run by itself. `[docs]`

## 5. Standing context

The habits above the threshold. Their size in practice is not stated.

## 6. Orchestration

None.

## 7. What it costs, and where it broke

1. **A habit that is put into the session proves itself.** The session follows it, the observer sees it followed, and its confidence rises. "Confidence measures how often" and not whether it was good, writes a team after 10 days on 3 projects. Of about 260 habits a quarter were new and useful, half repeated rules they had, and the rest were too narrow, risky or wrong; some wrong ones had 0.85. **What they did:** nothing learned is used until a person has approved it. Open. [#4286](https://github.com/affaan-m/ECC/issues/4286) `[issue]`
2. **It watched itself.** With another memory add-on, two observers ran all night on each other's sessions. [#398](https://github.com/affaan-m/ECC/issues/398) `[issue]`
3. **Failures were silent.** On macOS one failed run used up 3,073 observations and produced nothing. [#2417](https://github.com/affaan-m/ECC/issues/2417) `[issue]`
4. **For a while habits were stored and never used.** [#1231](https://github.com/affaan-m/ECC/issues/1231) `[issue]`
5. **Text from outside gets in.** The scan of a fork's copy on [Tessl](https://tessl.io/registry/skills/github/ysyecust/everything-claude-code/continuous-learning-v2--continuous-learning-v2/security) says "Critical", for a suspicious download address, and notes that the observer reads whatever tools printed, which strangers may have written. It is about the fork, five months old, and one scanner's opinion. `[press]`

**The same idea for OpenClaw:** [self-improving-agent](https://clawhub.ai/pskoett/skills/self-improving-agent) (4.0.5, 2026-10-22) has no observer. The agent itself writes corrections to `.learnings/LEARNINGS.md` and failures to `ERRORS.md`, and what proves itself is moved up into `AGENTS.md`, `TOOLS.md` or `SOUL.md`. Its rule is to check a claim again when what it rests on changes, and not by age. Its listing said "Clean" on 2026-12-25. An older scan by a third party rated it high for reading system prompts ([report](https://dev.to/alex_chen_3a43ce352a43d3d/i-scanned-500-ai-agent-skills-for-security-vulnerabilities-here-is-what-i-found-1l6), seen in a search summary only). `[docs]` `[press]`

## 8. For ph

**Take:** the small shape, one trigger, one action and its evidence, and the result of that trial: an agent may propose a rule, and a person makes it one. The place to propose is a list the session shows him. **Do not take:** hooks on every tool call, an observer, or a number for confidence.
