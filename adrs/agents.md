# Agents and control

Scope: `src/notify.rs` and `src/notify/cli.rs`, `helper/`, `src/agents.rs`, `src/index.rs` and `src/find.rs` (past sessions and the finder), `src/temp.rs`, `src/quick.rs` and `src/core/temp.rs` (temporary work), `src/auto.rs`, `src/auto/` and `src/core/auto.rs` (automations), `src/lead.rs`, `src/lead.md`, `src/lead/` and `src/mandate.md` (the phantom), `src/core/asks.rs` (who may do what), `src/core/tell.rs` (messages, and a yes under the mandate), `src/permit.rs`, `src/core/permit.rs` and `src/core/dialog.rs` (questions that the Phactory Floor answers), `src/core/mac.rs` and `src/heavy.rs` (the Mac), `src/main.rs` and `src/rows.rs` (the `ph` commands and the table of them), `src/skill.md` and `skills/ph/SKILL.md`, `tools/skill-eval/`, the pieces of `src/setup.rs` that touch his agents (`--agents`, `--notify`, `--hook`, `--trust`), `ph hook` in `src/client.rs`, and the status, attention, session and restore parts of the core: `src/core.rs` (`Core::set_status`, `Core::reported`, `Core::turn_ended`, `Core::next_needy`), `src/core/children.rs` (subagents), `src/core/pane.rs` (`Core::learn`, `Core::fg_agent`), `src/core/render.rs` (`Core::shown`), `src/core/requests.rs` (`Core::wait`) and `src/core/saved.rs` (`Core::restore`).

phactory is built around agent sessions: every pane running Claude Code, Codex or Copilot carries a mark for its state, the owner can jump to the agent waiting longest for him, agents come back after a restart, and agents drive panes with the same `ph` commands he uses. Status must come from the agent itself, never from guessing at the screen, and all that ph puts into an agent's settings are four hooks of Claude Code, for what its report does not say, and the rules by which it asks before five acts (both below). What works with which of the three, and how we know, is one table: [docs/agents-support.md](../docs/agents-support.md). The reasoning is in ADR-003 of the design record.

