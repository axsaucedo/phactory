// The socket side: refuse to replace a live daemon, accept connections, read
// one request per connection with a deadline and a size limit, hand it to the
// core, write the reply. A subscribe connection becomes a stream.
pub use crate::core::reload::handover_check;
use crate::core::reload::{self, Handover};
use crate::core::{Config, Core, Msg};
use crate::proto::{self, ReadErr, Reply, Req};
use crate::pty::{self, Reading};
use std::io::Read;
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, sync_channel};
use std::time::{Duration, Instant};

/// A connection that has not sent a whole request by then is closed.
const REQUEST_DEADLINE: Duration = Duration::from_secs(5);
/// How long a new daemon waits for one that is stopping.
const LOCK_WAIT: Duration = Duration::from_secs(2);
/// How long one that has only just connected has when the daemon is reloaded.
const LAST_CALL: Duration = Duration::from_millis(50);
/// Connections being served at once; more are closed at once.
const MAX_CONNS: usize = 512;

pub struct Args {
    pub sock: String,
    pub state: String,
    pub log: String,
    pub restore: bool,
}

pub fn run(a: Args) -> i32 {
    // Block the stop signals and SIGCHLD before any thread exists, so only the
    // signal thread below sees them. A child inherits the mask, so pty::spawn
    // clears it for pane programs.
    // SAFETY: sigset_t is plain data, filled by sigemptyset/sigaddset.
    let mut set: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: valid pointer to a sigset_t we own.
    unsafe {
        libc::sigemptyset(&mut set);
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGCHLD] {
            libc::sigaddset(&mut set, s);
        }
        // Without a handler a SIGCHLD is dropped, not kept for sigwait. This
        // one never runs.
        extern "C" fn never(_: libc::c_int) {}
        libc::signal(libc::SIGCHLD, never as *const () as libc::sighandler_t);
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
    }

    let handover = Handover::take(); // after a `ph reload`; first, since it brings the file limit
    pty::raise_file_limit();
    let dir = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_else(|_| "/".into());
    let default_argv: Vec<String> = std::env::var("PH_DEFAULT_CMD")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(|c| c.split_whitespace().map(String::from).collect())
        // A new pane runs the owner's shell as a login, interactive shell.
        .unwrap_or_else(|| vec![std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into()), "-l".into(), "-i".into()]);
    let num = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(d);
    let mut cfg = Config {
        state_path: a.state.clone(),
        log_path: a.log.clone(),
        sock_path: a.sock.clone(),
        dir,
        default_argv,
        // About 50,000 rows of a 118-column pane:
        // libghostty-vt keeps about 1 KiB per row at that width.
        scrollback_bytes: num("PH_SCROLLBACK_BYTES", 48 << 20),
        client_buffer: num("PH_CLIENT_BUFFER", 8 << 20),
        fds: (-1, -1),
    };
    // Held until this process ends, however it ends.
    let (lock, listener) = match &handover {
        Some(Ok(h)) => h.own(),
        Some(Err(e)) => {
            eprintln!("ph: cannot take over: {e}");
            reload::restart(&cfg);
        }
        None => match listen(&a) {
            Ok(own) => own,
            Err(e) => {
                eprintln!("ph: {e}");
                return 1;
            }
        },
    };
    cfg.fds = (lock.as_raw_fd(), listener.as_raw_fd());

    let (tx, rx) = std::sync::mpsc::channel::<Msg>();
    // A program may have ended while nobody heard: during a reload's exec.
    let _ = tx.send(Msg::Exited);
    let stx = tx.clone();
    std::thread::spawn(move || {
        let mut sig = 0;
        // SAFETY: sigwait on the set blocked above, with a valid out-pointer.
        while unsafe { libc::sigwait(&set, &mut sig) } == 0 {
            let _ = stx.send(if sig == libc::SIGCHLD {
                Msg::Exited
            } else {
                eprintln!("ph: signal {sig}, stopping");
                Msg::Shutdown
            });
        }
    });

    let mut core = Core::new(cfg.clone(), tx.clone());
    if let Some(Ok(h)) = handover {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| core.take_over(h))) {
            Ok(Ok(socks)) => {
                for (id, s) in socks {
                    let (tx, reading) = (tx.clone(), Reading::start());
                    std::thread::spawn(move || read_client(s, id, &tx, reading));
                }
            }
            r => {
                eprintln!("ph: cannot take over: {}", r.map_or("internal error".into(), |r| r.err().unwrap_or_default()));
                reload::restart(&cfg);
            }
        }
    } else if a.restore {
        core.restore();
    }
    core.index();
    core.drop_held();
    let (ltx, first) = (tx.clone(), core.next_client());
    let accept = listener.try_clone().map(UnixListener::from);
    match accept {
        Ok(l) => drop(std::thread::spawn(move || accept_loop(l, ltx, first))),
        Err(e) => {
            eprintln!("ph: cannot listen on {}: {e}", a.sock);
            return 1;
        }
    }
    eprintln!("ph: daemon pid {} on {}", std::process::id(), a.sock);
    drop(tx);
    core.run(rx, &a.sock);
    0
}

