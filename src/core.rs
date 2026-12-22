// The core: every pane, terminal and layout, owned by one thread.
//
// libghostty-vt terminals are not Send, so the compiler makes us keep them all
// on one thread. Everything else (socket connections, pty readers and
// writers, process waiters, stream writers) runs on its own thread and talks
// to the core only through the Msg channel. Nothing the core does blocks on a
// client or a program: pane input goes through a per-pane writer thread, and
// stream output through a per-client queue with a byte budget.
use crate::input::{self, Decoder, Ev, KeyEv};
use crate::layout::{self, Dir, Node, PaneId, Rect};
use crate::proto::{self, Facts, Reply, Req, frame};
use crate::stream::{self, Sub};
use crate::copy::{Copy, Outcome};
use crate::draw::{self, Cursor, Grid};
use crate::vt::{self, Coordinate, Key, Mode, Mods, Point, StatusKind, StatusState, Terminal};
use crate::agents::{self, Session};
use crate::{pty, screen};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Most input bytes queued for one pane whose program does not read them.
const MAX_PENDING_INPUT: usize = 4 << 20;
/// Chunks of pty output in flight from one pane's reader to the core.
const PTY_CREDIT: i32 = 4;
/// Longest a new pane's input waits for its program's first output.
const READY_WAIT: Duration = Duration::from_millis(500);
/// How long a closed pane's program has after SIGHUP before SIGKILL.
const KILL_GRACE: Duration = Duration::from_secs(1);

/// Hot reload spike: a pipe written once when the daemon hands over to a new
/// build. Every pane reader polls it with its pty, so it stops before its
/// next read and no byte is read by the old daemon and then lost.
static STOP: std::sync::OnceLock<(i32, i32)> = std::sync::OnceLock::new();
/// Pane readers still running, so a handover waits until all have stopped.
static READERS: AtomicUsize = AtomicUsize::new(0);