**On this page:** [Status comes from the agent's own OSC 7501 report](#status-comes-from-the-agents-own-osc-7501-report), [A turn that has ended is his turn, whatever runs behind it](#a-turn-that-has-ended-is-his-turn-whatever-runs-behind-it), [Subagents are a number on their agent's row, and one that waits makes the pane wait](#subagents-are-a-number-on-their-agents-row-and-one-that-waits-makes-the-pane-wait), [A session says that it needs him](#a-session-says-that-it-needs-him), [One state per pane, and what the owner sees of it](#one-state-per-pane-and-what-the-owner-sees-of-it), [Next-needs-me picks the pane waiting longest](#next-needs-me-picks-the-pane-waiting-longest), [Every row of the list has a notification, and nothing else has one](#every-row-of-the-list-has-a-notification-and-nothing-else-has-one), [Notifications begin as a log](#notifications-begin-as-a-log), [One notification per event, also with a hook of his own](#one-notification-per-event-also-with-a-hook-of-his-own), [An app of our own shows the notifications, once per notification](#an-app-of-our-own-shows-the-notifications-once-per-notification), [A known agent is a process name in the pane's foreground job](#a-known-agent-is-a-process-name-in-the-panes-foreground-job), [The daemon finds each agent's session from the agent's own files](#the-daemon-finds-each-agents-session-from-the-agents-own-files), [Agents come back by typing their resume command into a shell](#agents-come-back-by-typing-their-resume-command-into-a-shell), [Past sessions are indexed in one plain file](#past-sessions-are-indexed-in-one-plain-file), [Sessions that agents ran by themselves are hidden](#sessions-that-agents-ran-by-themselves-are-hidden), [A project is derived, never listed](#a-project-is-derived-never-listed), [Opening a session goes to it, or resumes it once](#opening-a-session-goes-to-it-or-resumes-it-once), [The palette is fzf over the ph commands](#the-palette-is-fzf-over-the-ph-commands), [A quick prompt runs in the popup, and he takes it out](#a-quick-prompt-runs-in-the-popup-and-he-takes-it-out), [Temporary is a property of the pane, and a note on its session](#temporary-is-a-property-of-the-pane-and-a-note-on-its-session), [Closing a temporary pane discards it, and a day later it is deleted](#closing-a-temporary-pane-discards-it-and-a-day-later-it-is-deleted), [Moving one to a folder leaves a link](#moving-one-to-a-folder-leaves-a-link), [One link between sessions](#one-link-between-sessions), [A pane remembers the pane whose command opened it](#a-pane-remembers-the-pane-whose-command-opened-it), [ph is the clock of an automation, and the agent does the rest](#ph-is-the-clock-of-an-automation-and-the-agent-does-the-rest), [A run is an ordinary pane, and leaves a line and a folder](#a-run-is-an-ordinary-pane-and-leaves-a-line-and-a-folder), [The phantom is Claude Code itself, and looks](#the-phantom-is-claude-code-itself-and-looks), [The commands are everything the keys and the mouse do, for the owner and for agents alike](#the-commands-are-everything-the-keys-and-the-mouse-do-for-the-owner-and-for-agents-alike), [Waiting is an event, and says when it is hopeless](#waiting-is-an-event-and-says-when-it-is-hopeless), [The skill is generated, and a setup step tells every agent where it is](#the-skill-is-generated-and-a-setup-step-tells-every-agent-where-it-is).

## Status comes from the agent's own OSC 7501 report

Claude Code and Codex report their state with OSC 7501 (`ESC ] 7501 ; state=...[:kind=...][:msg=<base64>] ESC \`). libghostty-vt parses it and calls `Effects::program_status`; only the root record (an empty id) is the agent's own state, and those with an id are its children (below). `Core::set_status` stores the state, kind (permission, question, auth) and the agent's message. Claude Code's hooks add the end of a turn (next section). Three other signals end a state: a shell prompt mark (OSC 133;A) in the pane's output sets it to `none`, since the agent that ran there is gone; so does `Core::learn`, which looks at the pane's processes a second after it printed, when whoever reported the state is gone, for shells that print no mark; and the pane's own program ending badly in a pane that stays (`engine.md`) sets `error`. The screen is never read to guess a state. The library drops a report whole when its decoded message has a newline in it, as the protocol's specification demands, or is over 2,048 bytes; neither agent sends one (Claude Code folds newlines into spaces, Codex sends no message), so nothing is done about it.

**The state belongs to who reported it** (`Pane::reporter`), for as long as that lives. Output does not say which process wrote it, so ph notes the job in front when a report comes, and the known agent in it if there is one. A job that had reported before an agent came into it stays the reporter: a program of his own that reports for itself and starts `claude` in its own process group keeps its state when that ends. Cleared then, `ph wait` would say that the agent has quit though the program lives (`j10`). What cannot be told apart: a program whose first report comes while its agent runs is taken for the agent, until it reports again.

**The agent of a job is the oldest process there with an agent's name** (`Core::fg_agent`, `r14`). An agent forks for each program it starts, and until the fork becomes that program it has the agent's name; macOS lists the newest process first. By the first in the list a report that comes at such a moment would belong to a process that is gone an instant later, and the next output of the pane would set the state to `none`: the agent `unknown` until its next turn, and refused by `ph tell`. A new worker that had begun on its brief had `quit` a second after it, and the phantom was woken for it (`k51`). Agents start most programs as they come up, so it struck resumed ones: `engine-3d` was idle and then unknown after each of five restarts, 1 second to an hour later.

Why: the agent's own report is the only source that is exact and needs nothing installed; a prompt mark is the cheap proof that it has exited.

## A turn that has ended is his turn, whatever runs behind it

Claude Code's root record stays `working` while a background command, a monitor or a subagent runs, on purpose (its changelog: "a session waiting on them shows as working instead of done"). So it says nothing when it has replied and waits for him, and he would hear nothing of the sessions that matter most, those that lead subagents. The records with ids are the things behind it, not the turn. Two hooks of Claude Code tell ph instead: `Stop`, which runs at the end of every turn of the main agent and lists `background_tasks`, and `UserPromptSubmit`, which runs at the start of every turn, also of one that a subagent's result starts.

After a `Stop` with something behind it the pane is `done` (`Core::turn_ended`), its message is `2 things still running`, and `working` is not believed until the next turn begins (`Core::reported`). A pane that asks him something stays `blocked`. Any other report of the agent counts as always. Tab, title, sidebar, logo and `ph ls` follow from the state; there is no state of its own for it, and `ph wait` ends there too. Without the hooks such a pane shows `working`.

The hooks run `ph hook` in the background (`async`), so no turn waits for them. It does nothing outside a pane of ph or for a `claude -p` inside another agent, prints nothing and never fails. `ph setup --notify` adds them to `settings.json`, which it reads and writes as JSON, so all that the file says stays and its layout does not. `--undo notify` takes them out again and gives the old layout back if the file says the same as before (`s10`).

Why hooks: they are documented. The message of the root record changes at that moment, but that is prose of one version; the session file stays `busy` with subagents; the transcript has the count, but would have to be watched. `idle_prompt` is not sent while a subagent runs.

Codex reports `done` at the end of a turn also with a terminal or a subagent running behind it, so it has no such gap. Copilot reports too, since a version between 1.0.130 and 1.0.130-6: idle, working, and blocked for a permission or a question.

Not covered: a turn he breaks off with Escape while something runs behind it shows `working`, since `Stop` does not run then; he is at the pane.

## Subagents are a number on their agent's row, and one that waits makes the pane wait

The owner, 2026-12-25: "when you run multiple subagents here, they are actually not visible in phactory ... I believe that is actually a blind spot. We should be able to engage with all sessions and track them to understand what is running." Claude Code had sent ph a record for each of them all along, and ph dropped every record with an id. Now `src/core/children.rs` keeps them on the pane (`Pane::children`): id, name, state, question, since when.

- **Three levels of detail, and ph has the first two.** What he needs to see what goes on: the number on the row (`client.md`) and that one waits. What an agent needs of the agents it works with: `children` in `ph ls --json`. The full trace stays in each agent's own files, and a subagent's result with the agent that started it; ph copies neither.
- **A child that waits makes its pane `blocked`** (`Core::settle`), so that all that finds a waiting pane finds it: `C-a n`, the counts, the tab, a closed heading, `ph wait`, a notification. What the agent said of itself is kept apart (`Pane::own`) and comes back when the child has its answer. The message has the child's name first.
- **The third hook, `PermissionRequest`, says which child.** Claude Code's own record says `blocked` when a subagent asks, but not whose question it is, and the subagent's record says `working`. The hook has the id. Its question is written as the record writes it, and equal words make the two one question, so he is told once. If the words are not equal, as with a tool whose record we have not seen, the pane says what it said before: the question without a name.
- **While a hook of his own holds a question** Claude Code says only `working`. The child that ph knows to wait makes the pane `blocked` there too.
- **When a question is over** the agent's own record says it: no hook comes after a "No". If his own hook answered, Claude Code's record never changes, and ph hears it with the child's end. Until then the pane says `blocked` although the child works. `PostToolUse` would say it sooner, but would start `ph hook` at every tool call of every session. We chose the wait. An answer from the board is known at once, since ph gave it.
- **The list cannot only grow.** Claude Code stays `working` while anything runs behind it, so its `done` or `idle` ends all children, also one whose end was never said. So does the end of the agent. There is no time limit, since a subagent can work for an hour without a word.
- **No tree.** The records have no parent, so a nested subagent looks like any other, and one that waits for its own child is gone from the list until that is done: the number goes down and up. It counts what Claude Code reports, which has been seen to include background commands.
- **A record with an id and no name is no subagent.** Codex asks "Hooks need review" that way before it reports anything of itself, and its row said nothing while it waited. It makes the pane `blocked` and is not counted.

Codex and Copilot report no children. Codex's hooks have a subagent's id, but he would have to trust them, and its name is not there.

Left open on purpose, and nothing here stands in the way: opening a subagent (a child has the id that is in its transcript's file name), and panes that are hidden. All verified with the recorded records and a fake agent (`b01` to `b03`), not with a real one.

## A session says that it needs him


- **It is `blocked` with a kind of its own, and no new state,** so all that finds a waiting pane finds it: the colour, `C-a n`, the counts, a closed heading, the notification with its sound and button, `ph wait`. The reason is the whole text.
- **It does not stop the work.** While the agent works the pane stays `working`, in its colour, with the reason on its row, and counts as waiting all the same: "I go on, but I want 4 downloads".
- **It stays until he answers,** which is Enter typed there by him. To look at it is no answer, nor is a letter, nor what another agent sends: a phantom with news for the session must not take his question away. An Enter that answers a permission answers only that. The session takes it back with `ph needs --done`, when it is settled in another way. It outlives a restart of ph.
- **What we could not tell:** Enter with something else than the answer ends it too. ph does not read what he types.

- **It can say what a yes and a no would change** (`--yes`, `--no`), since a question that names both is answered faster. Two fields beside the need, optional.

**The end of a worker goes to the session that started it** (`Core::tell_starter`), as a message, since the owner decided on 27 December 2026 that it is not his to read. It begins a turn there, which costs tokens, so one that waits for the worker anyway is not told twice. If the starter is gone the phantom has it, as every end.

**And that its work is done, with what shows it:** `ph done "41 tests pass, committed abc123"` (`Core::says_done`). To ph a finished turn, a question in words and a silent stop looked alike. The proof is the pane's message once the turn is over, so the row, `ph wait --any` and the phantom have it with nothing new to draw, and the next turn takes it away. An end without it is told to the phantom as "it did not say how it ended". Rejected: `ph needs --done "..."`, since that takes a need back, and a state of its own. It is a trial: the owner, 26 December 2026, "let's take it as a trial, and let's actually revisit in a day or two". To count it: lines with `done` in `~/.ph/log.jsonl` against those with `"state":"done"`. The row under TO READ has the proof as its words and is kept in a file, so it is there after a restart until he opens it; the field in `ph ls --json` is not. "Stuck" is `ph needs`.

**A prompt that no record tells of.** Claude Code's sandbox asks about a host without a word in its record, and the pane said `done`. The fourth hook, `Notification`, hears of every prompt, six seconds late, and counts only where the pane does not wait already (`Core::prompts`). No one says when it is over, so any key in the pane ends it, and so does the agent's next record.

## Only the host user's keyboard answers a question

While a session's dialog is open (`Pane::at_prompt`), ph types nothing into its pane but keys from a window of a terminal app (`Pane::keyboard_only`, `Core::hand`, `proc::window`, `proc::signed`). `ph send` is refused with the reason, also from the pane itself and from the session that started it. No session presses keys in another's open question.

**Copilot is typed to at its line** (`Core::no_line`, `at09`). It reports `idle` from its start on, also while it draws and while it asks something in a frame. So a message, `ph send` and ph's own word to go on enter it only while the line to type in is on its screen: `❯` at the left edge in the last 8 rows, with no frame after it. The keyboard of the host user types there at any time. Rejected: to know its questions by their words, since it says `idle` 2 seconds before the first one is drawn. If a later version draws its line otherwise, nothing is typed, and the sender is told why. Codex says `blocked` with its questions, and nothing before.

Why: a spike with the real Claude Code that day ran two commands without them. One was `ph send p7 --key Enter` from another pane, the other a window that a program had opened for itself and typed the yes into.

- **The kernel says who a client is,** and not the client: the pid at the other end, and its parents up to a terminal app. What was cut loose from its parent, runs below ph, or sits on a terminal that a program made (`script`, tmux) is not the keyboard.
- **What is a terminal app is said by who signed the program that runs,** and not by its path, which any program can choose. ph goes up from the client to the first program that calls itself one of the list (`TERMINALS`), and macOS's own `codesign` says whether that running process is signed with the app's name by its team: Ghostty, iTerm2 and Terminal by theirs, the others by any developer whom Apple knows, since their teams were not looked up. The app's folder is not asked: with an icon of one's own on it, as Ghostty's setting `macos-icon` puts there, the folder is no more as it was signed, and the program is.
- **Keys in iTerm2 answer no question for now** (`proc::SERVER`). iTerm2 keeps its windows in a server of its own, `iTermServer`, which is signed as the app is, and which any program can start and have open a terminal. So that server says nothing of who types, and the status line says so in a sentence at the first key. The way back, a piece of its own: count the server only while the other end of its socket is a running iTerm2 that is signed as such.
- **It is never refused without a word.** The question takes a tenth of a second, seconds on a busy Mac, so it runs beside the window that opens (`Core::ask_whose`). A key before the answer, or when macOS could not say, does nothing in a session's question, the status line says why, and ph asks again at that key. The log has a line for each window. The result is read from the output of `codesign`, since the daemon collects every child that ends and its exit code could be lost.
- **The price:** inside tmux or ssh, and in a terminal app that ph does not know, a question can be seen and not answered. The status line says why. The list is in `is_terminal`.
- **A coordinator no longer answers its worker's dialog.** The skill had taught that.
- All attacks that were tried are in `at01`, with stand-ins for the agent.

## What cannot be taken back is asked on a card of the Phactory Floor

The host user, 27 December 2026: "how do we make it such that these requests can be surfaced in this session so i can review and approve here properly?" And on 28 December, with their yes: "it shoudl be directly tied to the factory floor card. Not something that ph does on demand. [...] So that this explicitly triggers a user consent step." `src/permit.rs` has the hook, `src/core/permit.rs` what is held and whose answer counts.

- **For these five the card comes only from Claude Code's own question.** No session can put one up, no command of ph answers one, and no yes is kept for later. A session gets the act ready and runs it.
- **The hook decides, not keys on a screen.** The daemon keeps the hook's request open, and its reply is the decision. So the answer reaches the very question that was shown. Keys typed into a dialog could land on the next one, or on "always allow". It never returns `updatedPermissions`, so no rule can come of it.
- **Whose answer counts:** that of the Floor's own process, in the pane that ph itself opened beside the phantom (`Pane::floor`), since any session can start a program with the same words. `layout.json` does not say which pane that is, since any session can write into it: after a restart ph starts its own program anew in the place beside the phantom. The answer counts not of one that it starts, within 5 seconds of a key or a click of the host user's own keyboard there (`Pane::hand`), and only with the text of the question letter by letter.
- **Rejected: a code typed in the phantom's chat,** as it was first built. It needs a model to read it, and anything that types into the chat would say yes.
- **Rejected: a card that a session writes before the act.** Then ph would keep a yes and hand it out later, and what it was for could change in between.
- **ph holds only for a Floor that said it can answer** (the request `answer` with `ready`). A subagent that runs behind its agent shows no dialog while the hook waits, so a question that nobody can answer must not be held.
- **The question stands in both places,** seen with the real Claude Code 2.1.358 from 0.6 s after the call on, and what answers first counts. ph lets go when the host user comes to the pane or anything there moves on, or a later yes would stand in the ledger for a command that has run already.
- **While it waits the session stands still** at that command, a day at most.
- **A yes is for the command, not for what it finds.** The card shows the commit of the moment of asking. A yes to `git push --force` allows what stands there when it runs, so a commit made in between goes out with it. The target is shown for a plain `git push` only, since a wrong one is worse than none.

Tested with stand-ins (`at02` to `at04`, `s10`). On 28 December the real Claude Code and the real Floor did it with a scripted model and repositories on the disk: yes, no, once, and its own pane without ph, without the Floor and after the Floor was killed. Not tried with them: a subagent, a restart of ph while a card waits, and the commands of `gh`.

## A yes on a card does whatever is needed

No card sends them to a tab to type. It is still their own key that decides, by the same proof as above, and Claude Code's check stays on.

- **Words for a session** (the request `enter`, `src/core/tell.rs`): the text on the card goes into the pane as their own line, and a sentence behind it says that it was given by their key on that card, so that the session and Claude Code's check read what is true. It goes by the way of a yes under the mandate: never held for later, never into a question or a half written line, and what the session needed them for is over once it is taken. If it cannot go in, nothing is typed, and the card keeps it.
- **A dialog on the screen** (`src/core/dialog.rs`): read from the pane, whole, with the key that it has for yes and for no. The keys are pressed only if the dialog still stands there letter by letter as the card showed it. Yes is never the answer that allows more than this once.
- **Which dialogs:** permission dialogs with a plain Yes, "trust this folder", and "Run anyway?", which Claude Code shows after a block of its auto mode once the turn has ended: only as the frame directly above its input box, since a session may quote one. Any other, or one that does not fit on its screen, has no card: a guess would press the wrong key. The words are those of Claude Code 2.1.358, and with a version that draws them otherwise there is no card, and not a wrong one.
- **A block whose question has left the screen** (`src/core/recent.rs`), since the session went on, keeps its card. A yes opens Claude Code's own list, `/permissions` with "Recently blocked", right after their key, looks for the very call that the card showed, to the letter, presses `r` there and closes it. That lets Claude try it once more, with no rule, and its check looks at it again. If the call is not there, is cut, the session works or a line of theirs stands there, nothing is pressed. "Always allow" is never touched. The card goes when they answered in the tab, or the session has ended; ph does not know if the session has done the same thing since in another way, and Claude decides whether it tries again.
- **Codex asks in the same way** (as 0.180.0 draws it): whether a folder is trusted, and whether a command may run. Yes is "Yes, proceed", never "don't ask again"; its no is Escape, which cancels the command, or leaves the folder untrusted with the session at Codex's list of agents. Where a dialog has only a yes that is remembered, as both agents have for trust, the entry says so (`lasting`). Its questions for edits and for the network were not seen yet and have no card. Copilot, by our notes, does not say that it asks, so it has neither a row nor a card.
- **Rejected: a flag of Claude Code's that hands its questions on.** `--permission-prompt-tool` works only without a window, and the permission relay of `--channels` is a preview that an organization has to turn on. Neither is documented to answer a block of auto mode.

- **A row for a question goes with its agent.** After "Trust this folder?" Claude Code says nothing for a moment, and the row stayed for good, also after a no, and led to an empty shell.

Tested with stand-ins (`at05`, `at06`). On 28 December with the real Claude Code and the real Floor: a yes and a no went in as the user's own line, a text that had changed and a half written line kept everything out, "Trust this folder?" had its card within a second and yes and no did what they say, and "Run anyway?" had its card a second after it stood there and a no on it pressed `ctrl+x d`. The yes was not pressed there: to overrule the real check is for the host user's own key, also in a trial. After "No, exit" the pane says `ended with 1`, since Claude Code ends so. The look once a second costs nothing that shows: 0.04 to 0.06 s of CPU in 30 s with 28 panes and a Floor, 0.04 to 0.05 s without it.

Later on the same day (`at07`, `at08`): with the real Claude Code the card stayed when the question had gone, and ph opened its list, found the call and closed it again, with a ph that leaves out only the `r`. With the real Codex and the real Floor trust and a command were answered with yes and no, 10 of 10, and no rule was left.

## One state per pane, and what the owner sees of it

A pane's state is one of none, idle, working, blocked, done or error. What is drawn and listed is `Core::shown`: a done becomes idle once the owner has seen it, an agent with no report yet is `unknown`, and a pane with no report and no known agent (a shell, an editor) is `none`, drawn with no logo and no mark. Unknown is never shown as idle. A done or error that arrives while the owner is not looking at the pane is `unseen` until he is (`Core::visible`, `Core::mark_seen`). A tab shows the most urgent of its panes in the order of `State` (`src/state.rs`): blocked, error, done, working, unknown, idle.

Why: "nothing to report" and "idle" mean different things to someone deciding where to look, and a shell is not a problem to flag.

## Next-needs-me picks the pane waiting longest

`C-a n` (and the `next-needy` request) goes round the panes that wait for the owner: blocked, error, done while unseen, and one that needs him while it works, which are the ones the status line counts. Only unread rows of the sidebar count. The order is: what holds up work, what broke off, what is to read, and in each the longest wait first (`Core::urgency`, `client.md`). By the time alone, with many hidden sessions, he would go through finished work before a question. `Core::jumped` keeps the place in the round as that of the pane jumped to last, because that pane may have left the round by being looked at.

**The phantom fills that list** with `ph waiting --add`, `--look`, `--change` and `--drop` (`client.md`, The sidebar). Flags of the command that shows it, and no command of their own: one word for the list, and an agent that is not the phantom needs none of them.

**`ph waiting` is the sidebar's list,** the newest first, with the reason and since when. It is made from the rows of `src/core/inbox.rs`, which outlive the state of the panes, and not from the log of notifications: that says what was sent, and not whether he has settled it since, and what the tab in front kept quiet has to be there too. `ph notify log` stays the log.

Why: the owner runs many agents at once, and the one that has waited longest for him should be the next one he sees. With several waiting he has to be able to reach each of them with the same key; so it is a round with a place in it, or blocked before done would show him the same blocked panes for ever.

## Every row of the list has a notification, and nothing else has one

The owner, 27 December 2026: "any notifications that i get should get banners. no choosing of one vs other. etc." What is worth his attention is decided once, by what becomes a row (`client.md`, The sidebar), and no longer a second time by `notify::decide`. So `Core::comes`, and the end of a snooze or of what the phantom held, tell `notify` of a row (`Core::announce`), and a change of state does not. `docs/protocol.md` section 11 has the details.

- **One per row.** The same row said again has none, nor in other words of the phantom's: it is the same question. One that he made unread himself has none either.
- **What has one too,** since it is a row: a hidden session that only finished, and a program that failed where no agent was seen.
- **What had one and was no row is a row now** (`Core::auto_row`): that an automation missed its time, and that a command of one has ended well.
- **Silent after a restart** for every row that was there before. Only one that enters after it has a notification.
- **A question waits 6 s,** the setting `wait`, and the end of a turn 2 s (`notify::SETTLE`), so that one he deals with at once does not interrupt him.

**The end of the work is the news, not the first reply.** An agent with work behind it ends a turn each time a piece of that comes back, many times an hour. Such a turn is a row, but its notification waits for the end with nothing behind it (`replied, and work goes on behind it` in the log): `finished after 11 min`, with the time that its background work took. An alert at the first reply would bring him the acknowledgement of an agent that leads workers, and never its result. Turns that an agent starts by itself after that are the same row until he has been at the pane.

**It goes when it is settled:** its row is read or snoozed, he comes to the pane from elsewhere (`Core::came_to`) or types in it, or has given the agent new work. Never in its first 5 seconds (`notify::SHOWN`), because macOS thinks for up to 4 before it shows one, and never shows one that was cleared meanwhile. Being in the pane already does not take it away. When the pane closes, the mode changes or with `ph kill-server` it goes at once.

**Many at once share one.** Three notifications from the last minute can be up side by side; the rows after them share one, which counts once and leads to the one that has waited longest.

The core also tells `notify` when an agent works, for the time that a notification says, that he came to a pane or typed in it, and that it closed. That time is only its working time, not the time it waited for an answer.

Why: one place decides what reaches him. Two rules, one for the list and one for notifications, had drifted apart: a row without a notification, and a notification of what the phantom was seeing to.

## Notifications begin as a log



Why: he can look at a few of his own days and set the rule before it interrupts him.

## One notification per event, also with a hook of his own


Why: exactly one of the two must tell him, and a setting of ph does that without a change of his script. What it costs: a click on his notification does not lead to the pane. Who wants that puts `[ -n "$PH_PANE" ] && exit 0` near the top of the script himself.

## An app of our own shows the notifications, once per notification

macOS takes notifications only from an app bundle with an identifier. `helper/` is a small Rust program, a crate of its own with its own lock file, that `make helper` wraps into φactory.app (`dev.phiactory.notify`). It decides nothing. The daemon runs it once for each notification to show or take away, from one thread, so that they stay in order and the core never waits. When a notification is clicked macOS starts the app again; it sends `focus` to the socket whose path the notification carries, then has Ghostty raise the window (below). A notification is named after its pane, so the next one of that pane takes its place.

**The click shows the pane and raises its window.** `focus` without a `from` also takes away what of ph's own would cover the pane: the overview, the palette, the sidebar's hold on the keys (`Core::uncover`). A popup he runs something in stays, and the status line says where the pane is. It answers with the terminal device of the Ghostty window that shows it: a client whose terminal calls itself Ghostty sends its device when it attaches, and of several the one he last typed in or came to counts. The app then has Ghostty focus the terminal with that `tty`, through Ghostty 1.4's scripting dictionary, which brings its window, tab and split to the front. That is an Apple event, so macOS asks him once whether φactory may control Ghostty, which he chose. The app sends it itself, not `osascript`, so the permission is φactory's own. If he refuses, or Ghostty has no such terminal, the app opens Ghostty by its bundle identifier, which does nothing when Ghostty is in front already with another window, and `ph notify` says what was in the way. The ways that need no permission do not work; they are in `kb/concepts/banners-on-macos.md`. The app is not signed with the hardened runtime, so it needs no entitlement for this, only `NSAppleEventsUsageDescription`. No worker may send Ghostty such an event, so only he can try a real click.

It uses `objc2`, `block2`, `objc2-foundation` and `objc2-user-notifications`: one family of bindings made from Apple's headers, with only the needed features built.

**Installing it is a part of `ph setup --notify`.** `make install` puts the app in `share/ph/` beside the `bin/` that has `ph`; that one is taken first, and else the one in `target/helper`, which ph builds only if it is itself the build of that repository. So once it is installed, a folder he happens to be in cannot offer another app to sign. ph copies it to `~/.ph/`, signs the copy, and starts it once through `open`, because macOS answers nothing to an app it does not know. It signs with an Apple Development identity only if there is exactly one, after naming it, and only by his yes, `--sign` or the profile `full`. Else the ad hoc signature of the build stays, and if that does not hold on this Mac the copy is signed ad hoc again, which needs no keychain. `--ad-hoc` does not even look for an identity, and is what `ph setup --check` names to someone who has not set ph up. If macOS refuses the app, ph says so and notifications stay off. Signing changes the program, so a sum in `Info.plist` says which build is installed.

**What a notification looks like.** Its icon is φ in the look's colours, its title the tab and the agent (with the folder, if the tab has two of that agent, or he can't tell which to click), its subtitle the state as a face, a mark and a word (`draw::label`), its text what the agent wants. A blocked agent's has a button, "Go to it", which does what a click does. macOS allows a small picture, a sound and more buttons besides, and no colours, fonts or layout. Subtitle and button reach the app in the environment, so that an app and a daemon of different versions still work together.

**No answering from a notification.** A button "Allow" or a text field could send keys to the pane. It is not built: a notification shows a part of the question, the pane may show another by the time he clicks, and nothing types into an agent's permission prompt unless he does it there.

Why once per notification and not one process with a pipe: nothing has to be kept alive, and a click works whether or not the daemon was restarted in between. Showing one takes 30 ms. Why not `terminal-notifier`: he wants notifications with our own name, icon and entry in the settings.

**Not built: reaching him away from the desk.** The one place for it is in `Notify::send`, marked by a comment, where a decision has become a title and a text: another program would be run with the same words. It would need a rule for "away" (his keyboard idle, or the screen locked), which focus events do not tell, a service with its secret in a file of his, and a setting. For Claude Code its own push to the phone exists already.

## A known agent is a process name in the pane's foreground job

`Core::fg_agent` lists the whole foreground process group on the pane's pty (`pty::foreground`, `proc::group`) and looks for a process named `claude`, `claude.exe`, `codex` or `copilot` (`agents::kind`). The program shown for the pane is that agent's name if one is found, else the job leader's.

Why: the owner starts agents through shell functions and wrappers, so the leader of the job is often not the agent; macOS names a process after the binary, not the command typed.

## The daemon finds each agent's session from the agent's own files


Why: the owner starts agents by hand, with his own profiles, and the session must be found without changing how he starts them; a polling timer would keep an idle daemon awake.

## Agents come back by typing their resume command into a shell

On restore, a pane where an agent session was last seen comes back as a shell in its folder with the resume command typed into it, followed by Enter. An agent started by `ph new ... --session-id X` comes back as its own program with `--resume X`, or as it was started if nothing was said in it. A restored pane keeps the saved session until an agent is seen running in it (`Pane::resuming`), so a resume that fails (the agent's binary briefly missing during an update) is tried again at the next restore. An agent that exited on its own is forgotten the next time the pane is looked at.

A session in which nothing was said has no transcript: Claude Code and Codex write the first line with the first prompt, and refuse to resume without one ("No conversation found with session ID"). `agents::Session::back` looks for the transcript when the daemon starts, and if there is none begins the agent again in its folder, Claude Code under the same id and Copilot without one. Codex names no session before the first prompt (0.177.3, tried on 2026-12-23), so ph never learns of one, and that pane comes back as a shell.

Why: typing the command into the owner's own shell resumes the agent through his functions and profiles, exactly as if he had typed it.

**A resumed agent has the options it was started with** (`agents::Options`, `r15`, `r16`). By a bare `claude --resume ID` it would take the host user's defaults: one started with `--permission-mode default` came back in auto mode, without a word. So ph reads the agent's command line while it runs and puts its options into the resume command. They are in a list in `src/agents.rs`:

| | Given again | Not given again |
|---|---|---|
| Claude Code | what it may do (`--permission-mode`, `--dangerously-skip-permissions`, `--allowedTools`, `--disallowedTools`, `--tools`, `--restricted`), what it reads (`--settings`, `--setting-sources`, `--add-dir`, `--mcp-config`, `--plugin-dir`, `--system-prompt`), its model and effort, `--name` (with the name it has now) | the first prompt, `--session-id`, `--resume`, `--continue`, `--print`, `--fork-session`; what makes something new or opens a way in (`--worktree`, `--bg`, `--cloud`, `--remote-control`); `--append-system-prompt` and `--append-system-prompt-file` |
| Codex | `--sandbox`, `--ask-for-approval`, the bypass, `--approve-for-me`, `--model`, `--profile`, `-c`, `--enable`, `--disable`, `--add-dir`, `--search` | the first prompt, `--image`, `--cd` |
| Copilot | nothing yet | all: it is resumed without options |

- An option that is not in the list is left out, and `daemon.log` names it once, without its value. A list of what to leave out would be shorter, but an option we have never heard of could then do its work twice. A bypass of the permissions is only there if it was in the command line of that session.
- The text of the level comes from `told::again` as before, once. A text of his own for the end of the system prompt comes back only for an agent that ph started with `--session-id`, whose command line is in the layout.
- **His rules in `resume.conf` are still the command**, and the options are added to it. One that the rule names itself stays as the rule has it.
- What he changed while it ran (the mode with Shift+Tab, `/model`) is not in the command line: it comes back as it was started.
- An agent started with `--session-id X` is resumed without its first prompt too, which it had again before.
- A run of `ph auto` that goes on has the model that the automation has now, once (`temp::command`).
- Tried with a stand-in, not with the real agents. The options and what they take are from `claude --help` (2.1.358) and `codex resume --help`.

## Past sessions are indexed in one plain file

`src/index.rs` keeps `~/.ph/index/sessions.jsonl` (folder 0700, file 0600): one line of JSON per transcript of Claude Code (`projects/<folder>/<id>.jsonl`) and Codex (`sessions/YYYY/MM/DD/rollout-*.jsonl`). A line has the agent, id, folder, project, first and last time, title, every prompt the owner typed (4,000 characters of each), how the last answer began, and how far the transcript was read. Left out are what tools printed (most of the bytes, and it matches every search), the agent's other answers, its thinking, and Claude Code's subagents. Past sessions of Copilot are not in it. The stores are `~/.claude`, `~/.codex`, what `CLAUDE_CONFIG_DIR` and `CODEX_HOME` say, and every folder a command in `resume.conf` sets. They are only read.



Why: the spike's SQLite with full-text search answers in 5 ms, but at this size nobody can feel the difference, and it costs a dependency, a schema and a binary file. A file of lines can be read by anyone, written whole and renamed, and deleted without harm. If there are ever 50,000 sessions or answers are to be searched too, SQLite is the next step, and only `index.rs` changes.

## Sessions that agents ran by themselves are hidden

`claude -p`, `codex exec`, SDK runs and Codex subagents are in the index, but `ph find` shows them only with `--all` or while they are open in a pane, and they do not make a project recent.


## A project is derived, never listed

A folder's project is the repository it is in; a worktree belongs to the repository it was made from, also after the worktree is gone. Without a repository it is the folder itself. `ph find --projects` lists the repositories that sessions and panes were in, and other folders where the owner talked to an agent himself. Folders that are gone and the system's temporary folders are not on it.

Why: his own picker already derived its list, and a list to maintain is one more thing to forget.

## Opening a session goes to it, or resumes it once

`ph open` focuses the pane the session runs in. If it runs nowhere, it opens a shell in the session's folder and types the resume command, as a restore does. That is the command recorded when ph saw it run. For a session ph never saw there is no command line to match, so it is the first `*` rule of `resume.conf`, or the rule that names the agent folder the session is in, or the default with that folder set (`agents::resume_unseen`). A session that Claude Code says is open in another terminal is refused. An `id` with anything but letters, digits, `-` and `_` is refused, because it is typed into a shell. A request from a pane never takes the owner's focus, as for `ph new`.

Why: two agents on one transcript lose messages, and there is one set of rules for how he resumes agents.

## The palette is fzf over the `ph` commands

`ph finder` runs fzf with `ph find` as its list, `ph show` as its preview, and `ph open`'s code for what is picked. `C-a f` gives it a popup (`Core::toggle_popup`, `client.md`), so that no program is resized. The first character typed says what it lists (`find::palette`):

| First | Lists | Enter |
|---|---|---|
| nothing | the panes, those that wait first and the one in front last, then past sessions | goes there, or resumes in a new tab |
| `@` | the same, agents only | the same |
| `/` | the files under the folder of the pane in front: what git would take, or without a repository all but hidden ones | opens it in `$VISUAL` or `$EDITOR` in a new tab; `C-o` types its name into the pane in front |
| `>` | commands on the pane in front | does it |
| `?` | every key; `C-a ?` opens the palette on it | does it, if a key alone does something |

`C-s` and `C-i` open to the right and below, and `C-t`, `C-r` and `C-e` switch to projects, to this project and to what agents ran themselves.

**A command is a key, pressed.** `rows::KEYS` is the one list of ph's keys. `>` shows those of its rows that are about a pane, `?` all, and a pick sends the key to the daemon (`press`, `Core::press`), which does what the key does. So a label and what it runs cannot drift, and there is no second set of commands. Several keys in one row, and keys of a place that must be open first, are only to read.

**Over a quick prompt's agent** the palette is about that agent, and closing it leads back (`Popup::under`).

**The line under the cursor may be old.** Sessions are searched by us at every letter, so the list follows what he types by some 50 ms, and an Enter in that time would run a line he did not ask for. fzf says what was typed (`--print-query`), and if the line is not among what that finds, the first that is counts.

Sessions are searched in all the prompts, the few projects by fzf, which forgives a letter left out, and files by `fzf --filter`.

Why: the owner wants fzf unless we need our own, and one palette with the first character as in VS Code. The overview and the sidebar are drawn by ph (`client.md` says why fzf cannot), so what the three share is not the drawing but the rows and the filter: `rows::Row`, made by `Core::row`, and `rows::Filter`.

**A row begins with what it is called,** and where it is comes after that, dim, in no columns. An agent has the logo of its tool in place of its name, in the colour of its state (`client.md`); without pictures a character, `✻` Claude Code, `⬢` Codex, `∞` Copilot. A past session has it in a quiet grey. It is called what he called it in the agent (`/rename`), else as its tab, else as its folder. A past session is called by its title, which is that name if it has one.

**Where the name is,** seen with the real agents on 2026-12-23. All three write it at once, so `Core::learn` has it a second after the agent said so, and the lists are drawn again:

| Agent | Where |
|---|---|
| Claude Code 2.1.357 | `sessions/<pid>.json`: `name`, his if `nameSource` is `user`; it is there again after `--resume`. Also a `custom-title` line in the transcript |
| Codex 0.180.0 | a line in `session_index.jsonl` with the session's id |
| Copilot 1.0.130 | `session-state/<id>/workspace.yaml`: `name`, his if `user_named` is `true` |

The terminal's title has the name too, but each adds something else to it, and any program can set it.

**One small parser** for what is typed (`Filter::new`): words, all of which must be there, an `@` before them for agents only, and after that also `project=<part of a path>` and `harness=<agent>`, or `tool=`.

## A quick prompt runs in the popup, and he takes it out

`C-a Space` runs `ph quick` in the popup, a small program of ours that draws a box and reads keys (`src/quick.rs`). It is for one of two kinds, an agent or a shell. Tab goes from one to the other, and it always opens on the agent. `C-t` goes round the agents that are installed (`agents::installed`: a program of that name on the daemon's `PATH`), and it always opens on Claude Code: remembering the last one made another tool the default after one use of it. `C-o` drops down the folders (`find::pick_folder`, which is fzf). Enter calls `temp::start`, which makes the folder and asks the daemon for `quick`: the box goes and a shell takes its place in the popup, with `claude "$(/bin/cat '<file with the prompt>')"` typed into it. `C-a s`, `i`, `c` and `!` take that pane out (`Core::take_out`): it moves from the popup into the layout as it is, and nothing is restarted.

**A quick shell** takes the same way, with the text itself typed into the shell in place of an agent's name and prompt, so that it is his own shell with his aliases, and it stays open after the command. With no text only the shell opens. It runs in the folder of the pane he came from, which is the box's own. What he picks with `C-o` counts for both kinds, whatever Tab does after it. In a real folder it is an ordinary pane, and closing it holds nothing. If he picks the temporary folder it is temporary like an agent (below). Escape closes it as it closes a plain popup (`client.md`), and what still runs in it ends. For a day it went to the shell, so that no command could end by mistake; the owner's pick of 25 December 2026: "Escape closes a quick shell, as it closes a plain popup". A line over 1,000 bytes is refused, because macOS cuts one at 1,024 until the new shell reads keys itself. `ph quick --shell COMMAND` does the same from a command, in a new tab.

Why: the owner wants "to be able to call a quick shell" with the key he has (24 December 2026). He asked for Tab to swap the two and for an agent to be the default, so the kind is not remembered.

Why start first and place later: he does not know where he wants an answer before he has seen it.

Why a program in the popup and not a box drawn by the daemon: the box is an ordinary pane that way, so keys, pastes and the cursor work already, the core has no text editor in it, and it runs in any terminal. It is on screen with what was typed 13 to 28 ms after the key, with 22 panes open. Why the prompt goes through a file: the output of a command inside double quotes is not read by the shell again, so nothing in a prompt can run, and the agent gets it as its first argument. Typing it into the agent once that is ready would need to know when that is, and Claude Code asks first whether a new folder is trusted; the argument survives that question (seen in 2.1.356). `ph setup --trust` has him trust `~/.ph` once, and then no quick prompt asks. A single word or a leading dash gets a blank in front, or `update` would be a command of the agent's. Copilot takes its prompt after `-i`.


**Folders in the order he asked for:** a temporary one, which is the default for an agent, the folder of the pane he came from, those of the open sessions, then every project of the finder. A temporary folder is `~/.ph/tmp/<day>-<first words>`, and is no repository.

## Temporary is a property of the pane, and a note on its session

Temporary means one thing: the session has a folder of its own in `~/.ph/tmp`. One started in a real folder is an ordinary session, and closing it only ends the agent. `Pane::temp` is saved with the layout, so it survives a restart. What must be known when no pane has the session is in `~/.ph/sessions.json`, by session id (`temp::Note`): that it is temporary, that it was discarded, the name and folder it was kept with, and the session it was started from. The daemon writes it when it learns, keeps, discards or deletes a session, `ph keep` and `ph tmp restore` when they change something, one at a time by a lock. `index::load` lays the notes over the index. A session in `~/.ph/tmp` is temporary without a note.

A temporary pane marks the first session seen in it and those that the same process goes on with. One he resumes himself in its shell is not marked.

Why a file of its own: the index can be deleted and is made again from the transcripts, and these things are in no transcript.

## Closing a temporary pane discards it, and a day later it is deleted

However it goes, by a key, a click outside the popup, `ph close` or its program ending, `Core::discard` notes its sessions as discarded and, when its programs have ended, `temp::hold` renames its folder and what the agents kept of its sessions (`agents::Session::records`) into `~/.ph/held/<key>/`. So no finder shows it, ours or the agent's own. `ph tmp restore` puts all of it back where it was and resumes the session. After `temp::HELD`, 24 hours, it is deleted. The daemon looks when it starts and every hour (`Core::drop_held`), on a thread of its own.

**Not while another pane works in it** (`Core::works_in`), as a worker that the session started there or a shell: its folder would go from under it, and its work a day later. Then nothing is moved or noted, the status line names that pane, and once it has gone too the folder is one that was left behind, for `ph tmp clean`. The mark does not go over to the other pane: what it runs next would become temporary with it, and be deleted.

Nothing is asked, since nothing is lost at once. What the daemon had in the quick prompt's popup when it stopped is discarded in the same way at the next start. `ph tmp list` shows what was left behind, by `ph kill-server` or in this way, and `ph tmp clean` discards what of it is older than a week.

This is the one place where ph touches what an agent keeps of its sessions, and only files that are of that one session: Claude Code's `<id>.jsonl` and the folder of that name, Codex's rollout, Copilot's `session-state/<id>`. Lines about it in files the agents share between sessions stay (Codex's and Copilot's databases, Claude Code's `history.jsonl`). Only folders directly in `~/.ph/tmp` are ever moved.

Why: he wants a discarded session gone from the folder and from the agent's sessions, so that it is no noise. He confirmed the 24 hours; they are one constant.

## Moving one to a folder leaves a link

`C-o` in the popup (if what runs there is temporary, else the key is the program's), `C-a K` in a pane and `ph keep` take the mark away, give the session a name (the words of its prompt, unless `--name` says one) and move its own folder into the one he picks, or to `~/.ph/kept/<name>`. The picker is the box's list of folders (`ph move-to`), in a popup that lies over the agent's own: `Popup::under` holds that one until the list goes. The old path becomes a link to the new folder, for good. What that does, tried with the real agents on 2026-12-22 against a stand-in for their servers:

| | Claude Code 2.1.356 | Codex 0.177.3 |
|---|---|---|
| Closed, then resumed by id in the new folder | works; asks once whether the folder is trusted. The transcript stays under the old folder's name | works, and goes on in the new folder |
| Running while its folder moves | goes on through the link. Before it writes it asks once, because the link leads outside the folder it was started in; `/cd <new folder>` moves it along | goes on |
| How ph still knows the session | by process id, nothing changes | its rollout names the old folder, so `codex_id` follows the link; without that ph lost the session |

Nothing in an agent's store is written. The new folder is in our note, and the finder and `ph open` use that.

Why a link and not only a move: a running agent and the conversation itself are full of the old path.

## One link between sessions

A session started from a pane where an agent runs remembers that agent's session as its parent: the quick prompt from the pane in front, `ph new`, `ph quick` and `ph open <folder>` from the pane they are typed in. `ph show` says it on both sides. A session that is only opened again gets none.

Why: "where did this come from" is the one question he had; a tree of kinds of relations would have to be kept up.

## A pane remembers the pane whose command opened it

`Pane::about` is one line of what a session is for and where it ends, set by `ph about` or `ph new --about`, by whoever leads it or by itself. ph never makes it up from the screen or the prompt. It is saved with the layout and belongs to the pane, not to the agent's session, so it stays when that is over. The sidebar and the overview cut it to one dim line, over the agent's own message; the JSON has all of it.

`Pane::by` is the pane that asked for a new one, whatever the command was: `ph new`, `quick`, `open`, `popup`, `tmp restore`. For the box of the quick prompt, which has no pane of its own to name, it is the pane under it. It is saved with the layout. `ph ls --json` has its name as `parent` while it is open, and the sidebar and the overview say it on the row, `← factory`. Closing a pane does not close what it opened.

Why: with agents that start agents, "who started this" is the first question about a pane he does not know, and the first an agent has when it cleans up after itself. This link is between panes. The one above is between sessions, and outlives them.

## ph is the clock of an automation, and the agent does the rest

`ph auto` starts an agent on a prompt, or a command, at set times: `hourly`, `daily 07:00`, `weekly sat 09:00`, or five fields of cron, in local time. The owner's words: "at the end this is just thinking about the cron orchestrator. The executor would still be the respective harness". So ph has no rule about what a run may do; that is in the agent's own settings. Making and changing one is a command like any other, so that an agent can do it for him.

**The daemon's own clock.** `Core::look_at_clock` compares the wall clock with what is due when the daemon starts and then at each full minute, and only while there is an automation: without one an idle daemon still never wakes. For each it remembers up to when everything is dealt with (`auto::State::seen`), and notes that before it starts anything. Sleep, a daemon that was not running and a slow minute are then all the same: time has gone by. Every time that passed more than 2 minutes ago gets a line `missed` in the ledger, and one run makes up for all of them. With another schedule, by `ph auto edit` or a change of the file, the old times mean nothing. The timer does not run while the Mac sleeps, so a run comes within a minute of its waking.

Not cron: it leaves out what was due in sleep, and runs outside his login session, without his keychain. Not launchd: it makes up for sleep, but needs files outside `~/.ph` that outlive ph, and no workflow could test it. Both would need ph for the pane anyway. The price is that nothing runs while ph does not, and nothing starts ph at login.

**One file each,** `~/.ph/auto/<name>.conf`, lines of `key = value`; a value goes on in the lines under it that are moved in, for a prompt of more than one. `ph auto add shop/skills/scan.conf` takes one from a repository: `~/.ph/auto/scan.conf` is then a link to it, and is all that ph keeps of it. So the file is read at each run, a commit takes effect, `ph auto edit` changes the file where it is, and there is no copy to go stale. Its `folder` is seen from the file. What belongs to this machine, paused and `seen`, is in `auto/state.json`.

**`--model` takes a whole id.** `opus` is refused, by having no digit in it: a short name means another model after an update, and nobody notices.

**`--skip-if`** is a command run first with `/bin/sh` in the folder. If it exits with 0 there is nothing to do, and no agent is woken for that. It has 60 seconds; then the run begins.

The parser of schedules is ours (`src/auto/when.rs`, one page). A crate for cron brings one for dates as well, and reads no "weekly sat 09:00". When the clocks change, a time that is left out comes an hour later, and one that is there twice counts once.

## A run is an ordinary pane, and leaves a line and a folder

**The pane** is in the tab `auto`, which is made when it is needed, and has the automation's name. Opening it moves neither his focus nor his screen, and a client that attaches while there are only runs gets a tab of its own. Everything else is as for any pane: he can watch it and type in it, and what it asks him reaches him by the notifications there are, under the automation's name. The agent is started as a quick prompt starts it (`temp::command`), with `; exit` behind it, so that the shell says how it ended. In its environment are `PH_RUN_ID`, `PH_AUTO_NAME` and `PH_RUN_DIR`. Two runs of one automation never go on at once: the second is a line `skipped`.

**Its end.** An agent that he can type to does not exit. So a run is over when its agent has ended its turn, with nothing left running behind it, for 2 seconds; or when its program ends, its time limit is over or its pane is closed. A turn that he breaks off is no end. Copilot does not report its state: its run ends by what it writes (next), looked for once a minute, or when it exits. The pane then stays for him to read, until the next run takes its place, unless he is in it, its agent has gone on, or he has moved it to another tab.

**What it says of itself** is in `$PH_RUN_DIR/outcome`: first `ok`, `nothing-to-do`, `failed` or `blocked-on-owner`, then anything: a path that is a file becomes the report, an object in JSON the counters, the first other line the reason. Without the file, 0 or the end of a turn is `ok` and anything else `failed`. What it said does not count when its time limit, a close of its pane or a failure of its agent cut its work short: that is `failed`, with what it had said in the reason (`auto::end`), since an agent writes `ok` and works on. `nothing-to-do` is never shown as a failure: a check that is always red teaches people to ignore red.

**The record** is there for a view to come. `auto/runs.jsonl` has one line for each run, and for each time that was missed or skipped (`auto::Run`; `docs/protocol.md` section 12). A run's line is there from its start and is written again at its end, so a reader never has to put two together. It has what ph knows anyway, and no tokens or git state. `auto/runs/<id>/` has `log`, `outcome`, `prompt` and `run.json`. The log is the pane's text with its history, as much as a pane keeps, written at the end and once a minute until then. Not the raw output: an agent draws its screen again ten times a second, and hours of that can be read by nobody. Nothing deletes old runs yet.

**Cut off by a restart or a crash.** A line with a start and no end, when a daemon starts, is a run that nobody finished. It gets the outcome `interrupted`, and the run begins again once, as a run of its own with `resumed_from`: with the agent's session, by the command that resumes it anywhere in ph, and a prompt that tells it to go on, because a session that comes back alone waits for somebody to type. Without a session it starts from the beginning. `--resume no` leaves it. Its old pane does not come back with the layout. `ph kill-server` ends runs for good.


**Continued is the same run** (`Core::continue_run`): its conversation, its folder and its line, with what was before in `trail`. So a question and its answer stand together, and the count of runs is right. When he writes in its pane himself that is the same (`Core::taken_up`), or his answer would be work that no record has and no restart resumes. What the run said of itself holds until it says something else, so that a question of his in that pane does not end the matter with `ok`. After he has continued a run, one more cut starts it again by itself.

**Overdue** in `ph auto` is one whose last line is `failed`, `interrupted`, `missed` or `skipped`. That one was missed and runs now, and that a command ended well, are rows of what waits for him (`Core::auto_row`), and a run that could not start is an unfinished one, which is a row too.

**Awake.** `caffeinate -i -w <pid of the run's shell>` for as long as a run goes on. It ends with that shell even if the daemon dies, and ph ends it when the agent's turn is over and the shell stays. It does not keep a Mac awake whose lid is closed.

`Trigger` is `clock` or `manual`, a field of its own so that "after another run" and "try again" can come. They are not built. What he sees of automations besides the pane of a run is the list of `C-a a` and the count in the sidebar (`client.md`).

## The phantom is Claude Code itself, and looks

One session runs the others for the owner, behind the φ. It is Claude Code in a pane, in `~/.ph/phantom` (`src/lead.rs`), with a page of text (`src/lead.md`), its rights and hooks. He chose it on 26 December 2026 after five shapes had been tried on one made-up case: "yes lets start with b first".

- **It looks before it says what runs.** Its text had told it to answer from the state that ph gives it. ph sees that a session is busy and not that it is stuck, so it scored 9.5 of 16 and called a session that had failed 23 times "running". With a page that says how to look it scored 15.75. The whole state comes at each start and after a compaction, its rules first and the sessions last, so that the cut at 9,000 characters falls on what `ph ls --screens` gives again. With his words comes one line with the numbers and under it only what differs from what it was last told (`news` in `src/lead.rs`, kept in `.said`): each copy stays in its talk until the next compaction and is read again with every call. A wait is said as a time and not as a count of minutes, so that a line with nothing new is the same text.
- **The look is one call,** `ph ls --screens`: every session by what it wants of him, its subagents, the last commit where it works, the files there if it has ended, the end of its screen, and the automations. It had been a call for the list, one for each screen and one for each folder. The owner, 26 December 2026: "it seems every single step does ask for multiple steps so let's make sure things are fast". The state has the lines of the mandate for the same reason.
- **Its page opens with the names of the hierarchy** and is 93 lines in place of 138: "honestly this is too long". His home configuration reaches the phantom too, and no text of ours says which part of it is not meant for the phantom: he found that superfluous.
- **How to run a project's main session is five defaults and not rules.** He refused six strict ones: "let's be careful from being too prescriptive when we dont know yet the setup".
- **What he says to it is written down by ph** (`lead::note`), in `log.md`, with the time. In a trial it forgot after a new start that he had told a session to stop. Not what another session types in, nor a wait that has ended.
- **One log of what it saw and did,** `log.jsonl`, read with `ph phantom log`, so that a later agent can find out what went wrong. It is made from Claude Code's own record of the talk, at the start and the end of each turn, from where it was read last (`src/lead/log.rs`). So it has the refused calls too, a kill loses nothing, and no program runs for each tool. Rejected: a hook for each call, which costs a process each time and does not hear of a refusal. The price is that the form of that record is Claude Code's, and may change with a version.
- **ph wakes it, and the model never waits** (`src/lead/wait.rs`). A hook of Claude Code's (`asyncRewake`) runs `ph phantom-wait` behind each turn. That waits on ph and ends with 2, which begins a turn, only for what needs him or stands still: a question, a need, a failure, an agent that quit in its work, a stall, the Mac, a time under `## Wake` in `tasks.md`. What has merely ended is kept in `.wake` and told once, with the next of those or with his next words. It gives 4 s, so a question that he answers at once is none and several at once are one turn. An agent has `quit` if it worked or asked when its state went, and it wakes only if after those 4 s no agent is in front there (`k51`): one that was started again at once is none either. The last one that began counts and an older one ends by itself, so nothing is told twice. It begins with a turn and not only behind it, since Escape ends a turn of which no hook hears. The owner, 26 December 2026, of a talk with "idle ping / monitor alerts for miles and miles. Instead of my actual actionable chat", and of this hook: "ok let's test it". Measured with a real Sonnet, one morning of 10 events of which 2 needed him, and 2 messages: 2 turns of its own and 12 requests, in one run. The price: a session that ends and has a next step in the backlog does not wake it, so its page tells it to wait for that one session itself (`ph wait shop`).
- **A yes that the host user types there is their yes, for everything** (`Core::floor`, `wait::noted`): also to publish, push, delete, download, spend or install, for exactly what the card asks. The program there gives an answer to `ph floor`, and the daemon knows whether their keyboard went to that pane in the last 30 seconds (`Pane::just_keyed`). If so it keeps that in memory and writes a line into the ledger, for whoever wants to look it up. When the phantom hears the answer its hook asks the daemon, and each answer counts once. No file is asked: a program can write into all of them, the ledger too. So an answer written straight into the file, with a line in the ledger or without, and one that repeats an old answer, are said to be none of theirs. The price: one that was typed and not yet told when ph restarts is said to be not proven, and the phantom asks again. There is nothing more for them to do. The limits are those of the keyboard above: a program that sets out to forge it can. And it settles nothing for Claude Code's own check in the session that acts.
- **A note he leaves there is his word, and reaches the phantom at once** (`wait::noted`). The editor keeps all comments in `page-comments.txt` in the phantom's folder, and the hook that waits behind each turn looks there every 5 seconds. The file is written whole and in the order of the page, so ph compares (`panel::fresh`): `.wake` has the comments that the phantom has had, and one with the same words counts as had if its line or the text it is about is the same too. If in doubt one comes twice, and none is lost. One that he changes comes again, and one he still writes, which the editor marks, stays until he has ended it. When the page opens anew, those that the phantom has had are taken out of the file, or they would stand on it for ever. While the phantom works it comes with the next wait or his next words. It goes into `log.md` as what he said. Rejected: `ph tell`, which says of each message that he did not type it.
- **It is asked "How do things stand?" once, when its talk begins** (`lead::run`), and never at a start that goes on with that talk: after a restart of ph, a kill, `/exit` or `ph close phantom`. Asked at each start, he would see the question again and again in his chat. The state still comes at each such start, from the hook, without a turn. Since a wait begins with a turn and there is none, the same hook of `ph phantom-wait` is also at `SessionStart`, for `resume` only, and takes what was before it for no news. That Claude Code wakes an idle session so is from its documentation, and was not tried with the real one.
- **Its first wait knows where to begin.** The first line of the state has the number of the last event (`since` in the snapshot), taken before the sessions are, so nothing falls between. Without it the first wait ended at once with what it had just been told.
- **A mandate is there from the start** (`src/mandate.md`, `lead::mandate`). It names `phantom`, approves only research that costs nothing, and lists what stays his. It is created only if the file does not exist, so ph cannot write over his. The owner, 26 December 2026: "just call it phantom, that's easier", and "let's integrate this in to the setup for ph. because otherwise it would take too long". A flag of `ph setup` for one thing does not write it.
- **Three notes files,** as he decided: `rules.md`, `tasks.md` with the main session of each project, `log.md`. And `backlog.md`, ideas and possible work that nobody has decided on: a heading for each project, a line for each. Nothing there starts without his yes, and with it the line moves to Next in `tasks.md`. Only the phantom writes it, so nothing is overwritten. More work that a session finds inside its task it goes on with and never puts there: "it should probably just act normal, as its quite common that you'd just have a session that progresses and more is found. so it should continue". What it finds outside of its task it tells the phantom, which notes it as `ask`. The file stands in no state that it is given, so it costs nothing until something ends or he asks. The owner, of one file and no tool: "ok lets start with this for now".

## The Mac is ph's business while agents work on it




**Not for what is timed.** The low priority stretches ph's own waits, so a bench through `ph heavy` measures that and not ph. The skill says so, and ph's benches refuse to run there.


## The commands are everything the keys and the mouse do, for the owner and for agents alike

**A session acts on what it started, and tells everybody.** The daemon knows which pane asks (`engine.md`), and `Core::may` (`src/core/asks.rs`) goes by it: typing into a pane, closing, hiding and ranking it are for what started it, one above that, the phantom and the owner. `needs` and `done` are only the session's own. A yes in the owner's name and the changes of his list are the phantom's. The name `phantom` is refused to a pane that a session opens, since whoever has it counts as the phantom. To attach, to press ph's own keys, `kill-server` and the settings of the phantom are the owner's. All else is anyone's: `tell`, `read`, `wait`, `new`, `apply`, and what only moves panes. The table is in `docs/protocol.md`, section 3.

Why: it stops mistakes and an agent that a text has misled, such as one that closes the wrong pane or says done for another. It is no wall (`engine.md`). Still his: "a complete featureset for the programmatic interaction with features on the panes", and a skill that documents it.


**One table.** `rows::COMMANDS` has every command with its arguments, what it does, what it prints and the shape of its `--json`, and each row of `rows::KEYS` names the command that does the same as the key. `ph help`, `ph COMMAND --help`, and the usage line of a wrong call are printed from it. `ph help` has one line for each command, the first sentence of its text, and only names the commands of the person at the screen and those for scripts and editors: `ph help person` and `ph help scripts` have their lines. All of a command is in `ph help COMMAND`, so an agent pays for what it looks up. `main.rs` first looks a command up there and runs nothing that is not in it, so none can be added without being documented; `j07` checks the other direction, and that each key's command exists. Keys that only move his view or open something of ph's own (`C-\`, `C-a w`, `C-a f`, `C-a d`) have `ph press KEY`, which presses the key itself.

**Rules for a command.** Names stay as they are. It works on a pane by its name, from any pane or from outside. An empty name is an error (`client::pane`), though to the daemon it means the pane in front: it is what a script says whose `P=$(ph new)` failed. More words than it takes are an error where they could only be a mistake (`takes` in `main.rs`), and what picks with fzf says so without a terminal. What returns facts takes `--json`. It exits with 1 and one line on stderr when it could not do what it says; 2 is for a command that does not exist, and for a `ph find` that is called wrongly or cannot read its index. The daemon finds out which pane asks: asked from a pane, opening, splitting and moving leave the owner's focus and his zoom alone, and only `ph focus`, `move`, `press` and `popup` change what he looks at, and `ph zoom` if the pane is in the tab in front. A request from outside every pane is the owner's own; a program that works for him outside of any pane says `--no-focus` to `ph new` and `ph quick` to be treated as a pane is.

`src/main.rs` turns most commands into one request each. Those of the palette (`find`, `show`, `open`, `finder`, `project`) and of temporary work (`quick`, `tmp`, and `keep` for a session that is closed) work on the index and on files too. `ls` without `--json` is for a person and may change; `ls --json` is a stable flat list, and what agents and workflows read. `ph do SOCK JSON`, `daemon`, `screen-text` and a few more are hidden (`rows::HIDDEN`), for ph itself and the tests.

A tab is its number, its name or `last` in every command that takes one (`tab` in `src/main.rs`). Numbers change with every move, and an agent that counts gets them wrong. A name that several tabs have is refused with their numbers, and never taken for the first. `ph send` takes several panes with commas between them, unlike `read`, `wait`, `tell` and `close`, since every word after its pane is text. The daemon knows only numbers and one pane a request.

Why: one small command set that an agent and the owner share is easier to teach and to test than a tool server, which is not planned.

## A document is an order given once

`ph apply` (`src/apply.rs`) takes one JSON document of tabs and panes, opens what is missing, moves what is in another tab, and forgets it. It is an order, so what is open in another place is moved, also when the owner had put it there; `--dry` says so before. It closes nothing.


**Simpler and rejected:** a loop of `ph new` in the shell. It is enough for an empty window and not when some of the panes are open.

## Waiting is an event, and says when it is hopeless

`ph wait` takes several panes and ends with the first, or with `--all` when every one is there. It is answered when a pane's state or screen changes, never by polling, and means the states that `ph ls` shows (`Core::shown`); only `done` also matches after the owner has seen it, so an agent waiting for another does not miss the end because he was watching. Without `--state` or `--text` it waits for `done`, `blocked` or `error`, which is every way for an agent to need somebody.

- **It ends when nothing more can come,** with exit 1: the pane is `closed`, its agent has `quit`, or its program failed (`Core::met`). A timeout says what each pane is doing.
- **A session that needs him ends it, with the reason,** as `blocked` does, also while that session works on (`needs` in the answer). A wait for `done` alone ends with exit 1 once such a session's turn is over. So a phantom does not sleep through a worker that waits for the owner. ph types nothing into the phantom to tell it.
- **A message has a sender and arrives, or says why not** (`ph tell`, `src/core/tell.rs`). `ph send` stays the raw way to type. `ph tell` is typed too, for one way with every agent. Claude Code has messages between its own sessions, but Codex cannot use them, and what a program outside of a session has to send, and where, is not documented (looked up on 25 December 2026). The first line says that the owner did not type it, so that no agent takes another's word for his. Between the text and Enter there are 300 ms, since an agent takes what comes together with a paste for a part of it, and the state is looked at again before the Enter. `queued` is what ph can know of a busy agent: whether it has read the message is not in its reports. An agent that is `unknown` gets nothing: it has not reported since it came up, and may stand at a question that no report tells of (whether its folder is trusted, a login), or it is Copilot, which never reports. One that came back from a restart and waits at its prompt has said `idle`, and gets it (`r14`).
- **A message is never joined to a line that he has not sent** (`Pane::his_key` in `src/core/tell.rs`, `j32`, `j35`). The time since his last key does not settle it: he may pause in the middle of a sentence. ph follows his keys. Only what puts text into a line makes one: letters and a paste, and the keys with which an agent brings text back (C-v, C-y, C-s, C-r, C-g, C-_; and while it works Escape, C-c and Up, which can give back a stopped or waiting message). Every other key leaves an empty line empty: arrows, Tab, Escape, chords, and the one letter after C-x, which names a command in Claude Code. Enter empties the line, and so do C-u, C-c, C-w and Backspace while ph knows what is in it. Any other key in a line with text makes ph unsure of it, since Tab may complete it and an arrow moves the place where Backspace takes out. Escape empties nothing: once it closes a menu, and how many more clear the line depends on what was open. If the keys leave a doubt, the screen can end it, never raise it (`Pane::box_empty`): 10 seconds after the last key, the last row with `❯` holds nothing else and stands between two rules. That is the box of Claude Code as recorded (2.1.357); of other agents ph reads nothing. A suggestion shown in the box counts as text. Rejected: a time after which a line counts as empty, since a draft can stand all morning. What he types while a message is being typed waits for its Enter. Not known: text that an agent puts in its box by itself or takes from its history (Up while it is at rest, a suggestion taken with Tab, a rewind, an editor opened with C-x C-e), a chord of three keys, whose third counts as a letter, a letter typed long after a C-x that led to nothing, which does not count, an Escape in the moment before the agent says that it works, a prompt that the agent has not reported yet, and a click that moves the cursor. `ph send` stays raw and has no such guard: with an Enter it sends his line too.
- **One wait for all others** (`ph wait --any`, `src/core/news.rs`), for a session that leads. It ends on an event and not on a state, or a pane that has been blocked for an hour would end every wait at once. Events are numbered and an answer has the number to go on from, so what happens while the phantom thinks is not lost. The first wait has no number, and a need from before it has no event to come: a phantom slept through a session that already needed the owner. So a wait without a number first says what stands, once, each marked (`still` in words, `standing` in JSON), and waits only if nothing does (`Core::standing`, 26 December 2026). It ends at a time as well (`--until 07:30`), since a plan limit ends or the morning comes without any event. They are kept in memory only: after a restart ph says that it does not know, and the phantom looks at `ph ls`. No pane hears of itself, or of a pane that it closed. What a session needs the owner for (`ph needs`) is an event of its own, since such a session may go on working. `ph tell` reaches it, with a yes under the mandate too, since the phantom has to say "this is his, he knows" or to give what a line allows (decided on 26 December 2026). A message is no answer of his, so the need stays. A yes under the mandate is one: its line in the ledger says what the need was, and the need is over once the agent has it (decided the same day, after a real lead had said yes and its session still stood under "waits for you"). `queued` counts as had when that turn ends, which is the most that ph can know: if he presses Escape there, the yes is back in the box and the need is gone. A yes that is still in the box is not saved, so after a restart the need stays. At a prompt nothing is typed, also when the session has asked for him before.
- **A session that seems to hang has a row** (`Core::find_hanging`, `Core::hangs`). Until 27 December 2026 a stall was told only to who waited for it, and one search ran for 30 minutes unseen. Once a minute, with the look at the Mac, ph looks at the processes below each pane whose agent has worked for 10 minutes without a step: a command of this turn that runs for 10 minutes, a wait of 15 minutes in `ph heavy`, which is named as a wait and not as hanging, or 30 minutes with nothing at all. The host user said yes to these times, which are guesses. The phantom has the row first, for 10 minutes. No hook tells of tool calls: that would start a program for each call of each session. What the agent keeps beside itself (servers it talks to) stays in its own job, and its tool calls do not, seen with `ps`, so only those count. `git fsmonitor--daemon`, which git leaves running by itself, does not. ph ends nothing.
- **A stall is 30 minutes of `working` with no turn ended, no commit and no worker started or finished.** The screen is no measure, since Claude Code's clock runs on over a command that hangs. For a commit ph looks once, when the 30 minutes have passed, at the time of one file of git's in the folder the agent is in (`committed` in `src/core/news.rs`): no clock and no git command. So a commit that another session makes in the same folder counts for both, and one that an agent makes in a worktree it is not in counts for nothing.
- **The state from before is no answer.** After `ph send` or a key from a command, an agent's state does not count until it has reported another, for at most 3 seconds (`REACTS`). An agent that was done would otherwise end the wait for its next answer at once.

Why: an agent that waits for ever, or that reads an old answer as the new one, is the most expensive mistake there is here, and a model cannot see either.

## The skill is generated, and a setup step tells every agent where it is

`ph skill` (and `ph --skill`) prints `src/skill.md` without its frontmatter: 7 jobs, the first of them to start a worker and wait for it, each as steps with its commands, what they print and what to do when they fail. The owner, 26 December 2026, of a draft that also said how a session behaves: "this all reads more as an instruction file than a skill", and "this will only be called IF IT IS NEEDED". So behaviour is in the standing rules below, who is who is in the level texts, and the skill has only what a job needs: "this shoudl just be context on how to effectively interact with the ph cli and ecosystem".

**`ph skill JOB` prints one job,** after the few rules that hold for all: about 500 to 900 tokens in place of 3,000 (worked out). The short names of the jobs are in the text's own list, which the code reads, and the standing rules name them, so an agent needs one call.

**It does not list the commands.** `ph help` does, by what one wants to do, and `ph help COMMAND` is one in full with the shape of its `--json`; the skill sends there for whatever is in none of its jobs. With the list it was 38,360 letters or 14,156 tokens, and Claude Code cut it off and needed a second step to read it. `j07` fails above 13,000 letters.

`skills/ph/SKILL.md` is a copy of `src/skill.md`, written by `make skill` for whoever installs skills as folders, and `make lint` fails when it is stale. Its description says when to load it, for an agent that sees descriptions; for all others the last lines of the standing rules do.

**`ph setup --agents`** puts the standing rules (`src/rules.md`) between two marks at the end of what each tool reads at every start: `~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md` (or `AGENTS.override.md` if he has one, since Codex then reads no other) and `~/.copilot/copilot-instructions.md`, only for a tool whose folder is there. They are 5 things that an agent must always do: say what it works on, end as done, stuck or a question, `ph needs`, hand out long work as a session, ask before what can end every session. The lines after them are what loads the skill, where new work begins, and links in a page. Where it begins: the host user, 27 December 2026, "but yes def", to one line that new projects, features and research go through the skill `repo-new-adr-rpi` with the proposed research as the first stop, and that progress is shown on the Phactory Floor. The skill is a plugin and not ours, so the line says "if you have it". They are needed beside the level texts, since a session that he starts himself, and every one on Copilot, has nothing else. They repeat nothing of a level text, and no level text repeats them: "ensure they dont overlap, and are succint". The owner, 26 December 2026, of the 5 rules before them: "this is all written very cryptic and not clear. also the urgency is not present". They cost about 700 tokens in every session (worked out). Rule 5 asks and forbids nothing, since he wants no blanket bans. Another text of ours there is replaced in its place, and nothing else of his changes. `--undo` takes them out and gives the file back byte for byte. It is in `standard` and `full`.

**Three things the phantom keeps, in the owner's names:** the Phactory Floor (what needs him, a card for each thing, beside the phantom), the Phactory Work (what he accepted, running or next, `tasks.md`) and the Phactory Backlog (what nobody has decided). A text for each level says what it does for them: the master is selective about what reaches him, a coordinator tells the master early and often, a worker asks and reports to who started it. The details stand once each: for the master in the page of its folder (`src/lead.md`), for a coordinator in `ph skill lead`. The owner, 28 December 2026, on the texts: "id say these are stright forward. action them and go forwrad without antoher review". A session that is resumed keeps the system prompt it began with until its next compaction (Claude Code's own rule), so a change of these texts reaches one at work only by a message.



Not a skill folder: Codex since 0.176 lists only the name and place of a skill, not its description, and in other people's measurements a skill alone was often not opened. Not the whole text: it would be in every session, also outside ph, and out of date after an upgrade. Not a hook at the start of a session: each tool has another format, and it is one more thing to run. Not an MCP server: every one of these agents has a shell. What other tools do is in [kb/concepts/telling-agents.md](../kb/concepts/telling-agents.md).

**Models test the text.** `make skill-eval` gives a Sonnet twelve small tasks in a ph of its own with nothing but the skill, or only that paragraph, or tmux and no text. It costs tokens, so a person runs it. The results are in the design record, `research/agent-skill-eval.md`.

