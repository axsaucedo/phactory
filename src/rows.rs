// What a list of panes shows of one, and how what is typed picks from it: the
// overview, the sidebar and the palette have the same rows. Not here: making
// them from the panes (core/list.rs), and drawing them there or for fzf
// (core/list.rs, find.rs).
use crate::layout::PaneId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    /// Which tab, from 0, and what it is called. The popup is in none.
    pub tab: usize,
    /// It is the lead's, which has the number 0.
    pub lead: bool,
    /// It is hidden, and has none.
    pub hidden: bool,
    pub tab_name: String,
    pub id: PaneId,
    pub pane: String,
    /// In front in its tab, and that tab in front.
    pub front: bool,
    /// Which agent runs in it, if one does.
    pub agent: String,
    /// What to call it: the name he gave an agent's session, else that he gave its tab, else that
    /// it was opened with (`ph new -n`), else its folder's. A shell that nobody named is its program.
    pub name: String,
    pub program: String,
    pub folder: String,
    /// All of that folder's path.
    pub path: String,
    pub temporary: bool,
    pub state: String,
    pub waits: bool,
    /// What its session is about and where it ends (`ph about`).
    pub about: String,
    /// What it asks or is doing, in its own words.
    pub says: String,
    /// How long it has been in its state.
    pub age: String,
    /// How many subagents work behind its agent.
    pub children: usize,
    /// They by name, how each is and for how long, once he has opened the row.
    pub workers: Vec<(String, String, String)>,
}

impl Row {
    /// The number of its tab, as he sees it.
    pub fn number(&self) -> usize {
        if self.lead || self.hidden { 0 } else { self.tab.wrapping_add(1) }
    }

    /// Whether it is of the kind asked for and has every word.
    pub fn is(&self, f: &Filter) -> bool {
        self.is_in("", f)
    }

    /// The same, where the project it is in can have the words too.
    pub fn is_in(&self, project: &str, f: &Filter) -> bool {
        let temporary = if self.temporary { "temporary" } else { "" };
        let all = [self.name.as_str(), &self.tab_name, &self.pane, &self.program, &self.folder, &self.state, &self.about, &self.says, temporary, project].join(" ").to_lowercase();
        f.fits(&self.agent, &self.path) && f.words.iter().all(|w| all.contains(w.as_str()))
    }
}

/// What is typed over a list: words, and before them `@` for agents only. After
/// that `project=` and `harness=` (or `tool=`) pick too, among the words.
#[derive(Default)]
pub struct Filter {
    pub agents: bool,
    pub project: String,
    pub harness: String,
    pub words: Vec<String>,
}

impl Filter {
    pub fn new(typed: &str) -> Filter {
        let rest = typed.trim_start().strip_prefix('@');
        let mut f = Filter { agents: rest.is_some(), ..Default::default() };
        for w in rest.unwrap_or(typed).split_whitespace().map(str::to_lowercase) {
            match w.split_once('=').filter(|_| f.agents) {
                Some(("project", p)) => f.project = p.into(),
                Some(("harness" | "tool", h)) => f.harness = h.into(),
                _ => f.words.push(w),
            }
        }
        f
    }

    /// Whether an agent in a folder is one asked for, whatever the words. A
    /// part is enough, so that the list follows while he types.
    pub fn fits(&self, agent: &str, path: &str) -> bool {
        !self.agents || !agent.is_empty() && agent.starts_with(&self.harness) && path.to_lowercase().contains(&self.project)
    }
}

/// An agent in one character, in place of its name.
pub fn icon(agent: &str, ascii: bool) -> &'static str {
    match (agent, ascii) {
        ("claude", false) => "✻",
        ("codex", false) => "⬢",
        ("copilot", false) => "∞",
        ("claude", true) => "c",
        ("codex", true) => "x",
        ("copilot", true) => "p",
        _ => "",
    }
}

/// A key of ph's and what it does. One list: `C-a ?` shows it, and the palette's
/// commands are those of its rows that are about the pane in front. What a row
/// runs is its key, pressed, so the two cannot say different things.
pub struct KeyRow {
    /// As input::named_key reads them, or for a row that only tells, any text.
    pub key: &'static str,
    pub does: &'static str,
    pub on: On,
    /// The command that does the same, for an agent. Every row has one.
    pub command: &'static str,
}

#[derive(PartialEq, Clone, Copy)]
pub enum On {
    /// The pane in front, or the tab round it, and what ph opens beside it: a command.
    Pane,
    /// Anything else that a key alone does.
    Any,
    /// Only to read: several keys, or keys of a place that must be open.
    Read,
}

const fn k(key: &'static str, on: On, command: &'static str, does: &'static str) -> KeyRow {
    KeyRow { key, does, on, command }
}

