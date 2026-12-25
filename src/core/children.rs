// What runs behind a pane's agent and has a record of its own: its subagents, for
// Claude Code also its background shells, and a question that Codex asks before it has
// a state. The pane shows how many there are, and waits for him when one of them does.
// Not here: the agent's own state (core.rs), and what the row looks like (list.rs).
use super::Core;
use super::pane::{Pane, Report};
use crate::clock::Instant;
use crate::layout::PaneId;
use std::time::{SystemTime, UNIX_EPOCH};

/// No more than this many for one pane, whatever a program prints.
const MOST: usize = 256;

pub(super) struct Child {
    id: String,
    /// What the agent calls it; empty for what is no subagent.
    name: String,
    /// `working`, `blocked` or `idle`.
    state: String,
    kind: String,
    question: String,
    /// The question came from a hook, since its own record goes on saying `working`: so
    /// it is the agent's record that says when it is answered.
    hooked: bool,
    since: SystemTime,
}

impl Child {
    fn turn(&mut self, state: &str, kind: &str, question: &str, hooked: bool) {
        if self.state != state || self.question != question {
            self.since = SystemTime::now();
        }
        (self.state, self.kind, self.question, self.hooked) = (state.into(), kind.into(), question.into(), hooked);
    }

    /// Whether this is what the agent asks for it. Claude Code shows one question at a
    /// time and says which, but not whose. A long one may be cut.
    fn is_asked(&self, by_agent: &str) -> bool {
        let start = by_agent.trim_end_matches(['…', '.']);
        self.hooked && !start.is_empty() && self.question.starts_with(start)
    }
}

impl Pane {
    /// The agent's own record, before it counts: which questions of its subagents are
    /// answered by it, and whether any can still run.
    pub(super) fn agent_says(&mut self, state: &str, msg: &str) {
        let (was, asked, _) = &self.own;
        if was == "blocked" && (state != "blocked" || msg != asked) {
            // Another question may be next, and the others wait for theirs.
            for c in self.children.iter_mut().filter(|c| c.hooked && (state != "blocked" || c.is_asked(asked))) {
                c.turn("working", "", "", false);
            }
        }
        // Claude Code says `working` as long as anything runs behind it.
        if matches!(state, "done" | "idle") {
            self.children.clear();
        }
    }
}

impl Core {
    /// A record with an id: of a child of the pane's agent.
    pub(super) fn child_says(&mut self, id: PaneId, r: Report) {
        let Some(p) = self.panes.get_mut(&id) else { return };
        let at = p.children.iter().position(|c| c.id == r.id);
        if matches!(r.state, "none" | "done" | "error") {
            if let Some(i) = at {
                p.children.remove(i);
                p.worker = Some(Instant::now());
            }
        } else if at.is_some() || p.children.len() < MOST {
            let i = at.unwrap_or(p.children.len());
            if at.is_none() {
                p.worker = Some(Instant::now());
                p.children.push(Child { id: r.id, name: String::new(), state: String::new(), kind: String::new(), question: String::new(), hooked: false, since: SystemTime::now() });
            }
            let c = &mut p.children[i];
            if !r.title.is_empty() {
                c.name = r.title.chars().filter(|c| !c.is_control()).collect();
            }
            c.turn(r.state, r.kind, if r.state == "blocked" { &r.msg } else { "" }, false);
        }
        self.settle(id);
    }

    /// `ph hook`: a subagent asks for a permission. One that is not known has ended
    /// since: the hook runs beside the agent, and can come late.
    pub(super) fn child_asks(&mut self, id: PaneId, child: &str, question: &str) {
        let Some(p) = self.panes.get_mut(&id) else { return };
        let Some(c) = p.children.iter_mut().find(|c| c.id == child) else { return };
        c.turn("blocked", "permission", question, true);
        self.settle(id);
    }

    /// The pane shows its agent's own state, but `blocked` while a child waits for him.
    pub(super) fn settle(&mut self, id: PaneId) {
        let Some(p) = self.panes.get_mut(&id) else { return };
        p.count = p.children.iter().filter(|c| !c.name.is_empty()).count();
        let (state, msg, kind) = p.own.clone();
        let first = p.children.iter().filter(|c| c.state == "blocked").min_by_key(|c| c.since);
        let of = |name: &str, q: &str| [name, q].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(": ");
        let (state, kind, msg) = match (state.as_str(), first) {
            ("blocked", _) => {
                let whose = p.children.iter().filter(|c| c.is_asked(&msg)).min_by_key(|c| c.since).map_or("", |c| &c.name);
                let msg = of(whose, &msg);
                (state, kind, msg)
            }
            (_, Some(c)) => {
                let msg = of(&c.name, &c.question);
                ("blocked".into(), c.kind.clone(), if msg.is_empty() { c.id.clone() } else { msg })
            }
            // He has answered something that runs behind it: it waits again, which is no news.
            ("done", None) if p.state == "blocked" && p.behind > 0 => {
                p.own.0 = "idle".into();
                ("idle".into(), kind, msg)
            }
            _ => (state, kind, msg),
        };
        self.show_status(id, &state, &kind, &msg);
    }
}

/// For `ph ls --json`.
pub(super) fn json(p: &Pane) -> serde_json::Value {
    let of = |c: &Child| {
        let since = c.since.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        serde_json::json!({"id": c.id, "name": c.name, "state": c.state, "question": c.question, "since": since})
    };
    p.children.iter().map(of).collect()
}
