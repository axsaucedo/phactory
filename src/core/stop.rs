// `ph stop` halts a session at once, by the key that its program has for it, and keeps it still until `ph go`: no message is needed, and
// none goes in. A program can begin a turn by itself, as at a timer of its own, and then it is stopped again. An Enter of the host user
// there ends the stop too, since they go on with it themselves.
//
// What an agent runs goes on after that key, so ph ends it: each process that it had below the agent, by its number and start time, with a
// request to end first. The helpers of an agent stay, as an MCP server, since it could not go on without them. A Codex that shares its server
// with others is stopped by that (shared.rs), because the commands of all of them hang there. A process that made itself independent is not
// found. `--all` also ends what runs in a pane that a session opened, as a test run; that does not come back with `ph go`.
use super::Core;
use super::pane::Pane;
use super::saved::{is_shell, runs_something};
use crate::client::PHANTOM;
use crate::clock::Instant;
use crate::layout::PaneId;
use crate::proto::{Reply, Req};
use crate::state::State;
use crate::{agents, input, proc, pty, shared};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::time::Duration;

/// How often it is looked at while it is being stopped.
const LOOK: Duration = Duration::from_millis(100);
/// A key that went in so long ago has done what it does: the slowest rest took 0.2 s.
const HEARD: Duration = Duration::from_millis(500);
/// Before the same key goes in again. At rest a second one within this time would end Claude Code (C-c) or open its list of turns (Escape).
const AGAIN: Duration = Duration::from_millis(1500);
/// A command that heeds no signal took 4.8 s to end.
const LIMIT: Duration = Duration::from_secs(8);
/// A command that was asked to end is killed after this time.
const GRACE: Duration = Duration::from_secs(2);
/// What Codex starts within this time is a helper, unless a shell runs it: its MCP servers have a process group of their own, as its commands
/// do. In microseconds.
const HELPERS: u64 = 10_000_000;

/// A process and its start time, since a number comes again.
type Process = (i32, u64);

/// A session is stopped. In the layout, so that it is still stopped after a start of ph.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Stopped {
    /// Its turn was cut, or its subagents, so it is told to continue.
    pub(super) worked: bool,
    /// What it left itself for after a restart that came meanwhile (`ph then`).
    pub(super) then: String,
}

impl Stopped {
    /// The line that it left itself. One that is there already is not lost to none.
    pub(super) fn leaves(&mut self, then: String) {
        if !then.is_empty() {
            self.then = then;
        }
    }
}

/// One that is being stopped.
pub(super) struct Halt {
    pane: PaneId,
    pressed: Option<Instant>,
    key: &'static str,
    /// C-c went in for its subagents, which once is enough for.
    ended: bool,
    next: Instant,
    until: Instant,
    /// What it had running, also from before the key: what loses its parent is not found any more. And when each was asked to end.
    runs: Vec<(Process, Option<Instant>)>,
    /// A Codex was looked at for a shared server, and whether that could stop it.
    asked: bool,
    shared: Option<Receiver<bool>>,
    /// Whose commands it answers. None if ph stops it again.
    replies: Vec<SyncSender<Option<Reply>>>,
}

/// The key that ends a turn, or a question (`asks`), for an agent that ph can stop. C-c opens a menu in Codex that can end it. In Copilot
/// one Escape does nothing to a turn and two at rest open its list of turns, but at a question of its own C-c is no answer.
fn key(agent: &str, asks: bool) -> Option<&'static str> {
    match agent {
        "copilot" if !asks => Some("C-c"),
        "claude" | "codex" | "copilot" => Some("Escape"),
        _ => None,
    }
}

impl Halt {
    /// Whether nothing of it runs any more. What still does is asked to end, and killed if it does not.
    fn over(&mut self) -> bool {
        self.runs.retain(|r| proc::lives(&r.0));
        let now = Instant::now();
        for (process, asked) in &mut self.runs {
            match asked {
                None => {
                    pty::signal(&[*process], libc::SIGTERM);
                    *asked = Some(now);
                    self.until = self.until.max(now + GRACE + GRACE);
                }
                Some(t) if t.elapsed() >= GRACE => pty::signal(&[*process], libc::SIGKILL),
                Some(_) => {}
            }
        }
        self.runs.is_empty()
    }
}

