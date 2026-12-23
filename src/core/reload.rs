// `ph reload`: the daemon replaces itself with the ph that is now at its path
// and hands over what it holds. It is an exec, so the process stays the same one
// and the programs in the panes stay its children, on ptys that never close.
//
// THE RULE for whoever adds state to the daemon. Every field of `Core`, `Pane`,
// `Client` and `Notify` is in one of three bins:
//   saved        it is in the layout file (saved.rs), and handed over with that;
//   handed over  it is in `Handover` below;
//   lost         on purpose: said here, and in adrs/engine.md if he can notice.
// `Core::hand` and `Notify::hand` take those structs apart by naming every field,
// without `..`, so a new one does not compile until somebody has chosen.
//
// `Handover` is a contract between two builds, and so is what an attached client
// and the daemon say to each other (frames I, O and `ui-size`), since the client
// keeps running and its connection is handed over. A new field needs a default
// (`#[serde(default)]`); one may go. If either changes its meaning, raise
// HANDOVER: then the new build is refused, and only a restart gets there.
use super::pane::Pane;
use super::popup::{Kind, Popup};
use super::list::List;
use super::render::Client;
use super::saved::Saved;
use super::temp::Temp;
use super::{Core, Msg};
use crate::agents::Session;
use crate::fx::{self, Win};
use crate::input::Decoder;
use crate::layout::PaneId;
use crate::look::Look;
use crate::marks;
use crate::notify;
use crate::proto::{self, Reply, clock, frame};
use crate::pty;
use crate::screen;
use crate::stream;
use crate::vt::Terminal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::{Duration, Instant};

const HANDOVER: u32 = 1;
/// The new build finds the handover here: the number of a descriptor.
const VAR: &str = "PH_HANDOVER";
/// Longest the new build may take to say whether it can take over. macOS looks
/// at a program it has not seen before it lets it run.
const CHECK: Duration = Duration::from_secs(20);
/// Longest for the readers to stop and for a request to be answered.
const DRAIN: Duration = Duration::from_secs(2);
/// Longest for a client to read what it was sent. One that does not is let go.
const CLIENTS: Duration = Duration::from_millis(500);

#[derive(Serialize, Deserialize)]
pub struct Handover {
    v: u32,
    /// What the old build speaks, and which shader its clients have.
    proto: u32,
    shader: String,
    /// The lock and the socket: nobody else can take them meanwhile, and who
    /// connects during the exec waits in the socket's queue.
    lock: RawFd,
    listener: RawFd,
    files: Option<(u64, u64)>,
    saved: Saved,
    panes: Vec<OfPane>,
    clients: Vec<OfClient>,
    notify: notify::Handed,
    popup: Option<Popup>,
    list: Option<List>,
    side_keys: Option<List>,
    rename: Option<(PaneId, Option<String>)>,
    dec: Decoder,
    prefix: bool,
    attached: i64,
    term_focus: bool,
    typist: Option<u64>,
    came_to: Option<PaneId>,
    last: Option<PaneId>,
    jumped: Option<(PaneId, Moment)>,
    dying: Vec<(i32, Moment, bool)>,
    buffer: String,
    clip: Option<Vec<u8>>,
    bell: bool,
    drops: u64,
    unhandled: u64,
    turn: (f64, f64),
    reloads: u32,
}