/// Take the socket for this daemon: the lock beside it and the socket itself.
/// The programs of a daemon that died are ended in between.
fn listen(a: &Args) -> Result<(OwnedFd, OwnedFd), String> {
    let lock = lock(&a.sock)?;
    if let Ok(meta) = std::fs::symlink_metadata(&a.sock) {
        if UnixStream::connect(&a.sock).is_ok() {
            return Err(format!("another daemon answers on {}; leaving it alone", a.sock));
        }
        if !meta.file_type().is_socket() {
            return Err(format!("{} exists and is not a socket", a.sock));
        }
        let _ = std::fs::remove_file(&a.sock);
    }
    Core::kill_orphans(&a.state);
    let l = UnixListener::bind(&a.sock).map_err(|e| format!("cannot listen on {}: {e}", a.sock))?;
    let _ = std::fs::set_permissions(&a.sock, std::fs::Permissions::from_mode(0o600));
    Ok((lock.into(), l.into()))
}

/// Take the lock beside the socket. Everything after it (removing the socket,
/// ending the programs the last daemon left) would harm a daemon that is
/// alive, and a failed connection does not prove that it is dead. One that
/// is just stopping gets a moment to finish.
fn lock(sock: &str) -> Result<std::fs::File, String> {
    let path = format!("{sock}.lock");
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(&path).map_err(|e| format!("cannot open {path}: {e}"))?;
    let until = Instant::now() + LOCK_WAIT;
    // SAFETY: flock(2) on a file we own; the lock goes with the last copy of
    // the descriptor, which no program inherits (it is close-on-exec).
    while unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        if UnixStream::connect(sock).is_ok() || Instant::now() > until {
            return Err(format!("another daemon holds {path}; leaving it alone"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(f)
}

fn accept_loop(l: UnixListener, tx: Sender<Msg>, first: u64) {
    let live = Arc::new(AtomicUsize::new(0));
    let next_sub = Arc::new(AtomicU64::new(first));
    // At a reload who connects waits for the new build.
    while pty::readable(l.as_raw_fd(), -1) {
        let reading = Reading::start();
        let Ok((s, _)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(10)); // EMFILE and friends
            continue;
        };
        if live.load(Ordering::SeqCst) >= MAX_CONNS {
            continue; // dropped: closes it
        }
        live.fetch_add(1, Ordering::SeqCst);
        let (tx, live2, ns) = (tx.clone(), live.clone(), next_sub.clone());
        let spawned = std::thread::Builder::new().name("conn".into()).spawn(move || {
            serve(s, tx, &ns, reading);
            live2.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            live.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// `reading` is held until the request is answered, or while a client is read
/// from: a reload waits for that.
fn serve(mut s: UnixStream, tx: Sender<Msg>, next_sub: &AtomicU64, reading: Reading) {
    let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
    let reply = |s: &mut UnixStream, mut r: Reply| {
        r.v = proto::PROTO;
        let _ = proto::write_json(s, &r);
    };
    // At a reload a request that is on its way is still taken.
    let deadline = Instant::now() + if pty::readable(s.as_raw_fd(), REQUEST_DEADLINE.as_millis() as i32) { REQUEST_DEADLINE } else { LAST_CALL };
    let (kind, payload) = match proto::read_frame(&mut s, deadline) {
        Ok(f) => f,
        Err(ReadErr::Gone) => return,
        Err(ReadErr::Bad(e)) => return reply(&mut s, Reply::err(e)),
    };
    if kind != b'J' {
        return reply(&mut s, Reply::err(format!("frame type {:?} is not J", kind as char)));
    }
    let req: Req = match serde_json::from_slice(&payload) {
        Ok(r) => r,
        Err(e) => return reply(&mut s, Reply::err(format!("bad request: {e}"))),
    };
    if req.v != 0 && req.v != proto::PROTO && !proto::any_version(&req.op) {
        return reply(&mut s, Reply::err(proto::mismatch(proto::PROTO)));
    }
    let is_ui = req.op == "ui";
    let is_sub = req.op == "subscribe" || is_ui;
    let conn = if is_sub {
        let id = next_sub.fetch_add(1, Ordering::SeqCst);
        match s.try_clone() {
            Ok(c) => Some((id, c)),
            Err(_) => return,
        }
    } else {
        None
    };
    let sid = conn.as_ref().map(|c| c.0);
    let (rtx, rrx) = sync_channel(1);
    if tx.send(Msg::Req(Box::new(req), conn, rtx)).is_err() {
        return;
    }
    match rrx.recv() {
        Ok(Some(r)) => reply(&mut s, r),
        Ok(None) => {
            // Now a stream: the writer thread sends. Here we read what an
            // attached client sends (I frames of typed bytes, J frames such
            // as its size) and notice it going away. A subscriber's bytes
            // are ignored.
            let _ = s.set_read_timeout(None);
            let id = sid.unwrap_or_default();
            if is_ui {
                return read_client(s, id, &tx, reading);
            }
            drop(reading);
            let mut buf = [0u8; 4096];
            while matches!(s.read(&mut buf), Ok(n) if n > 0) {}
            let _ = tx.send(Msg::SubGone(id));
        }
        Err(_) => {}
    }
}

/// What an attached client sends, until it goes or the daemon is reloaded: then
/// the rest is for the new build, which takes the connection over.
fn read_client(mut s: UnixStream, id: u64, tx: &Sender<Msg>, _reading: Reading) {
    let forever = Instant::now() + Duration::from_secs(10 * 365 * 86400);
    while pty::readable(s.as_raw_fd(), -1) {
        let Ok((kind, payload)) = proto::read_frame(&mut s, forever) else {
            let _ = tx.send(Msg::SubGone(id));
            return;
        };
        let m = match kind {
            b'I' => Msg::ClientIn(id, payload),
            b'J' => match serde_json::from_slice::<Req>(&payload) {
                Ok(r) => Msg::ClientReq(id, Box::new(r)),
                Err(_) => continue,
            },
            _ => continue,
        };
        if tx.send(m).is_err() {
            return;
        }
    }
}
