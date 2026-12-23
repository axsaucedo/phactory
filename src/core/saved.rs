// The layout file: what is saved, when it is written, and starting everything
// again from it. Not here: how a pane starts (pane.rs) and how an agent's
// session is found (agents.rs).
use super::render::folder_name;
use super::temp::Temp;
use super::{Core, Tab, size};
use crate::agents::{self, Session};
use crate::layout::PaneId;
use crate::look::Look;
use crate::notify;
use crate::proto::Facts;
use super::reload::Handover;
use crate::proc;
use crate::pty;
use crate::temp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::os::fd::{FromRawFd, OwnedFd};

#[derive(Serialize, Deserialize, Default)]
pub(super) struct Saved {
    tabs: Vec<Tab>,
    cur: usize,
    next_id: PaneId,
    #[serde(default)]
    cols: u16,
    #[serde(default)]
    rows: u16,
    panes: BTreeMap<PaneId, SavedPane>,
    #[serde(default)]
    facts: Facts,
    #[serde(default)]
    look: BTreeMap<String, String>,
    #[serde(default)]
    notify: notify::Saved,
    /// The pid and start time of what runs in the popup. It does not come
    /// back, but must not outlive a daemon that died.
    #[serde(default)]
    popup: Option<(i32, u64)>,
    /// And if that is temporary, it is discarded then.
    #[serde(default)]
    popup_temp: Option<Temp>,
}

#[derive(Serialize, Deserialize, Clone)]
pub(super) struct SavedPane {
    name: String,
    argv: Vec<String>,
    #[serde(default)]
    explicit: bool,
    cwd: String,
    #[serde(default)]
    pid: i32,
    #[serde(default)]
    start: u64,
    #[serde(default)]
    agent: Option<Session>,
    #[serde(default)]
    temp: Option<Temp>,
    #[serde(default)]
    parent: String,
}

impl Core {
    // ---- save and restore ----

    pub(super) fn saved(&self) -> Saved {
        let popup = self.running().or(self.popup.as_ref().map(|p| p.id));
        Saved {
            popup: popup.and_then(|id| self.panes.get(&id)).map(|p| (p.pid, p.start)),
            popup_temp: popup.and_then(|id| self.panes.get(&id)).and_then(|p| p.temp.clone()),
            tabs: self.tabs.clone(),
            cur: self.cur,
            next_id: self.next_id,
            cols: self.ui_cols,
            rows: self.ui_rows,
            facts: self.facts.clone(),
            look: self.fx.look.saved(),
            notify: self.notify.saved(),
            panes: self
                .panes
                .values()
                .filter(|p| self.tab_of(p.id).is_some())
                .map(|p| (p.id, SavedPane { name: p.name.clone(), argv: p.argv.clone(), explicit: p.explicit, cwd: if p.here.is_empty() { p.cwd.clone() } else { p.here.clone() }, pid: p.pid, start: p.start, agent: p.agent.clone(), temp: p.temp.clone(), parent: p.parent.clone() }))
                .collect(),
        }
    }

    /// Write the state file atomically if anything changed. A failure is said
    /// on stderr once and shown in the snapshot until a save works again.
    pub(super) fn save(&mut self) {
        if self.cfg.state_path.is_empty() || self.shutting.is_some() {
            return;
        }
        let Ok(b) = serde_json::to_vec(&self.saved()) else { return };
        if b == self.last_saved && self.save_err.is_empty() {
            return;
        }
        let tmp = format!("{}.tmp", self.cfg.state_path);
        let res = std::fs::write(&tmp, &b).and_then(|_| std::fs::rename(&tmp, &self.cfg.state_path));
        match res {
            Ok(()) => {
                if !self.save_err.is_empty() {
                    eprintln!("ph: saving state works again");
                }
                self.save_err.clear();
                self.last_saved = b;
            }
            Err(e) => {
                let msg = format!("cannot save state to {}: {e}", self.cfg.state_path);
                if msg != self.save_err {
                    eprintln!("ph: {msg}");
                }
                self.save_err = msg;
            }
        }
    }

