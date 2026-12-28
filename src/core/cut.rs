// What a stop of ph cut off: which sessions were in a turn is on disk while they work
// (`working.jsonl`), so that it holds after a crash or a kill too. After the start the
// phantom is woken once with them (lead/wait.rs), and has them as all else that broke off
// (inbox.rs): what has not gone on and what it did not see to in 10 minutes is a row. ph itself tells none of them to go on: one may
// have been cut in the middle of something public. Only the session that asked for the
// restart gets the line that it left itself (`ph restart --then`). Not here: what comes
// back and how (saved.rs), and the rows (inbox.rs).
use super::inbox::HEARS;
use super::{Core, PaneId};
use crate::state::State;
use crate::agents::Session;
use crate::auto;
use crate::client::PHANTOM;
use crate::clock::{self, Instant};
use crate::proto::{Reply, Req};
use serde::{Deserialize, Serialize};
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::Duration;

/// For so long the others wait for one that does not say its state, as Copilot never does.
const BACK: Duration = Duration::from_secs(30);

/// A session that is in a turn, or was when ph stopped: a line of the file.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(super) struct Cut {
    pub(super) pane: String,
    /// What it works on (`ph about`), and since when, 0 if that is not known.
    about: String,
    since: i64,
    /// What it asked to be told after the restart.
    #[serde(skip_serializing_if = "String::is_empty")]
    then: String,
    #[serde(skip)]
    id: PaneId,
    #[serde(skip)]
    session: Option<Session>,
    /// It was told that, and what came of it is not known yet.
    #[serde(skip)]
    answer: Option<Receiver<Option<Reply>>>,
    #[serde(skip)]
    told: bool,
}

#[derive(Default)]
pub(super) struct Cuts {
    /// Those that have not gone on since the start.
    all: Vec<Cut>,
    start: Option<(Instant, i64)>,
    woke: bool,
    /// The phantom has them, or they are rows.
    kept: bool,
    /// Who restarts ph, and the line it leaves itself.
    then: Option<(String, String)>,
    /// The file as it was written last.
    written: Option<String>,
}

impl Core {
    /// Those that were in a turn when ph stopped.
    pub(super) fn were_working(&self) -> Vec<Cut> {
        let Some(dir) = self.dir() else { return Vec::new() };
        let text = std::fs::read_to_string(format!("{dir}/working.jsonl")).unwrap_or_default();
        text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }

    /// The session in `pane` restarts ph and is to be told `then` afterwards. False if that cannot be kept.
    pub(super) fn leave_line(&mut self, pane: &str, then: &str) -> bool {
        self.cuts.then = Some((pane.into(), then.into()));
        let kept = self.save_working();
        if !kept {
            self.cuts.then = None;
        }
        kept
    }

    /// Its pane is back, with its agent at rest.
    pub(super) fn was_cut(&mut self, c: Cut, id: PaneId, session: Option<Session>) {
        self.cuts.all.push(Cut { id, session, ..c });
    }

    /// With each save of the layout, and by the same rules: not once a stop has begun, nor just after panes were killed.
    /// Whether the file is as it should be.
    pub(super) fn save_working(&mut self) -> bool {
        let works = self.panes.values().filter(|p| p.state == State::Working && p.agent.is_some() && p.feed.is_empty() && self.tab_of(p.id).is_some());
        let mut now: Vec<Cut> = works.map(|p| Cut { pane: p.name.clone(), about: p.about.clone(), since: p.began, ..Default::default() }).collect();
        if let Some((pane, then)) = &self.cuts.then {
            match now.iter_mut().find(|c| c.pane == *pane) {
                Some(c) => c.then = then.clone(),
                None => now.push(Cut { pane: pane.clone(), then: then.clone(), ..Default::default() }),
            }
        }
        // Those that nobody has seen to yet are still cut if ph stops again.
        let left = self.cuts.all.iter().filter(|c| !now.iter().any(|n| n.pane == c.pane));
        let text: String = left.chain(&now).filter_map(|c| serde_json::to_string(c).ok()).map(|l| l + "\n").collect();
        if self.cuts.written.as_ref() == Some(&text) {
            return true;
        }
        let Some(path) = self.dir().map(|d| format!("{d}/working.jsonl")) else { return false };
        let tmp = format!("{path}.tmp");
        let kept = std::fs::write(&tmp, &text).and_then(|_| std::fs::rename(&tmp, &path)).is_ok();
        if kept {
            self.cuts.written = Some(text);
            crate::disk::soon(&path);
        }
        kept
    }