fn stop_pipe() -> (i32, i32) {
    *STOP.get_or_init(|| {
        let mut fds = [0; 2];
        // SAFETY: pipe fills two fds; both stay open for the daemon's life.
        unsafe {
            libc::pipe(fds.as_mut_ptr());
            libc::fcntl(fds[0], libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(fds[1], libc::F_SETFD, libc::FD_CLOEXEC);
        }
        (fds[0], fds[1])
    })
}

pub enum Msg {
    /// A request. For subscribe the connection comes along and the reply is
    /// sent on the stream instead (None comes back on the channel).
    Req(Box<Req>, Option<(u64, UnixStream)>, SyncSender<Option<Reply>>),
    PtyOut(PaneId, Vec<u8>),
    /// Bytes typed in an attached client's terminal, and a request sent on
    /// its connection (its size).
    ClientIn(u64, Vec<u8>),
    ClientReq(Box<Req>),
    Exited(i32),
    SubGone(u64),
    Shutdown,
}

/// What a terminal's callbacks saw during one vt_write.
#[derive(Default)]
struct Seen {
    /// Status reports and shell prompt marks (None), in the order they came:
    /// a prompt then an agent's first report must end as the report.
    status: Vec<Option<(String, String, String)>>,
    /// Columns, rows and the cell size in pixels, for size queries; None
    /// until a client has said how big its cells are.
    size: Option<(u16, u16, u32, u32)>,
    /// The program rang the bell.
    bell: bool,
}

fn status_names(r: &vt::ProgramStatus) -> Option<(&'static str, &'static str)> {
    if !r.id.is_empty() {
        return None; // only the root record is the pane's own state
    }
    let s = match r.state? {
        StatusState::Idle => "idle",
        StatusState::Working => "working",
        StatusState::Done => "done",
        StatusState::Blocked => "blocked",
        StatusState::Error => "error",
        StatusState::Clear => "none",
    };
    let k = match r.kind {
        StatusKind::Permission => "permission",
        StatusKind::Question => "question",
        StatusKind::Auth => "auth",
        StatusKind::None => "",
    };
    Some((s, k))
}

/// The terminal's callbacks: replies go to the program, the rest is noted
/// for the core to act on after vt_write returns.
struct Fx {
    input: InputQ,
    seen: Rc<RefCell<Seen>>,
}

impl vt::Effects for Fx {
    fn pty_write(&mut self, data: &[u8]) {
        self.input.send(data.to_vec());
    }
    fn program_status(&mut self, r: vt::ProgramStatus) {
        if let Some((st, k)) = status_names(&r) {
            let msg = String::from_utf8_lossy(r.message).into_owned();
            self.seen.borrow_mut().status.push(Some((st.into(), k.into(), msg)));
        }
    }
    fn prompt_start(&mut self) {
        self.seen.borrow_mut().status.push(None);
    }
    fn size(&mut self) -> Option<(u16, u16, u32, u32)> {
        self.seen.borrow().size
    }
    fn bell(&mut self) {
        self.seen.borrow_mut().bell = true;
    }
}

/// Input for one pane's program, written by its own thread so a program that
/// stops reading cannot block the core.
#[derive(Clone)]
struct InputQ {
    tx: Sender<Vec<u8>>,
    pending: Arc<AtomicUsize>,
}

impl InputQ {
    fn send(&self, b: Vec<u8>) {
        if b.is_empty() {
            return;
        }
        let n = b.len();
        if self.pending.fetch_add(n, Ordering::SeqCst) + n > MAX_PENDING_INPUT {
            self.pending.fetch_sub(n, Ordering::SeqCst);
            return; // the program is not reading; drop rather than grow
        }
        if self.tx.send(b).is_err() {
            self.pending.fetch_sub(n, Ordering::SeqCst);
        }
    }
}

/// Flow control between a pane's pty reader and the core.
pub struct Credit {
    m: Mutex<(i32, bool)>,
    cv: Condvar,
}

impl Credit {
    fn take(&self) -> bool {
        let mut g = self.m.lock().unwrap_or_else(|e| e.into_inner());
        while g.0 <= 0 && !g.1 {
            g = self.cv.wait(g).unwrap_or_else(|e| e.into_inner());
        }
        if g.1 {
            return false;
        }
        g.0 -= 1;
        true
    }
    fn give(&self, n: i32) {
        let mut g = self.m.lock().unwrap_or_else(|e| e.into_inner());
        g.0 += n;
        self.cv.notify_all();
    }
    fn close(&self) {
        let mut g = self.m.lock().unwrap_or_else(|e| e.into_inner());
        g.1 = true;
        self.cv.notify_all();
    }
}

pub struct Pane {
    pub id: PaneId,
    pub name: String,
    pub argv: Vec<String>,
    pub cwd: String,
    pub term: Terminal,
    seen: Rc<RefCell<Seen>>,
    master: OwnedFd,
    pub pid: i32,
    start: u64,
    input: InputQ,
    credit: Arc<Credit>,
    pub cols: u16,
    pub rows: u16,
    pub state: String,
    pub kind: String,
    pub unseen: bool,
    wait_seq: u64,
    pub exit: String,
    copy: Option<Copy>,
    /// The first row shown while the view is not live (scrolled back or in
    /// copy mode), followed by the library as output scrolls and old rows
    /// are trimmed, so new output never moves what the owner is reading.
    hold: Option<vt::Tracked>,
    /// Which screen the hold was made on: a switch drops it.
    held_alt: bool,
    msg: String,
    /// The pane's cells as last read, until its terminal changes.
    cache: Option<Grid>,
    /// Cursor shape the program asked for (DECSCUSR), 0 for the default.
    shape: u8,
    /// The folder the program in front was last seen in, saved for restore.
    here: String,
    /// The agent session last seen running in the pane, saved for restore.
    agent: Option<Session>,
    /// Restored with a resume command typed that has not yet been seen to
    /// start an agent: keep the session until one runs, so a resume that
    /// failed (the agent's binary briefly missing during an update) is
    /// tried again at the next restore instead of being forgotten.
    resuming: bool,
    /// When to look again at the pane's processes (after output settles).
    learn_due: Option<Instant>,
}

impl Pane {
    /// The first row shown, in screen space (row 0 is the oldest kept).
    fn top(&self) -> u32 {
        match &self.hold {
            Some(h) => h.at().map_or(0, |c| c.y),
            None => self.term.scrollbar().map_or(0, |s| s.offset as u32),
        }
    }

    /// The row the live screen starts at: the most the view can start at.
    fn bottom(&self) -> u32 {
        self.term.scrollbar().map_or(0, |s| s.total.saturating_sub(s.len) as u32)
    }

    /// Show the pane from row `top` on and hold it there; `None`, or the
    /// bottom outside copy mode, goes back to live.
    fn show(&mut self, top: Option<i64>) {
        self.cache = None;
        let bottom = self.bottom() as i64;
        match top.map(|y| y.clamp(0, bottom)) {
            Some(y) if y < bottom || self.copy.is_some() => {
                self.term.scroll(0, Some(y as u64));
                self.hold = self.term.track(Point::Viewport(Coordinate { x: 0, y: 0 }));
                self.held_alt = self.term.alt_screen().unwrap_or(false);
                if let Some(c) = self.copy.as_mut() {
                    c.viewed(y as u32);
                }
            }
            _ => {
                self.hold = None;
                self.term.scroll(0, None);
            }
        }
    }

    /// After output or a resize: a held view stays on the rows it showed.
    /// A switch to or from the alternate screen ends it.
    fn keep_view(&mut self) {
        if self.hold.is_none() {
            return;
        }
        if self.term.alt_screen().unwrap_or(false) != self.held_alt {
            self.copy = None;
            self.show(None);
            return;
        }
        let y = self.top();
        self.term.scroll(0, Some(y as u64));
        if let Some(c) = self.copy.as_mut() {
            c.rebase(y, &self.term);
        }
    }

    /// While not live: how many rows back the view is, and of how many.
    fn back(&self) -> Option<(u32, u32)> {
        self.hold.as_ref().map(|_| (self.bottom().saturating_sub(self.top()), self.bottom()))
    }

    /// Copy mode's cursor stays on screen: the view follows it.
    fn follow_copy(&mut self) {
        let Some(y) = self.copy.as_ref().map(|c| c.y() as i64) else { return };
        let (top, rows) = (self.top() as i64, self.rows as i64);
        if y < top {
            self.show(Some(y));
        } else if y >= top + rows {
            self.show(Some(y - rows + 1));
        }
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        self.credit.close();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Tab {
    pub root: Node,
    pub active: PaneId,
    /// Set by the owner; empty means the tab is named after its focused pane's folder.
    #[serde(default)]
    pub name: String,
    /// The pane filling the tab (`C-a z`). Saved with the layout, so a
    /// zoomed tab comes back zoomed.
    #[serde(default)]
    pub zoom: Option<PaneId>,
}

/// An attached client: the daemon draws the whole screen for it and it only
/// writes what it gets. With `pane` set it is "attach to one pane": that
/// pane's own output passed straight through, no chrome.
struct Client {
    sub: Sub,
    ascii: bool,
    pane: Option<PaneId>,
    prev: Grid,
    cursor: Option<Cursor>,
    /// The window title last sent.
    title: String,
}

/// What a held left button is doing.
#[derive(Clone, Copy)]
enum Drag {
    /// Selecting in a pane from (column, screen row); `on` once it moved.
    Select { pane: PaneId, x: u16, y: u32, on: bool },
    /// Moving the divider whose second box starts at `at`, crossing `cross`.
    Border { dir: Dir, at: i32, cross: i32, grab: i32 },
}

/// A `ph wait`: the pane, the states that end it, text that ends it once
/// on the pane's screen, the deadline, where to reply.
type Wait = (PaneId, Vec<String>, String, Option<Instant>, SyncSender<Option<Reply>>);

/// Over this many bytes not yet read by a client, frames wait: the client
/// gets one fresh frame when it catches up instead of every one in between.
const CLIENT_BEHIND: usize = 256 << 10;

#[derive(Serialize, Deserialize, Default)]
struct Saved {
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
}

#[derive(Serialize, Deserialize, Clone)]
struct SavedPane {
    name: String,
    argv: Vec<String>,
    cwd: String,
    #[serde(default)]
    pid: i32,
    #[serde(default)]
    start: u64,
    #[serde(default)]
    agent: Option<Session>,
}

pub struct Config {
    pub state_path: String,
    pub log_path: String,
    pub sock_path: String,
    pub dir: String,
    pub default_argv: Vec<String>,
    pub scrollback_bytes: usize,
    pub client_buffer: usize,
}

pub struct Core {
    cfg: Config,
    tx: Sender<Msg>,
    panes: BTreeMap<PaneId, Pane>,
    tabs: Vec<Tab>,
    cur: usize,
    ui_cols: u16,
    ui_rows: u16,
    clients: i64,
    subs: Vec<Sub>,
    drops: u64,
    unhandled: u64,
    dec: Decoder,
    prefix: bool,
    seq: u64,
    next_id: PaneId,
    dying: Vec<(i32, Instant, bool)>,
    last_saved: Vec<u8>,
    save_err: String,
    shutting: Option<Instant>,
    buffer: String,
    ui: Vec<Client>,
    /// Whether the client's own terminal window has focus (focus events).
    term_focus: bool,
    /// Something may look different: draw for the clients.
    dirty: bool,
    /// The client whose typing is being handled, for C-a d.
    from: Option<u64>,
    /// Resize keys repeat without the prefix until this time, as tmux's -r.
    repeat: Option<Instant>,
    /// Columns each tab spans on row 0, for clicks.
    tab_spans: Vec<(i32, i32)>,
    /// `ph wait` requests: pane, the states that end the wait, the deadline,
    /// where to reply.
    waits: Vec<Wait>,
    /// The append-only log of commands and state changes (ADR-001, ADR-002).
    log: Option<std::fs::File>,
    /// The pane focused before the current one, for C-\.
    last: Option<PaneId>,
    /// A pane rang the bell since the last frame.
    bell: bool,
    /// Text copied since the last frame, for the owner's clipboard.
    clip: Option<String>,
    /// A mouse drag in progress: a selection or a divider.
    drag: Option<Drag>,
    /// The last left click: when, where, and how many in a row.
    clicks: (Option<Instant>, i32, i32, u8),
    /// A double or triple click leaves copy mode a moment later, as tmux.
    leave: Option<(PaneId, Instant)>,
    /// The name of the tab in front, for the window title.
    tab_title: String,
    /// The owner's terminal's colours and cell size, from the last client
    /// that attached; programs asking for them get these.
    facts: Facts,
    /// Hot reload spike: the binary to hand over to after this batch.
    reload_to: Option<String>,
}

impl Core {
    pub fn new(cfg: Config, tx: Sender<Msg>) -> Self {
        let log = (!cfg.log_path.is_empty()).then(|| std::fs::OpenOptions::new().create(true).append(true).open(&cfg.log_path).ok()).flatten();
        let mut c = Core {
            cfg,
            tx,
            panes: BTreeMap::new(),
            tabs: Vec::new(),
            cur: 0,
            ui_cols: 120,
            ui_rows: 40,
            clients: 0,
            subs: Vec::new(),
            drops: 0,
            unhandled: 0,
            dec: Decoder::default(),
            prefix: false,
            seq: 0,
            next_id: 1,
            dying: Vec::new(),
            last_saved: Vec::new(),
            save_err: String::new(),
            shutting: None,
            buffer: String::new(),
            ui: Vec::new(),
            term_focus: true,
            dirty: false,
            from: None,
            repeat: None,
            tab_spans: Vec::new(),
            waits: Vec::new(),
            log: None,
            last: None,
            facts: Facts::default(),
            bell: false,
            clip: None,
            drag: None,
            clicks: (None, 0, 0, 0),
            leave: None,
            tab_title: String::new(),
            reload_to: None,
        };
        c.log = log;
        c
    }

    /// One line in the log: what happened, when. Never pane output or
    /// typed text: callers log the length of what was typed, not the bytes.
    fn log(&mut self, mut v: serde_json::Value) {
        let Some(f) = self.log.as_mut() else { return };
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        v["t"] = serde_json::json!(ms as u64);
        use std::io::Write;
        let _ = writeln!(f, "{v}");
    }

    /// The layout after a change, as pane names per tab and the focus.
    fn layout_log(&self) -> serde_json::Value {
        let tabs: Vec<Vec<&str>> = self
            .tabs
            .iter()
            .map(|t| {
                let mut ids = Vec::new();
                t.root.leaves(&mut ids);
                ids.iter().filter_map(|i| self.panes.get(i)).map(|p| p.name.as_str()).collect()
            })
            .collect();
        let focus = self.focus().and_then(|i| self.panes.get(&i)).map(|p| p.name.clone()).unwrap_or_default();
        serde_json::json!({"tabs": tabs, "focus": focus})
    }

    // ---- the loop ----

    pub fn run(mut self, rx: Receiver<Msg>, sock_path: &str) {
        loop {
            // Sleep until a message comes, or until something is due: a
            // SIGKILL after a grace period, a lone ESC or an unfinished
            // paste to flush, the end of a shutdown. With nothing due the
            // core blocks, so an idle daemon uses no CPU at all.
            let first = match self.next_due() {
                None => rx.recv().ok(),
                Some(t) => match rx.recv_timeout(t) {
                    Ok(m) => Some(m),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                    Err(_) => return,
                },
            };
            if first.is_none() && self.next_due().is_none() {
                return; // every sender is gone
            }
            let mut batch: Vec<Msg> = first.into_iter().collect();
            let until = Instant::now() + Duration::from_millis(2);
            while batch.len() < 256 && Instant::now() < until {
                match rx.try_recv() {
                    Ok(m) => batch.push(m),
                    Err(_) => break,
                }
            }
            // Output of one pane is fed in one vt_write, but never reordered
            // with requests or exits.
            let mut out: BTreeMap<PaneId, (Vec<u8>, i32)> = BTreeMap::new();
            for m in batch {
                match m {
                    Msg::PtyOut(id, b) => {
                        let e = out.entry(id).or_default();
                        e.0.extend_from_slice(&b);
                        e.1 += 1;
                    }
                    other => {
                        self.flush_output(&mut out);
                        self.handle(other);
                    }
                }
            }
            self.flush_output(&mut out);
            if let Some(exe) = self.reload_to.take() {
                let e = self.reload(&rx, &exe);
                eprintln!("ph: reload to {exe} failed, going on: {e}");
            }
            self.tick();
            self.render();
            if let Some(t) = self.shutting
                && (self.dying.is_empty() || Instant::now() > t + Duration::from_millis(500))
            {
                for (pid, _, _) in &self.dying {
                    pty::kill_group(*pid, libc::SIGKILL);
                }
                let _ = std::fs::remove_file(sock_path);
                eprintln!("ph: stopped");
                std::process::exit(0);
            }
        }
    }

    fn handle(&mut self, m: Msg) {
        self.dirty = true;
        match m {
            Msg::ClientIn(id, b) => {
                self.from = Some(id);
                let evs = self.dec.feed(&b);
                self.input_events(evs);
                self.from = None;
                self.save();
            }
            Msg::ClientReq(r) => {
                self.log(serde_json::json!({"op": r.op, "cols": r.cols, "rows": r.rows}));
                let _ = self.request(*r, None);
                self.save();
            }
            Msg::Req(r, _, reply) if r.op == "wait" => {
                self.log(serde_json::json!({"op": "wait", "from": r.from, "pane": r.pane, "state": r.state, "len": r.text.len()}));
                self.wait(&r, reply)
            }
            Msg::Req(r, conn, reply) => {
                let op = r.op.clone();
                let mut entry = (!matches!(op.as_str(), "state" | "redraw")).then(|| {
                    serde_json::json!({"op": op, "from": r.from, "pane": r.pane, "len": r.data.len(),
                        "argv0": r.argv.first(), "argc": r.argv.len(), "cwd": r.cwd, "cols": r.cols, "rows": r.rows})
                });
                let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.request(*r, conn)));
                let rep = match res {
                    Ok(rep) => rep,
                    Err(_) => {
                        eprintln!("ph: internal error handling op {op:?}; the request failed, the daemon goes on");
                        Some(Reply::err("internal error"))
                    }
                };
                if !matches!(op.as_str(), "state" | "redraw" | "read" | "get-buffer") {
                    self.save();
                }
                if let Some(e) = entry.as_mut() {
                    e["ok"] = serde_json::json!(rep.as_ref().is_none_or(|r| r.ok));
                    e["layout"] = self.layout_log();
                    let e = e.take();
                    self.log(e);
                }
                let _ = reply.send(rep);
            }
            Msg::Exited(pid) => self.exited(pid),
            Msg::SubGone(id) => {
                self.subs.retain(|s| {
                    if s.id == id {
                        s.close();
                    }
                    s.id != id
                });
                self.client_gone(id);
            }
            Msg::Shutdown => {
                if self.shutting.is_none() {
                    self.shutting = Some(Instant::now());
                    let ids: Vec<PaneId> = self.panes.keys().copied().collect();
                    for id in ids {
                        self.close_pane(id);
                    }
                }
            }
            Msg::PtyOut(..) => {}
        }
    }

    fn next_due(&self) -> Option<Duration> {
        let now = Instant::now();
        let mut due: Option<Instant> = self.dying.iter().filter(|d| !d.2).map(|d| d.1).chain(self.waits.iter().filter_map(|w| w.3)).chain(self.panes.values().filter_map(|p| p.learn_due)).chain(self.leave.map(|l| l.1)).min();
        let behind = self.ui.iter().any(|c| c.sub.queued() > CLIENT_BEHIND);
        if self.shutting.is_some() || !self.dying.is_empty() || self.dec.pending() || (behind && self.dirty) {
            due = Some(due.map_or(now + Duration::from_millis(20), |d| d.min(now + Duration::from_millis(20))));
        }
        due.map(|d| d.saturating_duration_since(now).max(Duration::from_millis(1)))
    }

    /// `ph wait`: reply now if the pane is already in one of the states,
    /// else when it reports one, closes, or the timeout passes.
    fn wait(&mut self, r: &Req, reply: SyncSender<Option<Reply>>) {
        let Some(id) = self.pane_by_name(&r.pane) else {
            let _ = reply.send(Some(Reply::err(format!("no such pane {}", r.pane))));
            return;
        };
        let want: Vec<String> = r.state.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if want.is_empty() && r.text.is_empty() {
            let _ = reply.send(Some(Reply::err("say what to wait for: --state done or --text TEXT")));
            return;
        }
        let deadline = (r.timeout_ms > 0).then(|| Instant::now() + Duration::from_millis(r.timeout_ms as u64));
        self.waits.push((id, want, r.text.clone(), deadline, reply));
        self.end_waits();
    }

    fn end_waits(&mut self) {
        let now = Instant::now();
        let panes = &self.panes;
        self.waits.retain(|(id, want, text, deadline, reply)| {
            let rep = match panes.get(id) {
                None => Some(Reply::err("the pane closed")),
                Some(p) if want.contains(&p.state) => Some(Reply::text(p.state.clone())),
                Some(p) if !text.is_empty() && screen::screen_text(&p.term).contains(text.as_str()) => Some(Reply::text(text.clone())),
                Some(_) if deadline.is_some_and(|d| now >= d) => Some(Reply::err("timed out")),
                Some(_) => None,
            };
            match rep {
                Some(r) => {
                    let _ = reply.send(Some(r));
                    false
                }
                None => true,
            }
        });
    }

    fn tick(&mut self) {
        let now = Instant::now();
        self.end_waits();
        let due: Vec<PaneId> = self.panes.values().filter(|p| p.learn_due.is_some_and(|t| now >= t)).map(|p| p.id).collect();
        for id in due {
            self.learn(id);
        }
        if let Some((id, at)) = self.leave
            && now >= at
        {
            self.leave = None;
            if let Some(p) = self.panes.get_mut(&id) {
                p.copy = None;
                p.show(None);
                self.dirty = true;
            }
        }
        for d in self.dying.iter_mut() {
            if !d.2 && now >= d.1 {
                pty::kill_group(d.0, libc::SIGKILL);
                d.2 = true;
            }
        }
        let evs = self.dec.flush_stale(now);
        if !evs.is_empty() {
            self.input_events(evs);
            self.save();
        }
    }

    fn flush_output(&mut self, out: &mut BTreeMap<PaneId, (Vec<u8>, i32)>) {
        for (id, (b, chunks)) in std::mem::take(out) {
            let Some(p) = self.panes.get_mut(&id) else { continue };
            p.credit.give(chunks);
            p.term.vt_write(&b);
            p.keep_view();
            p.cache = None;
            p.learn_due.get_or_insert(Instant::now() + LEARN_AFTER);
            self.dirty = true;
            if let Some(n) = cursor_shape(&b) {
                p.shape = n;
            }
            let seen = std::mem::take(&mut p.seen.borrow_mut().status);
            // A bell in any pane rings the owner's terminal, as in tmux.
            self.bell |= std::mem::take(&mut p.seen.borrow_mut().bell);
            let of = frame(b'O', &b);
            let mut dropped = Vec::new();
            for s in &self.subs {
                if (s.pane.is_none() || s.pane == Some(id)) && !s.push(&of) {
                    dropped.push(s.id);
                }
            }
            for c in self.ui.iter().filter(|c| c.pane == Some(id)) {
                if !c.sub.push(&of) {
                    dropped.push(c.sub.id);
                }
            }
            self.drop_subs(dropped);
            for ev in seen {
                match ev {
                    Some((st, k, msg)) => self.set_status(id, &st, &k, &msg),
                    None => {
                        if self.panes.get(&id).is_some_and(|p| p.state != "none") {
                            self.set_status(id, "none", "", "");
                        }
                    }
                }
            }
        }
    }

    fn drop_subs(&mut self, ids: Vec<u64>) {
        if ids.is_empty() {
            return;
        }
        for id in &ids {
            self.client_gone(*id);
        }
        self.subs.retain(|s| {
            if ids.contains(&s.id) {
                s.close();
                false
            } else {
                true
            }
        });
        self.drops += ids.len() as u64;
    }

    // ---- requests ----

    fn pane_by_name(&self, name: &str) -> Option<PaneId> {
        if name.is_empty() {
            return self.focus();
        }
        self.panes.values().find(|p| p.name == name).map(|p| p.id)
    }

    fn focus(&self) -> Option<PaneId> {
        self.tabs.get(self.cur).map(|t| t.active)
    }

    fn request(&mut self, r: Req, conn: Option<(u64, UnixStream)>) -> Option<Reply> {
        let target = if r.pane.is_empty() {
            self.focus()
        } else {
            match self.pane_by_name(&r.pane) {
                Some(id) => Some(id),
                None => return Some(Reply::err(format!("no such pane {}", r.pane))),
            }
        };
        let need = |t: Option<PaneId>| t.ok_or_else(|| Reply::err("no pane"));
        let rep = match r.op.as_str() {
            "newtab" | "split" => {
                let dir = if r.data == b"v" { Dir::V } else { Dir::H };
                let at = if r.op == "split" { target } else { None };
                if r.op == "split" && at.is_none() {
                    return Some(Reply::err("no pane to split"));
                }
                let (cur, actives) = (self.cur, self.tabs.iter().map(|t| t.active).collect::<Vec<_>>());
                match self.open(at, dir, &r.name, r.argv.clone(), &r.cwd) {
                    Ok(id) => {
                        // A pane opened by an agent (from a pane) does not take
                        // the owner's focus: his typing stays where it was.
                        if !r.from.is_empty() && !actives.is_empty() {
                            self.cur = cur;
                            for (t, a) in self.tabs.iter_mut().zip(actives) {
                                t.active = a;
                            }
                        }
                        Reply { ok: true, id, text: self.panes[&id].name.clone(), ..Default::default() }
                    }
                    Err(e) => Reply::err(e),
                }
            }
            "kill" => match need(target) {
                Ok(id) => {
                    self.close_pane(id);
                    Reply::ok()
                }
                Err(e) => e,
            },
            "focus" => match need(target) {
                Ok(id) => {
                    self.focus_pane(id);
                    Reply::ok()
                }
                Err(e) => e,
            },
            "tab" => {
                self.switch_tab(r.a, r.b);
                Reply::ok()
            }
            "ui-size" => {
                if r.cols > 1000 || r.rows > 1000 {
                    Reply::err("window larger than 1000x1000")
                } else {
                    if r.cols > 2 && r.rows > 4 {
                        self.ui_cols = r.cols as u16;
                        self.ui_rows = r.rows as u16;
                        self.relayout();
                    }
                    Reply::ok()
                }
            }
            "resize-pane" => match need(target) {
                Ok(id) => {
                    if r.data.len() == 1 {
                        let (want, sign) = match r.data[0] {
                            b'L' => (Dir::H, -1),
                            b'R' => (Dir::H, 1),
                            b'U' => (Dir::V, -1),
                            b'D' => (Dir::V, 1),
                            _ => return Some(Reply::err("direction must be L, R, U or D")),
                        };
                        if let Some(ti) = self.tab_of(id) {
                            let rects = self.rects(ti);
                            let cells = (r.a.clamp(0, 1000) as i32) * sign;
                            self.tabs[ti].root.resize(id, want, cells, &rects);
                            self.relayout();
                        }
                    }
                    Reply::ok()
                }
                Err(e) => e,
            },
            "input" => {
                let evs = self.dec.feed(&r.data);
                self.input_events(evs);
                Reply::ok()
            }
            "send" => match need(target) {
                Ok(id) => {
                    if let Some(p) = self.panes.get(&id).filter(|p| p.exit.is_empty()) {
                        p.input.send(r.data.clone());
                    }
                    Reply::ok()
                }
                Err(e) => e,
            },
            "key" => match need(target) {
                Ok(id) => {
                    let spec = String::from_utf8_lossy(&r.data).into_owned();
                    match input::named_key(&spec) {
                        None => Reply::err(format!("unknown key {spec:?}")),
                        Some(k) => {
                            if let Some(p) = self.panes.get(&id).filter(|p| p.exit.is_empty()) {
                                p.input.send(input::encode_for(&p.term, &k));
                            }
                            Reply::ok()
                        }
                    }
                }
                Err(e) => e,
            },
            "attach" => {
                self.clients += 1;
                self.mark_seen();
                Reply::ok()
            }
            "detach" => {
                self.clients = (self.clients - 1).max(0);
                Reply::ok()
            }
            "next-needy" => {
                if let Some(id) = self.next_needy() {
                    self.focus_pane(id);
                }
                Reply::ok()
            }
            "redraw" => match need(target) {
                Ok(id) => Reply { ok: true, data: screen::redraw(&self.panes[&id].term), ..Default::default() },
                Err(e) => e,
            },
            "state" => Reply::text(serde_json::to_string(&self.snapshot(r.a == 1)).unwrap_or_default()),
            "subscribe" => {
                let Some((sid, sock)) = conn else { return Some(Reply::err("subscribe needs a connection")) };
                let pane = if r.pane.is_empty() { None } else { target };
                let budget = self.cfg.client_buffer;
                let max_frames = if pane.is_none() { r.a.clamp(16, 1 << 20) as usize } else { usize::MAX };
                let Some(sub) = stream::start(sid, pane, sock, budget, max_frames) else {
                    return Some(Reply::err("cannot start stream"));
                };
                let ok = serde_json::to_vec(&Reply { ok: true, v: proto::PROTO, ..Default::default() }).unwrap_or_default();
                sub.push(&frame(b'J', &ok));
                if let Some(id) = pane {
                    sub.push(&frame(b'R', &screen::redraw(&self.panes[&id].term)));
                }
                self.subs.push(sub);
                return None;
            }
            "ui" => {
                let Some((sid, sock)) = conn else { return Some(Reply::err("ui needs a connection")) };
                let pane = if r.pane.is_empty() { None } else { target };
                let Some(sub) = stream::start(sid, None, sock, self.cfg.client_buffer, usize::MAX) else {
                    return Some(Reply::err("cannot start stream"));
                };
                let ok = serde_json::to_vec(&Reply { ok: true, v: proto::PROTO, ..Default::default() }).unwrap_or_default();
                sub.push(&frame(b'J', &ok));
                if let Some(id) = pane {
                    sub.push(&frame(b'R', &screen::redraw(&self.panes[&id].term)));
                } else if r.cols > 2 && r.rows > 4 && r.cols <= 1000 && r.rows <= 1000 {
                    self.ui_cols = r.cols as u16;
                    self.ui_rows = r.rows as u16;
                    self.relayout();
                }
                if let Some(f) = r.facts.clone().filter(|f| !f.is_empty()) {
                    self.facts = f;
                    let ids: Vec<PaneId> = self.panes.keys().copied().collect();
                    for id in ids {
                        self.apply_facts(id);
                    }
                }
                self.ui.push(Client { sub, ascii: r.ascii, pane, prev: Vec::new(), cursor: None, title: String::new() });
                self.clients += 1;
                if pane.is_none() && self.tabs.is_empty() {
                    let _ = self.open(None, Dir::H, "", Vec::new(), &r.cwd); // a first tab, where ph was run
                }
                self.term_focus = true;
                self.mark_seen();
                return None;
            }
            "move-pane" => match need(target) {
                Ok(id) => {
                    let dir = if r.dir == "v" { Dir::V } else { Dir::H };
                    match self.move_pane(id, r.tab, dir) {
                        Ok(()) => Reply::ok(),
                        Err(e) => Reply::err(e),
                    }
                }
                Err(e) => e,
            },
            "move-focus" => match need(target) {
                // `ph move left` from an editor at its edge: focus the pane
                // next to the asking one, wrapping as the keys do.
                Ok(id) => match r.dir.as_bytes().first().and_then(|d| self.neighbour(id, d.to_ascii_uppercase())) {
                    Some(to) => {
                        self.focus_pane(to);
                        Reply::text(self.panes[&to].name.clone())
                    }
                    None => Reply::err("no pane that way"),
                },
                Err(e) => e,
            },
            "move-tab" => match self.move_tab(r.tab, r.to) {
                Ok(()) => Reply::ok(),
                Err(e) => Reply::err(e),
            },
            "read" => match need(target) {
                Ok(id) => {
                    let t = &self.panes[&id].term;
                    Reply::text(if r.history { screen::history_text(t) } else { screen::screen_text(t) })
                }
                Err(e) => e,
            },
            "version" => Reply::ok(),
            // Hot reload spike: hand every pane to `text` (default: this
            // binary's path, which a rebuild has replaced) without stopping them.
            "reload" => {
                let exe = if r.text.is_empty() { std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default() } else { r.text.clone() };
                self.reload_to = Some(exe);
                Reply::ok()
            }
            "get-buffer" => Reply { ok: true, text: self.buffer.clone(), ..Default::default() },
            "kill-server" => {
                // Stop on purpose: forget the layout so the next start is empty.
                let _ = std::fs::remove_file(&self.cfg.state_path);
                self.handle(Msg::Shutdown);
                Reply::ok()
            }
            other => Reply::err(format!("unknown op {other}")),
        };
        Some(rep)
    }

    // ---- panes ----

    fn open(&mut self, at: Option<PaneId>, dir: Dir, name: &str, argv: Vec<String>, cwd: &str) -> Result<PaneId, String> {
        if !name.is_empty() && self.panes.values().any(|p| p.name == name) {
            return Err(format!("a pane named {name} exists"));
        }
        let argv = if argv.is_empty() { self.cfg.default_argv.clone() } else { argv };
        let cwd = if !cwd.is_empty() {
            cwd.to_string()
        } else if let Some(p) = at.and_then(|a| self.panes.get(&a)) {
            p.cwd.clone()
        } else {
            self.cfg.dir.clone()
        };
        let id = self.next_id;
        self.next_id += 1;
        let mut name = if name.is_empty() { format!("p{id}") } else { name.to_string() };
        while self.panes.values().any(|p| p.name == name) {
            name.push('_');
        }
        // Put it in the layout first so it starts at its real size.
        let (old_cur, old_active) = (self.cur, self.focus());
        match at {
            Some(at) => {
                let Some(ti) = self.tab_of(at) else { return Err("pane not in a tab".into()) };
                if let Some(r) = self.rects(ti).get(&at) {
                    let small = if dir == Dir::H { r.w < 4 } else { r.h < 4 };
                    if small {
                        return Err("pane too small to split".into());
                    }
                }
                self.tabs[ti].root.split(at, id, dir);
                self.tabs[ti].active = id;
                self.cur = ti;
            }
            None => {
                self.tabs.push(Tab { root: Node::Leaf(id), active: id, name: String::new(), zoom: None });
                self.cur = self.tabs.len() - 1;
            }
        }
        let ti = self.cur;
        let r = self.rects(ti).get(&id).copied().unwrap_or_default();
        match self.start_pane(id, name, argv.clone(), argv, cwd, size(r), None) {
            Ok(()) => {
                self.relayout();
                self.mark_seen();
                Ok(id)
            }
            Err(e) => {
                if at.is_some() {
                    self.tabs[ti].root.remove(id);
                    if let Some(a) = old_active {
                        self.tabs[ti].active = a;
                    }
                } else {
                    self.tabs.pop();
                }
                self.cur = old_cur;
                Err(e)
            }
        }
    }

    #[allow(clippy::too_many_arguments)] // the spike adds `adopt`; a real build would pass a struct
    fn start_pane(&mut self, id: PaneId, name: String, argv: Vec<String>, run: Vec<String>, cwd: String, (cols, rows): (u16, u16), adopt: Option<(OwnedFd, i32, u64)>) -> Result<(), String> {
        let mut term = Terminal::new(cols, rows).map_err(|e| format!("terminal: {e:?}"))?;
        let _ = term.set_scrollback_max_lines(None);
        let _ = term.set_scrollback_max_bytes(Some(self.cfg.scrollback_bytes));
        // Every pane knows its own name and the socket, and says it can do
        // 256 colours and true colour however the daemon was started.
        let env = [("PH_PANE", name.clone()), ("PH_SOCK", self.cfg.sock_path.clone()), ("COLORTERM", "truecolor".into())];
        let adopted = adopt.is_some();
        let (sp, start) = match adopt {
            // Hot reload: the program and its pty survived the exec.
            Some((master, pid, start)) => {
                // SAFETY: plain fcntl on an fd we own. Close it in programs we
                // start later, or their pane would never see a hangup.
                unsafe { libc::fcntl(master.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
                pty::resize(master.as_raw_fd(), cols, rows);
                (pty::Spawned { master, pid }, start)
            }
            None => {
                let sp = pty::spawn(&run, &cwd, &env, cols, rows).map_err(|e| format!("start {}: {e}", run.first().map(String::as_str).unwrap_or("")))?;
                let st = pty::start_time(sp.pid).unwrap_or(0);
                (sp, st)
            }
        };
        let pid = sp.pid;
        let fail = |e: std::io::Error| {
            pty::kill_group(pid, libc::SIGKILL);
            e.to_string()
        };
        // Writer thread: the only place that blocks on the program's input.
        // It holds input until the program has written something (or for
        // READY_WAIT), so text sent right after a pane opens reaches the
        // program after it has set up its terminal, instead of being echoed
        // by the tty's default cooked mode first.
        let (wtx, wrx) = std::sync::mpsc::channel::<Vec<u8>>();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<()>(1);
        let pending = Arc::new(AtomicUsize::new(0));
        let mut wf = std::fs::File::from(sp.master.try_clone().map_err(fail)?);
        let wpending = pending.clone();
        std::thread::Builder::new()
            .name(format!("pane-{id}-in"))
            .spawn(move || {
                use std::io::Write;
                if !adopted {
                    let _ = ready_rx.recv_timeout(READY_WAIT);
                }
                for b in wrx {
                    let ok = wf.write_all(&b).is_ok();
                    wpending.fetch_sub(b.len(), Ordering::SeqCst);
                    if !ok {
                        break;
                    }
                }
            })
            .map_err(fail)?;
        let input = InputQ { tx: wtx, pending };
        // Reader thread, with credits so a flooding program waits for the core.
        let credit = Arc::new(Credit { m: Mutex::new((PTY_CREDIT, false)), cv: Condvar::new() });
        let mut rf = std::fs::File::from(sp.master.try_clone().map_err(fail)?);
        let (rtx, rcredit) = (self.tx.clone(), credit.clone());
        std::thread::Builder::new()
            .name(format!("pane-{id}-out"))
            .spawn(move || {
                use std::io::Read;
                struct Live;
                impl Drop for Live {
                    fn drop(&mut self) {
                        READERS.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                READERS.fetch_add(1, Ordering::SeqCst);
                let _live = Live;
                let mut buf = vec![0u8; 64 << 10];
                let mut ready = Some(ready_tx);
                let stop = stop_pipe().0;
                loop {
                    let mut p = [libc::pollfd { fd: rf.as_raw_fd(), events: libc::POLLIN, revents: 0 }, libc::pollfd { fd: stop, events: libc::POLLIN, revents: 0 }];
                    // SAFETY: two valid pollfds.
                    if unsafe { libc::poll(p.as_mut_ptr(), 2, -1) } < 0 {
                        continue;
                    }
                    if p[1].revents != 0 {
                        return; // handing over: leave the bytes in the pty for the new build
                    }
                    let n = match rf.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => n,
                    };
                    if let Some(r) = ready.take() {
                        let _ = r.try_send(());
                    }
                    if !rcredit.take() || rtx.send(Msg::PtyOut(id, buf[..n].to_vec())).is_err() {
                        return;
                    }
                }
            })
            .map_err(fail)?;
        // Waiter thread: tells the core when the program ends, without reaping.
        let xtx = self.tx.clone();
        std::thread::Builder::new()
            .name(format!("pane-{id}-wait"))
            .spawn(move || {
                pty::wait_exit_nowait(pid);
                let _ = xtx.send(Msg::Exited(pid));
            })
            .map_err(fail)?;
        let seen = Rc::new(RefCell::new(Seen::default()));
        term.set_effects(Box::new(Fx { input: input.clone(), seen: seen.clone() }))
            .map_err(|e| {
                pty::kill_group(pid, libc::SIGKILL);
                format!("effects: {e:?}")
            })?;
        self.panes.insert(
            id,
            Pane {
                id,
                name,
                argv,
                cwd,
                term,
                seen,
                master: sp.master,
                pid,
                start,
                input,
                credit,
                cols,
                rows,
                state: "none".into(),
                kind: String::new(),
                unseen: false,
                wait_seq: 0,
                exit: String::new(),
                copy: None,
                hold: None,
                held_alt: false,
                msg: String::new(),
                cache: None,
                shape: 0,
                here: String::new(),
                agent: None,
                resuming: false,
                learn_due: None,
            },
        );
        self.apply_facts(id);
        Ok(())
    }

    /// Close a pane: end its program (SIGHUP now, SIGKILL after a grace
    /// period) and take it out of the layout.
    fn close_pane(&mut self, id: PaneId) {
        let Some(p) = self.panes.remove(&id) else { return };
        if p.exit.is_empty() && p.pid > 0 {
            pty::kill_group(p.pid, libc::SIGHUP);
            self.dying.push((p.pid, Instant::now() + KILL_GRACE, false));
        }
        drop(p); // closes the pty master; reader and writer threads end with the program
        self.remove_from_layout(id);
    }

    fn remove_from_layout(&mut self, id: PaneId) {
        let Some(ti) = self.tab_of(id) else { return };
        let t = &mut self.tabs[ti];
        if matches!(t.root, Node::Leaf(p) if p == id) {
            self.tabs.remove(ti);
            if ti < self.cur {
                self.cur -= 1;
            }
            self.cur = self.cur.min(self.tabs.len().saturating_sub(1));
        } else if let Some(took) = t.root.remove(id)
            && t.active == id
        {
            t.active = took;
        }
        self.relayout();
        self.mark_seen();
    }

    fn exited(&mut self, pid: i32) {
        let status = pty::reap(pid);
        if let Some(i) = self.dying.iter().position(|d| d.0 == pid) {
            self.dying.remove(i);
            return;
        }
        let Some(id) = self.panes.values().find(|p| p.pid == pid).map(|p| p.id) else { return };
        let status = status.unwrap_or_else(|| "?".into());
        let e = serde_json::json!({"pane": self.panes[&id].name, "exit": status});
        self.log(e);
        if status == "0" {
            self.close_pane(id);
        } else {
            let p = self.panes.get_mut(&id).expect("pane exists");
            p.exit = status;
            p.pid = 0;
            self.set_status(id, "error", "", "");
        }
        self.save();
    }

    /// Move a pane next to the active pane of tab `tab` (1-based), or into a
    /// new tab at the end when `tab` is 0. It leaves its tree as if closed;
    /// its program, screen and process stay; it is focused.
    fn move_pane(&mut self, id: PaneId, tab: i64, dir: Dir) -> Result<(), String> {
        let src = self.tab_of(id).ok_or("pane not in a tab")?;
        if tab < 0 || tab as usize > self.tabs.len() {
            return Err(format!("no tab {tab}"));
        }
        let alone = matches!(self.tabs[src].root, Node::Leaf(_));
        if tab as usize == src + 1 && alone {
            return Err("the pane is alone in that tab".into());
        }
        // Remember the target tab by identity, since removing the pane may
        // remove its tab and shift the numbers.
        let target_pane = if tab == 0 { None } else { Some(self.tabs[tab as usize - 1].active) };
        if let Some(t) = target_pane.filter(|t| *t != id)
            && let Some(ti) = self.tab_of(t)
            && let Some(r) = self.rects(ti).get(&t)
            && (if dir == Dir::H { r.w < 4 } else { r.h < 4 })
        {
            return Err("target pane too small to split".into());
        }
        // Leave the old tree.
        if alone {
            self.tabs.remove(src);
            if src < self.cur {
                self.cur -= 1;
            }
            self.cur = self.cur.min(self.tabs.len().saturating_sub(1));
        } else {
            let t = &mut self.tabs[src];
            if let Some(took) = t.root.remove(id)
                && t.active == id
            {
                t.active = took;
            }
        }
        // Join the new one.
        let at = target_pane.map(|t| if t == id { self.tabs[src].active } else { t });
        match at.and_then(|a| self.tab_of(a).map(|ti| (a, ti))) {
            Some((a, ti)) => {
                self.tabs[ti].root.split(a, id, dir);
                self.tabs[ti].active = id;
                self.cur = ti;
            }
            None => {
                self.tabs.push(Tab { root: Node::Leaf(id), active: id, name: String::new(), zoom: None });
                self.cur = self.tabs.len() - 1;
            }
        }
        self.relayout();
        self.mark_seen();
        Ok(())
    }

    /// Move tab `tab` to position `to` (both 1-based); the tab in front stays in front.
    fn move_tab(&mut self, tab: i64, to: i64) -> Result<(), String> {
        let n = self.tabs.len() as i64;
        if tab < 1 || tab > n || to < 1 || to > n {
            return Err(format!("tabs are numbered 1 to {n}"));
        }
        let front = self.tabs.get(self.cur).map(|t| t.active);
        let t = self.tabs.remove(tab as usize - 1);
        self.tabs.insert(to as usize - 1, t);
        if let Some(f) = front {
            self.cur = self.tab_of(f).unwrap_or(0);
        }
        Ok(())
    }

    // ---- attention ----

    /// The owner is looking at this pane: a client is attached, its window
    /// has focus, and the pane is the focused one of the tab in front.
    fn visible(&self, id: PaneId) -> bool {
        self.clients > 0 && self.term_focus && self.focus() == Some(id)
    }

    fn set_status(&mut self, id: PaneId, state: &str, kind: &str, msg: &str) {
        let vis = self.visible(id);
        let Some(p) = self.panes.get_mut(&id) else { return };
        if p.state != state || p.kind != kind {
            let e = serde_json::json!({"pane": p.name, "state": state, "kind": kind});
            self.log(e);
        }
        let Some(p) = self.panes.get_mut(&id) else { return };
        if p.state == state && p.kind == kind && p.msg == msg {
            return;
        }
        p.msg = msg.into();
        if p.state == state && p.kind == kind {
            return;
        }
        p.state = state.into();
        p.kind = kind.into();
        p.learn_due = Some(Instant::now());
        match state {
            "blocked" => {
                self.seq += 1;
                p.wait_seq = self.seq;
                p.unseen = false;
            }
            "done" | "error" => {
                self.seq += 1;
                p.wait_seq = self.seq;
                p.unseen = !vis;
            }
            _ => p.unseen = false,
        }
        let ev = serde_json::json!({"pane": p.name, "state": state, "kind": kind}).to_string();
        let ef = frame(b'E', ev.as_bytes());
        let mut dropped = Vec::new();
        for s in self.subs.iter().filter(|s| s.pane.is_none()) {
            if !s.push(&ef) {
                dropped.push(s.id);
            }
        }
        self.drop_subs(dropped);
    }

    fn mark_seen(&mut self) {
        if let Some(id) = self.focus()
            && self.visible(id)
            && let Some(p) = self.panes.get_mut(&id)
        {
            p.unseen = false;
        }
    }

    fn focus_pane(&mut self, id: PaneId) {
        let old = self.focus();
        if old != Some(id) {
            self.last = old;
        }
        if let Some(ti) = self.tab_of(id) {
            self.cur = ti;
            self.tabs[ti].active = id;
            self.mark_seen();
        }
        self.relayout();
        self.focus_moved(old);
    }

    /// Programs that asked for focus events hear when the owner's keys
    /// leave them and come to them, as in tmux.
    fn focus_moved(&self, old: Option<PaneId>) {
        let new = self.focus();
        if old == new {
            return;
        }
        for (id, b) in [(old, b"\x1b[O"), (new, b"\x1b[I")] {
            if let Some(p) = id.and_then(|i| self.panes.get(&i))
                && p.exit.is_empty()
                && p.term.mode(Mode::FOCUS_EVENTS).unwrap_or(false)
            {
                p.input.send(b.to_vec());
            }
        }
    }

    fn switch_tab(&mut self, a: i64, b: i64) {
        let n = self.tabs.len() as i64;
        if n == 0 {
            return;
        }
        let old = self.focus();
        if a > 0 && a <= n {
            self.cur = (a - 1) as usize;
        } else if a <= 0 && b != 0 {
            self.cur = ((self.cur as i64 + b.signum()).rem_euclid(n)) as usize;
        }
        self.mark_seen();
        self.focus_moved(old);
    }

    fn next_needy(&self) -> Option<PaneId> {
        let rank = |p: &Pane| {
            if p.state == "blocked" {
                2
            } else if p.unseen {
                1
            } else {
                0
            }
        };
        let f = self.focus();
        self.panes
            .values()
            .filter(|p| rank(p) > 0 && Some(p.id) != f)
            .max_by(|a, b| rank(a).cmp(&rank(b)).then(b.wait_seq.cmp(&a.wait_seq)))
            .map(|p| p.id)
    }

    // ---- layout ----

    fn tab_of(&self, id: PaneId) -> Option<usize> {
        self.tabs.iter().position(|t| t.root.contains(id))
    }

    /// Every pane's terminal in a tab. A zoomed pane has the whole area;
    /// the others keep their sizes while hidden, as in tmux.
    fn rects(&self, ti: usize) -> BTreeMap<PaneId, Rect> {
        let t = &self.tabs[ti];
        let mut r = layout::tab_rects(&t.root, self.ui_cols, self.ui_rows);
        if let Some(z) = t.zoom {
            r.insert(z, layout::inner(layout::area(self.ui_cols, self.ui_rows)));
        }
        r
    }

    /// The boxes drawn in a tab: only the zoomed pane's when it is zoomed.
    fn boxes(&self, ti: usize) -> BTreeMap<PaneId, Rect> {
        let t = &self.tabs[ti];
        match t.zoom {
            Some(z) => BTreeMap::from([(z, layout::area(self.ui_cols, self.ui_rows))]),
            None => layout::tab_boxes(&t.root, self.ui_cols, self.ui_rows),
        }
    }

    fn relayout(&mut self) {
        // Zoom ends when the focus moves off the zoomed pane (a movement
        // key, a split, a close) or it is alone, as tmux unzooms.
        for t in &mut self.tabs {
            if t.zoom.is_some_and(|z| z != t.active || matches!(t.root, Node::Leaf(_))) {
                t.zoom = None;
            }
        }
        for ti in 0..self.tabs.len() {
            for (id, r) in self.rects(ti) {
                let (w, h) = size(r);
                if let Some(p) = self.panes.get_mut(&id)
                    && (p.cols, p.rows) != (w, h)
                {
                    p.cache = None;
                    p.cols = w;
                    p.rows = h;
                    let (cw, ch) = (self.facts.cell_w, self.facts.cell_h);
                    let _ = p.term.resize(w, h, if cw > 0 { cw } else { 8 }, if ch > 0 { ch } else { 16 });
                    p.keep_view();
                    pty::resize(p.master.as_raw_fd(), w, h);
                    if cw > 0 && ch > 0 {
                        p.seen.borrow_mut().size = Some((w, h, cw, ch));
                    }
                }
            }
        }
    }

    // ---- input from the client's terminal ----

    fn input_events(&mut self, evs: Vec<Ev>) {
        // "Attach to one pane" sends everything to that pane; only C-a d
        // and C-a C-a are bound there.
        let only = self.from.and_then(|id| self.ui.iter().find(|c| c.sub.id == id)).and_then(|c| c.pane);
        for e in evs {
            if self.prefix {
                self.prefix = false;
                if only.is_some() {
                    match &e {
                        Ev::Key(k) if k.is('d', Mods::empty()) => self.detach_from(),
                        Ev::Key(k) if k.is('a', Mods::CTRL) => self.type_key(only, k),
                        _ => self.unhandled += 1,
                    }
                } else {
                    self.binding(&e);
                }
                continue;
            }
            if let Ev::Key(k) = &e {
                if k.is('a', Mods::CTRL) {
                    self.prefix = true;
                    self.repeat = None;
                    continue;
                }
                if only.is_none() && (self.repeated(k) || self.root_binding(k)) {
                    continue;
                }
            }
            self.repeat = None;
            if let Ev::Mouse(m) = e {
                if only.is_none() {
                    self.mouse(m);
                }
                continue;
            }
            if let Ev::Focus(on) = e {
                self.term_focus = on;
                if on {
                    self.mark_seen();
                }
                if let Some(p) = only.or(self.focus()).and_then(|id| self.panes.get(&id))
                    && p.term.mode(Mode::FOCUS_EVENTS).unwrap_or(false)
                {
                    p.input.send(if on { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() });
                }
                continue;
            }
            let Some(p) = only.or(self.focus()).and_then(|id| self.panes.get_mut(&id)) else {
                self.unhandled += 1;
                continue;
            };
            if p.copy.is_some() {
                // Copy mode takes every key; nothing reaches the program.
                if let Ev::Key(k) = &e {
                    let mut top = p.top() as i64;
                    let was = top;
                    let Some(c) = p.copy.as_mut() else { continue };
                    match c.key(&p.term, k, &mut top, p.rows as u32) {
                        Outcome::Stay => {
                            if top != was {
                                p.show(Some(top));
                            }
                            p.follow_copy();
                        }
                        Outcome::Leave => p.copy = None,
                        Outcome::Copied(text) => {
                            p.copy = None;
                            self.clip = Some(text.clone());
                            self.buffer = text;
                        }
                    }
                    if p.copy.is_none() {
                        p.show(None);
                    }
                    p.cache = None;
                }
                continue;
            }
            // Scrolled back: typing goes to the program and the view goes
            // back to live, as in a terminal.
            if p.hold.is_some() && matches!(e, Ev::Key(_) | Ev::Paste(_)) {
                p.show(None);
            }
            if !p.exit.is_empty() {
                continue; // an ended pane takes no input
            }
            // ADR-003: typing from the owner's own client may go anywhere.
            match e {
                Ev::Key(k) => p.input.send(input::encode_for(&p.term, &k)),
                Ev::Paste(text) => {
                    let bracketed = p.term.mode(Mode::BRACKETED_PASTE).unwrap_or(false);
                    p.input.send(paste(&text, bracketed));
                }
                _ => self.unhandled += 1,
            }
        }
    }

    /// A key as the program in `pane` (or the focused one) expects it.
    fn type_key(&mut self, pane: Option<PaneId>, k: &KeyEv) {
        if let Some(p) = pane.or(self.focus()).and_then(|id| self.panes.get(&id)).filter(|p| p.exit.is_empty()) {
            p.input.send(input::encode_for(&p.term, k));
        }
    }

    fn detach_from(&mut self) {
        if let Some(id) = self.from {
            self.client_gone(id);
        }
    }

    /// Keys bound without the prefix: C-h/j/k/l move between panes, M-1..9
    /// pick a tab, C-PageUp/C-PageDown the previous and next tab.
    fn log_key(&mut self, prefix: &str, k: &KeyEv) {
        let key = if k.text.is_empty() && k.cp != '\0' { k.cp.to_string() } else if k.text.is_empty() { format!("{:?}", k.key) } else { k.text.clone() };
        let e = serde_json::json!({"op": "key", "prefix": prefix, "key": key, "mods": format!("{:?}", k.mods), "from": format!("client {}", self.from.unwrap_or(0))});
        self.log(e);
    }

    fn root_binding(&mut self, k: &KeyEv) -> bool {
        let bound = self.root_binding_do(k);
        if bound {
            self.log_key("", k);
        }
        bound
    }

    fn root_binding_do(&mut self, k: &KeyEv) -> bool {
        let dir = match k.cp {
            'h' => Some(b'L'),
            'j' => Some(b'D'),
            'k' => Some(b'U'),
            'l' => Some(b'R'),
            '\\' => Some(b'P'),
            _ => None,
        };
        if k.mods == Mods::CTRL
            && let Some(d) = dir
            && let Some(f) = self.focus()
        {
            // Vim or Neovim anywhere in the focused pane's foreground job
            // gets the key itself, as with vim-tmux-navigator; it moves
            // between its own splits and calls `ph move` at its edge.
            if self.panes.get(&f).is_some_and(|p| self.fg_job(p).iter().any(|(_, n)| is_vim(n))) {
                return false;
            }
            let to = if d == b'P' { self.last.filter(|l| *l != f && self.tab_of(*l) == Some(self.cur)) } else { self.neighbour(f, d) };
            if let Some(id) = to {
                self.focus_pane(id);
            }
            return true;
        }
        if k.mods == Mods::ALT && ('1'..='9').contains(&k.cp) {
            self.switch_tab(k.cp as i64 - '0' as i64, 0);
            return true;
        }
        if k.mods == Mods::CTRL && (k.key == Key::PageUp || k.key == Key::PageDown) {
            self.switch_tab(0, if k.key == Key::PageUp { -1 } else { 1 });
            return true;
        }
        false
    }

    /// After C-a and a resize key, more resize keys within a moment resize
    /// again without the prefix, as tmux's `bind -r`.
    fn repeated(&mut self, k: &KeyEv) -> bool {
        if self.repeat.is_some_and(|t| Instant::now() < t) && resize_dir(k).is_some() {
            self.binding(&Ev::Key(k.clone()));
            return true;
        }
        false
    }

    /// The pane next to the focused one in direction L, R, U or D: the one
    /// whose box touches that side and overlaps it most.
    fn neighbour(&self, from: PaneId, d: u8) -> Option<PaneId> {
        let t = self.tabs.get(self.tab_of(from)?)?;
        let boxes = layout::tab_boxes(&t.root, self.ui_cols, self.ui_rows);
        let f = *boxes.get(&from)?;
        let overlap = |a0: i32, a1: i32, b0: i32, b1: i32| (a1.min(b1) - a0.max(b0)).max(0);
        // At the window's edge it wraps to the far side, as tmux does.
        let (x1, y0, y1) = (boxes.values().map(|b| b.x + b.w).max()?, boxes.values().map(|b| b.y).min()?, boxes.values().map(|b| b.y + b.h).max()?);
        let pick = |wrap: bool| {
            boxes
                .iter()
                .filter(|(id, _)| **id != from)
                .filter_map(|(id, b)| {
                    let (touch, ov) = match d {
                        b'L' => (if wrap { b.x + b.w == x1 } else { b.x + b.w == f.x }, overlap(b.y, b.y + b.h, f.y, f.y + f.h)),
                        b'R' => (if wrap { b.x == 0 } else { f.x + f.w == b.x }, overlap(b.y, b.y + b.h, f.y, f.y + f.h)),
                        b'U' => (if wrap { b.y + b.h == y1 } else { b.y + b.h == f.y }, overlap(b.x, b.x + b.w, f.x, f.x + f.w)),
                        _ => (if wrap { b.y == y0 } else { f.y + f.h == b.y }, overlap(b.x, b.x + b.w, f.x, f.x + f.w)),
                    };
                    (touch && ov > 0).then_some((*id, ov))
                })
                .max_by_key(|(id, ov)| (*ov, std::cmp::Reverse(*id)))
                .map(|(id, _)| id)
        };
        pick(false).or_else(|| pick(true))
    }

    /// The folder the focused pane's program is in now (not where it started).
    fn here(&self) -> String {
        self.focus().and_then(|id| self.panes.get(&id)).map(|p| self.fg_info(p).1).unwrap_or_default()
    }

    fn binding(&mut self, e: &Ev) {
        let Ev::Key(k) = e else {
            self.unhandled += 1;
            return;
        };
        self.log_key("C-a", k);
        let f = self.focus();
        let none = Mods::empty();
        let k: &KeyEv = k;
        if let Some(d) = resize_dir(k) {
            if let Some(id) = f
                && let Some(ti) = self.tab_of(id)
            {
                let (want, sign) = match d {
                    b'L' => (Dir::H, -1),
                    b'R' => (Dir::H, 1),
                    b'U' => (Dir::V, -1),
                    _ => (Dir::V, 1),
                };
                let rects = self.rects(ti);
                self.tabs[ti].root.resize(id, want, RESIZE_STEP * sign, &rects);
                self.relayout();
            }
            self.repeat = Some(Instant::now() + REPEAT_TIME);
        } else if k.is('s', none) || k.is('i', none) || k.is('c', none) {
            let (at, dir) = match k.cp {
                's' => (f, Dir::H),
                'i' => (f, Dir::V),
                _ => (None, Dir::H),
            };
            let here = self.here();
            if (k.cp != 'c' && at.is_none()) || self.open(at, dir, "", Vec::new(), &here).is_err() {
                self.unhandled += 1;
            }
        } else if k.is('x', none) && f.is_some() {
            self.close_pane(f.unwrap_or_default());
        } else if k.is('d', none) {
            self.detach_from();
        } else if (k.is('[', none) || (k.key == Key::PageUp && k.mods == none)) && f.is_some() {
            // C-a [ enters copy mode where the view is; C-a PageUp also goes
            // a page up, as tmux's default `copy-mode -u`.
            if let Some(p) = f.and_then(|id| self.panes.get_mut(&id))
                && p.copy.is_none()
            {
                let top = p.top();
                p.copy = Some(Copy::enter(&p.term, top, p.hold.is_some()));
                p.show(Some(top as i64));
                let mut top = top as i64;
                if k.key == Key::PageUp
                    && let Some(c) = p.copy.as_mut()
                {
                    c.key(&p.term, k, &mut top, p.rows as u32);
                    p.show(Some(top));
                }
            }
        } else if k.is('z', none) && f.is_some() {
            // C-a z: the focused pane fills the tab, and again back.
            if let Some(t) = self.tabs.get_mut(self.cur) {
                t.zoom = if t.zoom.is_some() { None } else { Some(t.active) };
            }
            self.relayout();
        } else if k.text == "!" && f.is_some() {
            if self.move_pane(f.unwrap_or_default(), 0, Dir::H).is_err() {
                self.unhandled += 1;
            }
        } else if k.text == "N" {
            if let Some(id) = self.next_needy() {
                self.focus_pane(id);
            }
        } else if k.is('n', none) {
            self.switch_tab(0, 1);
        } else if k.is('p', none) {
            self.switch_tab(0, -1);
        } else if k.is('a', Mods::CTRL) {
            self.type_key(None, k); // C-a C-a: a literal C-a for the program
        } else if k.mods == none && ('1'..='9').contains(&k.cp) {
            self.switch_tab(k.cp as i64 - '0' as i64, 0);
        } else {
            self.unhandled += 1;
        }
    }

    /// A click focuses the pane (or picks the tab) under the pointer; the
    /// wheel goes to the pane under the pointer, not the focused one. A pane
    /// gets mouse events only if its program asked for them.
    fn mouse(&mut self, m: input::MouseEv) {
        let (wheel, motion) = (m.b & 64 != 0, m.b & 32 != 0);
        let click = m.press && !wheel && !motion;
        let left = m.b & 3 == 0 && !wheel;
        // A drag that started on a divider or in a pane follows the
        // pointer wherever it goes until the button comes up.
        if let Some(d) = self.drag {
            if motion && left {
                self.drag_to(d, m);
                return;
            }
            if !m.press {
                self.drag = None;
                self.drag_end(d);
                return;
            }
        }
        if m.y == 0 {
            if click && let Some(i) = self.tab_spans.iter().position(|(a, b)| m.x >= *a && m.x < *b) {
                self.switch_tab(i as i64 + 1, 0);
            }
            return;
        }
        if self.tabs.get(self.cur).is_none() {
            return;
        }
        let boxes = self.boxes(self.cur);
        let Some((&id, &bx)) = boxes.iter().find(|(_, b)| m.x >= b.x && m.x < b.x + b.w && m.y >= b.y && m.y < b.y + b.h) else { return };
        // A press on a border between two panes grabs the divider, as tmux
        // does with the mouse on, whatever the program asked for.
        let (cols, rows) = (self.ui_cols as i32, self.ui_rows as i32);
        if click && left {
            let edge = if m.x == bx.x && bx.x > 0 {
                Some((Dir::H, m.x, m.y))
            } else if m.x == bx.x + bx.w - 1 && m.x + 1 < cols {
                Some((Dir::H, m.x + 1, m.y))
            } else if m.y == bx.y && bx.y > 1 {
                Some((Dir::V, m.y, m.x))
            } else if m.y == bx.y + bx.h - 1 && m.y + 1 < rows - 1 {
                Some((Dir::V, m.y + 1, m.x))
            } else {
                None
            };
            if let Some((dir, at, cross)) = edge {
                let grab = if dir == Dir::H { m.x } else { m.y };
                self.drag = Some(Drag::Border { dir, at, cross, grab });
                return;
            }
        }
        if click && Some(id) != self.focus() {
            self.focus_pane(id);
        }
        let r = layout::inner(bx);
        // A left press in a pane whose program did not ask for the mouse:
        // one starts a selection if it drags, two select a word and three a
        // row, copied at once, as tmux's.
        let tracking = self.panes.get(&id).is_some_and(|p| p.term.mouse_tracking().unwrap_or(false));
        if click && left && !tracking && m.x >= r.x && m.y >= r.y && m.x < r.x + r.w && m.y < r.y + r.h {
            let now = Instant::now();
            let again = self.clicks.0.is_some_and(|t| now.duration_since(t) < CLICK_TIME) && (self.clicks.1, self.clicks.2) == (m.x, m.y);
            let n = if again { (self.clicks.3 % 3) + 1 } else { 1 };
            self.clicks = (Some(now), m.x, m.y, n);
            let Some(p) = self.panes.get_mut(&id) else { return };
            let (x, y) = ((m.x - r.x) as u16, p.top() + (m.y - r.y) as u32);
            if n == 1 {
                self.drag = Some(Drag::Select { pane: id, x, y, on: false });
                return;
            }
            if p.copy.is_none() {
                let top = p.top();
                p.copy = Some(Copy::enter(&p.term, top, p.hold.is_some()));
                p.show(Some(top as i64));
            }
            let Some(c) = p.copy.as_mut() else { return };
            c.select_word(x, y, n == 3, &p.term);
            let text = c.text(&p.term);
            p.cache = None;
            self.clip = Some(text.clone());
            self.buffer = text;
            self.leave = Some((id, now + Duration::from_millis(300)));
            return;
        }
        let Some(p) = self.panes.get_mut(&id) else { return };
        // The wheel over a program that did not ask for the mouse scrolls
        // the pane's history, as tmux's does, five rows a notch.
        if wheel && !p.term.mouse_tracking().unwrap_or(false) && !p.term.alt_screen().unwrap_or(false) {
            let d = if m.b & 1 == 0 { -WHEEL_ROWS } else { WHEEL_ROWS };
            let top = p.top() as i64 + d;
            p.show(Some(top));
            let top = p.top();
            if let Some(c) = p.copy.as_mut() {
                c.clamp_rows(top, top + p.rows as u32 - 1, &p.term);
            }
            return;
        }
        let Some(p) = self.panes.get(&id).filter(|p| p.exit.is_empty()) else { return };
        let t = &p.term;
        if t.mouse_tracking().unwrap_or(false) {
            let any = t.mode(Mode::MOUSE_ANY).unwrap_or(false);
            if motion && !(any || t.mode(Mode::MOUSE_BUTTON).unwrap_or(false)) {
                return;
            }
            let (x, y) = ((m.x - r.x).clamp(0, r.w - 1), (m.y - r.y).clamp(0, r.h - 1));
            p.input.send(mouse_bytes(t.mode(Mode::MOUSE_SGR).unwrap_or(false), m.b, x, y, m.press));
        } else if wheel && t.alt_screen().unwrap_or(false) && t.mode(Mode::ALT_SCROLL).unwrap_or(false) {
            let key = if m.b & 1 == 0 { Key::ArrowUp } else { Key::ArrowDown };
            let k = input::KeyEv { key, mods: Mods::empty(), text: String::new(), cp: '\0' };
            for _ in 0..3 {
                p.input.send(input::encode_for(t, &k));
            }
        }
    }

    /// The pointer moved with the button held.
    fn drag_to(&mut self, d: Drag, m: input::MouseEv) {
        match d {
            Drag::Border { dir, at, cross, grab } => {
                let Some(t) = self.tabs.get_mut(self.cur) else { return };
                let to = at + if dir == Dir::H { m.x } else { m.y } - grab;
                if let Some(now) = t.root.drag(layout::area(self.ui_cols, self.ui_rows), dir, at, cross, to) {
                    self.drag = Some(Drag::Border { dir, at: now, cross, grab: grab + now - at });
                    self.relayout();
                }
            }
            Drag::Select { pane, x, y, on } => {
                let Some(r) = (self.cur < self.tabs.len()).then(|| self.boxes(self.cur)).and_then(|b| b.get(&pane).copied()).map(layout::inner) else { return };
                let Some(p) = self.panes.get_mut(&pane) else { return };
                if !on {
                    // The first move enters copy mode where the view is, as
                    // tmux's drag does, and starts the selection at the press.
                    if p.copy.is_none() {
                        let top = p.top();
                        p.copy = Some(Copy::enter(&p.term, top, p.hold.is_some()));
                        p.show(Some(top as i64));
                    }
                    if let Some(c) = p.copy.as_mut() {
                        c.select_from(x, y, &p.term);
                    }
                    self.drag = Some(Drag::Select { pane, x, y, on: true });
                    self.clicks.0 = None; // a press after a drag is a new first click
                }
                // Past the top or bottom edge the view scrolls a row a move.
                let top = p.top() as i64;
                let dy = if m.y < r.y { -1 } else if m.y >= r.y + r.h { 1 } else { 0 };
                if dy != 0 {
                    p.show(Some(top + dy));
                }
                let top = p.top();
                let row = top + (m.y - r.y).clamp(0, r.h - 1) as u32;
                let col = (m.x - r.x).clamp(0, r.w - 1) as u16;
                if let Some(c) = p.copy.as_mut() {
                    c.move_to(col, row, &p.term);
                }
                p.cache = None;
            }
        }
    }

    /// The button came up: a selection is copied and copy mode stays where
    /// it is, as his `MouseDragEnd1Pane` binding does.
    fn drag_end(&mut self, d: Drag) {
        let Drag::Select { pane, on: true, .. } = d else { return };
        let Some(p) = self.panes.get_mut(&pane) else { return };
        let Some(c) = p.copy.as_mut().filter(|c| c.has_selection()) else { return };
        let text = c.text(&p.term);
        c.clear();
        p.cache = None;
        self.clip = Some(text.clone());
        self.buffer = text;
    }

    // ---- drawing ----

    /// The program in front in a pane (an agent's name if one is anywhere
    /// in the foreground job, else the job leader's, without `.exe`) and the
    /// folder it is in now.
    fn fg_info(&self, p: &Pane) -> (String, String) {
        let pid = if p.pid > 0 { pty::foreground(p.master.as_raw_fd()).unwrap_or(p.pid) } else { 0 };
        let mut name = if pid > 0 { pty::name(pid) } else { String::new() };
        if name.is_empty() {
            name = p.argv.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default();
        }
        if let Some((_, a)) = self.fg_agent(p) {
            name = a.into();
        }
        let name = name.strip_suffix(".exe").unwrap_or(&name).to_string();
        let cwd = (pid > 0).then(|| pty::cwd(pid)).flatten().unwrap_or_else(|| p.cwd.clone());
        (name, cwd)
    }

    /// Every process of the pane's foreground job, with its name.
    fn fg_job(&self, p: &Pane) -> Vec<(i32, String)> {
        let Some(pg) = (p.pid > 0).then(|| pty::foreground(p.master.as_raw_fd())).flatten() else { return Vec::new() };
        pty::group(pg).into_iter().map(|pid| (pid, pty::name(pid))).collect()
    }

    /// A known agent in the pane's foreground job, recognised by its
    /// process name: its pid and which agent it is.
    fn fg_agent(&self, p: &Pane) -> Option<(i32, &'static str)> {
        self.fg_job(p).into_iter().find_map(|(pid, n)| agent_kind(&n).map(|k| (pid, k)))
    }

    /// Tell a pane's terminal the owner's colours and cell size, so it
    /// answers programs that ask (Neovim and Codex shade from the
    /// background colour) with his terminal's values, not the library's.
    fn apply_facts(&mut self, id: PaneId) {
        let f = &self.facts;
        let Some(p) = self.panes.get_mut(&id) else { return };
        if f.is_empty() {
            return;
        }
        let _ = p.term.set_colors(hex(&f.fg), hex(&f.bg), hex(&f.cursor), &palette(&f.palette));
        if f.cell_w > 0 && f.cell_h > 0 {
            let _ = p.term.resize(p.cols, p.rows, f.cell_w, f.cell_h);
            p.seen.borrow_mut().size = Some((p.cols, p.rows, f.cell_w, f.cell_h));
        }
    }

    /// Look at what runs in a pane now: the folder of the program in front
    /// and the agent session in its foreground job, both kept for restore.
    /// Done after output settles and on status changes, never on a timer, so
    /// an idle daemon stays idle.
    fn learn(&mut self, id: PaneId) {
        let Some(p) = self.panes.get(&id) else { return };
        let conf = std::path::Path::new(&self.cfg.state_path).with_file_name("resume.conf");
        let found = if p.exit.is_empty() { Some((self.fg_info(p).1, self.fg_agent(p).and_then(|(pid, k)| agents::find(pid, k, &conf.to_string_lossy())))) } else { None };
        let Some(p) = self.panes.get_mut(&id) else { return };
        p.learn_due = None;
        if let Some((here, agent)) = found {
            p.here = here;
            if agent.is_some() || !p.resuming {
                p.resuming = false;
                p.agent = agent;
            }
            self.save();
        }
    }

    /// The state the owner sees for a pane (ADR-003). Done becomes idle
    /// once seen. With no report, a known agent is "unknown" (never idle)
    /// and anything else, a shell or an editor, is "none": no mark at all.
    fn shown(&self, p: &Pane) -> &'static str {
        match p.state.as_str() {
            "blocked" => "blocked",
            "error" => "error",
            "working" => "working",
            "idle" => "idle",
            "done" if p.unseen => "done",
            "done" => "idle",
            _ if self.fg_agent(p).is_some() => "unknown",
            _ => "none",
        }
    }

    fn client_gone(&mut self, id: u64) {
        if let Some(i) = self.ui.iter().position(|c| c.sub.id == id) {
            self.log(serde_json::json!({"op": "detach", "client": id}));
            self.ui.remove(i).sub.close();
            self.clients = (self.clients - 1).max(0);
        }
    }

    /// Draw for every attached client what changed since its last frame.
    /// A client still busy with earlier frames is skipped and gets one
    /// fresh frame when it catches up.
    fn render(&mut self) {
        let bell = std::mem::take(&mut self.bell);
        // Copied text goes to the clipboard of the machine the owner sits
        // at, through his terminal (OSC 52), which also works over ssh where
        // pbcopy would fill the far machine's. Ghostty allows these writes
        // by default (clipboard-write = allow).
        let clip = self.clip.take().map(|t| {
            use base64::Engine;
            format!("\x1b]52;c;{}\x1b\\", base64::engine::general_purpose::STANDARD.encode(t))
        });
        if !self.dirty || self.ui.is_empty() {
            return;
        }
        if self.tabs.is_empty() {
            // The last pane closed: like tmux, the clients leave.
            let ids: Vec<u64> = self.ui.iter().filter(|c| c.pane.is_none()).map(|c| c.sub.id).collect();
            for id in ids {
                self.client_gone(id);
            }
        }
        self.dirty = false;
        let ready: Vec<usize> = (0..self.ui.len()).filter(|&i| self.ui[i].pane.is_none()).collect();
        if ready.iter().any(|&i| self.ui[i].sub.queued() > CLIENT_BEHIND) {
            self.dirty = true;
        }
        let ready: Vec<usize> = ready.into_iter().filter(|&i| self.ui[i].sub.queued() <= CLIENT_BEHIND).collect();
        if ready.is_empty() {
            return;
        }
        if let Some(t) = self.tabs.get(self.cur) {
            let mut ids = Vec::new();
            t.root.leaves(&mut ids);
            for id in ids {
                if let Some(p) = self.panes.get_mut(&id)
                    && p.cache.is_none()
                {
                    p.cache = Some(draw::read_pane(&p.term));
                }
            }
        }
        let mut frames: [Option<(Grid, Cursor)>; 2] = [None, None];
        let mut dropped = Vec::new();
        for i in ready {
            let ascii = self.ui[i].ascii;
            if frames[ascii as usize].is_none() {
                frames[ascii as usize] = Some(self.compose(ascii));
            }
            let Some((g, c)) = &frames[ascii as usize] else { continue };
            let title = format!("ph · {}", self.tab_title);
            let cl = &mut self.ui[i];
            let mut bytes = draw::diff(&cl.prev, g, cl.cursor.as_ref(), c);
            // The window title names the tab in front; ST, not BEL, ends it.
            if cl.title != title {
                bytes.extend_from_slice(format!("\x1b]2;{title}\x1b\\").as_bytes());
                cl.title = title;
            }
            if bell {
                bytes.push(7);
            }
            if let Some(c) = &clip {
                bytes.extend_from_slice(c.as_bytes());
            }
            if bytes.is_empty() {
                continue;
            }
            if !cl.sub.push(&frame(b'O', &bytes)) {
                dropped.push(cl.sub.id);
            }
            cl.prev = g.clone();
            cl.cursor = Some(Cursor { ..*c });
        }
        self.drop_subs(dropped);
    }

    fn compose(&mut self, ascii: bool) -> (Grid, Cursor) {
        let (cols, rows) = (self.ui_cols, self.ui_rows);
        let mut g = draw::grid(cols, rows);
        let mut tabs = Vec::new();
        let mut counts = [("blocked", 0), ("error", 0), ("done", 0)];
        for (ti, t) in self.tabs.iter().enumerate() {
            let mut ids = Vec::new();
            t.root.leaves(&mut ids);
            let marks: Vec<&'static str> = ids.iter().filter_map(|id| self.panes.get(id)).map(|p| self.shown(p)).collect();
            for m in &marks {
                if let Some(c) = counts.iter_mut().find(|c| c.0 == *m) {
                    c.1 += 1;
                }
            }
            let name = if t.name.is_empty() { self.panes.get(&t.active).map(|p| folder_name(&self.fg_info(p).1)).unwrap_or_default() } else { t.name.clone() };
            tabs.push(draw::TabView { name, marks, active: ti == self.cur, zoom: t.zoom.is_some() });
        }
        self.tab_title = tabs.iter().find(|t| t.active).map(|t| t.name.clone()).unwrap_or_default();
        self.tab_spans = draw::tab_bar(&mut g, &tabs, ascii);
        let mut cursor = Cursor { x: 0, y: 0, visible: false, shape: 0 };
        let mut hints: &[(&str, &str)] = &draw::HINTS;
        let mut prompt: Option<(String, String)> = None;
        if let Some(t) = self.tabs.get(self.cur) {
            for (id, bx) in self.boxes(self.cur) {
                let Some(p) = self.panes.get(&id) else { continue };
                let r = layout::inner(bx);
                if let Some(c) = &p.cache {
                    draw::blit(&mut g, c, r);
                }
                let focused = id == t.active;
                if let Some(c) = &p.copy {
                    let top = p.top();
                    for (dy, a, b) in c.matches(&p.term, top, r.h as u32) {
                        draw::paint(&mut g, r, dy as i32, a as i32, b as i32, draw::MATCH);
                    }
                    if let Some((s, e)) = c.selection(p.cols) {
                        for y in s.1.max(top)..=e.1.min(top + r.h as u32 - 1) {
                            let (a, b) = (if y == s.1 { s.0 } else { 0 }, if y == e.1 { e.0 } else { p.cols - 1 });
                            draw::paint(&mut g, r, (y - top) as i32, a as i32, b as i32, draw::MODE);
                        }
                    }
                    if focused && let Some((d, q)) = &c.prompt {
                        prompt = Some((d.to_string(), format!("{q}_")));
                    }
                }
                let (prog, cwd) = self.fg_info(p);
                let folder = folder_name(&cwd);
                let state = self.shown(p);
                let msg = if state == "blocked" && !p.kind.is_empty() {
                    if p.msg.is_empty() { p.kind.clone() } else { format!("{}: {}", p.kind, p.msg) }
                } else {
                    p.msg.clone()
                };
                let mode = match (p.copy.is_some(), p.back()) {
                    (true, Some((0, _)) | None) => "COPY".to_string(),
                    (true, Some((n, of))) => format!("COPY · {n}/{of} back"),
                    (false, Some((n, of))) => format!("{n}/{of} lines back · not live"),
                    (false, None) => String::new(),
                };
                if focused {
                    hints = if p.copy.is_some() { &draw::COPY_HINTS } else if p.hold.is_some() { &draw::SCROLL_HINTS } else { &draw::HINTS };
                }
                draw::pane_box(&mut g, &draw::PaneView { bx, focused, state, prog, folder, msg, mode }, ascii);
                if focused {
                    let (cx, cy) = (p.term.cursor_x().unwrap_or(0) as i32, p.term.cursor_y().unwrap_or(0) as i32);
                    // Scrolled back, the program's cursor is somewhere below the view.
                    let vis = p.exit.is_empty() && p.copy.is_none() && p.hold.is_none() && p.term.cursor_visible().unwrap_or(true);
                    cursor = Cursor { x: r.x + cx.min(r.w - 1), y: r.y + cy.min(r.h - 1), visible: vis, shape: p.shape };
                    // In copy mode the cursor is copy mode's, a steady block.
                    if let Some(c) = &p.copy {
                        let dy = c.y() as i32 - p.top() as i32;
                        cursor = Cursor { x: r.x + (c.x() as i32).min(r.w - 1), y: r.y + dy.clamp(0, r.h - 1), visible: true, shape: 2 };
                    }
                }
            }
        }
        // Typing a search: the status line is its prompt.
        let typing;
        if let Some((d, q)) = &prompt {
            typing = [(d.as_str(), q.as_str())];
            hints = &typing;
        }
        draw::status_line(&mut g, &counts, self.prefix, hints, ascii);
        (g, cursor)
    }

    // ---- snapshot ----

    fn snapshot(&self, check_redraw: bool) -> serde_json::Value {
        use serde_json::json;
        let rank_old = |m: &str| match m {
            "working" => 1,
            "done" => 2,
            "error" => 3,
            "blocked" => 4,
            _ => 0,
        };
        let mut tabs = Vec::new();
        let mut focus = String::new();
        for (ti, t) in self.tabs.iter().enumerate() {
            let rs = self.rects(ti);
            let mut ids = Vec::new();
            t.root.leaves(&mut ids);
            let mut mark = "";
            let mut roll = "none";
            let mut panes = Vec::new();
            for id in ids {
                let Some(p) = self.panes.get(&id) else { continue };
                let r = rs.get(&id).copied().unwrap_or_default();
                if ti == self.cur && id == t.active {
                    focus = p.name.clone();
                }
                let m = if p.state == "blocked" {
                    "blocked"
                } else if p.unseen {
                    p.state.as_str()
                } else if p.state == "working" {
                    "working"
                } else {
                    ""
                };
                if rank_old(m) > rank_old(mark) {
                    mark = m;
                }
                let shown = self.shown(p);
                if draw::rank(shown) > draw::rank(roll) {
                    roll = shown;
                }
                let (prog, cwd) = self.fg_info(p);
                let title = String::from_utf8_lossy(p.term.title().unwrap_or(b"")).into_owned();
                let mut v = json!({
                    "name": p.name, "x": r.x, "y": r.y, "w": r.w, "h": r.h,
                    "term_w": p.term.cols().unwrap_or(0), "term_h": p.term.rows().unwrap_or(0),
                    "title": title, "state": p.state, "kind": p.kind, "unseen": p.unseen,
                    "text": screen::screen_text(&p.term),
                    "cursor": format!("{},{}", p.term.cursor_x().unwrap_or(0), p.term.cursor_y().unwrap_or(0)),
                    "argv": p.argv, "pid": p.pid, "exit": p.exit, "mode": if p.copy.is_some() { "copy" } else { "" },
                    "scroll": p.back().map(|(n, of)| format!("{n}/{of}")).unwrap_or_default(),
                    "shown": shown, "prog": prog, "cwd": cwd, "msg": p.msg,
                    "session": p.agent.as_ref().map(|a| a.id.clone()).unwrap_or_default(),
                });
                if check_redraw {
                    v["redraw"] = json!(screen::redraw_check(&p.term));
                }
                panes.push(v);
            }
            let name = if t.name.is_empty() { self.panes.get(&t.active).map(|p| folder_name(&self.fg_info(p).1)).unwrap_or_default() } else { t.name.clone() };
            let zoom = t.zoom.and_then(|z| self.panes.get(&z)).map(|p| p.name.clone()).unwrap_or_default();
            tabs.push(json!({"active": ti == self.cur, "mark": mark, "shown": roll, "name": name, "panes": panes, "zoom": zoom}));
        }
        let mut s = json!({
            "cols": self.ui_cols, "rows": self.ui_rows, "focus": focus, "clients": self.clients,
            "subs": self.subs.len(), "drops": self.drops, "unhandled": self.unhandled, "tabs": tabs,
            "looking": self.clients > 0 && self.term_focus,
        });
        if !self.save_err.is_empty() {
            s["save_error"] = json!(self.save_err);
        }
        s
    }

    // ---- save and restore ----

    fn saved(&self) -> Saved {
        Saved {
            tabs: self.tabs.clone(),
            cur: self.cur,
            next_id: self.next_id,
            cols: self.ui_cols,
            rows: self.ui_rows,
            facts: self.facts.clone(),
            panes: self
                .panes
                .values()
                .map(|p| (p.id, SavedPane { name: p.name.clone(), argv: p.argv.clone(), cwd: if p.here.is_empty() { p.cwd.clone() } else { p.here.clone() }, pid: p.pid, start: p.start, agent: p.agent.clone() }))
                .collect(),
        }
    }

    /// Write the state file atomically if anything changed. A failure is said
    /// on stderr once and shown in the snapshot until a save works again.
    fn save(&mut self) {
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
        for p in s.panes.values() {
            if p.pid > 0 && p.start != 0 && pty::start_time(p.pid) == Some(p.start) {
                pty::kill_group(p.pid, libc::SIGKILL);
                // SAFETY: kill(2) of one pid, in case it left its group.
                unsafe { libc::kill(p.pid, libc::SIGKILL) };
            }
        }
    }

    pub fn restore(&mut self, mut h: Option<Handover>) {
        let s: Saved = match h.as_mut() {
            Some(h) => std::mem::take(&mut h.saved),
            None => {
                let b = match std::fs::read(&self.cfg.state_path) {
                    Ok(b) => b,
                    Err(e) => {
                        eprintln!("ph: nothing to restore: {e}");
                        return;
                    }
                };
                match serde_json::from_slice(&b) {
                    Ok(s) => s,
                    Err(e) => {
                        eprintln!("ph: state file unreadable, starting empty: {e}");
                        return;
                    }
                }
            }
        };
        self.next_id = s.next_id.max(s.panes.keys().max().map_or(1, |m| m + 1));
        self.facts = s.facts.clone();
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
            self.tabs.push(Tab { root: t.root, active, name: t.name, zoom: t.zoom });
        }
        self.cur = s.cur.min(self.tabs.len().saturating_sub(1));
        for ti in 0..self.tabs.len() {
            let mut ids = Vec::new();
            self.tabs[ti].root.leaves(&mut ids);
            let rs = self.rects(ti);
            for id in ids {
                let sp = s.panes[&id].clone();
                let r = rs.get(&id).copied().unwrap_or_default();
                // Hot reload: the program kept running; take its pty and
                // put back its screen, history and status.
                if let Some(hp) = h.as_mut().and_then(|h| h.panes.remove(&id)) {
                    use std::os::fd::FromRawFd;
                    // SAFETY: the old build cleared CLOEXEC on this pty master
                    // and nothing else in this process owns it.
                    let fd = unsafe { OwnedFd::from_raw_fd(hp.fd) };
                    if let Err(e) = self.start_pane(id, sp.name.clone(), sp.argv.clone(), sp.argv.clone(), sp.cwd.clone(), size(r), Some((fd, hp.pid, hp.start))) {
                        eprintln!("ph: cannot adopt pane {}: {e}", sp.name);
                        pty::kill_group(hp.pid, libc::SIGKILL);
                        continue;
                    }
                    let Some(p) = self.panes.get_mut(&id) else { continue };
                    p.term.vt_write(&hp.screen);
                    let _ = std::mem::take(&mut p.seen.borrow_mut().status);
                    (p.state, p.kind, p.msg, p.unseen, p.here, p.agent) = (hp.state, hp.kind, hp.msg, hp.unseen, sp.cwd.clone(), sp.agent.clone());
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
                let resumed = resume_argv(&sp.argv);
                let (argv, run, typed) = if resumed != sp.argv {
                    (sp.argv.clone(), resumed, None)
                } else {
                    let shell = if is_shell(&sp.argv) || sp.argv == self.cfg.default_argv { sp.argv.clone() } else { self.cfg.default_argv.clone() };
                    (shell.clone(), shell, sp.agent.as_ref().map(|a| a.resume.clone()).filter(|c| !c.is_empty()))
                };
                if let Err(e) = self.start_pane(id, sp.name.clone(), argv, run, cwd, size(r), None) {
                    eprintln!("ph: cannot restart pane {}: {e}", sp.name);
                    continue;
                }
                let Some(p) = self.panes.get_mut(&id) else { continue };
                if gone {
                    p.term.vt_write(format!("\x1b[33mph: {} no longer exists, so this pane opened in your home folder.\x1b[0m\r\n", sp.cwd).as_bytes());
                }
                if let Some(t) = typed {
                    p.agent = sp.agent.clone();
                    p.resuming = true;
                    p.input.send(format!("{t}\r").into_bytes());
                }
            }
        }
        // Panes that failed to start leave the layout.
        let gone: Vec<PaneId> = used.into_iter().filter(|i| !self.panes.contains_key(i)).collect();
        for id in gone {
            self.remove_from_layout(id);
        }
        self.relayout();
        self.save();
    }
}

// ---- hot reload spike ----

/// The handover format between two builds. Raise it whenever a field below,
/// or anything in Saved, changes meaning; a build that reads another number
/// falls back to a restart.
pub const HANDOVER: u32 = 1;

#[derive(Serialize, Deserialize, Default)]
pub struct Handover {
    v: u32,
    saved: Saved,
    panes: BTreeMap<PaneId, HPane>,
}

#[derive(Serialize, Deserialize)]
struct HPane {
    fd: i32,
    pid: i32,
    start: u64,
    state: String,
    kind: String,
    msg: String,
    unseen: bool,
    /// Bytes that rebuild the screen and its history in a fresh terminal.
    #[serde(with = "proto::b64")]
    screen: Vec<u8>,
}

/// Read a handover file. None, with the reason on stderr, means fall back
/// to a restart.
pub fn read_handover(path: &str) -> Option<Handover> {
    let b = std::fs::read(path).map_err(|e| eprintln!("ph: handover {path}: {e}")).ok()?;
    let _ = std::fs::remove_file(path);
    let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
    if v["v"].as_u64() != Some(HANDOVER as u64) {
        eprintln!("ph: handover format {} is not ours ({HANDOVER}); restarting the panes instead", v["v"]);
        return None;
    }
    serde_json::from_value(v).map_err(|e| eprintln!("ph: handover unreadable, restarting the panes instead: {e}")).ok()
}

/// `ph handover-check FILE`: can this build read that handover? The old
/// build asks before it stops anything.
pub fn check_handover(path: &str) -> i32 {
    let b = std::fs::read(path).unwrap_or_default();
    match serde_json::from_slice::<serde_json::Value>(&b) {
        Ok(v) if v["v"].as_u64() == Some(HANDOVER as u64) && serde_json::from_value::<Handover>(v.clone()).is_ok() => 0,
        _ => 1,
    }
}

/// Screen and history as bytes for a fresh terminal. The library's VT
/// formatter without a selection already writes the scrollback above the
/// screen, so the redraw a reattaching client gets carries both.
fn handover_screen(t: &Terminal) -> Vec<u8> {
    screen::redraw(t)
}

impl Core {
    fn handover(&self, screens: bool) -> Handover {
        let panes = self
            .panes
            .values()
            .filter(|p| p.exit.is_empty() && p.pid > 0)
            .map(|p| {
                let screen = if screens { handover_screen(&p.term) } else { Vec::new() };
                (p.id, HPane { fd: p.master.as_raw_fd(), pid: p.pid, start: p.start, state: p.state.clone(), kind: p.kind.clone(), msg: p.msg.clone(), unseen: p.unseen, screen })
            })
            .collect();
        Handover { v: HANDOVER, saved: self.saved(), panes }
    }

    /// Replace this process with `exe`, keeping every pane's program and
    /// pty. Returns only if it could not, with the reason.
    fn reload(&mut self, rx: &Receiver<Msg>, exe: &str) -> String {
        let t0 = Instant::now();
        let file = format!("{}.handover", self.cfg.state_path);
        let write = |h: &Handover| serde_json::to_vec(h).map_err(|e| e.to_string()).and_then(|b| std::fs::write(&file, b).map_err(|e| e.to_string()));
        // Ask the new build whether it reads our format before stopping anything.
        if let Err(e) = write(&self.handover(false)) {
            return e;
        }
        match std::process::Command::new(exe).args(["handover-check", &file]).stdin(std::process::Stdio::null()).status() {
            Ok(s) if s.success() => {}
            Ok(s) => return format!("the new build cannot read the handover ({s})"),
            Err(e) => return format!("cannot run {exe}: {e}"),
        }
        // Tell attached clients to stop reading typing and reconnect. Each
        // acks on its connection, so every key it sent before is handled here.
        let note = frame(b'J', br#"{"reload":true}"#);
        for c in &self.ui {
            c.sub.push(&note);
        }
        let mut acks = 0;
        let mut out: BTreeMap<PaneId, (Vec<u8>, i32)> = BTreeMap::new();
        let take = |core: &mut Core, acks: &mut usize, out: &mut BTreeMap<PaneId, (Vec<u8>, i32)>| {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::PtyOut(id, b) => {
                        let e = out.entry(id).or_default();
                        e.0.extend_from_slice(&b);
                        e.1 += 1;
                    }
                    Msg::ClientIn(..) => {
                        core.flush_output(out);
                        core.handle(m);
                    }
                    Msg::ClientReq(r) if r.op == "reload-ack" => *acks += 1,
                    _ => {} // requests get no reply: their connections close on exec
                }
            }
            core.flush_output(out);
        };
        let until = Instant::now() + Duration::from_millis(300);
        while acks < self.ui.len() && Instant::now() < until {
            take(self, &mut acks, &mut out);
            std::thread::sleep(Duration::from_millis(1));
        }
        // Stop the readers, and feed what they had already read.
        let stop = stop_pipe().1;
        // SAFETY: one byte to our own pipe.
        unsafe { libc::write(stop, b"x".as_ptr().cast(), 1) };
        let until = Instant::now() + Duration::from_secs(1);
        while READERS.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            take(self, &mut acks, &mut out);
            std::thread::sleep(Duration::from_millis(1));
        }
        take(self, &mut acks, &mut out);
        // Typing already queued for programs reaches them first.
        let until = Instant::now() + Duration::from_millis(200);
        while Instant::now() < until && self.panes.values().any(|p| p.input.pending.load(Ordering::SeqCst) > 0) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let h = self.handover(true);
        if let Err(e) = write(&h) {
            return e;
        }
        for p in self.panes.values() {
            // SAFETY: plain fcntl on an fd we own; the new build takes it over.
            unsafe { libc::fcntl(p.master.as_raw_fd(), libc::F_SETFD, 0) };
        }
        eprintln!("ph: handing over to {exe} after {} ms", t0.elapsed().as_millis());
        let mut args = vec!["daemon".to_string(), self.cfg.sock_path.clone(), self.cfg.state_path.clone()];
        if !self.cfg.log_path.is_empty() {
            args.push(self.cfg.log_path.clone());
        }
        args.push("restore".into());
        use std::os::unix::process::CommandExt;
        let e = std::process::Command::new(exe).args(&args).env("PH_HANDOVER", &file).exec();
        // The readers are stopped: there is no going on from here.
        eprintln!("ph: exec {exe} failed: {e}; stopping");
        std::process::exit(1);
    }
}

/// Which agent a process is, by its name: Claude Code's binary is
/// `claude` (`claude.exe` in some releases), Codex's is `codex`.
fn agent_kind(name: &str) -> Option<&'static str> {
    match name.strip_suffix(".exe").unwrap_or(name) {
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        _ => None,
    }
}

