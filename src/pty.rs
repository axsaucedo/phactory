// Pane programs: start on a new pty as a session leader, resize, signal, reap.
// Straight on libc. Looking at what a process is doing is in proc.rs.
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub struct Spawned {
    pub master: OwnedFd,
    pub pid: i32,
}

fn winsize(cols: u16, rows: u16) -> libc::winsize {
    libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 }
}

/// The open-file limit the daemon was started with, which is what its panes'
/// programs get.
static FILE_LIMIT: OnceLock<libc::rlimit> = OnceLock::new();
/// Three per pane and one or two per client. More than this macOS refuses
/// where the hard limit says "unlimited".
const MAX_FILES: libc::rlim_t = 10240;

/// macOS starts programs with 256 open files, enough for about 80 panes.
pub fn raise_file_limit() {
    let mut l = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: getrlimit fills a struct we own and setrlimit reads one.
    unsafe {
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut l) != 0 || l.rlim_cur >= MAX_FILES {
            return;
        }
        let _ = FILE_LIMIT.set(l);
        l.rlim_cur = MAX_FILES.min(l.rlim_max);
        if libc::setrlimit(libc::RLIMIT_NOFILE, &l) != 0 {
            eprintln!("ph: cannot raise the open-file limit: {}", io::Error::last_os_error());
        }
    }
}

/// That limit as numbers, for the next ph (core/reload.rs), which finds it raised.
pub fn file_limit() -> Option<(u64, u64)> {
    FILE_LIMIT.get().map(|l| (l.rlim_cur, l.rlim_max))
}

pub fn set_file_limit(l: Option<(u64, u64)>) {
    if let Some((rlim_cur, rlim_max)) = l {
        let _ = FILE_LIMIT.set(libc::rlimit { rlim_cur, rlim_max });
    }
}

// ---- threads that read, and how they stop ----

/// Written to once, when the daemon hands over to a new build. A thread that
/// reads waits for its descriptor and for this together, so it stops before a
/// read: what it has not read stays in the kernel for the new build. A pane's
/// reader, which has the most to read, is interrupted instead.
static STOP: OnceLock<(OwnedFd, OwnedFd)> = OnceLock::new();
/// The threads that hold a `Reading`.
static READING: AtomicUsize = AtomicUsize::new(0);

fn stop_pipe() -> &'static (OwnedFd, OwnedFd) {
    STOP.get_or_init(|| {
        let (r, w) = io::pipe().expect("a pipe"); // both close-on-exec
        (r.into(), w.into())
    })
}

/// Held by a thread between a read and the core's having what was read.
pub struct Reading;

impl Reading {
    pub fn start() -> Reading {
        READING.fetch_add(1, Ordering::SeqCst);
        Reading
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        READING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn reading() -> usize {
    READING.load(Ordering::SeqCst)
}

/// Set for good at a reload, before the pipe is written to.
static STOPPING: AtomicBool = AtomicBool::new(false);

pub fn stopping() -> bool {
    STOPPING.load(Ordering::SeqCst)
}

pub fn stop_reading() {
    STOPPING.store(true, Ordering::SeqCst);
    // SAFETY: writes one byte we own to a pipe we own.
    unsafe { libc::write(stop_pipe().1.as_raw_fd(), b"x".as_ptr().cast(), 1) };
}

/// Wait until there is something to read, or an end; false after `ms` (-1: never)
/// and once reading is to stop.
pub fn readable(fd: RawFd, ms: i32) -> bool {
    let at = |fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    let mut p = [at(fd), at(stop_pipe().0.as_raw_fd())];
    loop {
        // SAFETY: two valid pollfds.
        let n = unsafe { libc::poll(p.as_mut_ptr(), 2, ms) };
        if n >= 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return n > 0 && p[1].revents == 0;
        }
    }
}

/// Whether a read or write of a pty waits. It holds for every thread that shares it.
pub fn waits(fd: RawFd, yes: bool) {
    // SAFETY: plain fcntl on an fd the caller owns.
    unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_RDWR | if yes { 0 } else { libc::O_NONBLOCK }) };
}

/// Get a thread out of the read of a pty it waits in; `stop_reading` came first.
/// Asking for something to read before every read would do without this, and
/// make a program that prints a lot a third slower.
pub fn interrupt(fd: RawFd, t: &std::thread::JoinHandle<()>) {
    use std::os::unix::thread::JoinHandleExt;
    extern "C" fn nothing(_: libc::c_int) {}
    waits(fd, false); // the read it may be about to begin
    // SAFETY: sigaction with a handler that does nothing and no SA_RESTART, so
    // the read ends; the thread's id is good while its handle is there. SIGURG
    // is ignored by a program that has no handler, as the one after an exec.
    unsafe {
        let mut a: libc::sigaction = std::mem::zeroed();
        a.sa_sigaction = nothing as *const () as libc::sighandler_t;
        libc::sigaction(libc::SIGURG, &a, std::ptr::null_mut());
        libc::pthread_kill(t.as_pthread_t(), libc::SIGURG);
    }
}

