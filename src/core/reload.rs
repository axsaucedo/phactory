// `ph reload`: the daemon replaces itself with the ph that is now at its path. It
// is an exec, so the process stays the same one and the programs in the panes
// stay its children, on ptys that never close. The new build starts as after any
// stop, from the saved layout, but finds the panes' programs still there.
//
// Handed over is only what cannot be had again: each pane's pty and what its
// terminal shows, and the lock and the socket, so that nobody else can take them.
// Everything else is made again by restore, by the program's own processes and by
// the clients, which connect again.
//
// THE RULE for whoever adds a field to `Pane`: it is saved with the layout, handed
// over in `OfPane`, or lost on reload on purpose. `hand_pane` names every field,
// without `..`, so a new one does not compile until somebody has chosen.
//
// `Handover` is a contract between two builds. A new field needs a default; if one
// changes its meaning, raise HANDOVER, and a build that reads another is refused.
use super::pane::Pane;
use super::popup::Kind;
use super::saved::Saved;
use super::{Core, Msg};
use crate::layout::PaneId;
use crate::proto::{self, Reply, frame};
use crate::pty;
use crate::screen;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Read, Seek, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::{Duration, Instant};

const HANDOVER: u32 = 1;
/// The new build finds the handover here: the number of a descriptor.
const VAR: &str = "PH_HANDOVER";
/// Longest for programs to read what was typed, and for clients to let go.
const DRAIN: Duration = Duration::from_millis(500);

#[derive(Serialize, Deserialize)]
pub struct Handover {
    v: u32,
    pub(super) saved: Saved,
    lock: RawFd,
    listener: RawFd,
    pub(super) panes: BTreeMap<PaneId, OfPane>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct OfPane {
    pub(super) master: RawFd,
    /// How its program ended, if it has.
    pub(super) exit: String,
    /// Bytes that make the terminal again: never its memory, whose form is the
    /// library's own and changes with its releases.
    #[serde(with = "proto::b64")]
    pub(super) screen: Vec<u8>,
    /// What its program said last of its state, its title and its cursor, in the
    /// sequences it says it with. It will not say it again.
    #[serde(with = "proto::b64")]
    pub(super) said: Vec<u8>,
}

/// A reload that was asked for: who waits for the answer, and whether the new
/// build has said that it can.
pub(super) type Reload = (SyncSender<Option<Reply>>, bool);

// ---- the old build ----

fn hand_pane(p: &mut Pane, whole: bool) -> OfPane {
    let title: String = String::from_utf8_lossy(p.term.title().unwrap_or(b"")).chars().filter(|c| !c.is_control()).collect();
    let Pane {
        // Saved with the layout.
        id: _, name: _, argv: _, explicit: _, cwd: _, here: _, pid: _, start: _, agent: _, temp: _, parent: _,
        // Handed over.
        master, term, exit, state, kind, msg, unseen, shape,
        // Lost: where the view was scrolled to, copy mode, a selection, since when it waits.
        copy: _, sel: _, hold: _, held_alt: _, waiting: _, since: _, resuming: _,
        // Made again, or looked up again.
        cols: _, rows: _, seen: _, input: _, credit: _, reader: _, drawn: _, stale: _, fg: _, fg_old: _, learn_due: _,
    } = p;
    // Done and seen is idle, or it would be news again.
    let state = match state.as_str() {
        "none" => "clear",
        "done" if !*unseen => "idle",
        s => s,
    };
    let kind = if kind.is_empty() { String::new() } else { format!(":kind={kind}") };
    let msg = base64::engine::general_purpose::STANDARD.encode(msg);
    let said = format!("\x1b]2;{title}\x1b\\\x1b[{shape} q\x1b]7501;state={state}{kind}:msg={msg}\x1b\\").into_bytes();
    let mut bytes = Vec::new();
    if whole {
        bytes = screen::redraw_joined(term);
        // Under a program with a screen of its own lies the shell's. It is read by
        // leaving that screen, which only this terminal hears of, and goes first.
        if term.alt_screen().unwrap_or(false) {
            term.vt_write(b"\x1b[?1049l");
            bytes = [screen::redraw_joined(term), bytes].concat();
        }
    }
    OfPane { master: master.as_raw_fd(), exit: exit.clone(), screen: bytes, said }
}

/// Ask the ph at our path whether it can read `sketch`, a handover without
/// screens. The core may reap it first, so its answer is what it prints.
fn check(sketch: Vec<u8>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(&exe).arg("handover-check").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("cannot run {}: {e}", exe.display()))?;
    let _ = child.stdin.take().map(|mut to| to.write_all(&sketch));
    let mut said = String::new();
    let _ = child.stdout.take().map(|from| from.take(4096).read_to_string(&mut said));
    let _ = child.wait();
    match said.trim() {
        "ok" => Ok(()),
        "" => Err(format!("{} does not know how to take over", exe.display())),
        why => Err(format!("{} cannot take over: {why}", exe.display())),
    }
}

