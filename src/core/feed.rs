// Programs that stay connected (`ph feed`) and what each shows in ph while it does: what it
// sets is not saved, and goes with the connection. A row for something that has no pane is a pane
// in no tab, whose program begins when he goes to it: so all that ph does with an agent's pane
// holds for it. Not here: the connection (server.rs, stream.rs).
use super::pane::{Fg, Pane, env_of};
use super::views::id_of;
use super::{Core, Tab};
use crate::layout::{Node, PaneId};
use crate::index;
use crate::plug;
use crate::proto::{self, Reply, Req, frame};
use crate::stream::{self, Sub};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::net::UnixStream;

/// Of all feeds together. Each is a small shell that waits, and one of the 511 terminals of macOS.
const ROWS: usize = 100;
/// What waits in a row for him to come, and is then the program, on a clean screen.
const WAITS: &str = "read -r _ && printf '\\033[H\\033[2J' && exec \"$@\"";

pub(super) struct Feed {
    sub: Sub,
    /// Empty for one that only listens.
    name: String,
    /// What its entry in the sidebar says at the right, if it has one.
    entry: Option<String>,
    /// What it says on the status line, while ph has nothing to say there.
    line: String,
    /// What it was told last: of every pane its name, state, kind and message, and of the one
    /// in front its name and folder.
    told: BTreeMap<PaneId, [String; 4]>,
    front: (String, String),
}

/// What a program says, as a row can show it.
pub(super) fn short(s: &str, most: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(most).collect()
}

impl Core {
    /// The first request of a connection. One of each name, so that two never fight over a line.
    pub(super) fn begin_feed(&mut self, r: &Req, conn: Option<(u64, UnixStream)>) -> Option<Reply> {
        let Some((id, sock)) = conn else { return Some(Reply::err("feed needs a connection")) };
        if !r.name.is_empty() && self.feeds.iter().any(|f| f.name == r.name) {
            return Some(Reply::err(format!("a feed {} is connected already", r.name)));
        }
        let Some(sub) = stream::start(id, None, sock, self.cfg.client_buffer, usize::MAX) else { return Some(Reply::err("cannot start stream")) };
        sub.push(&frame(b'J', &serde_json::to_vec(&Reply { ok: true, v: proto::PROTO, ..Default::default() }).unwrap_or_default()));
        self.feeds.push(Feed { sub, name: r.name.clone(), entry: None, line: String::new(), told: BTreeMap::new(), front: Default::default() });
        None
    }

    /// Each one after it. Only what is wrong is answered.
    pub(super) fn feed(&mut self, id: u64, r: Result<Box<Req>, String>) {
        let Some(i) = self.feeds.iter().position(|f| f.sub.id == id) else { return };
        let done = r.and_then(|r| match r.op.as_str() {
            _ if self.feeds[i].name.is_empty() => Err("a feed without a name only listens".into()),
            "entry" => {
                self.feeds[i].entry = Some(short(&r.text, 12));
                Ok(())
            }
            "status" => {
                self.feeds[i].line = short(&r.text, 60);
                Ok(())
            }
            "row" => self.feed_row(self.feeds[i].name.clone(), &r),
            other => Err(format!("a feed has no op {other:?}")),
        });
        if let Err(e) = done {
            let e = frame(b'J', &serde_json::to_vec(&Reply::err(e)).unwrap_or_default());
            // One that has read nothing for 8 MB is not there.
            if !self.feeds.iter().any(|f| f.sub.id == id && f.sub.push(&e)) {
                self.feed_gone(id);
            }
        }
    }

    /// Its rows stay, and say that nobody knows any more.
    pub(super) fn feed_gone(&mut self, id: u64) {
        let Some(i) = self.feeds.iter().position(|f| f.sub.id == id) else { return };
        let f = self.feeds.remove(i);
        f.sub.close();
        let left: Vec<PaneId> = self.panes.values().filter(|p| !f.name.is_empty() && p.feed == f.name && p.exit.is_empty() && p.reporter.is_none()).map(|p| p.id).collect();
        for id in left {
            self.set_status(id, "unknown", "", &format!("{} is gone", f.name));
        }
    }

    // ---- rows without a pane ----

    /// A row by its key, which is the pane's name: new, changed, or with the state `closed` gone.
    fn feed_row(&mut self, feed: String, r: &Req) -> Result<(), String> {
        const STATES: [&str; 7] = ["working", "blocked", "done", "idle", "error", "unknown", "closed"];
        if r.pane.is_empty() || r.pane != short(&r.pane, 60) || !STATES.contains(&r.state.as_str()) {
            return Err(format!("a row needs pane, its key of at most 60 characters, and a state: {}", STATES.join(", ")));
        }
        let id = match self.panes.values().find(|p| p.name == r.pane) {
            Some(p) if p.feed != feed => return Err(format!("a pane named {} exists", r.pane)),
            Some(p) if r.state == "closed" => {
                // Once open it is his.
                if p.unopened {
                    self.close_pane(p.id);
                }
                return Ok(());
            }
            Some(p) => p.id,
            None if r.state == "closed" => return Ok(()),
            None if r.argv.is_empty() => return Err("a row needs argv, the command that opens it".into()),
            None if self.panes.values().filter(|p| p.unopened).count() >= ROWS => return Err(format!("there are {ROWS} rows already")),
            None => {
                let (id, name) = self.fresh(&r.pane);
                let run = ["/bin/sh", "-c", WAITS, "row"].map(String::from).into_iter().chain(r.argv.clone()).collect();
                self.start_pane(id, name, r.argv.clone(), run, (r.cwd.clone(), &env_of(r)?), (80, 24))?;
                self.panes.entry(id).and_modify(|p| (p.explicit, p.unopened, p.feed) = (true, true, feed));
                id
            }
        };
        let by = self.panes.values().find(|p| p.name == r.parent).map_or(0, |p| p.id);
        let Some(p) = self.panes.get_mut(&id) else { return Ok(()) };
        (p.by, p.called, p.fg) = (by, short(if r.name.is_empty() { &r.pane } else { &r.name }, 60), None);
        // Open, its program can say its state itself, and knows better.
        if p.exit.is_empty() && p.reporter.is_none() {
            p.set_children(&r.children);
            self.set_status(id, &r.state, &short(&r.kind, 20), &short(&r.text, 300));
        }
        Ok(())
    }

