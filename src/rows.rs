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
    pub tab_name: String,
    pub id: PaneId,
    pub pane: String,
    /// In front in its tab, and that tab in front.
    pub front: bool,
    /// Which agent runs in it, if one does.
    pub agent: String,
    /// What to call it: the name he gave an agent's session, else its tab's,
    /// else its folder. Without an agent, the program.
    pub name: String,
    pub program: String,
    pub folder: String,
    /// All of that folder's path.
    pub path: String,
    pub temporary: bool,
    pub state: String,
    pub waits: bool,
    /// What it asks or is doing, in its own words.
    pub says: String,
    /// How long it has been in its state.
    pub age: String,
}

impl Row {
    /// Whether it is of the kind asked for and has every word.
    pub fn is(&self, f: &Filter) -> bool {
        let temporary = if self.temporary { "temporary" } else { "" };
        let all = [&self.name, &self.tab_name, &self.pane, &self.program, &self.folder, &self.state, &self.says, temporary].join(" ").to_lowercase();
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
    /// The same without the prefix, where he has one (`ph keys direct=off` takes
    /// them all away). ctrl+w is not one: it deletes a word in a shell. Nor is
    /// ctrl+k, which goes to the pane above.
    pub direct: &'static str,
    pub does: &'static str,
    pub on: On,
}

#[derive(PartialEq, Clone, Copy)]
pub enum On {
    /// The pane in front, or the tab or the look round it: a command.
    Pane,
    /// Anything else that a key alone does.
    Any,
    /// Only to read: several keys, or keys of a place that must be open.
    Read,
}

const fn k(key: &'static str, on: On, does: &'static str) -> KeyRow {
    KeyRow { key, direct: "", does, on }
}

const fn d(key: &'static str, direct: &'static str, on: On, does: &'static str) -> KeyRow {
    KeyRow { key, direct, does, on }
}

pub const KEYS: &[KeyRow] = &[
    d("C-a s", "C-s", On::Pane, "split right"),
    d("C-a i", "C-i", On::Pane, "split below"),
    k("C-a !", On::Pane, "move it to a new tab"),
    k("C-a K", On::Pane, "move its temporary session to a folder"),
    d("C-a z", "C-Enter", On::Pane, "zoom, and back"),
    k("C-a x", On::Pane, "close it"),
    k("C-a ,", On::Pane, "rename the tab"),
    d("C-a g", "C-m", On::Pane, "sidebar: open it and go to it, from inside close it"),
    k("C-a [", On::Pane, "copy mode"),
    k("C-a PageUp", On::Pane, "copy mode, a page up"),
    k("C-a e", On::Pane, "look: the next thing that moves at the top right (E: the last)"),
    k("C-a o", On::Pane, "look: the next light of the logo (O: the last)"),
    k("C-a r", On::Pane, "look: the next light of the cursor (R: the last)"),
    k("C-a c", On::Any, "new tab"),
    k("C-a n", On::Any, "next tab"),
    k("C-a p", On::Any, "previous tab"),
    k("C-a 1 .. 9", On::Read, "go to a tab by its number"),
    k("M-1 .. 9", On::Read, "the same without the prefix"),
    k("C-PageUp", On::Any, "previous tab, without the prefix"),
    k("C-PageDown", On::Any, "next tab, without the prefix"),
    k("C-h", On::Any, "go to the pane on the left (Vim's splits first), round through the sidebar if it is open"),
    k("C-j", On::Any, "go to the pane below"),
    k("C-k", On::Any, "go to the pane above"),
    k("C-l", On::Any, "go to the pane on the right, round through the sidebar as well"),
    k("C-Backslash", On::Any, "back to the pane you moved from"),
    k("C-a h j k l", On::Read, "resize the pane, or the sidebar from inside it; the arrows too; again without the prefix"),
    d("C-a N", "C-n", On::Any, "go to the next pane that waits for you"),
    k("C-a w", On::Any, "overview: every pane, who waits first"),
    d("C-a f", "C-p", On::Any, "palette: panes and sessions, @ agents (project= harness=), / files, > commands, ? keys"),
    k("C-a ?", On::Any, "palette, on this list"),
    d("C-a Space", "C-Space", On::Any, "quick prompt"),
    k("C-a d", On::Any, "detach; everything keeps running"),
    k("C-a C-a", On::Any, "a C-a for the program in front"),
    k("C-a C-s ..", On::Read, "C-a and then one of the keys without a prefix: that key for the program"),
    k("quick prompt", On::Read, "Tab the next agent, C-o the folder, Enter start, S-Enter a new line"),
    k("quick prompt", On::Read, "while it runs: C-a s, i or c take it out, C-o moves it to a folder"),
    k("palette", On::Read, "Enter a new tab, C-s right, C-i below, C-o in the pane in front"),
    k("palette", On::Read, "C-t projects, C-r only this project, C-e what agents ran themselves"),
    k("overview", On::Read, "type to filter, arrows or C-j C-k move, Enter goes there"),
    k("copy mode", On::Read, "v select, V rows, y copy, / ? search, n N again, q leave"),
];
