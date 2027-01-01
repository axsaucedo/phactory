// What Copilot does, from the log that it keeps of its session: that its turn is over although a shell or a subagent still
// runs, for which it goes on reporting `working`, and what its subagents are called. Only what was added since the last look
// is read. Without a log, or with one of another form, its own reports count alone, as before its first prompt.
// Not here: where that log is (agents.rs), what a pane shows for it (`Core::turn_ended`, children.rs), and what stands on
// Copilot's screen (dialog.rs).
use super::Core;
use super::pane::{LEARN_AFTER, Report};
use crate::clock::Instant;
use crate::layout::PaneId;
use crate::state::State;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::time::Duration;

/// The log says that a turn ends after each answer of the model. It goes on within 0.3 s with what a tool brought, and in
/// autopilot by itself, 98 of 100 times within 1 s (measured in the logs of 1.0.97 to 1.0.130-18).
const SETTLE: Duration = Duration::from_secs(2);
/// The most that is read at the first look: of a longer log only its end counts.
const FIRST: u64 = 4 << 20;
/// And of what was added since: a few seconds of real logs brought more than 4 MB, one 18.6 MB, and a line that is left out can be
/// the start of a turn or the end of a subagent.
const MOST: u64 = 32 << 20;
/// All others are not even parsed: what tools printed can be megabytes.
const KINDS: [&str; 7] = ["assistant.turn_start", "assistant.turn_end", "subagent.started", "subagent.completed", "subagent.failed", "session.start", "session.resume"];

/// How far the log of a pane's Copilot was read.
#[derive(Default)]
pub(super) struct Followed {
    path: String,
    at: u64,
    /// When the end of a turn was read, until another begins or the pane shows it.
    over: Option<Instant>,
    /// The subagents that have answered, by their ids: the name, and when a turn of one that was given more to do ended.
    rested: HashMap<String, (String, Option<Instant>)>,
    /// Until when it is looked at once more after the first look. A change of state in between brings a look of its own, which must not take that one away.
    again: Option<Instant>,
}

impl Followed {
    /// The lines of those kinds since the last look, and whether some were left out or the log is another one.
    fn news(&mut self) -> std::io::Result<(Vec<Value>, bool)> {
        let mut f = std::fs::File::open(&self.path)?;
        let len = f.metadata()?.len();
        let most = if self.at == 0 || len < self.at { FIRST } else { MOST };
        let skipped = len < self.at || len - self.at > most;
        if skipped {
            self.at = len.saturating_sub(most);
        }
        let mut new = Vec::new();
        if len > self.at {
            f.seek(SeekFrom::Start(self.at))?;
            f.take(len - self.at).read_to_end(&mut new)?;
        }
        // It may be writing the last one now.
        new.truncate(new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1));
        self.at += new.len() as u64;
        let kind = |l: &[u8]| l.strip_prefix(br#"{"type":""#).is_some_and(|l| KINDS.iter().any(|k| l.starts_with(k.as_bytes()) && l.get(k.len()) == Some(&b'"')));
        Ok((new.split(|b| *b == b'\n').filter(|l| kind(l)).filter_map(|l| serde_json::from_slice(l).ok()).collect(), skipped))
    }
}

impl Core {
    /// What its log says since the last look. With `learn`, so no more than once a second and not while it is quiet.
    pub(super) fn follow_copilot(&mut self, id: PaneId) {
        let Some(p) = self.panes.get_mut(&id) else { return };
        let Some(path) = p.agent.as_ref().filter(|a| a.agent == "copilot").map(|a| a.copilot_log()) else { return };
        let mut log = p.copilot.take().filter(|l| l.path == path).unwrap_or_else(|| {
            p.children.clear();
            Followed { path, ..Default::default() }
        });
        let had = p.children.len();
        let first = log.at == 0;
        let (lines, skipped) = log.news().unwrap_or_default();
        if skipped {
            p.children.clear();
            log.rested.clear();
        }
        let mut began = false;
        for l in &lines {
            let of = l["agentId"].as_str().unwrap_or_default();
            match l["type"].as_str().unwrap_or_default() {
                "assistant.turn_start" if of.is_empty() => (began, log.over) = (true, None),
                "assistant.turn_end" if of.is_empty() => log.over = Some(Instant::now()),
                "session.start" | "session.resume" => {
                    log.over = None;
                    log.rested.clear();
                    self.panes.entry(id).and_modify(|p| p.children.clear());
                }
                kind if kind.starts_with("subagent.") && !of.is_empty() => {
                    let state = if kind == "subagent.started" { State::Working } else { State::None };
                    let name = ["agentDisplayName", "agentName"].iter().find_map(|k| l["data"][k].as_str().filter(|n| !n.is_empty())).unwrap_or("subagent");
                    match state {
                        State::Working => _ = log.rested.remove(of),
                        _ => _ = log.rested.insert(of.into(), (name.into(), None)),
                    }
                    self.child_says(id, Report { id: of.into(), app: String::new(), title: name.into(), state, kind: "", msg: String::new() });
                }
                // More to do for one that has answered. The log has only its turns then, and says neither that it began nor that it ended.
                "assistant.turn_start" => {
                    if let Some((name, end)) = log.rested.get_mut(of) {
                        *end = None;
                        let title = name.clone();
                        self.child_says(id, Report { id: of.into(), app: String::new(), title, state: State::Working, kind: "", msg: String::new() });
                    }
                }
                "assistant.turn_end" => _ = log.rested.get_mut(of).map(|r| r.1 = Some(Instant::now())),
                _ => {}
            }
        }
        // As with its own turns: another one that follows at once is the same work.
        for (of, (_, end)) in log.rested.iter_mut().filter(|(_, r)| r.1.is_some_and(|t| t.elapsed() >= SETTLE)) {
            *end = None;
            self.child_says(id, Report { id: of.clone(), app: String::new(), title: String::new(), state: State::None, kind: "", msg: String::new() });
        }
        if began {
            self.turn_began(id);
        }
        self.settle(id);
        let Some(p) = self.panes.get_mut(&id) else { return };
        self.dirty |= !lines.is_empty() || p.children.len() != had;
        // With nothing behind it Copilot says itself that it is done. An end that was read then is of no use any more.
        log.over = log.over.filter(|_| matches!(p.own.0, State::Working | State::Blocked));
        let over = log.over.filter(|_| p.own.0 == State::Working);
        if log.rested.values().any(|r| r.1.is_some()) {
            p.learn_due.get_or_insert(Instant::now() + LEARN_AFTER);
        }
        // A resumed Copilot notes that it is one only after it has drawn its screen, and then it is quiet. Until then its log tells of the
        // subagents that ended with the last one as if they still ran, so it is looked at once more.
        if first && !p.children.is_empty() {
            log.again = Some(Instant::now() + SETTLE);
        }
        log.again = log.again.filter(|t| *t > Instant::now());
        if let Some(t) = log.again {
            p.learn_due.get_or_insert(t);
        }
        if over.is_some_and(|t| t.elapsed() >= SETTLE) {
            log.over = None;
            // The log does not say how many shells still run, so without a subagent it is one thing.
            let behind = p.children.len().max(1);
            p.copilot = Some(log);
            return self.turn_ended(id, behind);
        }
        if over.is_some() {
            let soon = Instant::now() + LEARN_AFTER;
            p.learn_due = Some(p.learn_due.map_or(soon, |t| t.min(soon)));
        }
        p.copilot = Some(log);
    }
}
