# Spike 4: Claude Code and Codex, the Agent Plugins format

**The hypothesis held for the folder, and half held for approval.** One folder with one `plugin.json` at its root installs in both, and its skill and hook load in both. But Claude Code only reads that file, it does not follow the format: it takes any `$schema`, and its validator does not look at the file at all. Codex notices every change of the plugin's files and stops the hook. Claude Code has no approval by hash: a changed script or command just runs.




## 1. What the author writes

`agent-plugins/plugins/todo/`, 38 lines: `plugin.json` 15, `hooks/hooks.json` 7, `SKILL.md` 6, the script `bin/todo` 10. A `.claude-plugin/marketplace.json` of 5 lines beside it serves both programs.

**Which manifest is needed** (each installed in both):

| In the folder | Claude Code | Codex |
|---|---|---|
| Root `plugin.json`, schema 1.0.0 | installs | installs, **hook not seen** |
| The same, with `"com.openai": {"hooks": "./hooks/hooks.json"}` | works | works |
| Root, schema 1.1.0 (the published version) | installs | `missing or invalid plugin.json` |
| Root, no `$schema` | installs | `missing plugin.json` |
| Only `.claude-plugin/plugin.json` | works | works |
| All three, other versions | takes `.claude-plugin` | takes the root |


## 2. Install, update, pin, turn off, remove

| | Claude Code | Codex |
|---|---|---|
| Update | `marketplace update`, then `plugin update` | `marketplace upgrade` changes the installed plugin too |
| Version | with only the root file, each commit is an update (`0.1.0 to 51393ed91d48`). With `.claude-plugin`, a change without a new version is missed: `already at the latest version` | content replaced, also under the same version |
| Pin | `owner/repo@v1` | `--ref v1` |
| Turn off | `plugin disable` | `enabled = false`, or tab in `/plugins`; no command |
| Left after removal | every cached version, marked `.orphaned_at` | the hook's trust: the same files installed again are trusted at once |


## 3 and 4. Drawing and talking to the host


**The ph section** passed in silence in both, also when I made it a string instead of an object. In `.claude-plugin/plugin.json` the validator says `Unknown field 'extensions'. Claude Code ignores it at load time.` Only ph can check ph's part.

## 5. Another version of the host


## 6. What stops a bad plugin

**What Codex's hash covers.** It keeps two: `trusted_hash` for the definition and `trusted_content_hash` for the plugin's files.

| Change after approval | Codex | Claude Code |
|---|---|---|
| Script | stopped | runs |
| Command in `hooks.json` | stopped, both hashes differ | runs |
| `SKILL.md`, a new file, an empty folder, only the version | stopped | not tried |
| Put back as it was | trusted again | - |
| Script is a link out of the folder | `failed to fingerprint plugin contents` | not tried |

The check happens when the hook runs. A script changed under an open Codex gave `Hook failed / plugin contents changed; hook approval required`. The review screen says `Modified since last trusted`, but not which file.

**Before install.** Codex's `/plugins` page lists `Skills todo:todo` and `Hooks SessionStart (1)`, without the command. At the next start it asks: `Hooks need review`, with "Trust all" and "Continue without trusting". `codex plugin add` and `claude plugin install` show nothing. Claude's `/plugin` has a "Will install" list (read).

**Bad hooks**, with a limit of 5 seconds:

| | Claude Code | Codex |
|---|---|---|
| Exits 3 | goes on, stderr in the debug log only | `SessionStart Failed`, goes on |
| Hangs | stopped at 5 s | stopped at 5 s |
| Prints 200 MB | cut, 10.9 MB kept in a file | goes on after 1.2 s |
| Child holds stdout | goes on, **child stays** | waits 5 s, fails, child gone |
| Detached child | **stays** | **stays** |


## 7. What the author sees

- Claude Code's validator says `Validation passed` for a root `plugin.json` that is not even JSON. The install then names the fault: `name: Plugin name cannot contain spaces`.
- Codex says `missing or invalid plugin.json` for a wrong name, type or schema, and `missing plugin.json` for a syntax error. An agent has to guess.
- An unknown top-level field is silent in both. The format requires a report.

## What would ph gain, and what would it cost

| | Agent Plugins | A manifest of ph's own |
|---|---|---|
| The same ph part | 15 lines of JSON, 5 of them ph's | 16 lines of TOML (`agent-plugins/ph-own.toml`) |
| Reach | one install unit for skill, hook and ph part, but the user still installs it in each program | ph only; an agent plugin can lie beside it |
| Cost | `$schema` to track, a closed top level, a domain ph controls for the key, two hosts that ignore mistakes in ph's part | a format to document |


## What ph should take

- Codex's second hash: over every file of the plugin, checked at each start of a program, with links out of the folder refused.
- Show the commands before the install, and ask again after a change.
- A time limit on every short command, and stopping its whole process group.

## What ph should avoid

- A hash of the definition alone. The script is what changes.
- "Modified" without naming the file. ph should list the changed files.

## Not run

- Anything after a login: the skill in use, other hook events, publishing.
- Claude Code's own screens. It first asks to trust the folder, and I do not approve prompts in Claude apps. So its "Will install" list and how it shows a failed hook are not seen.
- Other versions of either program, and Claude Code's automatic updates.
