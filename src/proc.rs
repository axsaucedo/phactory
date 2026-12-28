// Looking at processes: name, folder, command line, start time, the members of
// a group; at what powers the machine, and how busy it is. Straight on libc and read-only; starting, signalling and reaping a
// pane's program is in pty.rs.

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

/// The parent of a process, also of one of root's, as `login` is.
pub fn parent(pid: i32) -> i32 {
    // SAFETY: proc_bsdshortinfo is plain data; proc_pidinfo fills at most `size` bytes of it.
    let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdshortinfo>() as i32;
    // SAFETY: valid pointer and size for PROC_PIDT_SHORTBSDINFO.
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDT_SHORTBSDINFO, 0, (&mut info as *mut libc::proc_bsdshortinfo).cast(), size) };
    if n == size { info.pbsi_ppid as i32 } else { 0 }
}

/// The terminal device that a process belongs to, if it may be asked: not one of root's.
fn tty(pid: i32) -> Option<u32> {
    // SAFETY: proc_bsdinfo is plain data; proc_pidinfo fills at most `size` bytes of it.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: valid pointer and size for PROC_PIDTBSDINFO.
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&mut info as *mut libc::proc_bsdinfo).cast(), size) };
    (n == size).then_some(info.e_tdev)
}

/// The file a process was started from.
fn path(pid: i32) -> String {
    let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: proc_pidpath writes at most the given size into buf.
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    String::from_utf8_lossy(&buf[..n.max(0) as usize]).into_owned()
}

/// The program that the tests type with, which stands for a terminal app: PH_TERMINAL has its path.
pub fn test_terminal(pid: i32) -> bool {
    std::env::var("PH_TERMINAL").is_ok_and(|t| !t.is_empty() && t == path(pid))
}

/// Whether this is a terminal app, by the file it was started from.
fn is_terminal(pid: i32) -> bool {
    let path = path(pid);
    let apps = ["Ghostty", "iTerm", "WezTerm", "kitty", "Alacritty", "Warp"];
    let app = path.strip_prefix("/Applications/").and_then(|p| p.split_once(".app/")).is_some_and(|(a, _)| apps.contains(&a));
    app || path.starts_with("/System/Applications/Utilities/Terminal.app/") || path.contains("/Library/Application Support/iTerm2/iTermServer-") || test_terminal(pid)
}

/// Whether a client runs in a window of a terminal app, by its parents, and in that window itself: not below a pane of
/// `daemon`, not left by a parent that has gone, and not on a terminal that a program in between made (script, tmux), which
/// could type there. It is no proof of a person: a program that runs as them can have the app itself type.
pub fn in_window(client: i32, daemon: i32) -> bool {
    let at = tty(client);
    let mut pid = client;
    for _ in 0..100 {
        if pid <= 1 || pid == daemon || tty(pid).is_some_and(|t| Some(t) != at) && !is_terminal(pid) {
            return false;
        }
        if is_terminal(pid) {
            return pid != client;
        }
        pid = parent(pid);
    }
    false
}

/// A process and those above it, the nearest first, up to this one or launchd, and then the
/// first process of the session that the last of them is in: that one's id stays also after a
/// parent on the way has ended.
pub fn line(pid: i32) -> Vec<i32> {
    let me = std::process::id() as i32;
    let mut all: Vec<i32> = std::iter::successors(Some(pid), |p| Some(parent(*p))).take_while(|p| *p > 1 && *p != me).take(64).collect();
    // SAFETY: getsid only asks, and says -1 of a process that is gone.
    all.extend(all.last().map(|p| unsafe { libc::getsid(*p) }));
    all
}

/// The program that shows the terminal we run in: what started the first
/// process of our session, which is often `login` with the shell under it. In a
/// pane that is ph and in tmux it is tmux, never the terminal further out.
pub fn terminal() -> i32 {
    // SAFETY: getsid of ourselves.
    parent(unsafe { libc::getsid(0) })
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
    listed(PROC_PGRP_ONLY, pgid)
}

/// The processes that a process started and that still run.
pub fn children(pid: i32) -> Vec<i32> {
    const PROC_PPID_ONLY: u32 = 6; // sys/proc_info.h; not in the libc crate
    listed(PROC_PPID_ONLY, pid)
}