impl Core {
    /// First half: ask the new build, on a thread, while everything goes on.
    pub(super) fn ask_reload(&mut self, asked: SyncSender<Option<Reply>>) {
        if self.reload.is_some() {
            let _ = asked.send(Some(Reply::err("ph is being reloaded already")));
            return;
        }
        let sketch = serde_json::to_vec(&self.hand(false)).unwrap_or_default();
        self.reload = Some((asked, false));
        let tx = self.tx.clone();
        std::thread::spawn(move || tx.send(Msg::Checked(check(sketch))));
    }

    pub(super) fn checked(&mut self, r: Result<(), String>) {
        match (r, &mut self.reload) {
            (Ok(()), Some(r)) => r.1 = true,
            (Err(e), Some(_)) => {
                let _ = self.reload.take().map(|r| r.0.send(Some(Reply::err(format!("not reloaded, everything runs on as it was: {e}")))));
            }
            _ => {}
        }
    }

    /// Second half, once the new build has said that it can. It does not come back,
    /// unless ph was told to stop meanwhile. Whatever goes wrong from here on ends
    /// in a restart that brings the layout back.
    pub(super) fn hand_over(&mut self, rx: &Receiver<Msg>) {
        self.log(serde_json::json!({"op": "reload"}));
        // What a popup runs would have no place after a restart: as C-a c, it
        // gets a tab. ph's own popups and lists close.
        if let Some(p) = self.popup.as_mut().filter(|p| p.kind == Kind::Asked) {
            p.kind = Kind::Quick;
        }
        self.take_out(None);
        self.close_popup();
        self.save();
        let mut out = BTreeMap::new();
        // From here on who connects waits for the new build. Then the clients are
        // told, and each closes its connection when it has sent all he typed. The
        // programs get that before their readers stop.
        pty::STOPPING.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(a) = &self.accepting {
            pty::interrupt(self.cfg.own.1, a);
        }
        self.drain(rx, &mut out, |c| c.accepting.as_ref().is_none_or(|a| a.is_finished()));
        for c in &self.ui {
            c.sub.push(&frame(b'J', br#"{"reload":true}"#));
        }
        let _ = self.reload.take().map(|r| r.0.send(Some(Reply::ok())));
        self.drain(rx, &mut out, |c| c.ui.is_empty() && c.panes.values().all(|p| p.input.empty()));
        self.panes.values().for_each(|p| pty::interrupt(p.master.as_raw_fd(), &p.reader));
        self.drain(rx, &mut out, |c| c.panes.values().all(|p| p.reader.is_finished()));
        if self.shutting.is_some() {
            return;
        }
        self.dying.iter().for_each(|d| pty::kill_group(d.0, libc::SIGKILL));
        let e = self.pass_on().unwrap_or_else(|e| e);
        eprintln!("ph: cannot hand over: {e}");
        self.restart();
    }

    /// Go on as ever until `done`, and through all that is in by then.
    fn drain(&mut self, rx: &Receiver<Msg>, out: &mut BTreeMap<PaneId, (Vec<u8>, i32)>, done: impl Fn(&Core) -> bool) {
        let until = Instant::now() + DRAIN;
        loop {
            let last = done(self) || Instant::now() > until;
            while let Ok(m) = rx.try_recv() {
                self.take_in(m, out);
            }
            self.flush_output(out);
            if last {
                return;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
    }

    fn hand(&mut self, whole: bool) -> Handover {
        let saved = self.saved();
        let (lock, listener) = self.cfg.own;
        Handover { v: HANDOVER, saved, lock, listener, panes: self.panes.iter_mut().map(|(id, p)| (*id, hand_pane(p, whole))).collect() }
    }

    /// Write the handover and become the new build; returns why that failed. The
    /// file has no name: it holds what is on the screens, and must not stay.
    fn pass_on(&mut self) -> Result<String, String> {
        let h = self.hand(true);
        let path = format!("{}.handover", self.cfg.state_path);
        let mut f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).mode(0o600).open(&path).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&path);
        f.write_all(&serde_json::to_vec(&h).map_err(|e| e.to_string())?).and_then(|_| f.rewind()).map_err(|e| e.to_string())?;
        h.fds().chain([f.as_raw_fd()]).for_each(|fd| pty::inherit(fd, true));
        Ok(become_ph(&self.cfg.sock_path, &self.cfg.state_path, &self.cfg.log_path, Some(f.as_raw_fd())))
    }

    pub(super) fn restart(&self) -> ! {
        restart(&self.cfg.sock_path, &self.cfg.state_path, &self.cfg.log_path)
    }
}

/// Run the ph at our path in place of this one. Returns only why it cannot.
fn become_ph(sock: &str, state: &str, log: &str, handover: Option<RawFd>) -> String {
    pty::lower_file_limit(); // it raises it again, and must know what programs get
    let mut cmd = Command::new(std::env::current_exe().unwrap_or_default());
    cmd.args(["daemon", sock, state]).args(Some(log).filter(|l| !l.is_empty())).arg("restore").env_remove(VAR);
    cmd.envs(handover.map(|fd| (VAR, fd.to_string()))).exec().to_string()
}

/// An ordinary restart, when a handover has failed: every descriptor goes, and
/// with the ptys the programs; then as if the daemon had died and was started.
pub fn restart(sock: &str, state: &str, log: &str) -> ! {
    eprintln!("ph: restarting instead; the layout comes back, what ran in the panes does not");
    (3..10240).for_each(|fd| pty::inherit(fd, false));
    eprintln!("ph: cannot start again: {}", become_ph(sock, state, log, None));
    std::process::exit(1);
}

// ---- the new build ----

impl Handover {
    fn read(mut from: impl Read) -> Result<Handover, String> {
        let mut b = Vec::new();
        from.read_to_end(&mut b).map_err(|e| e.to_string())?;
        // The number first: another format may not even parse.
        let v: serde_json::Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
        if v["v"] != HANDOVER {
            return Err(format!("it reads handovers of kind {HANDOVER} and this one is of kind {}", v["v"]));
        }
        serde_json::from_value(v).map_err(|e| e.to_string())
    }

    /// What the ph before this one left for it, if this start is a reload. If that
    /// cannot be read it is an ordinary restart.
    pub fn take(sock: &str, state: &str, log: &str) -> Option<Handover> {
        let fd: RawFd = std::env::var(VAR).ok()?.parse().unwrap_or(-1);
        // SAFETY: the daemon has no other thread yet, and the old build left this
        // descriptor open for us alone.
        let f = unsafe {
            std::env::remove_var(VAR);
            (fd > 2).then(|| std::fs::File::from_raw_fd(fd))
        };
        let h = f.ok_or("no handover".to_string()).and_then(Handover::read).unwrap_or_else(|e| {
            eprintln!("ph: cannot take over: {e}");
            restart(sock, state, log)
        });
        h.fds().for_each(|fd| pty::inherit(fd, false));
        Some(h)
    }

    fn fds(&self) -> impl Iterator<Item = RawFd> {
        [self.lock, self.listener].into_iter().chain(self.panes.values().map(|p| p.master))
    }

    /// The lock and the listening socket. To be called once.
    pub fn own(&self) -> (OwnedFd, OwnedFd) {
        pty::waits(self.listener, true);
        // SAFETY: the old build left them open for us alone.
        unsafe { (OwnedFd::from_raw_fd(self.lock), OwnedFd::from_raw_fd(self.listener)) }
    }
}

/// `ph handover-check`: the daemon that runs asks a new build whether it can take
/// over, before it stops anything.
pub fn handover_check() -> i32 {
    let r = Handover::read(std::io::stdin());
    println!("{}", r.as_ref().err().map_or("ok", |e| e));
    r.is_err() as i32
}
