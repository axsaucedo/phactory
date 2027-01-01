// Who asks, and what that one may. The daemon goes by the process at the other end of the connection (proc::line), never by
// what a request says. It guards against mistakes and agents that a text has misled. It is no wall:
// what it cannot tell stands in docs/security.md, under what ph does not protect against.
use super::pane::{Pane, takes_a_yes};
use super::popup::Kind;
use super::{Core, PaneId};
use crate::agents;
use crate::client::PHANTOM;
use crate::proc;
use crate::proto::Req;
use crate::told::STARTED_BY;

/// What one that only says which pane it is of may still do, beside `tell` and `wait`: it reads, and tells of its agent's turn.
const CLAIMED: [&str; 8] = ["version", "state", "panes", "read", "get-buffer", "keys", "subscribe", "hook"];

/// So many names of closed panes are kept.
const LEFT: usize = 1000;

/// How a `skip-if` is called in what ph says of it, before the name of its automation.
pub(super) const CHECK: &str = "the skip-if of ";

impl Core {
    /// Fill in who asks: the pane that the process runs in, by those above it. Says whether it is a popup of ph's
    /// own, in which only the host user types.
    pub(super) fn who_asks(&self, r: &mut Req) -> bool {
        let of = |pid: &i32| {
            let page = self.pages.iter().find(|p| p.0 == *pid).map(|p| p.1);
            page.or(self.panes.values().find(|p| p.pid > 0 && p.pid == *pid).map(|p| p.id))
        };
        let id = r.line.iter().find_map(of);
        let own = self.popup.as_ref().is_some_and(|p| Some(p.id) == id && matches!(p.kind, Kind::Own(_)));
        // What started it has ended, and nothing leads to a pane any more: its own word gives it little.
        r.claims = id.is_none() && !r.says.is_empty() && (self.panes.values().any(|p| p.name == r.says) || self.left.contains(&r.says));
        r.from = if r.claims { r.says.clone() } else { self.name_of(id.filter(|_| !own)) };
        // A `skip-if` has no pane. It is a session of its own, so what it leaves in the background leads to it too.
        if let Some(name) = self.check_of(&r.line).filter(|_| id.is_none()) {
            (r.claims, r.from) = (true, format!("{CHECK}{name}"));
        }
        own
    }

    /// A pane is a session's also if an agent has said its state there, since its program may have ended already.
    pub(super) fn is_a_sessions(&self, p: &Pane) -> bool {
        p.name != PHANTOM && (p.spoke || !self.theirs(p.id, &[]))
    }

    /// A pane closes. If it was a session's, what still runs of it must not count as the host user once the pane is gone.
    /// A name goes by the last pane that had it.
    pub(super) fn keep_name(&mut self, id: PaneId) {
        let Some(p) = self.panes.get(&id) else { return };
        let (name, sessions) = (p.name.clone(), self.is_a_sessions(p));
        self.left.retain(|n| *n != name);
        if sessions {
            self.left.push(name);
            self.left.drain(..self.left.len().saturating_sub(LEFT));
        }
    }

    /// Whether the host user types there: no known agent is on the way up from the command, no session opened the pane, and
    /// no automation runs in it, since any session can add one.
    pub(super) fn theirs(&self, id: PaneId, line: &[i32]) -> bool {
        let p = &self.panes[&id];
        p.name != PHANTOM && p.opener == 0 && p.auto.is_empty() && !p.env.contains_key(STARTED_BY) && self.no_agent(id, line)
    }

    /// Whose a pane is that this one opens: 0 for the host user. What a pane opens that is not theirs is not theirs either,
    /// however far down.
    pub(super) fn opener(&self, r: &Req) -> PaneId {
        self.panes.values().find(|p| p.name == r.from && !self.theirs(p.id, &r.line)).map_or(0, |p| p.id)
    }

    pub(super) fn no_agent(&self, id: PaneId, line: &[i32]) -> bool {
        self.fg_info(&self.panes[&id]).agent.is_none() && !line.iter().any(|pid| agents::kind(&proc::name(*pid)).is_some())
    }

    /// Whether a known agent runs in that pane: in front, behind a program that it started and that has the keys now, such as an editor,
    /// or on its way back after a restart, for as long as ph waits for it (missing.rs).
    fn agent_runs(&self, id: PaneId) -> bool {
        let p = &self.panes[&id];
        p.resuming && self.missing_due().is_some() || self.fg_info(p).agent.is_some() || agents::kind(&proc::name(p.agent_project.0)).is_some()
    }

    /// Whether pane `id` was started by `me`, or by one that is under it.
    fn is_under(&self, id: PaneId, me: PaneId) -> bool {
        let mut at = id;
        // Two that are under each other must not hold this for ever.
        for _ in 0..64 {
            let Some(p) = self.panes.get(&at) else { return false };
            if p.by == me || p.opener == me {
                return true;
            }
            at = p.by;
        }
        false
    }