    /// He goes to a row: it has a tab now, and its program begins.
    pub(super) fn open_row(&mut self, id: PaneId) {
        let Some(p) = self.panes.get_mut(&id).filter(|p| p.unopened) else { return };
        p.unopened = false;
        let name = p.called.clone();
        self.tabs.push(Tab { root: Node::Leaf(id), active: id, name, zoom: None, arranged: None });
        self.relayout();
        if let Some(p) = self.panes.get(&id) {
            p.input.send(b"\r".to_vec());
        }
    }

    // ---- what happens, told to each ----

    pub(super) fn tell_feeds(&mut self, e: &Value) {
        let f = frame(b'E', e.to_string().as_bytes());
        let gone: Vec<u64> = self.feeds.iter().filter(|x| !x.sub.push(&f)).map(|x| x.sub.id).collect();
        gone.into_iter().for_each(|id| self.feed_gone(id));
    }

    /// Panes that came, went or say something else now, and the one in front: seen by comparing, once
    /// for each round of the loop, since much opens and closes them. So a new feed is told of all there
    /// are in the same way, and one state that a next one replaced at once is left out.
    pub(super) fn tell_changes(&mut self) {
        if self.feeds.is_empty() || self.shutting.is_some() {
            return;
        }
        let fg = |p: &Pane| p.fg.clone().unwrap_or_else(|| self.fg_info(p));
        let now: BTreeMap<PaneId, [String; 4]> = self.panes.values().map(|p| (p.id, [p.name.clone(), Self::shown(p, &fg(p)).into(), p.kind.clone(), p.msg.clone()])).collect();
        let front = self.focus().and_then(|id| self.panes.get(&id)).map(|p| (p.id, p.name.clone(), if p.here.is_empty() { p.cwd.clone() } else { p.here.clone() })).unwrap_or_default();
        let mut feeds = std::mem::take(&mut self.feeds);
        let mut gone = Vec::new();
        for f in &mut feeds {
            let mut all: Vec<Value> = f.told.iter().filter(|t| !now.contains_key(t.0)).map(|t| json!({"event": "closed", "pane": t.1[0]})).collect();
            all.extend(now.iter().filter(|n| f.told.get(n.0) != Some(n.1)).map(|n| self.heard(if f.told.contains_key(n.0) { "state" } else { "opened" }, *n.0)));
            if !all.is_empty() {
                f.told = now.clone();
            }
            if (&f.front.0, &f.front.1) != (&front.1, &front.2) {
                all.push(self.heard("focus", front.0));
                f.front = (front.1.clone(), front.2.clone());
            }
            if !all.iter().all(|e| f.sub.push(&frame(b'E', e.to_string().as_bytes()))) {
                gone.push(f.sub.id);
            }
        }
        self.feeds = feeds;
        gone.into_iter().for_each(|id| self.feed_gone(id));
    }

    /// An event of a pane, with what `ph ls --json` says of it, by the same names.
    fn heard(&self, event: &str, id: PaneId) -> Value {
        let Some(p) = self.panes.get(&id) else { return json!({"event": event, "pane": ""}) };
        let fg: Fg = p.fg.clone().unwrap_or_else(|| self.fg_info(p));
        let tab = self.tab_of(id).filter(|t| Some(*t) != self.lead_tab()).map_or(0, |t| t + 1);
        json!({
            "event": event, "pane": p.name, "parent": self.name_of(Some(p.by)), "state": Self::shown(p, &fg), "kind": p.kind, "message": p.msg,
            "tab": tab, "program": fg.prog, "folder": fg.cwd, "since": index::now() - p.since.elapsed().as_secs() as i64,
        })
    }

    /// What they say on the status line, each after its name.
    pub(super) fn feed_lines(&self) -> Vec<(String, String)> {
        self.feeds.iter().filter(|f| !f.line.is_empty()).map(|f| (f.name.clone(), f.line.clone())).collect()
    }

    // ---- its entry in the sidebar ----

    /// The entries by name, each with the number of its line and what it says.
    pub(super) fn feed_entries(&self) -> Vec<(PaneId, String, String)> {
        let mut all: Vec<_> = self.feeds.iter().filter_map(|f| Some((id_of(&format!("feed {}", f.name)), f.name.clone(), f.entry.clone()?))).collect();
        all.sort_by(|a, b| a.1.cmp(&b.1));
        all
    }

    pub(super) fn feed_of(&self, id: PaneId) -> Option<String> {
        self.feed_entries().into_iter().find(|e| e.0 == id).map(|e| e.1)
    }

    /// Enter on it opens the view of the plugin with that name.
    pub(super) fn press_feed(&mut self, name: &str) {
        let opened = plug::read(&self.dir().unwrap_or_default(), name).and_then(|p| self.open_plugin(&p));
        if let Err(e) = opened {
            self.say(name, e);
        }
    }
}