#[derive(Serialize, Deserialize)]
struct Moment(#[serde(with = "clock")] Instant);

#[derive(Serialize, Deserialize)]
struct OfPane {
    id: PaneId,
    name: String,
    argv: Vec<String>,
    explicit: bool,
    cwd: String,
    here: String,
    master: RawFd,
    pid: i32,
    start: u64,
    cols: u16,
    rows: u16,
    state: String,
    kind: String,
    msg: String,
    unseen: bool,
    waiting: Moment,
    since: Moment,
    exit: String,
    shape: u8,
    agent: Option<Session>,
    resuming: bool,
    temp: Option<Temp>,
    parent: String,
    title: String,
    /// How many rows back the view is.
    back: u32,
    /// Bytes that make the terminal again: never its memory, whose form is the
    /// library's own and changes with its releases.
    #[serde(with = "proto::b64")]
    screen: Vec<u8>,
    /// Typed and not yet read by the program.
    #[serde(with = "proto::b64")]
    input: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct OfClient {
    id: u64,
    sock: RawFd,
    tty: String,
    used: Moment,
    dec: Decoder,
    ascii: bool,
    pane: Option<PaneId>,
    shader: bool,
    other_shader: bool,
    pictures: bool,
    win: (u16, u16, (u32, u32)),
}

/// A reload that was asked for: who waits for the answer, and whether the new
/// build has said that it can.
pub(super) struct Reload {
    asked: SyncSender<Option<Reply>>,
    go: bool,
}

fn exe() -> Result<String, String> {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).map_err(|e| e.to_string())
}

// ---- the old build ----

/// Everything a program needs to be back as it was: history and screen with
/// their colours, modes, cursor. Under a program with a screen of its own lies the
/// shell's: it is read by leaving that screen, which only this terminal hears of,
/// and it goes first, so that the program's `CSI ? 1049 l` finds it.
fn screen_of(t: &mut Terminal) -> Vec<u8> {
    let own = screen::redraw_joined(t);
    if !t.alt_screen().unwrap_or(false) {
        return own;
    }
    t.vt_write(b"\x1b[?1049l");
    [screen::redraw_joined(t), own].concat()
}

/// Ask the ph at `exe` whether it can read `sketch`, a handover without screens.
/// Its answer is what it prints: the core reaps it, so its status is not ours.
fn check(exe: &str, sketch: Vec<u8>) -> Result<(), String> {
    let mut child = Command::new(exe).arg("handover-check").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("cannot run {exe}: {e}"))?;
    let (to, from) = (child.stdin.take(), child.stdout.take());
    std::thread::spawn(move || to.map(|mut to| to.write_all(&sketch)));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut said = String::new();
        let _ = from.map(|f| f.take(4096).read_to_string(&mut said));
        let _ = tx.send(said);
    });
    let said = rx.recv_timeout(CHECK);
    if said.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    match said.as_deref().map(str::trim) {
        Ok("ok") => Ok(()),
        Ok("") => Err(format!("the ph at {exe} does not know how to take over")),
        Ok(why) => Err(format!("the ph at {exe} cannot take over: {why}")),
        Err(_) => Err(format!("the ph at {exe} did not answer within {} s", CHECK.as_secs())),
    }
}

