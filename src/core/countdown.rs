// `ph restart` counts down on the last row, and a click of the host user on a button there cancels it or ends the count. Without a window
// nobody could see that, so ph restarts at once then. Not here: how the row looks (draw.rs) and the windows that come back
// (client.rs).
use super::popup::Kind;
use super::saved::{is_shell, runs_something};
use super::{Core, Msg};
use crate::auto;
use crate::clock::{self, Instant};
use crate::draw;
use crate::input::MouseEv;
use crate::layout::PaneId;
use crate::proc;
use crate::proto::{Reply, Req};
use crate::pty;
use std::collections::BTreeSet;
use std::os::fd::AsRawFd;
use std::sync::mpsc::SyncSender;
use std::time::Duration;

/// How long it counts for a session or a program.
const SESSION: u64 = 60;
/// For the host user, who has just typed it.
const LAST: u64 = 10;
/// How long the row says that there is no restart.
const SAID: Duration = Duration::from_secs(5);
/// And for how many seconds a session is refused then.
const REFUSED: i64 = 600;

pub(super) struct Countdown {
    /// SESSION, or in a test what PH_COUNTDOWN says. With 0 ph restarts at once.
    secs: u64,
    run: Option<Run>,
    /// What the row says after a cancel, and until when.
    over: Option<(String, Instant)>,
    /// Until this second since 1970 only the host user restarts ph.
    refused: i64,
    /// Where Cancel and Now were drawn last: their row, and the columns of each.
    pub(super) buttons: Option<(i32, [draw::Span; 2])>,
}

struct Run {
    ends: Instant,
    /// The seconds on the row.
    shown: u64,
    /// What is lost, whole and for a narrow window.
    lost: [String; 2],
    asked: Vec<Asked>,
    lines: Vec<Line>,
}

/// A `ph restart` that waits for the end.
struct Asked {
    from: String,
    conn: u64,
    reply: SyncSender<Option<Reply>>,
}

/// What a session left itself for this restart, and what stood there before.
struct Line {
    pane: PaneId,
    left: (String, i64),
    was: Option<(String, i64)>,
}

impl Default for Countdown {
    fn default() -> Self {
        let secs = std::env::var("PH_COUNTDOWN").ok().and_then(|s| s.parse().ok()).unwrap_or(SESSION);
        Countdown { secs, run: None, over: None, refused: 0, buttons: None }
    }
}

/// A second that has begun counts whole.
fn whole(d: Duration) -> u64 {
    d.as_secs() + (d.subsec_nanos() > 0) as u64
}

impl Run {
    fn left(&self) -> Duration {
        self.ends.saturating_duration_since(Instant::now())
    }
}

impl Countdown {
    /// When the row says something else.
    pub(super) fn due(&self) -> Option<Instant> {
        let run = self.run.as_ref().map(|r| Instant::now() + r.left().saturating_sub(Duration::from_secs(whole(r.left()).saturating_sub(1))));
        run.into_iter().chain(self.over.as_ref().map(|o| o.1)).min()
    }

    /// That command has ended. The count goes on without it.
    pub(super) fn gone(&mut self, conn: u64) {
        if let Some(r) = &mut self.run {
            r.asked.retain(|a| a.conn != conn);
        }
    }

    pub(super) fn field(&self) -> Option<draw::Field> {
        if let Some(r) = &self.run {
            let short = format!("{} s", r.shown);
            return Some(draw::Field { text: format!("ph restarts in {short}"), short, beside: r.lost.clone(), asks: true });
        }
        self.over.as_ref().map(|o| draw::Field { text: o.0.clone(), short: "No restart".into(), beside: Default::default(), asks: false })
    }
}