    /// It begins a turn, so nobody has to send it on. One that has not had its own line yet still gets that.
    pub(super) fn goes_on(&mut self, id: PaneId) {
        self.cuts.all.retain(|c| c.id != id || !c.then.is_empty() && !c.told);
    }

    pub(super) fn cut_due(&self) -> Option<Instant> {
        let start = self.cuts.start.filter(|_| !self.cuts.all.is_empty())?.0;
        Some(if Instant::now() < start + BACK { start + BACK } else { start + Duration::from_secs(HEARS as u64) })
    }

    /// Whether its agent can be told something.
    pub(super) fn is_back(&self, id: PaneId) -> bool {
        self.panes.get(&id).is_none_or(|p| !p.resuming && p.own.0 != State::None)
    }

    /// At the start, and whenever something happens for as long as one of them has not gone on.
    pub fn see_to_cut(&mut self) {
        if self.cuts.all.is_empty() || self.shutting.is_some() {
            return;
        }
        let many = self.cuts.all.len();
        let (start, at) = *self.cuts.start.get_or_insert_with(|| (Instant::now(), clock::epoch()));
        let late = start.elapsed() >= BACK;
        let mut all = std::mem::take(&mut self.cuts.all);
        all.retain_mut(|c| {
            if !c.then.is_empty() && !c.told && (late || self.is_back(c.id)) {
                let (tx, rx) = sync_channel(1);
                (c.told, c.answer) = (true, Some(rx));
                self.tell(Req { pane: c.pane.clone(), from: c.pane.clone(), text: format!("Before the restart of ph you left yourself this line (ph restart --then): {}", c.then), ..Default::default() }, tx);
            }
            match c.answer.as_ref().map(Receiver::try_recv) {
                Some(Ok(Some(r))) if r.ok => return false,
                Some(Ok(_) | Err(TryRecvError::Disconnected)) => c.answer = None, // refused: whoever sends it on has its line
                _ => {}
            }
            self.panes.contains_key(&c.id)
        });
        self.cuts.all = all;
        let c = &self.cuts.all;
        let asked = c.iter().any(|c| c.answer.is_some() || !c.then.is_empty() && !c.told);
        let hears = self.waits.iter().any(|w| w.any.as_ref().is_some_and(|a| a.from == PHANTOM));
        if hears && !self.cuts.woke && !asked && (late || c.iter().all(|c| self.is_back(c.id))) {
            self.cuts.woke = true;
            for (id, how) in c.iter().map(|c| (c.id, c.how(at))).collect::<Vec<_>>() {
                self.event(id, "cut", how);
            }
            self.end_waits();
        }
        let alone = self.lead().is_none();
        if !asked && !self.cuts.kept {
            self.cuts.kept = true;
            let held = if alone { 0 } else { at + HEARS };
            for (id, session, about) in self.cuts.all.iter().map(|c| (c.id, c.session.clone(), c.about.clone())).collect::<Vec<_>>() {
                let says = if about.is_empty() { "ph stopped or was killed, work was running".into() } else { format!("cut by a restart of ph at {}, was: {about}", auto::clock(at)) };
                self.broke_off(id, session, says, held);
            }
        }
        // Until then they are cut also for the ph after the next stop.
        if !asked && (alone || clock::epoch() - at >= HEARS) {
            self.cuts.all.clear();
        }
        if self.cuts.all.len() < many {
            self.save();
        }
    }
}

impl Cut {
    /// For the phantom.
    fn how(&self, at: i64) -> String {
        let since = if self.since > 0 { format!(", at work since {}", auto::clock(self.since)) } else { String::new() };
        let was = if self.about.is_empty() { String::new() } else { format!(", was: {}", self.about) };
        let then = if self.then.is_empty() { String::new() } else { format!(", did not get the line it left itself: {}", self.then) };
        format!("by a restart of ph at {}{since}{was}{then}", auto::clock(at))
    }
}
