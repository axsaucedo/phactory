// The real ph-view in a terminal of our own, for the tests that send it what a terminal
// sends, byte for byte, and read what it draws.
#![allow(dead_code)] // each test uses its part of it
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The answers to what it asks at the start and when the window changes.
const ANSWERS: &str = "\x1b[6;33;16t\x1b_Gi=1;OK\x1b\\\x1b[?62;22c";

pub struct Hand {
    tty: File,
    pub child: Child,
    pub out: Vec<u8>,
    /// The folder of the test, with the page and the notes in it.
    pub dir: PathBuf,
    /// The rows of the last frame, without what is a picture, and the cursor.
    pub rows: Vec<String>,
    pub cursor: Option<(usize, usize)>,
    /// What it has copied last.
    pub copied: String,
}

impl Hand {
    pub fn open(name: &str, page: &str, size: (u16, u16)) -> Hand {
        Hand::open_with(name, page, size, &[])
    }

    pub fn open_with(name: &str, page: &str, (cols, rows): (u16, u16), more: &[&str]) -> Hand {
        let dir = std::env::temp_dir().join(format!("ph-view-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("page.md"), page).unwrap();
        let mut size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        let (mut m, mut s) = (0, 0);
        // SAFETY: openpty fills two descriptors, which are ours from then on.
        let (tty, slave) = unsafe {
            assert_eq!(libc::openpty(&mut m, &mut s, std::ptr::null_mut(), std::ptr::null_mut(), &mut size), 0);
            libc::fcntl(m, libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(m, libc::F_SETFL, libc::O_NONBLOCK);
            (File::from_raw_fd(m), File::from_raw_fd(s))
        };
        // Its pictures go with the folder: a reader that is killed leaves them.
        let end = || Stdio::from(slave.try_clone().unwrap());
        let mut c = Command::new(env!("CARGO_BIN_EXE_ph-view"));
        c.args(["--notes", "notes.txt"]).args(more).arg("page.md").current_dir(&dir).env("PH_VIEW_OPEN", "true").env("TMPDIR", &dir).stdin(end()).stdout(end()).stderr(end());
        // SAFETY: only calls that are allowed between fork and exec.
        unsafe { c.pre_exec(|| if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }) };
        let mut h = Hand { tty, child: c.spawn().unwrap(), out: Vec::new(), dir, rows: Vec::new(), cursor: None, copied: String::new() };
        h.answer("");
        h
    }

    /// Answer its next question. `with` comes before the answers, as what he types does.
    pub fn answer(&mut self, with: &str) {
        for _ in 0..5 {
            if !self.out.ends_with(b"\x1b[c") {
                self.take(2000, 0);
            }
        }
        self.out.clear();
        self.send(&format!("{with}{ANSWERS}"));
    }

    pub fn send(&mut self, s: &str) {
        self.send_bytes(s.as_bytes());
    }

    pub fn send_bytes(&mut self, b: &[u8]) {
        // Neither side reads while it writes, so with both ways full both would wait for ever.
        let mut b = b;
        while !b.is_empty() {
            match self.tty.write(b) {
                Ok(n) => b = &b[n..],
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => self.take(20, 0),
                Err(e) => panic!("the reader is gone: {e}"),
            }
        }
    }

    /// Take what comes until nothing has for this long.
    pub fn take(&mut self, mut wait: i32, quiet: i32) {
        let mut b = [0; 1 << 16];
        loop {
            let mut p = libc::pollfd { fd: self.tty.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: one valid pollfd.
            if unsafe { libc::poll(&mut p, 1, wait) } < 1 {
                return;
            }
            let Ok(n @ 1..) = self.tty.read(&mut b) else { return };
            self.out.extend_from_slice(&b[..n]);
            wait = quiet;
        }
    }

    pub fn resize(&mut self, (cols, rows): (u16, u16)) {
        let size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // SAFETY: a winsize for a terminal that is ours.
        unsafe { libc::ioctl(self.tty.as_raw_fd(), libc::TIOCSWINSZ, &size) };
    }

    /// Send this, and read the last frame that comes of it.
    pub fn does(&mut self, s: &str) {
        self.send(s);
        self.look();
    }

    /// Look until this holds: on a busy machine the frame for the last key comes when it comes.
    pub fn until(&mut self, holds: impl Fn(&Hand) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !holds(self) {
            assert!(Instant::now() < end, "not after 20 s either: {:?}", self.rows);
            self.look();
        }
    }

    pub fn look(&mut self) {
        self.take(500, 100);
        // A frame that stopped half way is no frame yet.
        let at = |out: &[u8], s: &[u8]| out.windows(s.len()).rposition(|w| w == s);
        for _ in 0..20 {
            if at(&self.out, b"\x1b[?2026h") <= at(&self.out, b"\x1b[?2026l") {
                break;
            }
            self.take(500, 100);
        }
        let out = String::from_utf8(std::mem::take(&mut self.out)).unwrap();
        if let Some(c) = out.rsplit_once("\x1b]52;c;") {
            use base64::Engine;
            self.copied = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(c.1.split('\x1b').next().unwrap()).unwrap()).unwrap();
        }
        let Some((_, f)) = out.rsplit_once("\x1b[?2026h") else { return };
        let f = f.split("\x1b[?2026l").next().unwrap();
        (self.rows, self.cursor) = (Vec::new(), None);
        for part in f.split("\x1b[").skip(1) {
            let Some(end) = part.find(|c: char| c.is_ascii_alphabetic()) else { continue };
            let text: String = part[end + 1..].chars().filter(|c| !('\u{300}'..'\u{370}').contains(c) && *c != '\u{10EEEE}').collect();
            if &part[end..=end] == "H" {
                let at: Vec<usize> = part[..end].split(';').map(|n| n.parse().unwrap()).collect();
                self.rows.resize(self.rows.len().max(at[0]), String::new());
                self.cursor = Some((at[0] - 1, at[1] - 1));
            }
            if let Some((y, _)) = self.cursor {
                self.rows[y] += &text;
            }
        }
        self.cursor = self.cursor.filter(|_| f.ends_with("\x1b[?25h"));
    }

    /// The rows of the field he types into, under the line that says what the note is about.
    pub fn field(&self) -> Vec<&str> {
        let from = self.rows.iter().position(|r| r.contains("note on \"")).expect("a note is open");
        self.rows[from + 1..].iter().map(|r| r.trim()).collect()
    }

    /// Empty as long as nothing has been drawn.
    pub fn foot(&self) -> &str {
        self.rows.last().map_or("", |r| r)
    }

    /// Send this, and wait until the foot says so.
    pub fn says(&mut self, s: &str, foot: &str) {
        self.does(s);
        self.until(|h| h.foot().contains(foot));
    }

    pub fn notes(&self) -> String {
        std::fs::read_to_string(self.dir.join("notes.txt")).unwrap_or_default()
    }
}

impl Drop for Hand {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
