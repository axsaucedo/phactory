// One pane: its program and the threads around it, its terminal's callbacks,
// the view into its history, and what runs in it (program, folder, agent).
// Not here: where a pane is on screen, its focus and its closing (core.rs).
use super::temp::Temp;
use super::{Core, Msg};
use crate::agents::{self, Session};
use crate::copy::Copy;
use crate::draw::{self, Drawn};
use crate::layout::PaneId;
use crate::proc;
use crate::pty;
use crate::vt::{self, Coordinate, Point, StatusKind, StatusState, Terminal};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::os::fd::{AsRawFd, OwnedFd};
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Most input bytes queued for one pane whose program does not read them.
const MAX_PENDING_INPUT: usize = 4 << 20;
/// Chunks of pty output in flight from one pane's reader to the core.
const PTY_CREDIT: i32 = 4;
/// Longest a new pane's input waits for its program's first output.
const READY_WAIT: Duration = Duration::from_millis(500);
/// How long after a pane's output we look at its processes again.
pub(super) const LEARN_AFTER: Duration = Duration::from_secs(1);

/// Most a program may put on the owner's clipboard at once.
const MAX_CLIP: usize = 1 << 20;
/// Longest a program may hold its screen (synchronised output), as in tmux:
/// one that never lets go must not freeze its pane.
const HOLD_MAX: Duration = Duration::from_secs(1);

/// What a terminal's callbacks saw during one vt_write.
#[derive(Default)]
pub(super) struct Seen {
    /// Status reports and shell prompt marks (None), in the order they came:
    /// a prompt then an agent's first report must end as the report.
    pub(super) status: Vec<Option<(String, String, String)>>,
    /// Columns, rows and the cell size in pixels, for size queries; None
    /// until a client has said how big its cells are.
    pub(super) size: Option<(u16, u16, u32, u32)>,
    /// The program rang the bell.
    pub(super) bell: bool,
    /// What the program put on the clipboard.
    pub(super) clip: Option<Vec<u8>>,
    /// The program holds its screen while it draws; until when we let it.
    pub(super) held: Option<Instant>,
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
    fn clipboard_write(&mut self, text: &[u8]) -> bool {
        let fits = !text.is_empty() && text.len() <= MAX_CLIP;
        if fits {
            self.seen.borrow_mut().clip = Some(text.to_vec());
        }
        fits
    }
    fn render_hold(&mut self, held: bool) {
        self.seen.borrow_mut().held = held.then(|| Instant::now() + HOLD_MAX);
    }
}

/// Input for one pane's program, written by its own thread so a program that
/// stops reading cannot block the core. What is in it has not reached the
/// program, to the byte, so a reload can hand the rest over.
#[derive(Clone)]
pub(super) struct InputQ {
    q: Arc<(Mutex<Queue>, Condvar)>,
    pty: Rc<OwnedFd>,
    /// The program has written something (see READY_WAIT).
    ready: Rc<Cell<bool>>,
}

#[derive(Default)]
struct Queue {
    bytes: VecDeque<u8>,
    /// The writer is to end, or has.
    closed: bool,
}

impl InputQ {
    fn lock(&self) -> std::sync::MutexGuard<'_, Queue> {
        self.q.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn send(&self, b: Vec<u8>) {
        let mut q = self.lock();
        if b.is_empty() || q.closed {
            return;
        }
        if b.len() == 1 && q.bytes.is_empty() && self.ready.get() && pty::write_byte(self.pty.as_raw_fd(), b[0]) {
            return; // a letter typed: its echo need not wait for a thread to wake up
        }
        if q.bytes.len() + b.len() > MAX_PENDING_INPUT {
            return; // the program is not reading; drop rather than grow
        }
        q.bytes.extend(b);
        self.q.1.notify_all();
    }

    /// End the writer; what the program has not been given.
    pub(super) fn close(&self) -> Vec<u8> {
        let mut q = self.lock();
        q.closed = true;
        self.q.1.notify_all();
        std::mem::take(&mut q.bytes).into()
    }

