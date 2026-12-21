// The client: a thin pipe between the owner's terminal and the daemon. It
// puts the terminal in raw mode on the alternate screen with the richest
// input it offers, tells the daemon its size, writes what the daemon draws
// and forwards what is typed. All drawing happens in the daemon.
use crate::proto::{self, frame};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

/// Where the daemon keeps everything (`PH_DIR`, else `~/.ph`).
pub fn dir() -> String {
    std::env::var("PH_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| format!("{}/.ph", std::env::var("HOME").unwrap_or_default()))
}

/// The daemon's socket (`PH_SOCK`, else `~/.ph/ph.sock`).
pub fn sock() -> String {
    std::env::var("PH_SOCK").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{}/ph.sock", dir()))
}

/// Start the daemon in the background if nothing answers on the socket. It
/// gets its own session and no terminal, so closing this terminal (and its
/// SIGHUP) leaves it running. It restores the last layout if there is one.
pub fn ensure_daemon() -> Result<(), String> {
    let sock = sock();
    if UnixStream::connect(&sock).is_ok() {
        return Ok(());
    }
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| format!("cannot make {d}: {e}"))?;
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700));
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let log = std::fs::OpenOptions::new().create(true).append(true).open(format!("{d}/daemon.log")).map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(["daemon", &sock, &format!("{d}/layout.json"), &format!("{d}/log.jsonl"), "restore"])
        .current_dir(std::env::var("HOME").unwrap_or_else(|_| "/".into()))
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log);
    use std::os::unix::process::CommandExt;
    // SAFETY: setsid is async-signal-safe.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    cmd.spawn().map_err(|e| format!("cannot start the daemon: {e}"))?;
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if UnixStream::connect(&sock).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(format!("the daemon did not answer on {sock}; see {d}/daemon.log"))
}

// ---- the terminal ----

static SAVED: OnceLock<libc::termios> = OnceLock::new();
static KITTY: OnceLock<bool> = OnceLock::new();
static SIG_W: AtomicI32 = AtomicI32::new(-1);

const SETUP: &str = "\x1b[?1049h\x1b[?2004h\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[?1004h\x1b[H\x1b[2J";
const TEARDOWN: &str = "\x1b[?1004l\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?2004l\x1b[0 q\x1b[?25h\x1b[0m\x1b[?1049l";

/// Put the terminal back as we found it. Safe to call twice, and from a
/// panic or a signal path.
fn restore() {
    let keys = if *KITTY.get().unwrap_or(&false) { "\x1b[<u" } else { "\x1b[>4m" };
    let mut out = std::io::stdout();
    let _ = out.write_all(format!("{keys}{TEARDOWN}").as_bytes());
    let _ = out.flush();
    if let Some(t) = SAVED.get() {
        // SAFETY: tcsetattr with the termios read from this terminal at start.
        // TCSANOW: draining output could wait for ever on a closed terminal.
        unsafe { libc::tcsetattr(0, libc::TCSANOW, t) };
    }
}

extern "C" fn on_signal(sig: libc::c_int) {
    let fd = SIG_W.load(Ordering::Relaxed);
    let b = sig as u8;
    // SAFETY: write(2) is async-signal-safe; one byte from a local.
    unsafe { libc::write(fd, (&b as *const u8).cast(), 1) };
}

fn size() -> (u16, u16) {
    // SAFETY: winsize is plain data; TIOCGWINSZ fills it.
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) };
    (ws.ws_col.max(1), ws.ws_row.max(1))
}

/// Ask the terminal whether it speaks the kitty keyboard protocol, with
/// device attributes as the end marker (every terminal answers those).
/// Returns whether it does and any typing that arrived meanwhile.
fn probe() -> (bool, Vec<u8>) {
    let mut out = std::io::stdout();
    let _ = out.write_all(b"\x1b[?u\x1b[c");
    let _ = out.flush();
    let mut got = Vec::new();
    let until = Instant::now() + Duration::from_millis(500);
    while Instant::now() < until {
        let mut p = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
        let left = until.saturating_duration_since(Instant::now()).as_millis() as i32;
        // SAFETY: one valid pollfd.
        if unsafe { libc::poll(&mut p, 1, left.max(1)) } <= 0 {
            break;
        }
        let mut b = [0u8; 1024];
        // SAFETY: read into a local buffer.
        let n = unsafe { libc::read(0, b.as_mut_ptr().cast(), b.len()) };
        if n <= 0 {
            break;
        }
        got.extend_from_slice(&b[..n as usize]);
        if find_reply(&got, b'c').is_some() {
            break;
        }
    }
    let kitty = find_reply(&got, b'u').is_some();
    let mut rest = got;
    for f in [b'u', b'c'] {
        if let Some((a, b)) = find_reply(&rest, f) {
            rest.drain(a..b);
        }
    }
    (kitty, rest)
}

/// The span of a `CSI ? ... <f>` reply in `b`.
fn find_reply(b: &[u8], f: u8) -> Option<(usize, usize)> {
    let mut i = 0;
    while i + 3 <= b.len() {
        if b[i..].starts_with(b"\x1b[?") {
            let mut j = i + 3;
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == b';') {
                j += 1;
            }
            if j < b.len() && b[j] == f {
                return Some((i, j + 1));
            }
        }
        i += 1;
    }
    None
}