/// Everything below these processes, and they themselves.
fn whole(roots: impl Iterator<Item = i32>) -> Vec<Process> {
    roots.filter_map(|r| Some((r, proc::start_time(r)?))).flat_map(|r| [vec![r], proc::below(r.0)].concat()).collect()
}

/// The commands of this agent. Each has a process group of its own, and a helper is in the agent's.
fn commands(job: &[(i32, String)], agent: (i32, &str)) -> Vec<Process> {
    let began = proc::start_time(agent.0).unwrap_or(0);
    let helper = |c: i32| {
        let argv = proc::argv(c);
        let early = proc::start_time(c).is_some_and(|t| t < began + HELPERS) && !(is_shell(&argv) && runs_something(&argv));
        agent.1 == "codex" && (early || argv.get(1).is_some_and(|w| w == "app-server"))
    };
    // Copilot runs in more than one process. What a helper has started is the helper's.
    let its = job.iter().filter(|j| agents::kind(&j.1) == Some(agent.1));
    whole(its.flat_map(|j| proc::children(j.0)).filter(|c| !job.iter().any(|j| j.0 == *c) && !helper(*c)))
}

impl Core {
    /// A pane without an agent in which something runs that a session opened, or an automation. Not one that shows a page, nor one in which the
    /// host user has typed: an editor there could have what they have not saved.
    fn is_run(&self, p: &Pane) -> bool {
        let shown = p.over.is_some() || p.notes.is_some() || p.floor || p.unopened || !p.plugin.is_empty() || !p.feed.is_empty();
        let rests = is_shell(&p.argv) && !runs_something(&p.argv) && proc::children(p.pid).is_empty();
        p.pid > 0 && p.exit.is_empty() && !p.resuming && !shown && !rests && p.typed.is_none() && (p.opener != 0 || !p.auto.is_empty()) && self.fg_info(p).agent.is_none()
    }

    /// Answers once it is at rest, or at once why it was left alone. With `all` the names of those to stop: each is then asked for alone.
    pub(super) fn stop(&mut self, r: Req, reply: SyncSender<Option<Reply>>) {
        if r.all {
            let _ = reply.send(Some(self.all_or(&r, true)));
            return;
        }
        self.log(json!({"op": "stop", "from": r.from, "pane": self.pane_word(&r.pane)}));
        match self.begin_stop(&r) {
            Ok(id) => self.halt(id, Some(reply)),
            Err(why) => _ = reply.send(Some(Reply::err(why))),
        }
        self.go_on_stopping();
    }

    /// `--all`: from now on, or no more, no automation starts and nothing but the host user wakes the phantom (lead/wait.rs).
    fn all_or(&mut self, r: &Req, stop: bool) -> Reply {
        self.log(json!({"op": r.op, "from": r.from, "all": true}));
        if let Err(why) = self.may(r, None) {
            return Reply::err(why);
        }
        self.all_stopped = stop;
        self.save();
        let lead = self.lead();
        let of = |p: &&Pane| if stop { p.name != PHANTOM && Some(p.id) != lead && p.exit.is_empty() && !p.unopened && (self.fg_info(p).agent.is_some() || p.resuming || self.is_run(p)) } else { p.stopped.is_some() };
        Reply::text(json!(self.panes.values().filter(of).map(|p| &p.name).collect::<Vec<_>>()).to_string())
    }

    fn begin_stop(&mut self, r: &Req) -> Result<PaneId, String> {
        let id = self.pane_by_name(&r.pane).filter(|_| !r.pane.is_empty()).ok_or(format!("no such pane {}", r.pane))?;
        self.may(r, Some(id))?;
        let p = &self.panes[&id];
        if p.name == PHANTOM || self.lead() == Some(id) {
            return Err("not: it is the phantom".into());
        }
        // It is not kept: there is nothing in it that could go on.
        if self.is_run(p) {
            return Ok(id);
        }
        // One that is on its way back after a start of ph has nothing to end yet.
        if !p.resuming && key(self.fg_info(p).agent.map_or("", |a| a.1), false).is_none() {
            return Err("not: no agent that ph can stop runs there".into());
        }
        let worked = matches!(p.own.0, State::Working | State::Blocked) || !p.children.is_empty();
        let cut = self.take_cut(id);
        if let Some(s) = self.panes.get_mut(&id).map(|p| p.stopped.get_or_insert_default()) {
            s.worked |= worked || cut.is_some();
            s.leaves(cut.unwrap_or_default());
        }
        self.save();
        Ok(id)
    }