impl Core {
    /// `ph reload`, first half: ask the new build, on a thread, while everything
    /// goes on. Its answer comes back as `Msg::Checked`.
    pub(super) fn ask_reload(&mut self, asked: SyncSender<Option<Reply>>) {
        if self.reload.is_some() || self.shutting.is_some() {
            let _ = asked.send(Some(Reply::err("ph is being reloaded or stopped already")));
            return;
        }
        let sketch = serde_json::to_vec(&self.hand(false)).map_err(|e| e.to_string());
        self.reload = Some(Reload { asked, go: false });
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let r = exe().and_then(|exe| check(&exe, sketch?));
            let _ = tx.send(Msg::Checked(r));
        });
    }

    pub(super) fn checked(&mut self, r: Result<(), String>) {
        match r {
            Ok(()) => self.reload.iter_mut().for_each(|r| r.go = true),
            Err(e) => {
                eprintln!("ph: not reloaded: {e}");
                if let Some(r) = self.reload.take() {
                    let _ = r.asked.send(Some(Reply::err(format!("not reloaded, everything runs on as it was: {e}"))));
                }
            }
        }
    }

    /// The new build can take over. What was discarded is first moved to where it
    /// is held, by a thread that an exec would end.
    pub(super) fn reload_waits(&self) -> bool {
        self.reload.as_ref().is_some_and(|r| r.go)
    }

    pub(super) fn reload_due(&mut self) -> bool {
        self.holding.retain(|h| !h.is_finished());
        self.reload_waits() && self.holding.is_empty() && self.shutting.is_none()
    }

    /// Second half. It does not come back, unless ph was told to stop meanwhile.
    /// Whatever goes wrong from here on ends in a restart that brings the layout
    /// back, which is what an upgrade was before.
    pub(super) fn hand_over(&mut self, rx: &Receiver<Msg>) {
        let began = Instant::now();
        self.log(serde_json::json!({"op": "reload"}));
        self.save(); // a restart after all would read this
        // Every thread that reads stops before its next read. What they have read
        // and the requests that are in are still dealt with.
        pty::stop_reading();
        self.panes.values().for_each(|p| pty::interrupt(p.master.as_raw_fd(), &p.reader));
        // Only now: ph reload then asks who is there, and this one must not answer.
        if let Some(r) = &self.reload {
            let _ = r.asked.send(Some(Reply { ok: true, id: self.reloads + 1, ..Default::default() }));
        }
        let mut out = BTreeMap::new();
        loop {
            let last = pty::reading() == 0 || began.elapsed() > DRAIN;
            while let Ok(m) = rx.try_recv() {
                self.take_in(m, &mut out);
            }
            self.flush_output(&mut out);
            for w in std::mem::take(&mut self.waits) {
                let _ = w.4.send(Some(Reply::err(proto::RELOADED)));
            }
            if self.shutting.is_some() {
                return;
            }
            if last {
                break;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        if pty::reading() > 0 {
            eprintln!("ph: {} connections or panes were still being read at the reload", pty::reading());
        }
        self.subs.drain(..).for_each(|s| s.end());
        self.notify.finish();
        let until = Instant::now() + CLIENTS;
        while self.ui.iter().any(|c| c.sub.queued() > 0) && Instant::now() < until {
            std::thread::sleep(Duration::from_micros(200));
        }
        // Half a frame may be on its way to it, so nothing can follow.
        let stuck: Vec<u64> = self.ui.iter().filter(|c| c.sub.queued() > 0).map(|c| c.sub.id).collect();
        self.drop_subs(stuck);

        let h = self.hand(true);
        let gone = self.pass_on(&h).err().unwrap_or_else(|| "it was not started".into());
        eprintln!("ph: cannot hand over: {gone}");
        restart(&self.cfg);
    }

    /// Write the handover and become the new build. The file has no name: it holds
    /// what is on the screens, and must not stay behind.
    fn pass_on(&self, h: &Handover) -> Result<(), String> {
        let path = format!("{}.handover", self.cfg.state_path);
        let mut f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).mode(0o600).open(&path).map_err(|e| format!("{path}: {e}"))?;
        let _ = std::fs::remove_file(&path);
        let b = serde_json::to_vec(h).map_err(|e| e.to_string())?;
        f.write_all(&b).and_then(|_| f.rewind()).map_err(|e| format!("{path}: {e}"))?;
        for fd in h.fds().chain([f.as_raw_fd()]) {
            pty::inherit(fd, true);
        }
        Err(become_ph(&self.cfg, Some(f.as_raw_fd())))
    }

    /// Everything that is handed over. A sketch for the check (`whole` false)
    /// changes nothing and leaves out the screens; the whole one uses them up.
    fn hand(&mut self, whole: bool) -> Handover {
        let saved = self.saved();
        let turn = self.fx.turn();
        // Every field by its name and no `..`: see the rule at the top.
        let Core {
            // The next build is told them, or reads or makes them itself.
            cfg, tx: _, log: _, logos: _,
            // Saved.
            tabs: _, cur: _, next_id: _, ui_cols: _, ui_rows: _, facts: _, fx: _,
            // Handed over.
            panes, ui, notify, popup, list, side_keys, rename, dec, prefix, clients, term_focus, typist, came_to, last, jumped, dying, buffer, clip, bell, drops, unhandled, reloads,
            // Lost: they were ended or waited for before this.
            subs: _, waits: _, holding: _, reload: _, shutting: _,
            // Lost: a movement of the hand, a flash, a line that is up for seconds.
            drag: _, clicks: _, leave: _, repeat: _, notice: _,
            // Lost: made again for the next frame, or asked again.
            last_saved: _, save_err: _, dirty: _, kept: _, over: _, drawn: _, from: _, tab_spans: _, tab_title: _, working: _, spun: _, front: _, glide: _, stepped: _, look_due: _, power_seen: _, side: _, aged: _,
        } = self;
        Handover {
            v: HANDOVER,
            proto: proto::PROTO,
            shader: fx::shader_id(),
            lock: cfg.fds.0,
            listener: cfg.fds.1,
            files: pty::file_limit(),
            saved,
            panes: panes.values_mut().map(|p| hand_pane(p, whole)).collect(),
            clients: ui.iter().map(hand_client).collect(),
            notify: notify.hand(),
            popup: popup.clone(),
            list: list.clone(),
            side_keys: side_keys.clone(),
            rename: rename.clone(),
            dec: dec.clone(),
            prefix: *prefix,
            attached: *clients,
            term_focus: *term_focus,
            typist: *typist,
            came_to: *came_to,
            last: *last,
            jumped: jumped.map(|(id, t)| (id, Moment(t))),
            dying: dying.iter().map(|(pid, t, killed)| (*pid, Moment(*t), *killed)).collect(),
            buffer: buffer.clone(),
            clip: clip.clone(),
            bell: *bell,
            drops: *drops,
            unhandled: *unhandled,
            turn,
            reloads: *reloads,
        }
    }
}