impl Core {
    /// `ph restart`: its reply comes when ph restarts or the host user has cancelled that.
    pub(super) fn restart(&mut self, r: Req, conn: u64, reply: SyncSender<Option<Reply>>) {
        let counts = self.may(&r, None).and_then(|()| self.counts(&r));
        self.log(serde_json::json!({"op": "restart", "from": r.from, "now": r.now, "ok": counts.is_ok(), "counts": counts.as_ref().is_ok_and(|c| *c), "why": counts.as_ref().err()}));
        match counts {
            Err(e) => _ = reply.send(Some(Reply::err(e))),
            Ok(true) => {
                if let Some(run) = &mut self.countdown.run {
                    run.asked.push(Asked { from: r.from, conn, reply });
                }
                self.see_to_countdown();
            }
            Ok(false) => {
                self.stop_to_restart();
                let _ = reply.send(Some(Reply::ok()));
            }
        }
    }

    /// Whether this one waits for the end of a count, or ph restarts now.
    fn counts(&mut self, r: &Req) -> Result<bool, String> {
        let own = self.typed_by_hand(r);
        let seen = self.ui.iter().any(|c| c.pane.is_none());
        if !own && clock::epoch() < self.countdown.refused {
            return Err(format!("the host user cancelled a restart, so ph refuses one from a session until {}; ask them before you try again", auto::clock(self.countdown.refused)));
        }
        if !own && r.now && seen {
            return Err("only the host user restarts ph without the countdown, by typing ph restart --now in a shell in ph".into());
        }
        let mut line = None;
        if !r.text.is_empty() {
            let pane = self.pane_by_name(&r.from).filter(|_| !r.from.is_empty());
            let was = pane.and_then(|id| self.line_of(id));
            if !self.leave_line(&r.from, &r.text) {
                return Err("cannot write working.jsonl, which keeps the text of --then; ph goes on".into());
            }
            line = pane.and_then(|pane| Some(Line { pane, left: self.line_of(pane)?, was }));
        }
        if self.countdown.run.is_none() {
            let secs = if own { self.countdown.secs.min(LAST) } else { self.countdown.secs };
            if !seen || r.now || secs == 0 {
                return Ok(false);
            }
            self.countdown.over = None;
            self.countdown.run = Some(Run { ends: Instant::now() + Duration::from_secs(secs), shown: 0, lost: Default::default(), asked: Vec::new(), lines: Vec::new() });
        }
        if let Some(run) = &mut self.countdown.run {
            run.lines.extend(line);
        }
        Ok(!(own && r.now))
    }

    /// Whether the host user has just typed this command into a shell in ph. What comes from outside of ph can be any program.
    fn typed_by_hand(&self, r: &Req) -> bool {
        let pane = self.panes.values().find(|p| p.pid > 0 && r.line.contains(&p.pid));
        pane.is_some_and(|p| p.just_keyed(10) && self.no_agent(p.id, &r.line))
    }

    pub(super) fn see_to_countdown(&mut self) {
        if self.shutting.is_some() {
            return;
        }
        let now = Instant::now();
        if self.countdown.over.as_ref().is_some_and(|o| now >= o.1) {
            self.countdown.over = None;
            self.dirty = true;
        }
        let Some(run) = &mut self.countdown.run else { return };
        if run.left().is_zero() {
            return self.stop_to_restart();
        }
        let shown = whole(run.left());
        if run.shown != shown {
            run.shown = shown;
            let lost = self.lost();
            if let Some(run) = &mut self.countdown.run {
                run.lost = lost;
            }
            self.dirty = true;
        }
    }

