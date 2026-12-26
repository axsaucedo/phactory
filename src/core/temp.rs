// Temporary panes: which pane is one, the notes on the sessions seen in it,
// moving it to another folder and discarding it. Not here: folders, notes and
// how one is started (src/temp.rs).
use super::{Core, KILL_GRACE};
use crate::agents::Session;
use crate::layout::PaneId;
use crate::proc;
use crate::proto::Req;
use crate::temp;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// A pane that is discarded when it is closed, unless he moves it to a folder.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Temp {
    /// What its folder and its prompt are called (temp::folder).
    pub(super) key: String,
    /// The agent sessions that ran in it (Claude Code starts another one at
    /// `/clear`), and the process of the last.
    pub(super) seen: Vec<Session>,
    #[serde(skip)]
    pid: i32,
}

impl Temp {
    pub(super) fn name(&self) -> &str {
        temp::name(&self.key)
    }
}

impl Core {
    /// What a request that opens a pane says of it: that it is temporary, and
    /// the pane it was started from. That is the pane the command was typed in,
    /// unless it names another, as the quick prompt's box does.
    pub(super) fn opened(&mut self, id: PaneId, r: &Req) {
        let from = self.panes.values().find(|p| p.name == r.parent && !r.parent.is_empty()).map(|p| p.id);
        if let Some(f) = from.filter(|f| self.panes[f].agent.is_none()) {
            self.learn(f); // its agent may have only just started
        }
        let parent = from.and_then(|f| self.panes[&f].agent.as_ref()).map(|a| a.id.clone()).unwrap_or_default();
        let own = !r.temporary.is_empty() && self.dir().is_some_and(|d| temp::folder(&d, &r.temporary) == r.cwd);
        let ti = self.tab_of(id);
        let named = |n: &str| self.panes.values().find(|p| p.name == n && !n.is_empty()).map(|p| p.id);
        let by = named(&r.parent).or(named(&r.from)).unwrap_or(0);
        let Some(p) = self.panes.get_mut(&id) else { return };
        (p.parent, p.by, p.about) = (parent, by, super::requests::one_line(&r.about));
        p.notes = Some(&r.notes).filter(|n| !n.is_empty()).map(Into::into);
        if own {
            let t = Temp { key: r.temporary.clone(), ..Default::default() };
            if let Some(tab) = ti.filter(|_| r.op == "newtab").and_then(|ti| self.tabs.get_mut(ti)) {
                tab.name = t.name().into();
            }
            p.temp = Some(t);
        }
    }

    /// Process `pid` runs the pane's agent session: note what only we know of
    /// it. A temporary pane marks the session it was started for, and those
    /// the same process goes on with, but not what he resumes in its shell.
    pub(super) fn note_session(&mut self, id: PaneId, pid: i32) {
        let Some(dir) = self.dir() else { return };
        let Some(p) = self.panes.get_mut(&id) else { return };
        let Some(a) = p.agent.clone() else { return };
        let s = a.id.clone();
        let mut key = String::new();
        if let Some(t) = &mut p.temp {
            let known = t.seen.iter().any(|k| k.id == s);
            if known || t.seen.is_empty() || t.pid == pid {
                t.pid = pid;
            }
            if !known && t.pid == pid {
                t.seen.push(a);
                key = t.key.clone();
            }
        }
        let parent = Some(std::mem::take(&mut p.parent)).filter(|f| !f.is_empty() && *f != s);
        if key.is_empty() && parent.is_none() {
            return;
        }
        self.note(&dir, |notes| {
            let n = notes.entry(s).or_default();
            if !key.is_empty() {
                (n.temporary, n.discarded) = (key, false);
            }
            if let Some(f) = parent.filter(|_| n.parent.is_empty()) {
                n.parent = f;
            }
        });
    }

    fn note(&self, dir: &str, change: impl FnOnce(&mut temp::Notes)) {
        if let Err(e) = temp::note(dir, change) {
            eprintln!("ph: {e}");
        }
    }

    /// Close a pane. If it is temporary it is discarded: its folder and what its
    /// agents kept of it are held for a day, in case he wants it back.
    pub(super) fn discard(&mut self, id: PaneId) {
        if self.panes.get(&id).is_some_and(|p| p.temp.as_ref().is_some_and(|t| t.seen.is_empty())) {
            self.learn(id); // closed before anybody looked what runs in it
        }
        let gone = self.panes.get_mut(&id).and_then(|p| Some((p.temp.take()?, p.pid)));
        self.close_pane(id);
        let Some(((t, pid), dir)) = gone.zip(self.dir()) else { return };
        // Hidden at once.
        self.note(&dir, |notes| t.seen.iter().for_each(|s| notes.entry(s.id.clone()).or_default().discarded = true));
        self.say("discarded", format!("{}, held for a day: ph tmp restore brings it back", t.name()));
        // Its programs may still write on their way out, so not before they
        // have ended, and not on this thread.
        let left: Vec<_> = [pid, t.pid].into_iter().filter(|p| *p > 0).filter_map(|p| Some((p, proc::start_time(p)?))).collect();
        std::thread::spawn(move || {
            let until = Instant::now() + KILL_GRACE * 3;
            while left.iter().any(|(p, start)| proc::start_time(*p) == Some(*start)) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Err(e) = temp::hold(&dir, &t.key, t.seen) {
                eprintln!("ph: {e}");
            }
        });
    }

    /// Keep a temporary pane: its session gets a name, and its folder moves to
    /// where kept work is, or to `to`. Returns that folder.
    pub(super) fn keep(&mut self, id: PaneId, name: &str, to: &str) -> Result<String, String> {
        if self.panes.get(&id).is_some_and(|p| p.temp.as_ref().is_some_and(|t| t.seen.is_empty())) {
            self.learn(id);
        }
        let dir = self.dir().ok_or("no folder to keep it in")?;
        let p = self.panes.get(&id).ok_or("no pane")?;
        let t = p.temp.clone().ok_or(format!("{} is not temporary: it has no folder of its own to move", p.name))?;
        let name = temp::title(name, &t.key);
        let folder = temp::keep_folder(&dir, &t.key, &name, to)?;
        let project = self.project_at(&folder);
        if let Some(p) = self.panes.get_mut(&id) {
            (p.temp, p.project) = (None, project); // it is work of that place now
        }
        // Programs in it are in the new place already. What we remember of
        // panes that were in it is not.
        let old = temp::folder(&dir, &t.key);
        for p in self.panes.values_mut() {
            for d in [&mut p.cwd, &mut p.here] {
                if let Some(rest) = d.strip_prefix(&old).filter(|r| r.is_empty() || r.starts_with('/')) {
                    *d = format!("{folder}{rest}");
                }
            }
            p.fg_old = true;
        }
        if let Some(tab) = self.tab_of(id).and_then(|ti| self.tabs.get_mut(ti)).filter(|tab| tab.name == t.name()) {
            tab.name = name.clone();
        }
        temp::note(&dir, |notes| t.seen.iter().for_each(|s| notes.entry(s.id.clone()).or_default().keep(&name, &folder)))?;
        Ok(folder)
    }
}