fn hand_pane(p: &mut Pane, whole: bool) -> OfPane {
    let back = p.back().map_or(0, |b| b.0);
    let title = String::from_utf8_lossy(p.term.title().unwrap_or(b"")).chars().filter(|c| !c.is_control()).collect();
    let Pane {
        id, name, argv, explicit, cwd, here, term, master, pid, start, input, cols, rows, state, kind, msg, unseen, waiting, since, exit, shape, agent, resuming, temp, parent,
        // Lost: copy mode and a selection. The view stays where it is.
        copy: _, sel: _, hold: _, held_alt: _,
        // Lost: made again, or looked up again.
        seen: _, credit: _, reader: _, drawn: _, stale: _, fg: _, fg_old: _, learn_due: _,
    } = p;
    OfPane {
        id: *id,
        name: name.clone(),
        argv: argv.clone(),
        explicit: *explicit,
        cwd: cwd.clone(),
        here: here.clone(),
        master: master.as_raw_fd(),
        pid: *pid,
        start: *start,
        cols: *cols,
        rows: *rows,
        state: state.clone(),
        kind: kind.clone(),
        msg: msg.clone(),
        unseen: *unseen,
        waiting: Moment(*waiting),
        since: Moment(*since),
        exit: exit.clone(),
        shape: *shape,
        agent: agent.clone(),
        resuming: *resuming,
        temp: temp.clone(),
        parent: parent.clone(),
        title,
        back,
        screen: if whole { screen_of(term) } else { Vec::new() },
        input: if whole { input.close() } else { Vec::new() },
    }
}

fn hand_client(c: &Client) -> OfClient {
    let Client {
        sub, tty, used, dec, ascii, pane, shader, other_shader, pictures, win,
        // Lost: it gets a whole frame.
        prev: _, cursor: _, title: _, logos: _, sent: _,
    } = c;
    OfClient { id: sub.id, sock: sub.fd(), tty: tty.clone(), used: Moment(*used), dec: dec.clone(), ascii: *ascii, pane: *pane, shader: *shader, other_shader: *other_shader, pictures: *pictures, win: (win.cols, win.rows, win.cell) }
}

/// Run the ph at our path in place of this one. It returns only why it cannot.
fn become_ph(cfg: &super::Config, handover: Option<RawFd>) -> String {
    let exe = match exe() {
        Ok(e) => e,
        Err(e) => return e,
    };
    let mut cmd = Command::new(&exe);
    cmd.args(["daemon", &cfg.sock_path, &cfg.state_path]).args(Some(&cfg.log_path).filter(|l| !l.is_empty())).arg("restore");
    match handover {
        Some(fd) => cmd.env(VAR, fd.to_string()),
        None => cmd.env_remove(VAR),
    };
    format!("{exe}: {}", cmd.exec())
}