    /// What does not come back after the restart, besides what stands on the screens.
    fn lost(&self) -> [String; 2] {
        let some = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}{}", if n == 1 { "" } else { "s" }));
        let programs = self.panes.keys().filter(|id| self.ends_for_good(**id)).count();
        let lines: Vec<&str> = self.panes.values().filter(|p| p.exit.is_empty() && p.has_typed() && self.fg_info(p).agent.is_some()).map(|p| p.name.as_str()).collect();
        let short = some(lines.len(), "unsent line");
        let long = if let [one] = lines[..] { Some(format!("a line in {one} that you haven't sent")) } else { short.clone() };
        let say = |line: Option<String>| {
            let all: Vec<String> = some(programs, "program").into_iter().chain(line).collect();
            if all.is_empty() { String::new() } else { format!("lost then: {}", all.join(", ")) }
        };
        [say(long), say(short)]
    }

    /// Whether a program runs in front there that nobody starts again. The one that asked for the restart is none.
    fn ends_for_good(&self, id: PaneId) -> bool {
        let p = &self.panes[&id];
        let own = self.popup.as_ref().is_some_and(|q| q.id == id && matches!(q.kind, Kind::Own(_)));
        let asked = self.countdown.run.as_ref().is_some_and(|r| r.asked.iter().any(|a| a.from == p.name));
        if own || asked || p.pid <= 0 || !p.exit.is_empty() || p.floor || !p.plugin.is_empty() || !p.feed.is_empty() {
            return false;
        }
        let argv = proc::argv(pty::foreground(p.master.as_raw_fd()).unwrap_or(p.pid));
        let shell = argv == self.cfg.default_argv || is_shell(&argv) && !runs_something(&argv);
        !shell && self.fg_info(p).agent.is_none()
    }

    /// A click with the left button on Cancel or Now. Nothing else presses them, so that no session can.
    pub(super) fn press_countdown(&mut self, m: &MouseEv) -> bool {
        const HELD: u32 = 4 | 8 | 16; // shift, alt and ctrl
        let on = self.countdown.buttons.and_then(|(y, both)| both.iter().position(|b| m.y == y && (b.0..b.1).contains(&m.x)));
        let Some(on) = on.filter(|_| self.countdown.run.is_some() && m.press && m.b & !HELD == 0) else { return false };
        if !self.hand {
            self.say("not pressed", self.not_his().into());
        } else if on == 0 {
            self.cancel_restart();
        } else if self.shutting.is_none() {
            self.log(serde_json::json!({"op": "restart", "by": "now"}));
            self.stop_to_restart();
        }
        true
    }

    fn cancel_restart(&mut self) {
        let Some(run) = self.countdown.run.take() else { return };
        for l in run.lines.into_iter().rev() {
            self.take_line_back(l.pane, &l.left, l.was);
        }
        let names: BTreeSet<&str> = run.asked.iter().map(|a| a.from.as_str()).filter(|n| !n.is_empty()).collect();
        let names: Vec<&str> = names.into_iter().collect();
        let told = match names.len() {
            0 if run.asked.is_empty() => String::new(),
            0 => ". Whoever asked was told".into(),
            1 => format!(". {} was told", names[0]),
            n => format!(". {} and {} were told", names[..n - 1].join(", "), names[n - 1]),
        };
        self.log(serde_json::json!({"op": "restart", "by": "cancelled", "told": names}));
        for a in &run.asked {
            let _ = a.reply.send(Some(Reply::err("the host user cancelled the restart; ask them before you try again")));
        }
        self.countdown.over = Some((format!("No restart{told}"), Instant::now() + SAID));
        self.countdown.refused = clock::epoch() + REFUSED;
        self.dirty = true;
    }

    /// Stop as on SIGTERM, and have the attached clients come back.
    fn stop_to_restart(&mut self) {
        (self.unsaved, self.worked) = (None, None); // it is asked for, and what is gone has been seen
        // Also in the last second, which ph has not looked at yet.
        for id in self.panes.values().filter(|p| p.learn_due.is_some()).map(|p| p.id).collect::<Vec<_>>() {
            self.learn(id);
        }
        self.save();
        self.restarting = true;
        self.handle(Msg::Shutdown);
    }

    /// ph stops, for this restart or for something else that came first.
    pub(super) fn answer_restarts(&mut self) {
        for a in self.countdown.run.take().into_iter().flat_map(|r| r.asked) {
            let _ = a.reply.send(Some(if self.restarting { Reply::ok() } else { Reply::err("ph was stopped during the countdown, so it does not restart") }));
        }
    }
}