fn listed(kind: u32, of: i32) -> Vec<i32> {
    let mut buf = vec![0i32; 256];
    // SAFETY: proc_listpids writes at most buffersize bytes of pids into buf.
    let n = unsafe { libc::proc_listpids(kind, of as u32, buf.as_mut_ptr().cast(), (buf.len() * 4) as i32) };
    buf.truncate((n.max(0) / 4) as usize);
    buf.retain(|p| *p > 0);
    buf
}

/// A process's whole command line, arguments joined by spaces, or empty.
pub fn args(pid: i32) -> String {
    argv(pid).join(" ")
}

/// The same, word by word.
pub fn argv(pid: i32) -> Vec<String> {
    let (argc, mut all) = args_env(pid);
    all.truncate(argc);
    all
}

/// A variable in the environment a process was started with.
pub fn env(pid: i32, name: &str) -> Option<String> {
    let (argc, all) = args_env(pid);
    all.iter().skip(argc).find_map(|v| v.strip_prefix(name)?.strip_prefix('=')).filter(|v| !v.is_empty()).map(String::from)
}

/// A process's arguments and, after that many strings, its environment.
fn args_env(pid: i32) -> (usize, Vec<String>) {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut buf = vec![0u8; 256 << 10];
    let mut len = buf.len();
    // SAFETY: sysctl writes at most len bytes into buf and the length back into len.
    let r = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) };
    if r != 0 || len < 4 {
        return (0, Vec::new());
    }
    // argc, the executable path, padding NULs, then argc NUL-ended arguments
    // and the environment. An argument can be empty and still counts.
    let argc = i32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    let b = &buf[4..len];
    let path = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    let first = b[path..].iter().position(|c| *c != 0).map_or(b.len(), |i| path + i);
    (argc, b[first..].split(|c| *c == 0).map(|s| String::from_utf8_lossy(s).into_owned()).collect())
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

/// Whether the machine runs on mains power, if it can be told. One without a
/// battery always does. PH_POWER_FILE names a file that says `mains` or `battery`
/// instead, for the tests; there no file is a machine that cannot tell.
pub fn mains() -> Option<bool> {
    if let Some(f) = std::env::var_os("PH_POWER_FILE") {
        return std::fs::read_to_string(f).ok().map(|t| t.trim() == "mains");
    }
    // Loaded here and not linked: linked, it costs every ph command a
    // millisecond at its start, and only the daemon ever asks.
    // SAFETY: the function takes nothing and returns a number: seconds, -1
    // while the battery's time is not known yet, -2 for a source without an end.
    unsafe {
        let kit = libc::dlopen(c"/System/Library/Frameworks/IOKit.framework/IOKit".as_ptr(), libc::RTLD_LAZY);
        let ask = if kit.is_null() { kit } else { libc::dlsym(kit, c"IOPSGetTimeRemainingEstimate".as_ptr()) };
        (!ask.is_null()).then(|| std::mem::transmute::<*mut libc::c_void, extern "C" fn() -> f64>(ask)() == -2.0)
    }
}

/// Whether macOS still knows who we are. After a sign-out it does not: what goes on running
/// then has a number and no name, and no program in it can log in anywhere. This can take
/// its time. PH_LOGIN_FILE names a file that says `gone` instead, for the tests.
pub fn login() -> bool {
    if let Some(f) = std::env::var_os("PH_LOGIN_FILE") {
        return std::fs::read_to_string(f).map_or(true, |t| t.trim() != "gone");
    }
    // SAFETY: only asked whether there is an answer; nothing is read from it.
    unsafe { !libc::getpwuid(libc::getuid()).is_null() }
}

/// The load of the last minute, if it can be told. PH_LOAD_FILE names a file with the
/// number instead, for the tests; there no file is a machine that cannot tell.
pub fn load() -> Option<f64> {
    if let Some(f) = std::env::var_os("PH_LOAD_FILE") {
        return std::fs::read_to_string(f).ok()?.trim().parse().ok();
    }
    let mut load = 0.0;
    // SAFETY: getloadavg writes as many numbers as it is asked for, here one.
    (unsafe { libc::getloadavg(&mut load, 1) } == 1).then_some(load)
}
