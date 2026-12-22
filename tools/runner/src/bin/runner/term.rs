// The real client in a real pty, as the owner runs it, and the ph commands
// as an agent runs them. What a client drew is read back through the real
// emulator: its bytes go through the hidden `ph screen-text`, a fresh
// libghostty-vt terminal of the pty's size, which prints every cell.
//
//   term N COLS ROWS [@own] [ph args...]  start `ph [args]` in a pty; @own gives it
//                                  its own socket and folder (so `ph` starts a daemon)
//   termkeys N keys...             what the outer terminal sends for keys (as keys)
//   termraw N "bytes"              raw bytes from the outer terminal (mouse, focus)
//   termpaste N "text"             a bracketed paste
//   termsize N COLS ROWS           resize the pty (the client gets SIGWINCH)
//   termkill N SIG                 signal the client process
//   termclose N                    close the terminal (the client's session gets SIGHUP)
//   samescreen N M                 the two clients' drawn screens are identical, cell for cell
//   phrun NAME [@own|@N] args...   run `ph args` and wait; NAME.out NAME.err NAME.code
//   phbg NAME [@own|@N] args...    the same in the background; NAME.code is "" until it ends
//
// Keys for term N: N.row.Y, N.screen, N.cursor, N.cursor_visible, N.sgr.X.Y
// (the SGR of one cell), N.modes, N.tty (raw or cooked), N.alive, N.code,
// N.bells (BEL bytes the client wrote), N.title (the last window title) and
// N.clip (the last clipboard write, OSC 52, decoded).
use crate::daemon::{Daemon, Keys, Proc, SOCK_N, env_or, sock_prefix};
use crate::proto::Snap;
use crate::wf::{Step, outer_key, settle};
use ph_tools::{b64_decode, lossy, quote};
use serde_json::Value;
use std::ffi::CStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

pub struct Term {
    master: Mutex<Option<Arc<File>>>, // None once closed
    proc: Arc<Proc>,
    seen: Mutex<Seen>,
    composed: bool, // the whole screen, not one pane passed through
}

struct Seen {
    out: Vec<u8>,
    cols: i64,
    rows: i64,
}

#[derive(Clone)]
pub struct Own {
    sock: String,
    dir: String,
}

pub fn ph_bin() -> String {
    std::env::var("PH_BIN").ok().filter(|b| !b.is_empty()).unwrap_or_else(|| {
        let b = std::path::absolute("target/release/ph").unwrap_or_default();
        b.to_string_lossy().into_owned()
    })
}

fn set_size(f: &File, cols: i64, rows: i64) {
    let ws = libc::winsize { ws_row: rows as u16, ws_col: cols as u16, ws_xpixel: 0, ws_ypixel: 0 };
    // SAFETY: TIOCSWINSZ reads a winsize.
    unsafe { libc::ioctl(f.as_raw_fd(), libc::TIOCSWINSZ, &ws) };
}

fn open_pty() -> io::Result<(File, File)> {
    // Non-blocking, so no thread sits in a read that would keep the terminal
    // open after it is closed.
    let open = |path: &str, flags| OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY | flags).open(path);
    let m = open("/dev/ptmx", libc::O_NONBLOCK)?;
    let mut name = [0u8; 128];
    // SAFETY: three ioctls on the pty master; the last writes at most 128 bytes.
    let r = unsafe {
        let fd = m.as_raw_fd();
        libc::ioctl(fd, libc::TIOCPTYGRANT as _) | libc::ioctl(fd, libc::TIOCPTYUNLK as _) | libc::ioctl(fd, libc::TIOCPTYGNAME as _, name.as_mut_ptr())
    };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    let s = open(&CStr::from_bytes_until_nul(&name).unwrap_or_default().to_string_lossy(), 0)?;
    Ok((m, s))
}

/// Wait up to `ms` for the pty to be ready.
pub fn ready(f: &File, events: i16, ms: i32) {
    let mut p = libc::pollfd { fd: f.as_raw_fd(), events, revents: 0 };
    // SAFETY: one valid pollfd.
    unsafe { libc::poll(&mut p, 1, ms) };
}