    fn halt(&mut self, pane: PaneId, reply: Option<SyncSender<Option<Reply>>>) {
        // One that is under way goes on for both: each of two would press its own C-c.
        if let Some(h) = self.halts.iter_mut().find(|h| h.pane == pane) {
            h.replies.extend(reply);
            return;
        }
        let now = Instant::now();
        self.halts.push(Halt { pane, pressed: None, key: "", ended: false, next: now, until: now + LIMIT, runs: Vec::new(), asked: false, shared: None, replies: reply.into_iter().collect() });
    }

    /// `ph go`: it may work again, and continues if its turn was cut.
    pub(super) fn go(&mut self, r: &Req) -> Reply {
        if r.all {
            return self.all_or(r, false);
        }
        self.log(json!({"op": "go", "from": r.from, "pane": self.pane_word(&r.pane)}));
        let Some(id) = self.pane_by_name(&r.pane).filter(|_| !r.pane.is_empty()) else { return Reply::err(format!("no such pane {}", r.pane)) };
        if let Err(why) = self.may(r, Some(id)) {
            return Reply::err(why);
        }
        let Some(was) = self.may_go_on(id) else { return Reply::err("not: it was not stopped") };
        // One word, and none to one that rested: each costs a turn. A line that it left itself says what to do next.
        if was.worked && was.then.is_empty() {
            self.sends_on(id, "continue".into());
        }
        self.go_on_telling();
        Reply::text("goes on".into())
    }

    /// It is stopped no more, by `ph go` or by an Enter of the host user there.
    pub(super) fn may_go_on(&mut self, id: PaneId) -> Option<Stopped> {
        let was = self.panes.get_mut(&id)?.stopped.take()?;
        self.waits_anew(id);
        if !was.then.is_empty() {
            self.sends_on(id, format!("From ph: you left yourself this line (ph then), and ph was started again while you were stopped: {}", was.then));
        }
        self.save();
        for h in self.halts.extract_if(.., |h| h.pane == id) {
            h.replies.iter().for_each(|r| _ = r.send(Some(Reply::err("not: it was let go meanwhile"))));
        }
        Some(was)
    }

    /// Before what is held there, and a few at a time.
    fn sends_on(&mut self, id: PaneId, says: String) {
        let due = self.takes_place();
        self.tell_first(id, says, due);
    }

    pub(super) fn is_stopped(&self, id: PaneId) -> bool {
        self.panes.get(&id).is_some_and(|p| p.stopped.is_some())
    }

    /// A stopped one has begun a turn.
    pub(super) fn keep_still(&mut self, id: PaneId) {
        if self.is_stopped(id) && !self.halts.iter().any(|h| h.pane == id) {
            self.log(json!({"op": "stop", "by": "again", "pane": self.name_of(Some(id))}));
            self.halt(id, None);
        }
    }

    pub(super) fn stop_due(&self) -> Option<Instant> {
        self.halts.iter().map(|h| h.next).min()
    }

    pub(super) fn go_on_stopping(&mut self) {
        for mut h in std::mem::take(&mut self.halts) {
            let came = if Instant::now() < h.next { None } else { self.stop_step(&mut h) };
            let Some(came) = came else {
                self.halts.push(h);
                continue;
            };
            self.log(json!({"pane": self.name_of(Some(h.pane)), "stopped": came.is_ok()}));
            h.replies.iter().for_each(|r| _ = r.send(Some(came.clone().map_or_else(Reply::err, Reply::text))));
        }
    }

