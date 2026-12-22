// Pane programs: start on a new pty as a session leader, resize, signal, reap.
// Straight on libc; every unsafe block in the daemon that is not about the
// socket lives here.
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

pub struct Spawned {
    pub master: OwnedFd,
    pub pid: i32,
}

fn winsize(cols: u16, rows: u16) -> libc::winsize {
    libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 }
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
    // SAFETY: plain fcntl on an fd we own.
    unsafe { libc::fcntl(master.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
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
    // SAFETY: the closure only calls async-signal-safe functions (sigprocmask, signal, setsid, ioctl).
    unsafe {
        cmd.pre_exec(|| {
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
    // The Child handle is dropped without waiting: the waiter thread owns reaping.
    Ok(Spawned { master, pid: child.id() as i32 })
}

pub fn resize(fd: RawFd, cols: u16, rows: u16) {
    let ws = winsize(cols.max(1), rows.max(1));
    // SAFETY: TIOCSWINSZ reads a winsize; fd is a pty master owned by the caller.
    unsafe { libc::ioctl(fd, libc::TIOCSWINSZ, &ws) };
}

/// Signal a pane program's whole process group (it is a session leader, so
/// its pgid is its pid).
pub fn kill_group(pid: i32, sig: i32) {
    if pid > 0 {
        // SAFETY: kill(2) with a negative pid signals a process group; no memory involved.
        unsafe { libc::kill(-pid, sig) };
    }
}

/// Block until `pid` has ended, without reaping it, so the pid cannot be
/// reused before the core has seen the exit and reaped it itself.
pub fn wait_exit_nowait(pid: i32) {
    loop {
        // SAFETY: siginfo_t is plain data; waitid fills it.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: waitid on our own child with a valid out-pointer.
        let r = unsafe { libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, libc::WEXITED | libc::WNOWAIT) };
        if r == 0 {
            return;
        }
        if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
            return; // ECHILD: already reaped or not ours
        }
    }
}

/// Reap `pid` if it has ended. "N" for exit code N, "sigN" for a signal.
pub fn reap(pid: i32) -> Option<String> {
    let mut status = 0;
    // SAFETY: waitpid with a valid out-pointer.
    let r = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
    if r != pid {
        return None;
    }
    if libc::WIFEXITED(status) {
        Some(libc::WEXITSTATUS(status).to_string())
    } else if libc::WIFSIGNALED(status) {
        Some(format!("sig{}", libc::WTERMSIG(status)))
    } else {
        Some("?".into())
    }
}

/// A signal in the words a shell uses for it ("Killed: 9").
pub fn signal_name(sig: i32) -> String {
    // SAFETY: strsignal returns a NUL-terminated string for any number; it is
    // copied at once, and only the core thread calls this.
    unsafe { std::ffi::CStr::from_ptr(libc::strsignal(sig)) }.to_string_lossy().into_owned()
}

/// Start time of a process in microseconds since the epoch, or None if it
/// does not exist. Used to recognise our own orphans after a crash without
/// trusting a pid that may have been reused.
pub fn start_time(pid: i32) -> Option<u64> {
    if pid <= 0 {
        return None;
    }
    // SAFETY: proc_bsdinfo is plain data; proc_pidinfo fills at most `size` bytes of it.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: valid pointer and size for PROC_PIDTBSDINFO.
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&mut info as *mut libc::proc_bsdinfo).cast(), size) };
    if n != size {
        return None;
    }
    Some(info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec)
}

/// The process group in front on a pane's pty (the program the owner is
/// talking to: a shell, or what the shell started), or None.
pub fn foreground(master: RawFd) -> Option<i32> {
    // SAFETY: tcgetpgrp on a pty master we own.
    let pg = unsafe { libc::tcgetpgrp(master) };
    (pg > 0).then_some(pg)
}

/// A process's short name ("zsh", "claude", "nvim").
pub fn name(pid: i32) -> String {
    let mut buf = [0u8; 256];
    // SAFETY: proc_name writes at most the given size into buf.
    let n = unsafe { libc::proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    String::from_utf8_lossy(&buf[..n.max(0) as usize]).into_owned()
}

/// Every process in a process group: the whole foreground job, not only its
/// leader, so Neovim started by a notes app or an agent behind a wrapper
/// still counts.
pub fn group(pgid: i32) -> Vec<i32> {
    const PROC_PGRP_ONLY: u32 = 2; // sys/proc_info.h; not in the libc crate
    let mut buf = vec![0i32; 256];
    // SAFETY: proc_listpids writes at most buffersize bytes of pids into buf.
    let n = unsafe { libc::proc_listpids(PROC_PGRP_ONLY, pgid as u32, buf.as_mut_ptr().cast(), (buf.len() * 4) as i32) };
    buf.truncate((n.max(0) / 4) as usize);
    buf.retain(|p| *p > 0);
    buf
}

/// A process's whole command line, arguments joined by spaces, or empty.
pub fn args(pid: i32) -> String {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut buf = vec![0u8; 256 << 10];
    let mut len = buf.len();
    // SAFETY: sysctl writes at most len bytes into buf and the length back into len.
    let r = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
    if r != 0 || len < 4 {
        return String::new();
    }
    // argc, the executable path, padding NULs, then argc NUL-ended arguments.
    let argc = i32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    let mut parts = buf[4..len].split(|b| *b == 0).filter(|s| !s.is_empty()).skip(1);
    (0..argc).filter_map(|_| parts.next()).map(|s| String::from_utf8_lossy(s).into_owned()).collect::<Vec<_>>().join(" ")
}

/// The folder a process is in now.
pub fn cwd(pid: i32) -> Option<String> {
    // SAFETY: proc_vnodepathinfo is plain data; proc_pidinfo fills at most `size` bytes.
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as i32;
    // SAFETY: valid pointer and size for PROC_PIDVNODEPATHINFO.
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, (&mut info as *mut libc::proc_vnodepathinfo).cast(), size) };
    if n != size {
        return None;
    }
    let p = &info.pvi_cdir.vip_path;
    // SAFETY: the kernel writes a NUL-terminated path into this fixed array.
    let s = unsafe { std::ffi::CStr::from_ptr(p.as_ptr().cast()) };
    Some(s.to_string_lossy().into_owned()).filter(|s| !s.is_empty())
}