/// Write everything, waiting while the pty is full.
pub fn write_all(mut f: &File, mut b: &[u8]) -> Result<(), String> {
    while !b.is_empty() {
        match f.write(b) {
            Ok(n) => b = &b[n..],
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => ready(f, libc::POLLOUT, 20),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

pub fn find(b: &[u8], what: &str) -> Option<usize> {
    b.windows(what.len()).position(|w| w == what.as_bytes())
}

/// What stands between the last `start` and the string terminator after it.
fn last_osc<'a>(b: &'a [u8], start: &str) -> Option<&'a [u8]> {
    let i = b.windows(start.len()).rposition(|w| w == start.as_bytes())?;
    let rest = &b[i + start.len()..];
    find(rest, "\x1b\\").map(|j| &rest[..j])
}

/// Keep what the client writes, until the terminal is closed or it ends.
fn read_master(master: Weak<File>, t: Arc<Term>) {
    let mut buf = vec![0u8; 64 << 10];
    while let Some(m) = master.upgrade() {
        ready(&m, libc::POLLIN, 20);
        let n = match (&*m).read(&mut buf) {
            Ok(0) => return,
            Ok(n) => n,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => continue,
            Err(_) => return,
        };
        let q = &buf[..n];
        t.seen.lock().unwrap().out.extend_from_slice(q);
        answer(&m, q);
    }
}

/// Answer the client's questions in `q` the way Ghostty does, with colours
/// and a cell size of our own so a test can tell them from the emulator
/// library's defaults.
pub fn answer(m: &File, q: &[u8]) {
    for (ask, answer) in [
        ("\x1b[?u", "\x1b[?0u"),
        ("\x1b]10;?", "\x1b]10;rgb:c0c0/c0c0/c0c0\x1b\\"),
        ("\x1b]11;?", "\x1b]11;rgb:1010/2020/3030\x1b\\"),
        ("\x1b]12;?", "\x1b]12;rgb:ffff/cccc/0000\x1b\\"),
        ("\x1b]4;1;?", "\x1b]4;1;rgb:d6d6/3232/3232\x1b\\"),
        ("\x1b[16t", "\x1b[6;33;16t"),
        ("\x1b[c", "\x1b[?62;22c"),
    ] {
        if find(q, ask).is_some() {
            let _ = write_all(m, answer.as_bytes());
        }
    }
}

/// Start a program with a new pty of this size as its terminal.
pub fn spawn_in_pty(mut cmd: Command, cols: i64, rows: i64) -> Result<(File, Arc<Proc>), String> {
    let (m, s) = open_pty().map_err(|e| format!("pty: {e}"))?;
    set_size(&m, cols, rows);
    let slave = || s.try_clone().map_err(|e| e.to_string());
    cmd.stdin(slave()?).stdout(slave()?).stderr(slave()?);
    // SAFETY: the closure only calls async-signal-safe functions.
    unsafe {
        cmd.pre_exec(|| {
            // New session, and the pty (now fd 0) as its controlling terminal.
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = cmd.spawn().map_err(|e| e.to_string())?;
    // Our copies of the client's side of the pty close here (cmd holds
    // three), or the terminal would never see the client leave.
    Ok((m, Proc::watch(child)))
}

impl Term {
    fn master(&self) -> Result<Arc<File>, String> {
        self.master.lock().unwrap().clone().ok_or_else(|| "the terminal is closed".into())
    }

    /// The client's bytes through a real emulator of the pty's size.
    fn screen(&self) -> Result<Value, String> {
        let (b, cols, rows) = {
            let s = self.seen.lock().unwrap();
            (s.out.clone(), s.cols, s.rows)
        };
        let mut c = Command::new(ph_bin())
            .args(["screen-text", &cols.to_string(), &rows.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("screen-text: {e}"))?;
        // It reads everything before it prints, so writing first cannot block for good.
        if let Some(mut i) = c.stdin.take() {
            let _ = i.write_all(&b);
        }
        let o = c.wait_with_output().map_err(|e| format!("screen-text: {e}"))?;
        if !o.status.success() {
            return Err(format!("screen-text: {}", o.status));
        }
        serde_json::from_slice(&o.stdout).map_err(|e| e.to_string())
    }

    fn keys(&self, name: &str, m: &mut Keys) {
        let v = match self.screen() {
            Ok(v) => v,
            Err(e) => {
                m.insert(format!("{name}.error"), e);
                return;
            }
        };
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        let rows: Vec<String> = list(&v["rows"]).iter().map(text).collect();
        m.insert(format!("{name}.screen"), rows.join("\n"));
        for (y, r) in rows.into_iter().enumerate() {
            m.insert(format!("{name}.row.{y}"), r);
        }
        for (y, r) in list(&v["styles"]).iter().enumerate() {
            for (x, c) in list(r).iter().enumerate() {
                m.insert(format!("{name}.sgr.{x}.{y}"), text(c));
            }
        }
        if let [x, y] = &list(&v["cursor"])[..] {
            m.insert(format!("{name}.cursor"), format!("{x},{y}"));
        }
        m.insert(format!("{name}.cursor_visible"), v["cursor_visible"].to_string());
        m.insert(format!("{name}.modes"), text(&v["modes"]));
        // SAFETY: termios is plain data, zero if the terminal is closed.
        let mut tio: libc::termios = unsafe { std::mem::zeroed() };
        if let Ok(f) = self.master() {
            // SAFETY: tcgetattr fills the termios it is given.
            unsafe { libc::tcgetattr(f.as_raw_fd(), &mut tio) };
        }
        let cooked = tio.c_lflag & libc::ICANON != 0 && tio.c_lflag & libc::ECHO != 0;
        m.insert(format!("{name}.tty"), if cooked { "cooked" } else { "raw" }.into());
        m.insert(format!("{name}.code"), self.proc.code());
        let s = self.seen.lock().unwrap();
        m.insert(format!("{name}.bells"), s.out.iter().filter(|b| **b == 7).count().to_string());
        if let Some(t) = last_osc(&s.out, "\x1b]2;") {
            m.insert(format!("{name}.title"), lossy(t));
        }
        // The last clipboard write (OSC 52) the client sent its terminal, decoded.
        let clip = last_osc(&s.out, "\x1b]52;c;").map_or(Vec::new(), b64_decode);
        m.insert(format!("{name}.clip"), lossy(&clip));
        m.insert(format!("{name}.alive"), self.proc.alive().to_string());
    }
}

/// An own daemon's name at the start of the arguments, and the rest.
fn target(args: &[String]) -> (&str, &[String]) {
    match args.first() {
        Some(a) if a.starts_with('@') => (a, &args[1..]),
        _ => ("", args),
    }
}

impl Daemon {
    /// The ph binary with the test daemon's socket (or an own one), and fakes for panes.
    pub fn ph_command(&self, target: &str, args: &[String]) -> Command {
        let (mut sock, mut dir) = (self.sock.clone(), self.dir.clone());
        if !target.is_empty() {
            let mut owns = self.owns.lock().unwrap();
            let n = owns.len() + SOCK_N.load(Ordering::SeqCst) * 10;
            let o = owns.entry(target.into()).or_insert_with(|| Own {
                sock: format!("{}/.{}-{}-own{n}.sock", env_or("HOME", ""), sock_prefix(), std::process::id()),
                dir: format!("{}/own-{}", self.dir, target.trim_start_matches('@')),
            });
            (sock, dir) = (o.sock.clone(), o.dir.clone());
        }
        let mut cmd = Command::new(ph_bin());
        for (k, _) in std::env::vars_os() {
            let n = k.to_string_lossy();
            if n.starts_with("PH_") || n.starts_with("TMUX") || n.starts_with("LC_") {
                cmd.env_remove(&k);
            }
        }
        cmd.args(args).current_dir(&self.dir).env("PH_SOCK", sock).env("PH_DIR", dir);
        cmd.env("PH_DEFAULT_CMD", format!("{} sh", self.fake)).env("TERM", "xterm-256color").env("LANG", "en_US.UTF-8");
        cmd
    }

    fn start_term(&self, name: &str, cols: i64, rows: i64, args: &[String]) -> Result<(), String> {
        let (target, args) = target(args);
        let (m, proc) = spawn_in_pty(self.ph_command(target, args), cols, rows)?;
        let m = Arc::new(m);
        let weak = Arc::downgrade(&m);
        let t = Arc::new(Term {
            master: Mutex::new(Some(m)),
            proc,
            seen: Mutex::new(Seen { out: Vec::new(), cols, rows }),
            composed: args.is_empty(),
        });
        self.terms.lock().unwrap().insert(name.into(), t.clone());
        std::thread::spawn(move || read_master(weak, t));
        Ok(())
    }

    fn term(&self, name: &str) -> Result<Arc<Term>, String> {
        self.terms.lock().unwrap().get(name).cloned().ok_or_else(|| format!("no client {name}"))
    }

    /// Add the drawn screen of every client the step names.
    pub fn term_keys(&self, text: &str, m: &mut Keys) {
        let terms = self.terms.lock().unwrap().clone();
        for (name, t) in terms.iter().filter(|(n, _)| text.contains(&format!("{n}."))) {
            t.keys(name, m);
        }
        m.extend(self.cmd_out.lock().unwrap().clone());
    }

    /// What must hold on every live client's drawn screen once it has caught
    /// up with the daemon: the tab bar on row 0, exactly one focused border,
    /// and every focused corner closed inside the window.
    pub fn drawn_invariants(&self, s: &Snap) -> Vec<String> {
        let mut bad = Vec::new();
        let terms = self.terms.lock().unwrap().clone();
        for (name, t) in &terms {
            let (cols, rows) = {
                let s = t.seen.lock().unwrap();
                (s.cols, s.rows)
            };
            if !t.composed || !t.proc.alive() || s.tabs.is_empty() || (cols, rows) != (s.cols, s.rows) || s.clients == 0 {
                continue;
            }
            let mut m = Keys::new();
            t.keys(name, &mut m);
            let screen: Vec<Vec<char>> = (0..rows).map(|y| m.get(&format!("{name}.row.{y}")).map_or(Vec::new(), |r| r.chars().collect())).collect();
            if !screen.first().is_some_and(|r| r.starts_with(&[' ', '1', ' '])) {
                let row0 = m.get(&format!("{name}.row.0")).cloned().unwrap_or_default();
                bad.push(format!("client {name}: row 0 is not the tab bar: {}", quote(row0.as_bytes())));
                continue;
            }
            let active = "38;2;43;183;253";
            let is = |x: i64, y: i64, ch: char| {
                screen[y as usize].get(x as usize) == Some(&ch) && m.get(&format!("{name}.sgr.{x}.{y}")).is_some_and(|s| s.contains(active))
            };
            let cells = (0..rows).flat_map(|y| (0..cols).map(move |x| (x, y)));
            let corners: Vec<(i64, i64)> = cells.filter(|(x, y)| is(*x, *y, '╭')).collect();
            let [(x0, y0)] = corners[..] else {
                bad.push(format!("client {name}: {} focused borders drawn, want 1", corners.len()));
                continue;
            };
            if y0 < 1 || !(y0 + 1..rows - 1).any(|y| is(x0, y, '╰')) {
                bad.push(format!("client {name}: the focused border at {x0},{y0} is not closed inside the window"));
            }
        }
        bad
    }

    fn run_ph(&self, name: &str, args: &[String], wait: bool) -> Result<(), String> {
        let (target, args) = target(args);
        let args: Vec<String> = args.iter().map(|a| if a == "fake" { self.fake.clone() } else { a.clone() }).collect();
        let mut cmd = self.ph_command(target, &args);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let (mut so, mut se) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
        let p = Proc::watch(child);
        self.cmd_out.lock().unwrap().insert(format!("{name}.code"), String::new());
        let (done, finished) = channel();
        let (q, cmd_out, name) = (p.clone(), self.cmd_out.clone(), name.to_string());
        std::thread::spawn(move || {
            let err = std::thread::spawn(move || {
                let mut b = Vec::new();
                let _ = se.read_to_end(&mut b);
                b
            });
            let mut out = Vec::new();
            let _ = so.read_to_end(&mut out);
            let err = err.join().unwrap_or_default();
            q.wait(Duration::MAX);
            let mut m = cmd_out.lock().unwrap();
            m.insert(format!("{name}.out"), lossy(&out).trim_end_matches('\n').into());
            m.insert(format!("{name}.err"), lossy(&err));
            m.insert(format!("{name}.code"), q.code());
            let _ = done.send(());
        });
        if !wait {
            self.bg.lock().unwrap().push(p);
            return Ok(());
        }
        finished.recv_timeout(Duration::from_secs(15)).map_err(|_| {
            let _ = p.signal(libc::SIGKILL);
            format!("ph {} did not finish in 15 s", args.join(" "))
        })
    }

    pub fn term_step(&self, st: &Step) -> Result<(), String> {
        let what = st.arg(0);
        match what.as_str() {
            "term" => return self.start_term(&st.arg(1), st.num(2), st.num(3), &st.args(4)),
            "phrun" | "phbg" => return self.run_ph(&st.arg(1), &st.args(2), what == "phrun"),
            _ => {}
        }
        let t = self.term(&st.arg(1))?;
        match what.as_str() {
            "samescreen" => {
                let u = self.term(&st.arg(2))?;
                settle(self, |_| {
                    let (mut a, mut b) = (Keys::new(), Keys::new());
                    t.keys("x", &mut a);
                    u.keys("x", &mut b);
                    let empty = String::new();
                    a.iter()
                        .filter(|(k, _)| k.contains(".row.") || k.contains(".sgr.") || *k == "x.cursor")
                        .map(|(k, v)| (k, v, b.get(k).unwrap_or(&empty)))
                        .find(|(_, v, w)| v != w)
                        .map(|(k, v, w)| format!("the screens differ at {k}: {} against {}", quote(v.as_bytes()), quote(w.as_bytes())))
                        .into_iter()
                        .collect()
                })
            }
            "termkeys" => {
                let b: Vec<u8> = st.args(2).iter().flat_map(|k| outer_key(k)).collect();
                write_all(&*t.master()?, &b)
            }
            "termraw" => write_all(&*t.master()?, st.raw(2)),
            "termpaste" => write_all(&*t.master()?, &[b"\x1b[200~", st.raw(2), b"\x1b[201~"].concat()),
            "termsize" => {
                let (cols, rows) = (st.num(2), st.num(3));
                {
                    let mut s = t.seen.lock().unwrap();
                    (s.cols, s.rows) = (cols, rows);
                }
                if let Ok(m) = t.master() {
                    set_size(&m, cols, rows);
                }
                Ok(())
            }
            "termkill" => t.proc.signal(st.num(2) as i32),
            _ => {
                // termclose: the reader lets go within 20 ms, and that closes the pty.
                t.master.lock().unwrap().take();
                if t.proc.wait(Duration::from_secs(3)) { Ok(()) } else { Err("the client did not end when its terminal closed".into()) }
            }
        }
    }

    pub fn close_terms(&self) {
        for t in self.terms.lock().unwrap().values() {
            let _ = t.proc.signal(libc::SIGKILL);
            t.master.lock().unwrap().take();
        }
        for p in self.bg.lock().unwrap().iter() {
            let _ = p.signal(libc::SIGKILL);
        }
        let owns = self.owns.lock().unwrap().clone();
        for (target, o) in owns {
            let _ = self.run_ph("cleanup", &[target, "kill-server".into()], true);
            let _ = std::fs::remove_file(format!("{}.lock", o.sock));
            let _ = std::fs::remove_file(o.sock);
        }
    }
}