/// `rrggbb` as a colour.
fn hex(s: &str) -> Option<(u8, u8, u8)> {
    let v = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some(((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// The 256-colour palette: the owner's first 16 where his terminal gave
/// them, xterm's otherwise, then xterm's 6x6x6 cube and grey ramp.
fn palette(first: &[String]) -> [(u8, u8, u8); 256] {
    const XTERM: [(u8, u8, u8); 16] = [
        (0, 0, 0), (205, 0, 0), (0, 205, 0), (205, 205, 0), (0, 0, 238), (205, 0, 205), (0, 205, 205), (229, 229, 229),
        (127, 127, 127), (255, 0, 0), (0, 255, 0), (255, 255, 0), (92, 92, 255), (255, 0, 255), (0, 255, 255), (255, 255, 255),
    ];
    let mut p = [(0, 0, 0); 256];
    let level = |v: usize| if v == 0 { 0 } else { (55 + v * 40) as u8 };
    for (i, c) in p.iter_mut().enumerate() {
        *c = match i {
            0..16 => first.get(i).and_then(|h| hex(h)).unwrap_or(XTERM[i]),
            16..232 => (level((i - 16) / 36), level((i - 16) / 6 % 6), level((i - 16) % 6)),
            _ => {
                let g = (8 + (i - 232) * 10) as u8;
                (g, g, g)
            }
        };
    }
    p
}

/// Vim or Neovim, by process name.
fn is_vim(name: &str) -> bool {
    matches!(name, "vi" | "vim" | "nvim" | "view" | "vimdiff" | "nvimdiff" | "gvim")
}

/// A tab's name: the last part of its focused pane's folder, `~` for home.
fn folder_name(cwd: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if cwd == home { "~".to_string() } else { cwd.rsplit('/').find(|s| !s.is_empty()).unwrap_or("/").to_string() }
}

fn size(r: Rect) -> (u16, u16) {
    (r.w.clamp(1, 1000) as u16, r.h.clamp(1, 1000) as u16)
}

/// A shell, by its program's name: it comes back as itself after a restart.
fn is_shell(argv: &[String]) -> bool {
    let n = argv.first().map(|a| a.rsplit('/').next().unwrap_or(a)).unwrap_or("");
    matches!(n.trim_start_matches('-'), "sh" | "bash" | "zsh" | "fish" | "dash" | "ksh" | "tcsh" | "csh" | "nu")
}

/// An agent started with --session-id X comes back with --resume X.
fn resume_argv(argv: &[String]) -> Vec<String> {
    argv.iter().map(|a| if a == "--session-id" { "--resume".to_string() } else { a.clone() }).collect()
}

/// Cells a resize key moves a divider, and how long it repeats.
const RESIZE_STEP: i32 = 5;
/// How long after a pane's output we look at its processes again.
const LEARN_AFTER: Duration = Duration::from_secs(1);
const REPEAT_TIME: Duration = Duration::from_millis(600);
/// Two clicks closer than this, on the same cell, are a double click.
const CLICK_TIME: Duration = Duration::from_millis(400);
/// Rows one notch of the wheel scrolls a pane's history, as in tmux.
const WHEEL_ROWS: i64 = 5;

/// A resize key after the prefix: arrows or h/j/k/l, as L R U D.
fn resize_dir(k: &KeyEv) -> Option<u8> {
    if !k.mods.is_empty() {
        return None;
    }
    match (k.key, k.cp) {
        (Key::ArrowLeft, _) | (_, 'h') => Some(b'L'),
        (Key::ArrowRight, _) | (_, 'l') => Some(b'R'),
        (Key::ArrowUp, _) | (_, 'k') => Some(b'U'),
        (Key::ArrowDown, _) | (_, 'j') => Some(b'D'),
        _ => None,
    }
}

/// A mouse event for a program: SGR if it asked for it, else the old X10
/// form (which cannot carry a cell past 223).
fn mouse_bytes(sgr: bool, b: u32, x: i32, y: i32, press: bool) -> Vec<u8> {
    if sgr {
        return format!("\x1b[<{};{};{}{}", b, x + 1, y + 1, if press { 'M' } else { 'm' }).into_bytes();
    }
    let b = if press { b } else { (b & !3) | 3 };
    let c = |v: i32| (32 + v + 1).clamp(33, 255) as u8;
    vec![0x1b, b'[', b'M', (32 + b).min(255) as u8, c(x), c(y)]
}

/// The last cursor shape (DECSCUSR, `CSI n SP q`) a program asked for in
/// this output. The emulator keeps no shape we can read, so we watch for it.
fn cursor_shape(b: &[u8]) -> Option<u8> {
    let mut found = None;
    let mut i = 0;
    while let Some(at) = b[i..].windows(2).position(|w| w == b"\x1b[") {
        let start = i + at + 2;
        let mut j = start;
        while j < b.len() && b[j].is_ascii_digit() && j - start < 2 {
            j += 1;
        }
        if b.get(j) == Some(&b' ') && b.get(j + 1) == Some(&b'q') {
            found = Some(std::str::from_utf8(&b[start..j]).ok().and_then(|n| n.parse().ok()).unwrap_or(0));
        }
        i = start;
    }
    found
}

fn paste(text: &[u8], bracketed: bool) -> Vec<u8> {
    vt::paste(text, bracketed)
}