    /// Programs left running by a daemon that died without closing them:
    /// recognised by pid and start time from the state file, and killed.
    pub fn kill_orphans(state_path: &str) {
        let Ok(b) = std::fs::read(state_path) else { return };
        let Ok(s) = serde_json::from_slice::<Saved>(&b) else { return };
        for (pid, start) in s.panes.values().map(|p| (p.pid, p.start)).chain(s.popup) {
            if pid > 0 && start != 0 && proc::start_time(pid) == Some(start) {
                pty::kill_group(pid, libc::SIGKILL);
                // SAFETY: kill(2) of one pid, in case it left its group.
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        }
    }

    /// Everything as it was saved. After a `ph reload` the panes in `h` have their
    /// programs still, and only what is round them is made again.
    pub fn restore(&mut self, h: Option<Handover>) {
        self.reloaded = h.is_some();
        let (handed, mut h) = h.map_or_else(Default::default, |h| (Some(h.saved), h.panes));
        let path = &self.cfg.state_path;
        let read = std::fs::read(path);
        if let (Err(e), None) = (&read, &handed)
            && e.kind() == std::io::ErrorKind::NotFound
        {
            eprintln!("ph: nothing to restore: {e}");
            return;
        }
        let s: Saved = match handed.map_or_else(|| read.map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())), Ok) {
            Ok(s) => s,
            Err(e) => {
                // The next save would write over it, and it may be all there
                // is of the owner's layout: keep it for him to look at.
                let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let aside = format!("{path}.unreadable-{secs}");
                match std::fs::rename(path, &aside) {
                    Ok(()) => eprintln!("ph: cannot read the saved layout ({e}); starting empty, the old file is kept as {aside}"),
                    Err(r) => eprintln!("ph: cannot read the saved layout ({e}); starting empty, and cannot keep the old file as {aside}: {r}"),
                }
                return;
            }
        };
        self.next_id = s.next_id.max(s.panes.keys().max().map_or(1, |m| m + 1));
        self.facts = s.facts.clone();
        self.fx.look = Look::restored(&s.look);
        if s.cols > 2 && s.rows > 4 && s.cols <= 1000 && s.rows <= 1000 {
            self.ui_cols = s.cols;
            self.ui_rows = s.rows;
        }
        // Keep only tabs whose every leaf is a known pane, each pane once.
        let mut used = std::collections::BTreeSet::new();
        for t in s.tabs {
            let mut ids = Vec::new();
            t.root.leaves(&mut ids);
            if ids.is_empty() || ids.iter().any(|i| !s.panes.contains_key(i) || !used.insert(*i)) {
                eprintln!("ph: dropping a malformed tab from the state file");
                continue;
            }
            let active = if ids.contains(&t.active) { t.active } else { ids[0] };
            // A layout from before tabs had names: the one he saw last.
            let name = if t.name.is_empty() { folder_name(&s.panes[&active].cwd) } else { t.name };
            self.tabs.push(Tab { root: t.root, active, name, zoom: t.zoom });
        }
        let dir = self.dir();
        if let Some((t, d)) = s.popup_temp.zip(dir.as_ref())
            && let Err(e) = temp::hold(d, &t.key, t.seen)
        {
            eprintln!("ph: {e}");
        }
        self.cur = s.cur.min(self.tabs.len().saturating_sub(1));
        let mut said = Vec::new();
        for ti in 0..self.tabs.len() {
            let mut ids = Vec::new();
            self.tabs[ti].root.leaves(&mut ids);
            let rs = self.rects(ti);
            for id in ids {
                let sp = s.panes[&id].clone();
                let r = rs.get(&id).copied().unwrap_or_default();
                if let Some(o) = h.remove(&id) {
                    // SAFETY: the old build left it open for us alone.
                    let known = (unsafe { OwnedFd::from_raw_fd(o.master) }, sp.pid, sp.start);
                    self.start_pane(id, sp.name, sp.argv, Vec::new(), sp.cwd, size(r), Some(known)).expect("a terminal for a program that runs");
                    let p = self.panes.get_mut(&id).expect("just made");
                    (p.explicit, p.agent, p.temp, p.parent, p.exit) = (sp.explicit, sp.agent, sp.temp, sp.parent, o.exit);
                    p.term.vt_write(&o.screen);
                    p.seen.borrow_mut().status.clear();
                    said.push((id, o.said));
                    continue;
                }
                // A folder that is gone: the home folder, and say so in the pane.
                let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
                let gone = !sp.cwd.is_empty() && !std::path::Path::new(&sp.cwd).is_dir();
                let cwd = if gone { home } else { sp.cwd.clone() };
                // An agent we started with an id we chose resumes as its own
                // program. Anything else comes back as a shell (the pane's own
                // if it was one), with the agent session that ran in it, if
                // any, resumed by typing its resume command.
                // One in which nothing was said yet is begun again instead.
                let resumed = resume_argv(&sp.argv, sp.agent.as_ref());
                let (argv, run, typed) = if let Some(resumed) = resumed {
                    (sp.argv.clone(), resumed, None)
                } else {
                    let shell = if is_shell(&sp.argv) || sp.argv == self.cfg.default_argv { sp.argv.clone() } else { self.cfg.default_argv.clone() };
                    (shell.clone(), shell, sp.agent.as_ref().map(Session::back).filter(|c| !c.is_empty()))
                };
                if let Err(e) = self.start_pane(id, sp.name.clone(), argv, run, cwd, size(r), None) {
                    eprintln!("ph: cannot restart pane {}: {e}", sp.name);
                    continue;
                }
                let Some(p) = self.panes.get_mut(&id) else { continue };
                // A program that came back as the default shell is a shell now.
                p.explicit = sp.explicit && p.argv == sp.argv;
                // One from an older ph can be temporary in a project, without
                // a folder of its own.
                p.temp = sp.temp.clone().filter(|t| dir.as_ref().is_some_and(|d| std::path::Path::new(&temp::folder(d, &t.key)).is_dir()));
                p.parent = sp.parent.clone();
                if gone {
                    // The path goes last: it can be any length, and must not push
                    // what happened off a narrow pane's first row.
                    p.term.vt_write(format!("\x1b[33mph: folder no longer exists, opened in home instead: {}\x1b[0m\r\n", sp.cwd).as_bytes());
                }
                if let Some(t) = typed {
                    p.agent = sp.agent.clone();
                    p.resuming = true;
                    p.input.send(format!("{t}\r").into_bytes());
                }
            }
        }
        self.notify.restore(s.notify, self.panes.values().map(|p| (p.id, p.name.clone(), said.iter().all(|s| s.0 != p.id))));
        // Panes that failed to start leave the layout.
        let gone: Vec<PaneId> = used.into_iter().filter(|i| !self.panes.contains_key(i)).collect();
        for id in gone {
            self.remove_from_layout(id);
        }
        self.relayout();
        for (id, b) in said {
            self.pane_output(id, &b, 0); // as if they said it again now
        }
        self.save();
    }
}

/// A shell, by its program's name: it comes back as itself after a restart.
pub(super) fn is_shell(argv: &[String]) -> bool {
    let n = argv.first().map(|a| a.rsplit('/').next().unwrap_or(a)).unwrap_or("");
    matches!(n.trim_start_matches('-'), "sh" | "bash" | "zsh" | "fish" | "dash" | "ksh" | "tcsh" | "csh" | "nu")
}

/// An agent started with --session-id X comes back with --resume X, or as it
/// was started if we know that it has no transcript. None for anything else.
fn resume_argv(argv: &[String], seen: Option<&Session>) -> Option<Vec<String>> {
    let i = argv.iter().position(|a| a == "--session-id")?;
    let kind = agents::kind(argv[0].rsplit('/').next().unwrap_or_default());
    let known = kind.map(|k| Session { agent: k.into(), id: argv.get(i + 1).cloned().unwrap_or_default(), resume: String::new(), store: seen.map(|s| s.store.clone()).unwrap_or_default(), name: String::new() });
    let mut out = argv.to_vec();
    if known.is_none_or(|s| !s.transcripts().is_empty()) {
        out[i] = "--resume".into();
    }
    Some(out)
}