/// Attach to the daemon: the whole screen, or with `pane` that one pane
/// passed straight through. Returns the exit code.
pub fn attach(pane: Option<&str>) -> i32 {
    let sock = sock();
    let mut s = match UnixStream::connect(&sock) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("ph: cannot reach the daemon on {sock}: {e}");
            return 1;
        }
    };
    // SAFETY: isatty and tcgetattr on fd 0 with a termios we own.
    let mut t: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::isatty(0) } == 0 || unsafe { libc::tcgetattr(0, &mut t) } != 0 {
        eprintln!("ph: attach needs a terminal");
        return 1;
    }
    let _ = SAVED.set(t);
    let mut raw = t;
    // SAFETY: cfmakeraw edits our copy; tcsetattr applies it.
    unsafe {
        libc::cfmakeraw(&mut raw);
        libc::tcsetattr(0, libc::TCSAFLUSH, &raw);
    }
    std::panic::set_hook(Box::new(|i| {
        restore();
        eprintln!("ph: {i}");
    }));
    let mut fds = [0; 2];
    // SAFETY: pipe fills two fds; the handler only writes to the second.
    unsafe {
        libc::pipe(fds.as_mut_ptr());
        libc::fcntl(fds[1], libc::F_SETFL, libc::O_NONBLOCK);
    }
    SIG_W.store(fds[1], Ordering::Relaxed);
    for sig in [libc::SIGWINCH, libc::SIGTERM, libc::SIGHUP, libc::SIGINT, libc::SIGQUIT] {
        // SAFETY: installing a handler that only calls write(2).
        unsafe { libc::signal(sig, on_signal as *const () as libc::sighandler_t) };
    }

    let (kitty, early) = probe();
    let _ = KITTY.set(kitty);
    let keys = if kitty { "\x1b[>1u" } else { "\x1b[>4;2m" };
    let mut out = std::io::stdout();
    let _ = out.write_all(format!("{SETUP}{keys}").as_bytes());
    let _ = out.flush();

    let (cols, rows) = size();
    let ascii = std::env::var("PH_ASCII").is_ok_and(|v| v == "1")
        || ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
            .is_some_and(|v| !v.to_lowercase().replace('-', "").contains("utf8"));
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let req = serde_json::json!({"op": "ui", "cols": cols, "rows": rows, "pane": pane.unwrap_or(""), "ascii": ascii, "cwd": cwd});
    let _ = s.write_all(&frame(b'J', req.to_string().as_bytes()));
    if !early.is_empty() {
        let _ = s.write_all(&frame(b'I', &early));
    }
    let why = pump(&mut s, fds[0]);
    restore();
    match why {
        Ok(msg) => {
            let _ = writeln!(std::io::stdout(), "{msg}"); // the terminal may be gone
            0
        }
        Err(e) => {
            eprintln!("ph: {e}");
            1
        }
    }
}

/// Copy bytes both ways until the daemon closes (a detach) or a signal.
fn pump(s: &mut UnixStream, sig_r: i32) -> Result<String, String> {
    let mut inb: Vec<u8> = Vec::new();
    let mut out = std::io::stdout();
    let mut first = true;
    loop {
        let mut p = [
            libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: s.as_raw_fd(), events: libc::POLLIN, revents: 0 },
            libc::pollfd { fd: sig_r, events: libc::POLLIN, revents: 0 },
        ];
        // SAFETY: three valid pollfds; no timeout, so an idle client sleeps.
        if unsafe { libc::poll(p.as_mut_ptr(), 3, -1) } < 0 {
            continue; // EINTR from a signal; the pipe has it
        }
        if p[2].revents != 0 {
            let mut b = [0u8; 16];
            // SAFETY: read into a local buffer.
            let n = unsafe { libc::read(sig_r, b.as_mut_ptr().cast(), b.len()) };
            for &sig in &b[..n.max(0) as usize] {
                if sig as i32 == libc::SIGWINCH {
                    let (cols, rows) = size();
                    let r = serde_json::json!({"op": "ui-size", "cols": cols, "rows": rows});
                    let _ = s.write_all(&frame(b'J', r.to_string().as_bytes()));
                } else {
                    return Ok(format!("ph: stopped by signal {sig}"));
                }
            }
        }
        if p[0].revents != 0 {
            let mut b = [0u8; 4096];
            // SAFETY: read into a local buffer.
            let n = unsafe { libc::read(0, b.as_mut_ptr().cast(), b.len()) };
            if n <= 0 {
                return Ok("ph: the terminal went away".into());
            }
            if s.write_all(&frame(b'I', &b[..n as usize])).is_err() {
                return Ok("[detached]".into());
            }
        }
        if p[1].revents != 0 {
            let mut b = [0u8; 64 << 10];
            let n = match s.read(&mut b) {
                Ok(0) | Err(_) => return Ok("[detached]".into()),
                Ok(n) => n,
            };
            inb.extend_from_slice(&b[..n]);
            while inb.len() >= 5 {
                let len = u32::from_be_bytes([inb[1], inb[2], inb[3], inb[4]]) as usize;
                if len > proto::MAX_FRAME {
                    return Err("bad frame from the daemon".into());
                }
                if inb.len() < 5 + len {
                    break;
                }
                let payload = &inb[5..5 + len];
                match inb[0] {
                    b'O' | b'R' => {
                        let _ = out.write_all(payload);
                    }
                    b'J' if first => {
                        let v: serde_json::Value = serde_json::from_slice(payload).unwrap_or_default();
                        if v["ok"] != true {
                            return Err(v["err"].as_str().unwrap_or("the daemon refused").to_string());
                        }
                    }
                    _ => {}
                }
                first = false;
                inb.drain(..5 + len);
            }
            let _ = out.flush();
        }
    }
}