/// An ordinary restart, when a handover has failed: every descriptor goes, and
/// with the ptys the programs; then as if the daemon had died and was started.
pub fn restart(cfg: &super::Config) -> ! {
    eprintln!("ph: restarting instead; the layout comes back, what ran in the panes does not");
    (3..10240).for_each(|fd| pty::inherit(fd, false));
    eprintln!("ph: cannot start again: {}", become_ph(cfg, None));
    std::process::exit(1);
}

// ---- the new build ----

impl Handover {
    fn read(b: &[u8]) -> Result<Handover, String> {
        // The number first: another format may not even parse.
        let v: serde_json::Value = serde_json::from_slice(b).map_err(|e| e.to_string())?;
        if v["v"] != HANDOVER {
            return Err(format!("it reads handovers of kind {HANDOVER} and this one is of kind {}", v["v"]));
        }
        serde_json::from_value(v).map_err(|e| e.to_string())
    }

    /// What the ph before this one left for it, if this start is a reload.
    pub fn take() -> Option<Result<Handover, String>> {
        let fd = std::env::var(VAR).ok()?;
        // SAFETY: the daemon has no other thread yet.
        unsafe { std::env::remove_var(VAR) };
        let read = || {
            let fd: RawFd = fd.parse().ok().filter(|fd| *fd > 2).ok_or(format!("{VAR} is {fd:?}"))?;
            // SAFETY: the old build left this descriptor open for us alone.
            let mut f = unsafe { std::fs::File::from_raw_fd(fd) };
            let mut b = Vec::new();
            f.read_to_end(&mut b).map_err(|e| e.to_string())?;
            let h = Handover::read(&b)?;
            h.fds().for_each(|fd| pty::inherit(fd, false)); // no program started from now on
            pty::set_file_limit(h.files);
            Ok(h)
        };
        Some(read())
    }

    fn fds(&self) -> impl Iterator<Item = RawFd> {
        [self.lock, self.listener].into_iter().chain(self.panes.iter().map(|p| p.master)).chain(self.clients.iter().map(|c| c.sock))
    }

    /// The lock and the listening socket.
    pub fn own(&self) -> (OwnedFd, OwnedFd) {
        // SAFETY: the old build left them open for us alone, and this is called once.
        unsafe { (OwnedFd::from_raw_fd(self.lock), OwnedFd::from_raw_fd(self.listener)) }
    }
}

/// `ph handover-check`: the daemon that runs asks a new build whether it can
/// take over, before it stops anything.
pub fn handover_check() -> i32 {
    let mut b = Vec::new();
    let r = std::io::stdin().read_to_end(&mut b).map_err(|e| e.to_string()).and_then(|_| Handover::read(&b));
    println!("{}", r.as_ref().err().map_or("ok", |e| e));
    r.is_err() as i32
}