/// Whether programs started from here on inherit a descriptor, and an exec keeps it.
pub fn inherit(fd: RawFd, yes: bool) {
    // SAFETY: plain fcntl; a descriptor that is not open is an error, not a harm.
    unsafe { libc::fcntl(fd, libc::F_SETFD, if yes { 0 } else { libc::FD_CLOEXEC }) };
}

pub fn spawn(argv: &[String], cwd: &str, env: &[(&str, String)], cols: u16, rows: u16) -> io::Result<Spawned> {
    if argv.is_empty() || argv[0].is_empty() {
        return Err(io::Error::other("empty argv"));
    }
    let (mut m, mut s): (RawFd, RawFd) = (-1, -1);
    let mut ws = winsize(cols.max(1), rows.max(1));
    // SAFETY: openpty writes two fds into the out-parameters; name and termios may be null.
    if unsafe { libc::openpty(&mut m, &mut s, std::ptr::null_mut(), std::ptr::null_mut(), &mut ws) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both fds were just returned by openpty and are owned by nobody else.
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(m), File::from_raw_fd(s)) };
    inherit(master.as_raw_fd(), false);
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    if !cwd.is_empty() {
        cmd.current_dir(cwd);
    }
    // Never let a pane believe it runs inside the owner's tmux.
    for k in ["TMUX", "TMUX_PANE"] {
        cmd.env_remove(k);
    }
    cmd.env("TERM", "xterm-256color");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::from(slave.try_clone()?)).stdout(Stdio::from(slave.try_clone()?)).stderr(Stdio::from(slave));
    let files = FILE_LIMIT.get().copied();
    // SAFETY: the closure only calls async-signal-safe functions (setrlimit, sigprocmask, signal, setsid, ioctl).
    unsafe {
        cmd.pre_exec(move || {
            if let Some(l) = &files {
                libc::setrlimit(libc::RLIMIT_NOFILE, l);
            }
            // The daemon blocks its stop signals for its signal thread, and
            // may itself have been started with some ignored (by nohup, or a
            // script's `&`). A program inherits both, and then Ctrl-C or a
            // hangup never reaches it, so it starts with neither.
            let mut none: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&mut none);
            libc::sigprocmask(libc::SIG_SETMASK, &none, std::ptr::null_mut());
            for sig in 1..32 {
                libc::signal(sig, libc::SIG_DFL); // KILL and STOP refuse, harmlessly
            }
            // New session, and the pty (now fd 0) as its controlling terminal.
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let child = cmd.spawn()?;
    // The Child handle is dropped without waiting: the core reaps.
    Ok(Spawned { master, pid: child.id() as i32 })
}

pub fn resize(fd: RawFd, cols: u16, rows: u16) {
    let ws = winsize(cols.max(1), rows.max(1));
    // SAFETY: TIOCSWINSZ reads a winsize; fd is a pty master owned by the caller.
    unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &ws) };
}

/// Write one byte, if the pty takes it without waiting. A pty that polls as
/// writable has room for one byte and promises no more.
pub fn write_byte(fd: RawFd, b: u8) -> bool {
    let mut p = libc::pollfd { fd, events: libc::POLLOUT, revents: 0 };
    // SAFETY: one valid pollfd and no wait; the write reads one byte we own.
    unsafe { libc::poll(&mut p, 1, 0) == 1 && p.revents == libc::POLLOUT && libc::write(fd, (&raw const b).cast(), 1) == 1 }
}

/// Signal a pane program's whole process group (it is a session leader, so
/// its pgid is its pid).
pub fn kill_group(pid: i32, sig: i32) {
    if pid > 0 {
        // SAFETY: kill(2) with a negative pid signals a process group; no memory involved.
        unsafe { libc::kill(-pid, sig) };
    }
}

/// Reap one program that has ended, if any: its pid, and "N" for exit code N
/// or "sigN" for a signal.
pub fn reap() -> Option<(i32, String)> {
    let mut status = 0;
    // SAFETY: waitpid with a valid out-pointer. The daemon's only children
    // are its panes' programs and `ph index`, which no pane is found for.
    let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
    let how = if libc::WIFEXITED(status) {
        libc::WEXITSTATUS(status).to_string()
    } else if libc::WIFSIGNALED(status) {
        format!("sig{}", libc::WTERMSIG(status))
    } else {
        "?".into()
    };
    (pid > 0).then_some((pid, how))
}

/// A signal in the words a shell uses for it ("Killed: 9").
pub fn signal_name(sig: i32) -> String {
    // SAFETY: strsignal returns a NUL-terminated string for any number; it is
    // copied at once, and only the core thread calls this.
    unsafe { std::ffi::CStr::from_ptr(libc::strsignal(sig)) }.to_string_lossy().into_owned()
}

/// The process group in front on a pane's pty (the program the owner is
/// talking to: a shell, or what the shell started), or None.
pub fn foreground(master: RawFd) -> Option<i32> {
    // SAFETY: tcgetpgrp on a pty master we own.
    let pg = unsafe { libc::tcgetpgrp(master) };
    (pg > 0).then_some(pg)
}
