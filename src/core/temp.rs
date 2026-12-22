// Temporary panes: which pane is one, the notes on the sessions seen in it,
// keeping it and wiping it. Not here: folders, notes and how one is started
// (src/temp.rs), and the keys that ask first (keys.rs).
use super::{Core, KILL_GRACE};
use crate::layout::PaneId;
use crate::proc;
use crate::proto::Req;
use crate::temp;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// A pane that is wiped when it is closed, unless he keeps it.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Temp {
    /// What its folder and its prompt are called (temp::folder).
    pub(super) key: String,
    /// It has a folder of its own; without one it works in a project, whose
    /// files are never touched.
    pub(super) own: bool,
    /// The agent sessions that ran in it (Claude Code starts another one at
    /// `/clear`), and the process of the last.
    sessions: Vec<String>,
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
    /// the pane it was started from.
    pub(super) fn opened(&mut self, id: PaneId, r: &Req) {
        let from = self.panes.values().find(|p| p.name == r.parent && !r.parent.is_empty()).map(|p| p.id);
        if let Some(f) = from.filter(|f| self.panes[f].agent.is_none()) {
            self.learn(f); // its agent may have only just started
        }
        let parent = from.and_then(|f| self.panes[&f].agent.as_ref()).map(|a| a.id.clone()).unwrap_or_default();
        let own = self.dir().is_some_and(|d| temp::folder(&d, &r.temporary) == r.cwd);
        let ti = self.tab_of(id);
        let Some(p) = self.panes.get_mut(&id) else { return };
        p.parent = parent;
        if !r.temporary.is_empty() {
            let t = Temp { key: r.temporary.clone(), own, ..Default::default() };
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
        let Some(s) = p.agent.as_ref().map(|a| a.id.clone()) else { return };
        let mut key = String::new();
        if let Some(t) = &mut p.temp {
            let known = t.sessions.contains(&s);
            if known || t.sessions.is_empty() || t.pid == pid {
                t.pid = pid;
            }
            if !known && t.pid == pid {
                t.sessions.push(s.clone());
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

    /// How many files are in the folder of a temporary pane, if it has one.
    pub(super) fn files(&self, id: PaneId) -> usize {
        let t = self.panes.get(&id).and_then(|p| p.temp.as_ref()).filter(|t| t.own);
        t.zip(self.dir()).map_or(0, |(t, d)| temp::contents(&temp::folder(&d, &t.key)).0)
    }

    /// Close a pane, and if it is temporary wipe it: its sessions are marked
    /// as discarded and its own folder goes, with what is in it only if `files`
    /// says so.
    pub(super) fn discard(&mut self, id: PaneId, files: bool) {
        if self.panes.get(&id).is_some_and(|p| p.temp.as_ref().is_some_and(|t| t.sessions.is_empty())) {
            self.learn(id); // closed before anybody looked what runs in it
        }
        let gone = self.panes.get_mut(&id).and_then(|p| Some((p.temp.take()?, p.pid, p.start)));
        self.close_pane(id);
        let Some(((t, pid, start), dir)) = gone.zip(self.dir()) else { return };
        self.note(&dir, |notes| t.sessions.iter().for_each(|s| notes.entry(s.clone()).or_default().discarded = true));
        // Its programs may still write on their way out, so not before they
        // have ended, and not on this thread.
        std::thread::spawn(move || {
            let until = Instant::now() + KILL_GRACE * 2;
            while pid > 0 && proc::start_time(pid) == Some(start) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Err(e) = temp::remove(&dir, &t.key, files) {
                eprintln!("ph: {e}");
            }
        });
    }

    /// A pane whose program ended by itself. Nobody is there to be asked, so a
    /// folder with files in it stays, for `ph tmp`.
    pub(super) fn close_ended(&mut self, id: PaneId) {
        let n = self.files(id);
        if n == 0 {
            return self.discard(id, false);
        }
        self.close_pane(id);
        self.say("ph tmp", format!("its folder has {}, so it stays", temp::count(n)));
    }

    /// Keep a temporary pane: its session gets a name, and its own folder moves
    /// to where kept work is, or to `to`. Returns that folder, or nothing if it
    /// works in a project.
    pub(super) fn keep(&mut self, id: PaneId, name: &str, to: &str) -> Result<String, String> {
        if self.panes.get(&id).is_some_and(|p| p.temp.as_ref().is_some_and(|t| t.sessions.is_empty())) {
            self.learn(id);
        }
        let dir = self.dir().ok_or("no folder to keep it in")?;
        let p = self.panes.get(&id).ok_or("no pane")?;
        let t = p.temp.clone().ok_or(format!("{} is not temporary", p.name))?;
        let name = temp::title(name, &t.key);
        let folder = temp::keep_folder(&dir, &t.key, t.own, &name, to)?;
        if let Some(p) = self.panes.get_mut(&id) {
            p.temp = None;
        }
        if t.own {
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
        }
        if let Some(tab) = self.tab_of(id).and_then(|ti| self.tabs.get_mut(ti)).filter(|tab| tab.name == t.name()) {
            tab.name = name.clone();
        }
        temp::note(&dir, |notes| t.sessions.iter().for_each(|s| notes.entry(s.clone()).or_default().keep(&name, &folder)))?;
        Ok(folder)
    }
}
