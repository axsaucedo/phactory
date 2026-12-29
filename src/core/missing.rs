// What has not come back after a start: once each has had the time and the second try that it gets by itself, ph looks at what stood
// there before the stop. What is missing is a line in the log and for a moment on the status line. All back is a line in the log.
// Nothing is started or sent on from here: sessions that were cut (cut.rs), the Floor (lead.rs), plugins (feed.rs) and comments
// (comments.rs) have their own way back.
use super::{Core, PaneId, cut};
use crate::clock::Instant;
use std::time::Duration;

/// A plugin that ended at once has its second start after a minute.
const LOOK: Duration = Duration::from_secs(75);

#[derive(Default)]
pub(super) struct Missing {
    /// When ph looks, until it has.
    at: Option<Instant>,
    /// The sessions with an agent that stood there and have not said their state since, and whether they had before. Copilot never does.
    sessions: Vec<(PaneId, String, bool)>,
    /// The page beside the phantom stood there.
    floor: bool,
    /// A window that shows pictures was there.
    pictures: bool,
}

impl Missing {
    /// It has said its state. If somebody ends it after that, it is not missed.
    pub(super) fn came_back(&mut self, id: PaneId) {
        self.sessions.retain(|s| s.0 != id);
    }
}

impl Core {
    /// Before the first pane is started again.
    pub(super) fn look_later(&mut self, sessions: Vec<(PaneId, String, bool)>, floor: bool, pictures: bool) {
        self.missing = Missing { at: Some(Instant::now() + LOOK), sessions, floor, pictures };
    }

    pub(super) fn missing_due(&self) -> Option<Instant> {
        self.missing.at.filter(|_| self.shutting.is_none())
    }

    /// Its pane closes. If somebody closed it, or left its shell, nobody misses it.
    pub(super) fn not_missed(&mut self, id: PaneId) {
        let killed = self.panes.get(&id).is_some_and(|p| p.exit.starts_with("sig"));
        self.missing.sessions.retain(|s| s.0 != id || killed);
    }

    /// What is not there of all that stood there before.
    pub(super) fn missing(&self) -> Vec<String> {
        let mut all = Vec::new();
        for (id, name, spoke) in &self.missing.sessions {
            let why = match self.panes.get(id) {
                None => "its pane is gone".into(),
                Some(p) if !p.exit.is_empty() => format!("its program ended with {}", p.exit),
                Some(p) if self.fg_info(p).agent.is_none() && (*spoke || p.resuming) => "its agent is not there".into(),
                Some(_) if *spoke => cut::ASKS.into(),
                Some(_) => continue,
            };
            all.push(format!("the session {name}: {why}"));
        }
        all.extend(self.no_floor(self.missing.floor));
        // One that is late with it passes for a plain terminal. With no window at all nobody waits for one.
        if self.missing.pictures && !self.ui.is_empty() && !self.ui.iter().any(|c| c.pictures) {
            all.push("the window: it showed pictures before and has not said yet that it does, so no page opens in it".into());
        }
        all.extend(self.feeds_missing());
        all.extend(self.not_sent_on());
        all.extend(self.still_owed());
        all
    }

    pub(super) fn see_what_is_missing(&mut self) {
        if self.missing_due().is_none_or(|t| Instant::now() < t) {
            return;
        }
        self.missing.at = None;
        let all = self.missing();
        self.log(serde_json::json!({"op": "back", "missing": all}));
        if all.is_empty() {
            return;
        }
        // Those that asked something or ended with an error are rows of what waits already.
        self.say("not back", all.join("; "));
        self.dirty = true;
    }
}