pub const KEYS: &[KeyRow] = &[
    k("C-a s", On::Pane, "ph new --right PANE", "split right"),
    k("C-a i", On::Pane, "ph new --below PANE", "split below"),
    k("C-a !", On::Pane, "ph move-pane PANE", "move it to a new tab"),
    k("C-a }", On::Pane, "ph swap-pane PANE", "change places with the next pane"),
    k("C-a {", On::Pane, "ph swap-pane PANE --back", "change places with the pane before"),
    k("C-a =", On::Pane, "ph layout TAB", "rearrange the tab: columns, rows, a large pane at the left or on top, tiled, and as it was"),
    k("C-a K", On::Pane, "ph keep PANE --to DIR", "move its temporary session to a folder"),
    k("C-a z", On::Pane, "ph zoom PANE", "zoom, and back"),
    k("C-a x", On::Pane, "ph close PANE", "close it"),
    k("C-a b", On::Pane, "ph hide PANE", "hide the tab: it runs on, asks you as before, and stands under hidden in the overview; in a hidden one, give it its tab again"),
    k("C-a ,", On::Pane, "ph rename-tab TAB NAME", "rename the tab"),
    k("C-a m", On::Pane, "ph look sidebar=on", "sidebar, what waits for you or your tabs: open it and go to it, from inside close it"),
    k("C-a e", On::Any, "ph press C-a e", "the overview with every heading closed but that of the pane in front, and again with all open; in it e alone"),
    k("C-a a", On::Pane, "ph press C-a a", "automations: what ph starts by itself, when, and how it went"),
    k("C-a p", On::Pane, "ph press C-a p", "projects: pick one, for a new tab in it"),
    k("C-a S", On::Pane, "ph press C-a S", "settings: the look, the sidebar, notifications and keys, to change on the spot"),
    k("C-a [", On::Pane, "ph read PANE --history", "copy mode"),
    k("C-a PageUp", On::Pane, "ph read PANE --history", "copy mode, a page up"),
    k("C-a c", On::Any, "ph new", "new tab"),
    k("C-a 1 .. 9", On::Read, "ph focus --tab N", "go to a tab by its number"),
    k("M-1 .. 9", On::Read, "ph focus --tab N", "the same without the prefix"),
    k("C-a g", On::Any, "ph phantom", "the phantom: open it or go to it, and from it back to where you were; a click on φ too"),
    k("M-0", On::Any, "ph phantom", "the same without the prefix"),
    k("C-Tab", On::Any, "ph focus --tab next", "next tab, without the prefix"),
    k("C-S-Tab", On::Any, "ph focus --tab previous", "previous tab, without the prefix"),
    k("C-h", On::Any, "ph move left PANE", "go to the pane on the left (Vim's splits first), round through the sidebar if it is open"),
    k("C-j", On::Any, "ph move down PANE", "go to the pane below"),
    k("C-k", On::Any, "ph move up PANE", "go to the pane above"),
    k("C-l", On::Any, "ph move right PANE", "go to the pane on the right, round through the sidebar as well"),
    k("C-Backslash", On::Any, "ph press C-Backslash", "back to the pane you moved from"),
    k("C-a h j k l", On::Read, "ph resize PANE left", "resize the pane, or the sidebar from inside it; the arrows too; again without the prefix"),
    k("C-a o", On::Any, "ph press C-a o", "back to the pane you were in before, in any tab; again, one further back"),
    k("C-a O", On::Any, "ph press C-a O", "forward again, after C-a o"),
    k("C-a n", On::Any, "ph focus --waiting", "go to the next session that waits for you, and round them all"),
    k("C-a w", On::Any, "ph press C-a w", "overview: every pane, who waits first"),
    k("C-a /", On::Any, "ph press C-a /", "search the panes, by a word or a tab's number, in the overview"),
    k("C-a f", On::Any, "ph press C-a f", "palette: panes and sessions, @ agents (project= harness=), / files, ! what waited, > commands, ? keys"),
    k("C-a ?", On::Any, "ph keys --json", "the keyboard shortcuts: this list, to look one up or press it"),
    k("C-a Space", On::Any, "ph quick PROMPT", "quick prompt, or a quick shell with Tab"),
    k("C-a d", On::Any, "ph press C-a d", "detach; everything keeps running"),
    k("C-a C-a", On::Any, "ph press C-a C-a", "a C-a for the program in front"),
    k("quick prompt", On::Read, "ph quick --agent A -c DIR PROMPT", "Tab a shell or an agent, C-t the next tool, C-o the folder, Enter start, S-Enter a new line"),
    k("quick shell", On::Read, "ph quick --shell COMMAND", "Tab in the quick prompt: Enter runs what is typed here, and the shell stays open"),
    k("quick prompt", On::Read, "ph move-pane PANE", "while it runs: C-a s, i or c take it out, C-o moves it to a folder"),
    k("palette", On::Read, "ph open ID --right", "Enter a new tab, C-s right, C-i below, C-o in the pane in front"),
    k("palette", On::Read, "ph find --project DIR --all", "C-t projects, C-r only this project, C-e what agents ran themselves"),
    k("overview", On::Read, "ph focus PANE", "every pane: type to search, Enter goes there; Down leaves the search, and then j k move, l goes in and h out, / searches again"),
    k("overview Tab", On::Read, "ph look group=tabs", "between projects and tabs, whatever is selected; Enter on a heading closes and opens it"),
    k("overview m", On::Read, "ph move-pane PANE TAB", "move the pane that is selected to another tab: j k, its number or the mouse, then Enter; so C-a m and m moves yours"),
    k("overview Space", On::Read, "ph ls --json", "show the subagents behind the agent that is selected, by name and how each is, and hide them again; a click on +N does it too"),
    k("overview p", On::Read, "ph look pin=DIR", "p or * pins the project of what is selected to the top, and again takes it off"),
    k("sidebar", On::Read, "ph waiting", "what waits for you: j k move, C-j C-k go from zone to zone, Enter or l opens that session and marks the row read, or New, Automations, Projects, the overview, Settings, Keys"),
    k("sidebar Tab", On::Read, "ph look side=tabs", "between what waits and the tabs, which stay in their places, the hidden sessions after them; a click on its title too"),
    k("sidebar Backspace", On::Read, "ph waiting", "mark the row as seen, x too, and X all of them: it goes dim and stays where it is. D takes that back, for the selected row or else for the one marked last; s snoozes for 60 minutes"),
    k("sidebar C-d", On::Read, "ph waiting", "half a page down in the list, to older rows, and C-u up"),
    k("sidebar /", On::Read, "ph press C-a /", "/ or a number searches all panes, in the overview; m moves the pane of the row there, or yours"),
    k("automations", On::Read, "ph auto", "r run now, p pause, e edit, n new, d remove, / filter, Enter its runs and then the log, o go on with a run"),
    k("settings", On::Read, "ph look glow=high", "Enter or right the next value, left the one before, / filter; each row has the command that does the same"),
    k("page", On::Read, "ph view FILE", "j k from paragraph to paragraph, C-d C-u half a page, C-f C-b a page, Tab and S-Tab from link to link and picture, Enter then opens it and everywhere else comments on where you are, Backspace goes back, / n N search, ]c [c the next comment, v or drag to select, q closes; in ph edit Vim's keys, and :w saves; C-a s, i or c take it to a pane of its own, C-a z gives it the whole window, and again its place"),
    k("copy mode", On::Read, "ph copied", "v select, V rows, y copy, / ? search, n N again, q leave"),
];

/// What the status line and `ph ls` say of programs that do not end though their pane was
/// closed, or nothing.
pub fn stuck(pids: &[i32]) -> Option<String> {
    let which = pids.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
    match pids.len() {
        0 => None,
        1 => Some(format!("a program of a closed pane does not end (pid {which}): save your work and restart the Mac before opening more panes")),
        n => Some(format!("{n} programs of closed panes do not end (pids {which}): save your work and restart the Mac before opening more panes")),
    }
}

/// A text of ours, in which the prefix is `C-a`, as he has to read it.
pub fn keyed(text: &str, leader: char) -> String {
    text.replace("C-a", &format!("C-{leader}"))
}