impl Core {
    /// Go on where the ph before this one stopped. Returns its clients'
    /// connections, to be read from.
    pub fn take_over(&mut self, h: Handover) -> Result<Vec<(u64, UnixStream)>, String> {
        self.next_id = h.saved.next_id;
        self.facts = h.saved.facts;
        self.fx.look = Look::restored(&h.saved.look);
        self.fx.set_turn(h.turn);
        (self.ui_cols, self.ui_rows) = (h.saved.cols, h.saved.rows);
        (self.tabs, self.cur) = (h.saved.tabs, h.saved.cur);
        for p in h.panes {
            self.take_pane(p)?;
        }
        let mut socks = Vec::new();
        for c in h.clients {
            // SAFETY: the old build left it open for us alone.
            let s = unsafe { UnixStream::from_raw_fd(c.sock) };
            socks.push((c.id, s.try_clone().map_err(|e| e.to_string())?));
            let sub = stream::start(c.id, None, s, self.cfg.client_buffer, usize::MAX).ok_or("cannot start a client's stream")?;
            // Its window has the shader of the ph before: if ours is another, it
            // is drawn in cells, as when he attaches.
            let ours = c.shader && h.shader == fx::shader_id();
            if c.shader && !ours {
                sub.push(&frame(b'O', fx::RESET));
            }
            let win = Win { cols: c.win.0, rows: c.win.1, cell: c.win.2 };
            self.ui.push(Client { sub, tty: c.tty, used: c.used.0, dec: c.dec, ascii: c.ascii, pane: c.pane, prev: Vec::new(), cursor: None, title: String::new(), shader: ours, other_shader: c.other_shader || c.shader && !ours, pictures: c.pictures, logos: Default::default(), win, sent: Vec::new() });
        }
        self.logos = marks::Logos::read(&self.dir().unwrap_or_default());
        self.notify.take_over(h.notify);
        (self.popup, self.list, self.side_keys, self.rename) = (h.popup, h.list, h.side_keys, h.rename);
        (self.dec, self.prefix, self.clients, self.term_focus, self.typist) = (h.dec, h.prefix, h.attached, h.term_focus, h.typist);
        (self.came_to, self.last, self.jumped) = (h.came_to, h.last, h.jumped.map(|(id, t)| (id, t.0)));
        self.dying = h.dying.into_iter().map(|(pid, t, killed)| (pid, t.0, killed)).collect();
        (self.buffer, self.clip, self.bell, self.drops, self.unhandled) = (h.buffer, h.clip, h.bell, h.drops, h.unhandled);
        self.reloads = h.reloads + 1;
        if h.proto != proto::PROTO {
            // A palette that runs asks in words this build may not know.
            while self.popup.as_ref().is_some_and(|p| matches!(p.kind, Kind::Own(_) | Kind::Note)) {
                self.close_top();
            }
            self.notice = Some(("reloaded".into(), "this window still runs the ph from before: C-a d, then ph, for all that is new".into(), Instant::now() + Duration::from_secs(10)));
        } else {
            self.say("reloaded", "the new ph runs, and nothing was stopped".into());
        }
        if self.ui.iter().any(|c| c.other_shader && c.pane.is_none()) && h.shader != fx::shader_id() {
            self.shader_note();
        }
        self.relayout(); // a new build may measure in another way
        self.check_power();
        self.dirty = true;
        eprintln!("ph: reloaded, {} panes and {} clients taken over", self.panes.len(), self.ui.len());
        Ok(socks)
    }

    fn take_pane(&mut self, h: OfPane) -> Result<(), String> {
        // SAFETY: the old build left it open for us alone.
        let master = unsafe { OwnedFd::from_raw_fd(h.master) };
        self.watch_pane(h.id, h.name, h.argv, h.cwd, (h.cols, h.rows), (master, h.pid, h.start), true)?;
        let Some(p) = self.panes.get_mut(&h.id) else { return Ok(()) };
        p.term.vt_write(&h.screen);
        p.term.vt_write(format!("\x1b]2;{}\x1b\\", h.title).as_bytes());
        // What it says of itself was heard when the program wrote it.
        let mut seen = p.seen.borrow_mut();
        (seen.status, seen.bell, seen.clip) = (Vec::new(), false, None);
        drop(seen);
        p.input.send(h.input);
        if h.back > 0 {
            p.show_back(h.back);
        }
        (p.explicit, p.here, p.state, p.kind, p.msg, p.unseen) = (h.explicit, h.here, h.state, h.kind, h.msg, h.unseen);
        (p.waiting, p.since, p.exit, p.shape) = (h.waiting.0, h.since.0, h.exit, h.shape);
        (p.agent, p.resuming, p.temp, p.parent) = (h.agent, h.resuming, h.temp, h.parent);
        p.learn_due = Some(Instant::now());
        Ok(())
    }

    /// Past every id a client has had.
    pub fn next_client(&self) -> u64 {
        self.ui.iter().map(|c| c.sub.id).max().unwrap_or(0) + 1
    }
}