    fn stop_step(&mut self, h: &mut Halt) -> Option<Result<String, String>> {
        let now = Instant::now();
        h.next = now + LOOK;
        let Some(p) = self.panes.get(&h.pane) else {
            return match h.runs.is_empty() {
                true => Some(Err("not: it was closed".into())),
                // A run that is over can close its pane.
                false => (h.over() || now >= h.until).then(|| Ok("stopped".into())),
            };
        };
        let agent = self.fg_info(p).agent;
        let found = match agent {
            Some(a) => commands(&self.fg_job(p), a),
            // The shell of the pane stays, and a script or a program that is the pane's own does not.
            None if self.is_run(p) => {
                let own = Some(p.pid).filter(|_| !is_shell(&p.argv) || runs_something(&p.argv)).and_then(|pid| Some((pid, proc::start_time(pid)?)));
                own.into_iter().chain(proc::below(p.pid)).collect()
            }
            None => Vec::new(),
        };
        for f in found {
            if !h.runs.iter().any(|r| r.0 == f) {
                h.runs.push((f, None));
            }
        }
        let heard = h.pressed.is_none_or(|t| t.elapsed() >= HEARD);
        let Some((pid, agent)) = agent.filter(|_| p.exit.is_empty()) else {
            // C-c first, or a shell would go on with the next command of its line.
            if h.pressed.is_none() && !h.runs.is_empty() {
                (h.pressed, h.key) = (Some(now), "C-c");
                self.press_in(h.pane, "C-c");
                return None;
            }
            return match heard && h.over() {
                true => Some(Ok("stopped".into())),
                false if now >= h.until => Some(Err("not: what runs there does not end".into())),
                false => None,
            };
        };
        // In Claude Code the subagents go on after Escape, and it says `working` for as long as they do. C-c at rest ends them. It would
        // also take away a line of the host user, and a second one just after it ends the program.
        let below = agent == "claude" && (!p.children.is_empty() || p.behind > 0);
        let rests = !matches!(p.own.0, State::Working | State::Blocked) || p.own.0 == State::Working && below && h.pressed.is_some_and(|t| t.elapsed() >= HEARD);
        // Also where it still says that it works: Copilot does while it waits for a command behind it, and then no key ends that.
        let over = heard && (rests || h.pressed.is_some()) && h.over();
        if below && rests && !h.ended {
            if p.unsent() {
                return (over || now >= h.until).then(|| Err("not: its turn is ended, but its subagents may go on, since a line that the host user has not sent stands there".into()));
            }
            (h.ended, h.pressed) = (true, Some(now));
            self.press_in(h.pane, "C-c");
            return None;
        }
        if !matches!(p.own.0, State::Working | State::Blocked) {
            // The key that has just gone in may not have been heard yet, or something still runs.
            if !over {
                return (now >= h.until).then(|| Err("not: its turn is ended, but a command of it does not end".into()));
            }
            if agent != "codex" {
                return Some(Ok("stopped".into()));
            }
            if !std::mem::replace(&mut h.asked, true) && let Some(home) = agents::codex_shares(pid) {
                let (tx, rx) = mpsc::channel();
                let text = p.text(true);
                // It answers in milliseconds, or not for seconds.
                std::thread::spawn(move || tx.send(shared::halt(&home, &text).is_ok_and(|ended| ended.is_some())));
                (h.shared, h.until) = (Some(rx), now + LIMIT);
            }
            return match h.shared.as_ref().map(Receiver::try_recv) {
                Some(Ok(true)) => Some(Ok("stopped".into())),
                Some(Err(TryRecvError::Empty)) if now < h.until => None,
                Some(_) => Some(Err("not: its turn is ended, but its commands and subagents may go on: it shares a server with other Codex sessions, and that did not say which is this one".into())),
                None if !p.children.is_empty() => Some(Err("not: its turn is ended, but its subagents may go on".into())),
                None => Some(Ok("stopped".into())),
            };
        }
        if now >= h.until {
            return Some(Err("not: it is still at work; ph read shows what is there".into()));
        }
        // Copilot goes on after its own question, and what ends that is another key, so it goes in at once.
        let k = key(agent, p.own.0 == State::Blocked)?;
        if k != h.key || h.pressed.is_none_or(|t| t.elapsed() >= AGAIN) {
            (h.pressed, h.key) = (Some(now), k);
            self.press_in(h.pane, k);
        }
        None
    }

    /// Straight to the program: `type_into` keeps every key but the host user's away from a question, and this one answers nothing.
    fn press_in(&mut self, id: PaneId, key: &str) {
        if let (Some(p), Some(k)) = (self.panes.get_mut(&id), input::named_key(key)) {
            let bytes = input::encode_for(&p.term, &k);
            p.input.send(bytes);
        }
    }
}