/// The letter of a prefix, `C-b`, or why that can't be one.
pub fn leader(key: &str) -> Result<char, String> {
    let c = key.strip_prefix("C-").filter(|k| k.len() == 1).and_then(|k| k.chars().next()).filter(char::is_ascii_lowercase);
    match c.ok_or_else(|| format!("{key:?} cannot be the prefix; it is ctrl and a letter, as in prefix=C-b"))? {
        'i' => Err("C-i cannot be the prefix: to many terminals it is Tab".into()),
        'm' => Err("C-m cannot be the prefix: to many terminals it is Enter".into()),
        c @ 'h'..='l' => Err(format!("C-{c} cannot be the prefix: it goes to the next pane")),
        c => Ok(c),
    }
}

/// What an icon becomes after C-a: the key of that row, in one character. None if it has no
/// such key, or the table no such row.
pub fn after_prefix(key: &str, ascii: bool) -> Option<char> {
    let k = KEYS.iter().find(|k| k.key == key)?.key.strip_prefix("C-a ")?;
    if k == "Space" { Some(if ascii { '_' } else { '␣' }) } else { k.chars().next().filter(|_| k.len() == 1) }
}

/// What ph does itself with this key after the prefix, if anything.
pub fn taken(key: &str) -> Option<&'static str> {
    let of = |k: &KeyRow| k.key.strip_prefix("C-a ").is_some_and(|all| all.split(' ').any(|w| w == key) || all.starts_with('1') && matches!(key.as_bytes(), [b'1'..=b'9']));
    KEYS.iter().find(|k| of(k)).map(|k| k.does)
}

/// A command of ph's. One list again: `ph help` is made from it, and main.rs runs no command that is not in it.
pub struct Command {
    /// The heading it has in ph help.
    pub group: &'static str,
    /// Its arguments. Two rows can be one command.
    pub usage: &'static str,
    pub does: &'static str,
    /// What it prints, for an agent; empty if that is nothing.
    pub prints: &'static str,
    /// What `--json` prints instead, if it takes that.
    pub json: &'static str,
}

const LOOK: &str = "Look around";
const OPEN: &str = "Open a pane or an agent";
const TYPE: &str = "Type, wait, read";
const ARRANGE: &str = "Arrange and close";
const FIND: &str = "Find past sessions and projects";
const TEMP: &str = "Temporary work";
const AUTO: &str = "Automations";
const MAC: &str = "The Mac";
const PERSON: &str = "For the person at the screen";
const GROUPS: [&str; 9] = [LOOK, OPEN, TYPE, ARRANGE, FIND, TEMP, AUTO, MAC, PERSON];

const fn c(group: &'static str, usage: &'static str, prints: &'static str, json: &'static str, does: &'static str) -> Command {
    Command { group, usage, does, prints, json }
}

const PANE: &str = "the pane's name";
const PANE_JSON: &str = r#"{"pane":"p5"}"#;

const VIEWED: &str = "the pane's name, then the path of the file that appears when it is closed, then a line that says so";
const VIEWED_JSON: &str = r#"{"pane":"p5","notes":"/path/notes/plan-1.txt"}"#;