    /// The writer: the only place that waits for the program to read.
    fn write_out(q: &(Mutex<Queue>, Condvar), mut pty: std::fs::File) {
        use std::io::Write;
        let fd = pty.as_raw_fd();
        let mut waits = true;
        loop {
            let mut g = q.0.lock().unwrap_or_else(|e| e.into_inner());
            if g.bytes.is_empty() && !waits {
                // Its reader goes back to waiting in the read itself, which is
                // faster, but not when a reload wants it to stop.
                pty::waits(fd, true);
                if pty::stopping() {
                    pty::waits(fd, false);
                }
                waits = true;
            }
            while g.bytes.is_empty() && !g.closed {
                g = q.1.wait(g).unwrap_or_else(|e| e.into_inner());
            }
            if g.closed {
                return;
            }
            // Written under the lock, which takes no time, since it takes what
            // fits and does not wait: so what is left is known to the byte.
            if waits {
                pty::waits(fd, false);
                waits = false;
            }
            match pty.write(g.bytes.as_slices().0) {
                Ok(n) => drop(g.bytes.drain(..n)),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    drop(g);
                    let mut p = libc::pollfd { fd, events: libc::POLLOUT, revents: 0 };
                    // SAFETY: one valid pollfd.
                    unsafe { libc::poll(&mut p, 1, -1) };
                }
                Err(_) => {
                    g.closed = true;
                    return;
                }
            }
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
    pub(super) fn give(&self, n: i32) {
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
    /// Started with a program the owner or an agent named, not the default
    /// command: only then is a non-zero exit worth keeping on screen.
    pub(super) explicit: bool,
    pub cwd: String,
    pub term: Terminal,
    pub(super) seen: Rc<RefCell<Seen>>,
    pub(super) master: Rc<OwnedFd>,
    pub pid: i32,
    pub(super) start: u64,
    pub(super) input: InputQ,
    pub(super) credit: Arc<Credit>,
    /// The thread that reads its pty.
    pub(super) reader: std::thread::JoinHandle<()>,
    pub cols: u16,
    pub rows: u16,
    pub state: String,
    pub kind: String,
    pub unseen: bool,
    /// When it last became blocked, failed or done: since when it waits for
    /// the owner, if it does.
    pub(super) waiting: Instant,
    /// When it came into the state it reports.
    pub(super) since: Instant,
    pub exit: String,
    pub(super) copy: Option<Copy>,
    /// What the mouse is selecting, or has just copied. Not a mode: no key
    /// goes to it.
    pub(super) sel: Option<Copy>,
    /// The first row shown while the view is not live (scrolled back, in
    /// copy mode or while the mouse selects), followed by the library as output scrolls and old rows
    /// are trimmed, so new output never moves what the owner is reading.
    pub(super) hold: Option<vt::Tracked>,
    /// Which screen the hold was made on: a switch drops it.
    pub(super) held_alt: bool,
    pub(super) msg: String,
    /// The pane as last read for drawing, while its tab is in front. While its
    /// program holds the screen this stays the last whole frame.
    pub(super) drawn: Option<Drawn>,
    /// Its terminal changed since `drawn` was read.
    pub(super) stale: bool,
    /// Cursor shape the program asked for (DECSCUSR), 0 for the default.
    pub(super) shape: u8,
    /// The folder the program in front was last seen in, saved for restore.
    pub(super) here: String,
    /// The agent session last seen running in the pane, saved for restore.
    pub(super) agent: Option<Session>,
    /// Restored with a resume command typed that has not yet been seen to
    /// start an agent: keep the session until one runs, so a resume that
    /// failed (the agent's binary briefly missing during an update) is
    /// tried again at the next restore instead of being forgotten.
    pub(super) resuming: bool,
    /// Wiped when it is closed, unless he keeps it.
    pub(super) temp: Option<Temp>,
    /// The session whose pane it was started from, until a session of its own
    /// is seen in it.
    pub(super) parent: String,
    /// What runs in front, for drawing. None until a frame needs it.
    pub(super) fg: Option<Fg>,
    /// The pane printed since `fg` was looked up, so it may be another now.
    pub(super) fg_old: bool,
    /// When to look again at the pane's processes (after output settles).
    pub(super) learn_due: Option<Instant>,
}

impl Pane {
    /// Feed the program's output to the terminal. `shown`: someone sees this
    /// pane, so the last frame it finished is kept if another has begun.
    pub(super) fn output(&mut self, b: &[u8], shown: bool) {
        self.input.ready.set(true);
        // One read of the pty often has the end of a frame and the start of
        // the next: that is the moment to look, or a program that draws all
        // the time would be seen only when a hold runs out.
        const HOLD: &[u8] = b"\x1b[?2026h";
        let begins = b.windows(HOLD.len()).rposition(|w| w == HOLD).filter(|_| shown);
        let (before, rest) = b.split_at(begins.unwrap_or(0));
        self.write(before);
        if begins.is_some() && self.seen.borrow().held.is_none() {
            self.read();
        }
        self.write(rest);
    }

    /// Bring `drawn` up to date.
    pub(super) fn read(&mut self) {
        if self.stale || self.drawn.is_none() {
            draw::read_pane(&mut self.drawn, &mut self.term);
            self.stale = false;
        }
    }

    fn write(&mut self, b: &[u8]) {
        if b.is_empty() {
            return;
        }
        self.term.vt_write(b);
        self.keep_view();
        if self.seen.borrow().held.is_none() {
            self.stale = true;
        }
    }

    /// The first row shown, in screen space (row 0 is the oldest kept).
    pub(super) fn top(&self) -> u32 {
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
    /// bottom with nothing to hold it for, goes back to live.
    pub(super) fn show(&mut self, top: Option<i64>) {
        self.stale = true;
        let bottom = self.bottom() as i64;
        match top.map(|y| y.clamp(0, bottom)) {
            Some(y) if y < bottom || self.copy.is_some() || self.sel.is_some() => {
                self.term.scroll(0, Some(y as u64));
                self.hold = self.term.track(Point::Viewport(Coordinate { x: 0, y: 0 }));
                self.held_alt = self.term.alt_screen().unwrap_or(false);
                for c in self.copy.iter_mut().chain(&mut self.sel) {
                    c.viewed(y as u32);
                }
            }
            _ => {
                self.hold = None;
                self.term.scroll(0, None);
            }
        }
    }

    /// Show the pane so many rows back.
    pub(super) fn show_back(&mut self, rows: u32) {
        self.show(Some(self.bottom() as i64 - rows as i64));
    }

    /// After output or a resize: a held view stays on the rows it showed.
    /// A switch to or from the alternate screen ends it.
    pub(super) fn keep_view(&mut self) {
        if self.hold.is_none() {
            return;
        }
        if self.term.alt_screen().unwrap_or(false) != self.held_alt {
            (self.copy, self.sel) = (None, None);
            self.show(None);
            return;
        }
        let y = self.top();
        self.term.scroll(0, Some(y as u64));
        for c in self.copy.iter_mut().chain(&mut self.sel) {
            c.rebase(y, &self.term);
        }
    }

    /// It waits for the owner: what the status line counts and C-a N visits.
    pub(super) fn waits(&self) -> bool {
        matches!(self.state.as_str(), "blocked" | "error") || (self.state == "done" && self.unseen)
    }

    /// While not live: how many rows back the view is, and of how many. A
    /// view the mouse holds at the bottom while it selects counts as live.
    pub(super) fn back(&self) -> Option<(u32, u32)> {
        let n = self.hold.as_ref().map(|_| self.bottom().saturating_sub(self.top()))?;
        (n > 0 || self.copy.is_some()).then(|| (n, self.bottom()))
    }

    /// Copy mode's cursor stays on screen: the view follows it.
    pub(super) fn follow_copy(&mut self) {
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
        self.input.close();
    }
}

/// The program in front in a pane, the folder it is in, and the known agent
/// in its job (its pid and which one).
#[derive(Clone, PartialEq, Default)]
pub(super) struct Fg {
    pub(super) prog: String,
    pub(super) cwd: String,
    pub(super) agent: Option<(i32, &'static str)>,
}

impl Core {
    pub(super) fn start_pane(&mut self, id: PaneId, name: String, argv: Vec<String>, run: Vec<String>, cwd: String, (cols, rows): (u16, u16)) -> Result<(), String> {
        // Every pane knows its own name and the socket, and says it can do
        // 256 colours and true colour however the daemon was started.
        let env = [("PH_PANE", name.clone()), ("PH_SOCK", self.cfg.sock_path.clone()), ("COLORTERM", "truecolor".into()), ("PH_DIR", self.dir().unwrap_or_default())];
        let sp = pty::spawn(&run, &cwd, &env, cols, rows).map_err(|e| format!("start {}: {e}", run.first().map(String::as_str).unwrap_or("")))?;
        let (pid, start) = (sp.pid, proc::start_time(sp.pid).unwrap_or(0));
        self.watch_pane(id, name, argv, cwd, (cols, rows), (sp.master, pid, start), false).inspect_err(|_| pty::kill_group(pid, libc::SIGKILL))
    }

    /// A pane round a program that runs already: one just started, or with
    /// `known` one that the ph before this one has handed over.
    #[allow(clippy::too_many_arguments)] // two callers, and a struct would only name them again
    pub(super) fn watch_pane(&mut self, id: PaneId, name: String, argv: Vec<String>, cwd: String, (cols, rows): (u16, u16), (master, pid, start): (OwnedFd, i32, u64), known: bool) -> Result<(), String> {
        let mut term = Terminal::new(cols, rows).map_err(|e| format!("terminal: {e:?}"))?;
        let _ = term.set_scrollback_max_lines(None);
        let _ = term.set_scrollback_max_bytes(Some(self.cfg.scrollback_bytes));
        let fail = |e: std::io::Error| e.to_string();
        // Writer thread: the only place that waits on the program's input.
        // It holds input until the program has written something (or for
        // READY_WAIT), so text sent right after a pane opens reaches the
        // program after it has set up its terminal, instead of being echoed
        // by the tty's default cooked mode first.
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<()>(1);
        if known {
            let _ = ready_tx.try_send(());
        }
        let wf = std::fs::File::from(master.try_clone().map_err(fail)?);
        let master = Rc::new(master);
        let input = InputQ { q: Default::default(), pty: master.clone(), ready: Rc::new(Cell::new(known)) };
        let q = input.q.clone();
        std::thread::Builder::new()
            .name(format!("pane-{id}-in"))
            .spawn(move || {
                let _ = ready_rx.recv_timeout(READY_WAIT);
                InputQ::write_out(&q, wf);
            })
            .map_err(fail)?;
        // Reader thread, with credits so a flooding program waits for the core.
        let credit = Arc::new(Credit { m: Mutex::new((PTY_CREDIT, false)), cv: Condvar::new() });
        let mut rf = std::fs::File::from(master.try_clone().map_err(fail)?);
        let (rtx, rcredit) = (self.tx.clone(), credit.clone());
        let reading = pty::Reading::start(); // before the thread runs, so a reload waits for it
        pty::waits(master.as_raw_fd(), true); // the ph before this one may have left it otherwise
        let reader = std::thread::Builder::new()
            .name(format!("pane-{id}-out"))
            .spawn(move || {
                use std::io::Read;
                let _reading = reading;
                let mut buf = [0u8; 4 << 10]; // macOS gives at most 1 KiB of a pty at once
                let mut ready = Some(ready_tx);
                while !pty::stopping() {
                    let n = match rf.read(&mut buf) {
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        // Something is being typed that does not all fit.
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            pty::readable(rf.as_raw_fd(), -1);
                            continue;
                        }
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
        let seen = Rc::new(RefCell::new(Seen::default()));
        term.set_effects(Box::new(Fx { input: input.clone(), seen: seen.clone() })).map_err(|e| format!("effects: {e:?}"))?;
        self.panes.insert(
            id,
            Pane {
                id,
                name,
                argv,
                explicit: false,
                cwd,
                term,
                seen,
                master,
                pid,
                start,
                input,
                reader,
                credit,
                cols,
                rows,
                state: "none".into(),
                kind: String::new(),
                unseen: false,
                waiting: Instant::now(),
                since: Instant::now(),
                exit: String::new(),
                copy: None,
                sel: None,
                hold: None,
                held_alt: false,
                msg: String::new(),
                drawn: None,
                stale: true,
                shape: 0,
                here: String::new(),
                agent: None,
                resuming: false,
                temp: None,
                parent: String::new(),
                fg: None,
                fg_old: false,
                learn_due: None,
            },
        );
        self.apply_facts(id);
        Ok(())
    }

    /// The program in front in a pane (an agent's name if one is anywhere
    /// in the foreground job, else the job leader's, without `.exe`) and the
    /// folder it is in now.
    pub(super) fn fg_info(&self, p: &Pane) -> Fg {
        let pid = if p.pid > 0 { pty::foreground(p.master.as_raw_fd()).unwrap_or(p.pid) } else { 0 };
        let mut name = if pid > 0 { proc::name(pid) } else { String::new() };
        if name.is_empty() {
            name = p.argv.first().map(|a| a.rsplit('/').next().unwrap_or(a).to_string()).unwrap_or_default();
        }
        let agent = self.fg_agent(p);
        if let Some((_, a)) = agent {
            name = a.into();
        }
        let prog = name.strip_suffix(".exe").unwrap_or(&name).to_string();
        let cwd = (pid > 0).then(|| proc::cwd(pid)).flatten().unwrap_or_else(|| p.cwd.clone());
        Fg { prog, cwd, agent }
    }

    /// Every process of the pane's foreground job, with its name.
    pub(super) fn fg_job(&self, p: &Pane) -> Vec<(i32, String)> {
        let Some(pg) = (p.pid > 0).then(|| pty::foreground(p.master.as_raw_fd())).flatten() else { return Vec::new() };
        proc::group(pg).into_iter().map(|pid| (pid, proc::name(pid))).collect()
    }

    /// A known agent in the pane's foreground job, recognised by its
    /// process name: its pid and which agent it is.
    fn fg_agent(&self, p: &Pane) -> Option<(i32, &'static str)> {
        self.fg_job(p).into_iter().find_map(|(pid, n)| agents::kind(&n).map(|k| (pid, k)))
    }

    /// Tell a pane's terminal the owner's colours and cell size, so it
    /// answers programs that ask (Neovim and Codex shade from the
    /// background colour) with his terminal's values, not the library's.
    pub(super) fn apply_facts(&mut self, id: PaneId) {
        let f = &self.facts;
        let Some(p) = self.panes.get_mut(&id) else { return };
        if f.is_empty() {
            return;
        }
        let _ = p.term.set_colors(hex(&f.fg), hex(&f.bg), hex(&f.cursor), &palette(&f.palette));
        if f.cell_w > 0 && f.cell_h > 0 {
            let _ = p.term.resize(p.cols, p.rows, f.cell_w, f.cell_h);
            p.stale = true; // a resize ends a hold, so what was kept for it is old
            p.seen.borrow_mut().size = Some((p.cols, p.rows, f.cell_w, f.cell_h));
        }
    }

    /// Look at what runs in a pane now: the folder of the program in front
    /// and the agent session in its foreground job, both kept for restore.
    /// Done after output settles and on status changes, never on a timer, so
    /// an idle daemon stays idle.
    pub(super) fn learn(&mut self, id: PaneId) {
        let Some(p) = self.panes.get_mut(&id) else { return };
        p.learn_due = None; // first, so trouble below is not tried again at once
        let Some(p) = self.panes.get(&id) else { return };
        let conf = std::path::Path::new(&self.cfg.state_path).with_file_name("resume.conf");
        let found = p.exit.is_empty().then(|| {
            let fg = self.fg_info(p);
            let agent = fg.agent.and_then(|(pid, k)| agents::find(pid, k, &conf.to_string_lossy(), p.agent.as_ref()));
            (fg, agent)
        });
        let Some(p) = self.panes.get_mut(&id) else { return };
        if let Some((fg, agent)) = found {
            p.here = fg.cwd.clone();
            let pid = fg.agent.filter(|_| agent.is_some()).map(|a| a.0);
            // What is drawn was looked up as the output came, which is often
            // before the program it started was in front.
            self.dirty |= p.fg.as_ref() != Some(&fg);
            (p.fg, p.fg_old) = (Some(fg), false);
            let id_of = |a: &Option<agents::Session>| a.as_ref().map(|a| a.id.clone());
            let new = agent.is_some() && id_of(&agent) != id_of(&p.agent);
            // A session that did not come back stays noted, but not once he has
            // started another agent there: its command is not for that one.
            let other = p.fg.as_ref().and_then(|f| f.agent).is_some_and(|(_, k)| p.agent.as_ref().is_some_and(|s| s.agent != k));
            if agent.is_some() || !p.resuming || other {
                p.resuming = false;
                self.dirty |= p.agent != agent; // a list may show its new name
                p.agent = agent;
            }
            if let Some(pid) = pid {
                self.note_session(id, pid);
            }
            self.save();
            if new {
                self.index();
            }
        }
    }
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

/// The last cursor shape (DECSCUSR, `CSI n SP q`) a program asked for in
/// this output. The emulator keeps no shape we can read, so we watch for it.
pub(super) fn cursor_shape(b: &[u8]) -> Option<u8> {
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