    /// Why this one may not ask for that, if so.
    pub(super) fn may(&self, r: &Req, target: Option<PaneId>) -> Result<(), String> {
        let op = r.op.as_str();
        if r.claims && op == "hook" && r.pane != r.from {
            return Err(format!("only the session in a pane says that of itself, and pane {} asks", r.from));
        }
        if r.claims {
            // ph's own sending of the phantom's notes outlives the hook that started it: where they go, and that they did not arrive.
            let sends = op == "phantom" && ["backup-to", "backup-wrong"].contains(&r.text.as_str()) && !r.from.starts_with(CHECK);
            return if CLAIMED.contains(&op) || sends { Ok(()) } else if r.from.starts_with(CHECK) { Err(format!("{} may only tell, read and wait", r.from)) } else { Err(format!("ph cannot see that pane {} asks, since what started this command has ended: such a one may only tell, read and wait. If you are the host user, ask from a new window of your terminal", r.from)) };
        }
        let Some(me) = self.panes.values().find(|p| p.name == r.from).map(|p| p.id) else { return Ok(()) };
        let lead = self.lead() == Some(me);
        // Asked for only where it counts, since it looks at processes.
        let theirs = || self.theirs(me, &r.line);
        let under = |id: PaneId| lead || self.is_under(id, me);
        let named = || r.panes.iter().filter_map(|n| self.pane_by_name(n));
        let not = match op {
            "kill-server" | "attach" | "ui" | "input" | "press" => return if theirs() { Ok(()) } else { Err(format!("only the host user may do that, and pane {} asks", r.from)) },
            "compact" => return if lead || theirs() { Ok(()) } else { Err(format!("only the phantom and the host user compact a session, and pane {} asks", r.from)) },
            "heavy" => return if lead || theirs() { Ok(()) } else { Err(format!("only the phantom and the host user change how many run at once, and pane {} asks", r.from)) },
            "stop" | "go" => return if lead || theirs() { Ok(()) } else { Err(format!("only the phantom and the host user stop a session or let it go on, and pane {} asks", r.from)) },
            // Whoever has that name counts as the phantom from then on. The real one is started by the daemon, outside of every pane.
            "newtab" | "split" if r.name == PHANTOM => return if theirs() { Ok(()) } else { Err(format!("a session cannot open a pane called {PHANTOM}, and pane {} asks: ph phantom starts it", r.from)) },
            // Their `n` on the card before its first start (lead/first.rs): no agent runs there yet, and no session can type there.
            "set" if lead && r.argv == ["phantom=off"] && self.no_agent(me, &r.line) => return Ok(()),
            "popup" if takes_a_yes(&r.argv) => return if theirs() { Ok(()) } else { Err(format!("only the host user opens a page that takes their yes, and pane {} asks", r.from)) },
            // `ph phantom restore` asks whether it may, before it writes the notes.
            "phantom" if r.text == "restore" => return if theirs() { Ok(()) } else { Err("only the host user changes the settings of the phantom".into()) },
            "set" if self.settings().iter().any(|s| s.group == "Phantom" && !(lead && s.name == "check") && r.argv.iter().any(|w| w.split('=').next() == Some(s.name))) => return if theirs() { Ok(()) } else { Err("only the host user changes the settings of the phantom".into()) },
            // One could give itself all rights that way.
            "set" if r.argv.iter().any(|w| w.starts_with("copilot=") || w.starts_with("copilot-account=")) => return if theirs() { Ok(()) } else { Err("only the host user sets the options and the account of Copilot".into()) },
            "hook" | "needs" | "done" | "then" if target != Some(me) => return if theirs() { Ok(()) } else { Err(format!("only the session in a pane says that of itself, and pane {} asks", r.from)) },
            "send" | "key" => {
                let not = target.filter(|id| !under(*id));
                // The phantom too. What it started itself is no exception, nor is any key.
                if let Some(id) = target.filter(|id| not.is_none() && self.agent_runs(*id) && !theirs()) {
                    let p = &self.panes[&id];
                    return Err(p.keyboard_only().unwrap_or_else(|| format!("an agent runs in {}, and only the host user types there: ph tell reaches it, and ph close ends it", p.name)));
                }
                not
            }
            "about" | "kill" | "keep" => target.filter(|id| *id != me && !under(*id)),
            "kill-tab" => self.tab_panes(r.tab).into_iter().find(|id| *id != me && !under(*id)),
            "hide" | "show" => named().find(|id| *id != me && !under(*id)),
            "level" => {
                let above = if r.under.is_empty() && r.level == "coordinator" { PHANTOM } else { &r.under };
                named().find(|id| !under(*id)).or(self.pane_by_name(above).filter(|id| !above.is_empty() && *id != me && !under(*id)))
            }
            _ => None,
        };
        match not {
            Some(id) if !theirs() => Err(format!("pane {} did not start {}: only what started it, the phantom and the host user may do that; ph tell reaches it", r.from, self.name_of(Some(id)))),
            _ => Ok(()),
        }
    }
}