pub const COMMANDS: &[Command] = &[
    c(PERSON, "attach", "", "", "attach, starting the daemon if it is not running; so does ph alone"),
    c(PERSON, "attach <pane>", "", "", "one pane on its own, passed straight through"),
    c(LOOK, "ls", "the tabs and their panes, laid out for a person", r#"[{"pane":"p2","tab":1,"tab_name":"shop","program":"claude","command":["claude"],"exit":"","shell":false,"folder":"/path/src","project":"/path","state":"blocked","kind":"permission","message":"tests: approve Bash: make","about":"round 3, ends at the ADRs","needs":"","yes":"","no":"","why_done":"","waiting_since":1798229289,"children":[{"id":"a1","name":"tests","state":"blocked","question":"approve Bash: make","since":1798229289}],"session":"<id>","parent":"p1","level":"worker","phantom":false,"focused":false,"zoomed":false,"over":"","temporary":false,"hidden":false}]"#, "every pane: its tab (0 and hidden for one that ph hide took out of the row), program, folder, state, and what its agent asks or does. With --json also the command it was opened with (command, an array as it was given; for a shell the default one), how its program ended if the pane is still there (exit: 3 for that status, sig9 for a signal, empty while it runs; one that ends with 0 closes its pane), the project it is in (project: a repository's folder, that the shell or the agent in it was started in; it stays when the folder changes; empty if that was none), the pane whose command opened it (parent, empty if that was none), whether its shell waits for a command (shell), whether it is the phantom, the session behind the φ (phantom; its tab is 0), and the subagents that its agent reports (children, since: the second it came into its state). Every pane also has stuck, a list of pids, while a program of a closed pane does not end: open no more panes then and tell the owner, since macOS may need a restart"),
    c(LOOK, "ls --screens", "the sessions by what they want of him, each with its subagents, the last commit where it works (and the files there, of one that has ended) and the last lines of its screen, then the automations", "", "what is running, in one look and one call: to answer that question, or before you say how the sessions that you lead are doing. Of one that is at rest the last 3 lines, of the others 12; ph read has the whole screen"),
    c(LOOK, "waiting [--history [TEXT]]", "a line for each: pane, tab, state, for how long, and what it says", "as ph ls for these, with waiting_since in seconds, as date +%s, who, and group: holds (it holds up work), broke (it broke off), read (to read)", "what waits for the owner, the newest first, the same rows as the unread ones of his sidebar. It asks something, says that it needs him (ph needs), has failed or ended while it worked, or has finished and he has not looked yet. A row stays whatever its pane shows next, until he answers there, opens it or marks it read, the need is settled, it goes on, or its pane is closed; one that he snoozed is not here until its time. While the phantom runs, what a session needs is told to it and is no row until it puts it there or 10 minutes are over; its state is gone if its pane is. --history: what was read, the last first, with TEXT only what has these words; its --json has since, left and how. A run of ph auto that stopped short is among them until it is finished or dismissed, also when its pane is gone (pane is empty then, and run_id says which). The Mac itself is among them, with no pane, while its load is above 200 or ph has lost the login. C-a n goes to one after the other"),
    c(LOOK, "waiting --add | --look PANE TEXT", "the number of the row", "", "only the phantom, from its own pane: a row in the list of the host user, for that session. --add is a question, and takes the place of what the session itself asked, so the answer there ends it. --look is something that has finished and that they should go and see"),
    c(LOOK, "waiting --change NUMBER TEXT | --drop NUMBER|PANE WHY", "", "", "only the phantom: say a row in other words, or take it out; with a pane all that it has of that session, also what is not in the list yet. WHY is in ph waiting --history. Never a dialog that the host user has to answer"),
    c(OPEN, "new [--right [PANE] | --below [PANE]] [-c DIR] [-n NAME] [--about TEXT] [--level coordinator|worker] [--env NAME=VALUE]... [--no-focus] [--hidden] [COMMAND ARGS...]", PANE, PANE_JSON, "a pane in DIR (default: here) running COMMAND (default: your shell), in a new tab, or right of or below PANE (default: this one). From a pane it leaves the owner where he is; a program outside of any pane says --no-focus for that. --hidden is ph hide at once. --about is as ph about. --level says which text of ph's an agent gets at the end of its system prompt: coordinator for the main session of a project, worker for one piece of work. Without it, what the phantom starts with a name is coordinator, all else that a session starts is worker, and what the owner starts gets none. --env gives the program a variable, which the pane has again after a restart: the value is saved in plain text in layout.json, so never a password or a key. Its own options come before COMMAND; -- ends them"),
    c(OPEN, "apply [--dry] FILE | -", "what it did, as JSON, and [] if there was nothing to do", "", r#"open and arrange many panes in one call, from one JSON document (- is the standard input): {"tabs":[{"name":"shop","panes":[{"name":"shop-main","folder":"~/shop","about":"ends at the ADRs","session":"<id>"},{"name":"shop-tests","folder":"~/shop","command":"make test","place":"below"}]}]}. Tabs in their order, and in each its panes. A pane needs a name; folder (default: here, or that of its session), about, and session to resume or command to type into its shell are optional; place is right (the default) or below, seen from the pane before it, and with "hidden":true it is in no tab of the row (ph hide). What is open already, by its session or else its name, is not opened again, but moved to its tab if it is in another. A tab is known by its name, or by its panes. Nothing is ever closed, tabs that it does not name stay, and ph does not keep it: the same document again does nothing, unless something was closed or moved since. --dry only says what it would do. It returns before the agents are ready: ph wait P1 P2 --all --state idle"#),
    c(OPEN, "popup [--size 80x80] [--at 50x50] [--title TEXT] [-c DIR] [--env NAME=VALUE]... [COMMAND ARGS...]", PANE, PANE_JSON, "a pane that floats over the tab in front and takes the keys until COMMAND ends (default: your shell) or Escape closes it. Size and place in percent. One at a time"),
    c(OPEN, "view [--split | --tab | --full] [--line N] FILE", VIEWED, VIEWED_JSON, "a file for him to read, over this pane while its program runs on, or beside it, in a tab, or over the whole tab (--full). It never comes in front of him: if he is in another pane it waits over yours, and your row says so until he closes it. Markdown as a page, code with its colours. The page follows its file, and he can comment on any line with Enter. The file it names appears once the page is closed, with each comment, its line and the text it is about, or with the line \"no notes\", or, if he did not close it himself, with \"closed early: \" and why as the last line. What he said of this page before is on it too, and not in that file. Nothing he does there changes the page: ph edit is for that. HTML and pictures open outside of ph, and what is over 1 MB or no text in bat or less, without comments"),
    c(OPEN, "edit [--split | --tab | --full] [--line N] FILE", VIEWED, VIEWED_JSON, "a Markdown file for him to edit as the finished page, with Vim's keys, in the same places as ph view and with comments too. A name that is not there yet is a new file"),
    c(OPEN, "view --diff REF [FILE]", VIEWED, VIEWED_JSON, "what has changed since a commit, in the same way. A comment names the file that has changed, from the top of the repository, and its line as it is now"),
    c(OPEN, "view --print [--all] [FILE]", "the page", "", "Markdown as a page into the output here, as cat would, also from a pipe; the first 240 rows, or --all. In a terminal without pictures it is coloured text"),
    c(LOOK, "files <pane> [FOLDER]", "names, then what is not committed and the last 5 commits", "", "what is in the folder that a pane works in, or in a FOLDER of it: to see whether what its session calls done is there"),
    c(LOOK, "about [<pane>] TEXT", "", "", "say in one line what the session in a pane (default: this one) is about and where it ends: \"round 3, ends at the ADRs\". It stands under the pane in the sidebar, the overview and ph ls until it is changed; an empty TEXT takes it away. TEXT in quotes"),
    c(LOOK, "level <pane>[,<pane>...] coordinator|worker|none [--under PANE]", "for each pane its level, whom it works under, and from when", "", "set the level of a session that is there already and the session it works under, as ph new --level does for a new one. A coordinator is under the phantom unless --under says otherwise, a worker needs --under, and none takes both away. Nothing that runs is stopped: its agent has the text of the level from its next start in the pane, and a restart of ph resumes every agent with it. In a conversation that goes on Claude Code keeps the system prompt that it began with until a compaction, so there it counts after a /compact. ph ls --json shows level and parent of each pane. Copilot takes no such text"),
    c(TYPE, "send <pane>[,<pane>...] [TEXT] [--key KEY]... [--enter]", "", "", "type TEXT into a pane, or into several with commas between them (p3,p4), then press the keys, then Enter with --enter. KEY is Enter, Escape, Tab, Space, Backspace, Up, Down, Left, Right, Home, End, PageUp, PageDown or a character, with C-, M- or S- before it: C-c, S-Tab"),
    c(TYPE, "tell <pane>... TEXT", "for each pane its name and taken (its agent began a turn with it) or queued (it was busy, and has it when its turn ends) or held (the owner may have a line there that he has not sent: it has not arrived, and does after his next Enter)", r#"[{"pane":"p7","answer":"taken","why":""},{"pane":"p9","answer":"","why":"no such pane p9"}]"#, "a message for the agents in these panes, typed and submitted in one step, with who sends it on its first line. Nothing is typed where a question is open, where the owner sent a line in the last 10 seconds, or where no agent runs: that pane is named with the reason, the others get it, and the exit code is 1. One that is held for 30 minutes is given up, and the pane that sent it gets a message that says so; a restart of ph loses it without a word. A session that needs the owner (ph needs) gets it, and needs him still. TEXT in quotes, of any length"),
    c(TYPE, "tell <pane> --yes LINE TEXT", "the same", "the same", "a yes in the owner's name, only from the phantom's own pane, and only if the Who line of mandate.md in ph's folder names \"the phantom\" and it has a line with that number; only the owner writes that file. It adds a line to mandate-ledger.md beside it (when, who asked and for what, the answer, which line), one for each yes, and one more only if it did not arrive, and tells that session to read the mandate for itself. What the session needs the owner for (ph needs) is over once it has the yes. It is never held. Else nothing is sent"),
    c(TYPE, "read <pane>... [--history]", "the text; of several panes each after a line with its name: --- p5", r#"{"text":"..."}, or of several [{"pane":"p5","text":"..."}]"#, "the visible text of a pane, or of several (--history: scrollback too)"),
    c(TYPE, "wait <pane>... [--state S[,S2]] [--text TEXT] [--any | --all] [--timeout SECS]", "the state or the text that ended it; with several panes a line for each, its name first", r#"[{"pane":"p5","state":"done","text":false,"ok":true}]"#, "wait until one of the panes (--all: every one) is in one of the states (default: done,blocked,error), or has TEXT on its screen. A session that needs the owner (ph needs) is blocked to it, also while it works, and the reason is printed. The states are those of ph ls: working blocked done idle error unknown none. After ph send it waits for what comes of that, not for the state from before. It ends at once, with exit 1, if a pane is closed, its agent quit or its program failed; and on the timeout"),
    c(TYPE, "done PROOF", "", "", "say that your work is done, and what shows it, in one line: \"41 tests pass, committed abc123\". The session that started yours is told, unless it waits for you. It stands on your row once your turn has ended, and whoever waits for you gets it. Run it last. Not when you wait for something: that is ph needs"),
    c(TYPE, "needs REASON | --done", "", "", "say that your session needs the owner, and for what, in one line: he is told, and REASON stands on your row until he types Enter in your pane, or the phantom gives you a yes under his mandate. Also while you go on working. --done takes it back, when it is settled in another way"),
    c(TYPE, "needs REASON --yes TEXT --no TEXT", "", "", "the same for a yes or a no that you want, with what each would change, in a few words"),
    c(TYPE, "wait --any [--since NUMBER] [--stall SECS] [--until HH:MM | --timeout SECS]", "a line for each thing that happened (p5 done, p7 blocked: permission: edit main.go) or that stood before a wait without --since (p7 still blocked: permission: edit main.go; in JSON \"standing\":true), then a line with the number to go on from: since 1798229289000; and with --stall or --until a line that says them again: with --until \"2026-12-27 07:30\"", r#"{"since":1798229289000,"events":[{"pane":"p7","why":"blocked","kind":"permission","message":"edit main.go"}]}"#, "wait for all other panes at once, for whoever leads other sessions: until an agent is done, blocked, failed, quit, closed, needs the owner (p5 needs: 3 decisions wait, also while it works) or the Mac itself is in trouble (no pane; needs: the load reached 213), or an agent is stalled, which is that it works for 1800 seconds, or SECS, with no turn ended, no commit in the repository or worktree it is in, and no worker of its own started or finished. Without --since it first looks at what stands already: if a pane needs the owner, is blocked, has failed or has stalled, or the Mac is in trouble, it ends at once with those, each with the word still, and else it waits. With --since and the number of the last answer it ends at once if something has happened after that and does not say again what stands, so nothing is lost between two waits and nothing is told twice. With --until it ends at that time in any case, by the clock of this Mac (local time; the next time it is HH:MM, or \"2026-12-27 07:30\"), with the line time: 07:30. No wait outlives a restart of ph"),
    c(TYPE, "copied", "the text", r#"{"text":"..."}"#, "what was last copied in ph, with the mouse or in copy mode"),
    c(ARRANGE, "close <pane>...", "", "", "close panes and end their programs; a temporary one is discarded, and held for a day. The phantom and the page beside it are started anew instead, the phantom in the same talk"),
    c(ARRANGE, "close-tab <tab>", "", "", "close every pane in a tab. A tab, here and below, is its number, its name if no other has that, or last"),
    c(ARRANGE, "focus <pane> | --tab <tab>|next|previous | --waiting", PANE, PANE_JSON, "bring a pane to the front, or a tab, or the pane that has waited longest for you. It moves what you look at, whoever asks"),
    c(ARRANGE, "move left|right|up|down [<pane>]", "", "", "focus the pane next to this one, or to <pane> (for an editor at its edge; docs/guide.md has the lines for Neovim)"),
    c(ARRANGE, "hide <pane>...", "", "", "take sessions out of the tab row while they run on. Each still asks him as before, but its end makes no notification; he finds it under hidden in the overview, and going there is a visit: it is hidden again once he leaves. The panes of a tab that are not named stay"),
    c(ARRANGE, "show <pane>...", "", "", "give hidden sessions a tab again, the last one"),
    c(ARRANGE, "zoom <pane> [--off]", "", "", "a pane floats over nearly all of its tab and is in front there, or goes back to its place. The tab in front stays: ph focus after it brings the pane into view, still zoomed"),
    c(ARRANGE, "resize <pane> left|right|up|down [CELLS]", "", "", "move the nearest line beside or below a pane that way, by 5 cells or CELLS. The sidebar's width: ph look width=40"),
    c(ARRANGE, "move-pane <pane> [<tab>] [--below]", "the number of its tab", r#"{"tab":3}"#, "move a pane, with its program, to a tab of its own, or into a tab, right of or below the pane in front there"),
    c(ARRANGE, "swap-pane <pane> [--back]", "", "", "a pane changes places with the next pane of its tab, or with the one before, going round at the ends; both keep their programs"),
    c(ARRANGE, "layout <tab> [next|columns|rows|main-left|main-top|tiled|own]", "which one it is now", r#"{"layout":"tiled"}"#, "arrange all panes of a tab: side by side, one above the other, the one in front large at the left or on top and the rest beside or under it, or in a grid. next, the default, goes round them, and own is how they were before. Programs keep running and are told their new size"),
    c(ARRANGE, "move-tab <tab> <to>", "", "", "move a tab to another place in the row: a number, or last"),
    c(ARRANGE, "rename-tab <tab> [NAME]", "", "", "name a tab (without NAME: after its first pane's folder)"),
    c(ARRANGE, "press KEY", "", "", "press a key of ph's own (ph keys lists them) in the window used last. C-a in it is ph's prefix, also if that was changed: C-a w for the overview, C-a a for the automations, C-a S for the settings, C-a f for the palette, C-a d to detach"),
    c(TEMP, "quick [--right [PANE] | --below [PANE] | --tab] [--agent claude|codex|copilot | --shell] [-c DIR] [--no-focus] [PROMPT]", PANE, PANE_JSON, "start an agent with PROMPT in a new tab: Claude Code in a temporary folder (or in DIR). With --shell PROMPT is a command, in one pair of quotes: it runs in the owner's shell, here (or in DIR), and the shell stays open. --no-focus as for ph new. Without PROMPT, a box to type it in (C-a Space)"),
    c(TEMP, "keep [<pane or session>] [--name NAME] [--to DIR]", "where it is now", r#"{"folder":"/path"}"#, "a temporary session stays: it gets a name, and its folder moves to ~/.ph/kept, or to DIR"),
    c(TEMP, "tmp list", "one a line", r#"[{"name":"...","key":"...","pane":"p5","session":"<id>","folder":"/path","files":2,"changed":1790000000,"held":null}]"#, "temporary work that is open, was left behind, or was discarded and is still held"),
    c(TEMP, "tmp restore [NAME]", PANE, PANE_JSON, "what was discarded comes back in a new tab (without NAME, the latest); after a day it is deleted"),
    c(TEMP, "tmp clean [--older-than 7d]", "how many", r#"{"discarded":2}"#, "discard what was left behind"),
    c(AUTO, "auto", "a line for each: when, how its last run went, when the next is, whether it is overdue", r#"[{"name":"deps-check","when":"weekly sat 09:00","says":"every Saturday at 09:00","next":1790000000,"paused":false,"overdue":false,"error":"","agent":"claude","model":"","folder":"/path","prompt":"...","cmd":"","skip_if":"","timeout":7200,"resume":true,"file":"/path","registered":false,"last":{a run},"running":{a run},"unfinished":[{a run}],"pane":"deps-check","state":"working"}]"#, "agents and commands that ph starts by itself at set times. A run that ended with failed, blocked-on-owner or interrupted, and was not started again, is unfinished until auto continue or auto dismiss, whatever runs after it"),
    c(AUTO, "auto add NAME --when WHEN [--agent claude|codex|copilot] [--model ID] [-c DIR] [--skip-if CMD] [--timeout 2h] [--resume no] PROMPT", "when it will run, in words, and the next time", "as ph auto for this one", "run an agent with PROMPT in DIR (default: here); for a person, ph auto add alone is a box to type it in. WHEN is hourly, \"daily 07:00\", \"weekly sat 09:00\" or five fields of cron, in local time. --model takes a whole model id. --skip-if is a cheap command that runs first: if it exits with 0 there is nothing to do and no agent is started. Over its --timeout a run is ended. A run that was cut off by a restart is resumed once, or not with --resume no. One that was missed, since the Mac slept, runs once when it is awake"),
    c(AUTO, "auto add NAME --when WHEN --cmd COMMAND [-c DIR]", "the same", "the same", "the same with a command in the owner's shell in place of an agent"),
    c(AUTO, "auto add FILE.conf", "the same", "the same", "take one that is declared in a file of key = value lines (when, agent, model, folder, prompt, cmd, skip-if, timeout, resume), beside a skill in a repository for example. The file stays where it is and is read at each run. Its folder is seen from the file"),
    c(AUTO, "auto edit NAME [--when WHEN] [any option of add] [PROMPT]", "the same", "the same", "change what is said, in its file; an empty value takes an option out. For a person, ph auto edit NAME alone is a box with what it has"),
    c(AUTO, "auto run NAME", "the id of the run", "the same, with run_id", "run it now. Its pane is in the tab auto and has its name, and nobody's focus moves"),
    c(AUTO, "auto continue NAME [ANSWER]", "the id of the run", "the same, with run_id", "go on with its unfinished run, the latest, in its own conversation and as the same run, with ANSWER as what the owner says to it. An error if it was a command or left no conversation"),
    c(AUTO, "auto dismiss NAME", "", "the same", "its unfinished runs need the owner no more. Nothing runs"),
    c(AUTO, "auto pause|resume NAME", "", "the same", "stop starting it, and go on. What was due meanwhile is not made up for"),
    c(AUTO, "auto log NAME [RUN]", "its runs, the latest last, and all that happened to one that was cut, continued or dismissed; with RUN what was on the screen of that one", r#"[{"run_id":"deps-check-20261226-0900","name":"deps-check","trigger":"clock","scheduled_at":1790000000,"start":1790000000,"end":1790000300,"exit":0,"outcome":"ok","reason":"","agent":"claude","model":"","session":"<id>","folder":"/path","log":"/path","report":"/path","counters":{},"resumed_from":"","trail":[{"at":1790000300,"what":"blocked-on-owner","why":"which of the two"},{"at":1790003600,"what":"continued","why":"the second"}]}]"#, "how its runs went. Outcomes: ok, nothing-to-do, failed, blocked-on-owner; interrupted when ph was stopped; missed and skipped when it was due and did not run"),
    c(AUTO, "auto rm NAME", "", r#"{"name":"deps-check"}"#, "forget it. What its runs left stays, and so does a file in a repository"),
    c(FIND, "find [WORDS] [--sessions | --projects] [--agent A] [--project DIR] [--live] [--temporary] [--all]", "one a line, its id first, the best match first", r#"[{"kind":"session","id":"<id>","title":"...","agent":"claude","project":"/path","folder":"/path","changed":1790000000,"turns":4,"last_prompt":"...","match":"...","pane":"p5","state":"idle"}]"#, "agent sessions, past and running, and projects that have all the words. Looks in titles, folders and all you typed (--all: also what agents ran by themselves; --live: only what is open)"),
    c(FIND, "show <id>", "the text", r#"as find for this one, with "prompts" and "reply"; a project has "all", its sessions"#, "what a session was about, or what happened in a project"),
    c(FIND, "open <id> [--tab | --right [PANE] | --below [PANE] | --here]", PANE, PANE_JSON, "resume a session, or open a shell in a project, in a new tab, beside a pane or in this one. If the session runs in a pane already, that pane's name, and nothing is opened"),
    c(MAC, "heavy COMMAND ARGS...", "what the command prints", "", "run a build, a test suite or a render so that the Mac stays usable: it waits while the load is above 80 (HEAVY_LOAD) and until one of 6 slots (HEAVY_SLOTS) for the whole Mac is free, and says so once on stderr, then runs COMMAND here at low priority with 2 parallel jobs for cargo and make, and exits as it does. Not for a command that mostly waits, as for a model: it would keep a slot. Not for a bench or anything that is timed: the low priority makes short waits 5 times as long"),
    c(MAC, "awake [on | off | working]", "on, off or working, and with working whether it is awake now", "", "keep the Mac awake and its screen unlocked: on, or working: only while an agent works. Kept for next time, and while it does the status line says awake. A closed lid still puts it to sleep"),
    c(PERSON, "finder", "", "", "the palette (C-a f): panes and sessions with fzf, or by its first character @ agents, / files, ! what waited, > commands, ? keys"),
    c(PERSON, "keys", "", r#"[{"key":"C-a s","does":"split right","command":"ph new --right PANE"}]"#, "every key and what it does (C-a ?)"),
    c(PERSON, "keys prefix=C-b", "the prefix", "", "the key before most of ph's own, kept for next time: ctrl and a letter, but for h i j k l m. Pressed twice it goes to the program"),
    c(PERSON, "phantom", "the pane in front then", "", "go to the phantom, the one session that is always behind the φ at the left of the tab row, or start it; from it, back to where you were. The same as C-a g, M-0 and a click on φ"),
    c(PERSON, "phantom claude|wrapper|off", "what it is now", "", "which one it is, kept for next time: claude, which is Claude Code in ~/.ph/phantom with ph's instructions (what a new ph has); wrapper, a program of ph's round claude -p that shows the sessions beside the talk; or off: there is none, and what sessions say reaches you as before. Also in C-a S. A command of your own is cmd=COMMAND: it opens a pane called phantom (cmd='ph new -n phantom claude') and ends"),
    c(PERSON, "phantom wakes=on|off", "what it is now", "", "what begins a turn of the phantom that is Claude Code. on, what a new ph has: ph waits behind it, and wakes it only for what needs you or stands still; what has merely ended it hears with that or with your next words. off: it runs ph wait --any itself, and each thing that happens is a turn in its talk. It counts from the next time that the phantom opens (ph close phantom, then C-a g). Also in C-a S"),
    c(PERSON, "phantom check=off|MINUTES", "what it is now", "", "for a night without you: so many minutes after a session ended a turn and said neither ph done nor ph needs, ph wakes the phantom with the last 15 lines of its screen, and of all others that did, to find a question that was asked only in words. Nothing ended, no turn. off is what a new ph has. It counts at once, for Claude Code with wakes=on. Also in C-a S"),
    c(PERSON, "phantom model=ID", "what it is now", "", "the model that the phantom starts with, in both its forms, by its whole id: claude-opus-5-6 is what a new ph has, whatever your own default is. It counts from the next time that the phantom starts, which ph close phantom has it do at once, in the same talk"),
    c(PERSON, "phantom panel=on|off|COMMAND", "what it is now", "", "the page of its tasks (tasks.md in ~/.ph/phantom) on the right half of the phantom's tab. on, what a new ph has: it comes with the phantom that is Claude Code and goes with it, follows the file, and the comments left there with Enter reach the phantom at once. It stays open: q leads back to the phantom, and the page is on the tasks again. With less room it is hidden, with a comment that you write, until there is room. The phantom keeps 80 columns or half of the tab, and the page needs 40: as soon as there is room it comes, and as you go to the phantom ph says how much is missing. Nor does it come in a window without pictures. COMMAND, with its path, is a program of yours in its place, such as a board. sh -c runs it in ~/.ph/phantom with PH_BIN, PH_SOCK, PH_PANE, PH_THEME (the three colours of the theme, as rrggbb), PH_GRAPH (the command of map=, which is the program's to run) and PH_NOTES: what it adds to that file, each message with its further lines set in by four blanks, reaches the phantom at once as your words. It is started again when it ends"),
    c(PERSON, "phantom map=COMMAND|off", "what it is now", "", "a second view for the page beside the phantom: Tab there runs COMMAND in its place, such as a map of the sessions, and when that ends the page is back where it was. off, what a new ph has: Tab shows nothing else. An open page begins anew"),
    c(PERSON, "phantom log [WORD...] [--since 7d]", "one a line, the latest last", r#"one a line: {"t":"2026-12-26T16:08:16.501Z","kind":"told","pane":"shop","text":"..."}"#, "what the phantom saw and did: he (what you typed), woke, message (from a session), ran, read, wrote, told, yes (with the line of your mandate), refused, failed, said. WORDs pick the lines that have them all, a kind among them: ph phantom log yes"),
    c(PERSON, "p", "the same", "", "short for ph phantom, with all its words"),
    c(PERSON, "ph", "the same", "", "the same as ph p"),
    c(PERSON, "a", "", "", "short for ph attach"),
    c(PERSON, "project", "its folder", "", "pick a project with fzf"),
    c(PERSON, "look [glow=high sidebar=on ...]", "every setting", r#"{"sidebar":"on","theme":"...","pins":["/path"]}"#, "how ph looks: what is set and what there is to choose from, or change some of it at once, kept for next time"),
    c(PERSON, "look pin=DIR | unpin=DIR", "the same", "the same", "the project that DIR is in stays at the top of the sidebar, also with nothing open in it; or no more"),
    c(PERSON, "notify [mode=on wait=10 ...]", "every setting", r#"{"settings":{"mode":"log"},"sent":3}"#, "notifications, one for each new row of what waits for you (ph waiting): what is set, or change it. mode=log, the default, only writes down what it would send; mode=off does neither"),
    c(PERSON, "notify log [--since 7d]", "one a line", "a list of them", "what was sent or would have been, and what not and why"),
    c(PERSON, "notify install [APP]", "", "", "is ph setup --notify; with APP, the app from there"),
    c(PERSON, "notify test", "", "", "one notification now"),
    c(PERSON, "kill-server", "", "", "stop the daemon and every pane, forget the layout"),
    c(PERSON, "restart [--then TEXT]", "", "", "start the installed ph in place of the one that runs. The window stays, tabs, splits and folders come back, agents are resumed; other programs and the scrollback go. The phantom is woken with the sessions that were cut in a turn. --then: the session that runs this gets TEXT as a message afterwards"),
    c(PERSON, "setup", "", "", "set up everything ph needs outside itself: asks for each piece, says first what it would change, and can remember your answers"),
    c(PERSON, "setup minimal|standard|full", "", "", "the same without questions: only files in ~/.ph; with your Ghostty, zsh and Neovim configs and what your agents read; all there is"),
    c(PERSON, "setup --again", "", "", "once more what you chose before, for after an upgrade"),
    c(PERSON, "setup --check", "how each piece stands", r#"[{"piece":"shader","state":"missing","about":"...","fix":"ph setup --shader"}]"#, "how each piece stands, and what would put it right; before you have set anything up also what each would change. Changes nothing"),
    c(PERSON, "setup --all, or --shader --ghostty --prompt --zshrc --neovim --agents --notify --hook --trust", "", "", "do these at once. --ghostty and --zshrc add lines to your own configs, --neovim a file to yours, --agents the standing rules to what Claude Code, Codex and Copilot read at every start, for a session in ph, --notify four hooks to Claude Code's settings, by which ph knows when it waits for you, and which of its subagents does"),
    c(PERSON, "setup --phantom", "", "", "never needed: put the phantom's files in place without opening it, and choose it. ph does that by itself each time it opens it. --undo phantom takes them out, turns it off and leaves its notes"),
    c(PERSON, "setup --undo [PIECE...]", "", "", "take out what ph setup put in and give your files back as they were (PIECE: shader ...)"),
    c(LOOK, "feed [NAME]", "a line of JSON for each thing that happens, and for each wrong line", "", "for a program that stays connected (docs/plugins.md): each line of its input, one object of JSON, shows something in ph until it ends. NAME is the plugin it is of; without one it only listens"),
    c(LOOK, "plugins", "for each its name and about line, what it has, and a line for each problem", r#"[{"name":"todo","about":"...","folder":"/path","from":"","off":"","command":"ph todo","key":"C-a t","opens":["gltf"],"feed":"running","again":false,"entry":"3 open","status":"","refused":"","rows":[{"pane":"...","name":"...","state":"blocked","message":"...","open":false}],"problems":["..."]}]"#, "the plugins in ~/.ph/plugins (docs/plugins.md): the command, the key and the kinds of file that each one has, how its feed is and what that shows now, and what is wrong with its plugin.conf, its programs or its key, with what to do about it"),
    c(LOOK, "plugins restart NAME", "", "", "start the feed of a plugin again, or for the first time if ph has not started since it was put there"),
    c(LOOK, "plugins test NAME", "NAME: its test passed", "", "run the test of a plugin (test = COMMAND in its plugin.conf) against a ph of its own that nobody sees, with only this plugin in it. Exits with 1 and says why if it fails"),
    c(LOOK, "plugins find [WORDS]", "for each what it is, who made it and what its programs do", "", "the plugins on ph's list, which somebody has read and the owner of ph said yes to"),
    c(LOOK, "plugins add NAME, or ADDRESS [FOLDER]", "NAME: its page is open", "", "fetch a plugin with git, one of the list by its name or any other from an address or a folder on this Mac, and show it to the host user: what it is, what it runs and when, its files and what is wrong with it. Nothing of it runs before they press y there. For an agent it asks them instead, and exits with 1"),
    c(LOOK, "plugins update [NAME]", "for each that was added, whether there is a newer one", "", "with NAME, show the host user what changed in it, which y takes. One whose files are not those they said yes to is off until then"),
    c(LOOK, "plugins check ADDRESS [FOLDER]", "its file for plugin-list/ in ph's repository", "", "what a program can say of a plugin before it goes on the list, and the lines to look at. Runs nothing of it, and exits with 1 and says why if it cannot go there"),
    c(LOOK, "plugins remove NAME", "NAME is gone, and where what it saved is", "", "end its feed and delete its folder, if it was added with ph plugins add"),
    c(LOOK, "skill", "the skill", "", "print the skill that teaches an agent to use ph; ph --skill too"),
    c(PERSON, "version", "", "", "which version of ph this is, as ph 0.1.0; so does ph --version"),
    c(LOOK, "help [COMMAND]", "this", "", "every command, or one; so does ph COMMAND --help"),
];

/// Commands that ph runs itself, or the tests, and no one types.
pub const HIDDEN: [&str; 15] = ["told", "daemon", "hook", "do", "screen-text", "index", "move-to", "shader-note", "dev-window", "phantom-open", "phantom-panel", "phantom-run", "phantom-state", "phantom-wait", "phantom-wrapper"];

/// The whole word of a short one.
pub fn long(word: &str) -> &str {
    match word {
        "p" | "ph" => "phantom",
        "a" => "attach",
        w => w,
    }
}

impl Command {
    pub fn name(&self) -> &'static str {
        self.usage.split(' ').next().unwrap_or("")
    }

    /// The whole of it. What follows --json may be another program's.
    fn line(&self) -> String {
        let at = [" [COMMAND ", " [PROMPT]"].iter().find_map(|w| self.usage.find(w)).unwrap_or(self.usage.len());
        format!("ph {}{}{}", &self.usage[..at], if self.json.is_empty() { "" } else { " [--json]" }, &self.usage[at..])
    }
}

/// How a command that was called wrongly is called.
pub fn usage(name: &str) -> String {
    let all: Vec<String> = COMMANDS.iter().filter(|c| c.name() == name).map(Command::line).collect();
    format!("usage: {}", all.join(", or "))
}

/// `ph help`: what each command does, beside it, or under it if it is long, by what one wants to do. Of
/// only one command also what it prints.
pub fn help(only: &str) -> String {
    const LEFT: usize = 30;
    const WIDTH: usize = 88;
    let (mut out, mut group) = (String::new(), "");
    let mut all: Vec<&Command> = COMMANDS.iter().filter(|c| only.is_empty() || c.name() == only).collect();
    if only.is_empty() {
        all.sort_by_key(|c| GROUPS.iter().position(|g| *g == c.group));
    }
    for c in all {
        if only.is_empty() && group != c.group {
            out += &format!("{}{}\n\n", if group.is_empty() { "" } else { "\n" }, c.group);
            group = c.group;
        }
        // Not broken inside brackets.
        let mut depth = 0;
        let whole = |c: char| {
            depth += (c == '[') as i32 - (c == ']') as i32;
            if c == ' ' && depth > 0 { '\u{a0}' } else { c }
        };
        let left: Vec<String> = wrap(&c.line().chars().map(whole).collect::<String>(), WIDTH - 10).iter().map(|l| l.replace('\u{a0}', " ")).collect();
        out += &format!("  {}", left.join("\n          "));
        let prints = if c.prints.is_empty() || only.is_empty() { String::new() } else { format!(". Prints {}", c.prints) };
        let mut pad = LEFT.checked_sub(left[0].len() + 2).filter(|p| *p > 0 && left.len() == 1);
        for l in wrap(&format!("{}{prints}", c.does), WIDTH - LEFT) {
            out += &match pad.take() {
                Some(p) => format!("{:p$}{l}", ""),
                None => format!("\n{:LEFT$}{l}", ""),
            };
        }
        if !only.is_empty() && !c.json.is_empty() {
            out += &format!("\n{:LEFT$}--json: {}", "", c.json);
        }
        out += "\n";
    }
    out
}

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in s.split(' ') {
        match out.last_mut() {
            Some(l) if l.chars().count() + 1 + w.chars().count() <= width => *l += &format!(" {w}"),
            _ => out.push(w.into()),
        }
    }
    out
}

/// `ph skill`: how to do each job, as steps. The commands are not listed in it: `ph help` does that, and one in full costs
/// an agent only what it needs. With the list it was 36,717 letters, which Claude Code cut off.
pub fn skill() -> &'static str {
    include_str!("skill.md")
}
