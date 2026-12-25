// The reader as a hand on a trackpad moves it: the real ph-view in a terminal of our
// own, which sends wheel reports the way Ghostty does (one for each row the fingers
// moved, several at once in a fast swipe, sideways ones among them) and looks at every
// frame that comes back. No workflow of ph can see this: it looks once the screen is
// quiet, and a page that jumps back and goes on is where it should be by then.
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const PLACE: char = '\u{10EEEE}';
/// Which row of its picture a cell shows.
const ROWS: [char; 8] = ['\u{305}', '\u{30d}', '\u{30e}', '\u{310}', '\u{312}', '\u{33d}', '\u{33e}', '\u{33f}'];

struct Reader {
    tty: File,
    child: Child,
    /// Where on the page a picture is, counted in pictures.
    at: BTreeMap<u32, i64>,
    top: i64,
    out: Vec<u8>,
    /// How much came before the last look.
    bytes: usize,
}

impl Reader {
    fn open(name: &str) -> Reader {
        let file = std::env::temp_dir().join(format!("ph-view-test-{}-{name}.md", std::process::id()));
        let page: String = (1..200).map(|i| format!("## Part {i}\n\nWords of part {i}.\n\n")).collect();
        std::fs::write(&file, page).unwrap();
        let mut size = libc::winsize { ws_row: 50, ws_col: 170, ws_xpixel: 0, ws_ypixel: 0 };
        let (mut m, mut s) = (0, 0);
        // SAFETY: openpty fills two descriptors, which are ours from then on.
        let (tty, slave) = unsafe {
            assert_eq!(libc::openpty(&mut m, &mut s, std::ptr::null_mut(), std::ptr::null_mut(), &mut size), 0);
            libc::fcntl(m, libc::F_SETFD, libc::FD_CLOEXEC);
            (File::from_raw_fd(m), File::from_raw_fd(s))
        };
        let end = || Stdio::from(slave.try_clone().unwrap());
        let mut c = Command::new(env!("CARGO_BIN_EXE_ph-view"));
        c.arg(&file).stdin(end()).stdout(end()).stderr(end());
        // SAFETY: only calls that are allowed between fork and exec.
        unsafe { c.pre_exec(|| if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 { Err(std::io::Error::last_os_error()) } else { Ok(()) }) };
        let mut r = Reader { tty, child: c.spawn().unwrap(), at: BTreeMap::new(), top: 0, out: Vec::new(), bytes: 0 };
        // It asks what the terminal can do. An answer from before that would be lost.
        for _ in 0..5 {
            if !r.out.ends_with(b"\x1b[c") {
                r.take(2000, 0);
            }
        }
        r.out.clear();
        r.send("\x1b[6;33;16t\x1b_Gi=1;OK\x1b\\\x1b[?62;22c");
        assert_eq!(r.look(), [0]);
        let _ = std::fs::remove_file(file);
        r
    }

    fn send(&mut self, s: &str) {
        self.tty.write_all(s.as_bytes()).unwrap();
    }

    /// Take what comes until nothing has for this long.
    fn take(&mut self, mut wait: i32, quiet: i32) {
        let mut b = [0; 1 << 16];
        loop {
            let mut p = libc::pollfd { fd: self.tty.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: one valid pollfd.
            if unsafe { libc::poll(&mut p, 1, wait) } < 1 {
                return;
            }
            let n = self.tty.read(&mut b).unwrap();
            self.out.extend_from_slice(&b[..n]);
            wait = quiet;
        }
    }

    /// The first row in view in each frame that came until it was quiet.
    fn look(&mut self) -> Vec<i64> {
        self.take(if self.at.is_empty() { 5000 } else { 1000 }, 400);
        self.bytes = self.out.len();
        let out = String::from_utf8(std::mem::take(&mut self.out)).unwrap();
        out.split("\x1b[?2026h").skip(1).map(|f| self.frame(f.split("\x1b[?2026l").next().unwrap())).collect()
    }

    fn frame(&mut self, f: &str) -> i64 {
        // The picture that each line shows, and which row of it.
        let lines: Vec<(u32, i64)> = f.split(";1H\x1b[38;2;").skip(1).filter_map(|l| {
            let (colour, cells) = l.split_once('m')?;
            let id = colour.split(';').fold(0, |n, v| n << 8 | v.parse::<u32>().unwrap());
            let mut c = cells.chars();
            assert_eq!(c.next(), Some(PLACE));
            let mark = c.next()?;
            Some((id, ROWS.iter().position(|r| *r == mark).unwrap() as i64))
        }).collect();
        assert_eq!(lines.len(), 49, "a line of the page is missing");
        // The first of all is the top of the page, and one beside a known one is the next.
        self.at.entry(if self.at.is_empty() { lines[0].0 } else { u32::MAX }).or_insert(0);
        let mut order: Vec<u32> = lines.iter().map(|l| l.0).collect();
        order.dedup();
        let (i, from) = order.iter().enumerate().find_map(|(i, id)| Some((i as i64, *self.at.get(id)?))).expect("a picture that was in view before");
        for (j, id) in order.iter().enumerate() {
            assert_eq!(*self.at.entry(*id).or_insert(from + j as i64 - i), from + j as i64 - i, "the pictures are not in their order");
        }
        let tops: Vec<i64> = lines.iter().enumerate().map(|(y, (id, row))| self.at[id] * 8 + row - y as i64).collect();
        assert!(tops.iter().all(|t| *t == tops[0]), "one frame shows two places of the page: {tops:?}");
        self.top = tops[0];
        self.top
    }

    /// Reports of the wheel, as many at once as there are in a word.
    fn swipe(&mut self, words: &str) -> Vec<i64> {
        let from = self.top;
        for w in words.split(' ') {
            let all: String = w.chars().map(|c| match c {
                'u' => "\x1b[<64;900;700M",
                'd' => "\x1b[<65;900;700M",
                'l' => "\x1b[<66;900;700M",
                _ => "\x1b[<67;900;700M",
            }).collect();
            self.send(&all);
            self.take(8, 1); // or it would stop at a full terminal
        }
        [vec![from], self.look()].concat()
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The page follows the fingers a row for each report, never takes a step back while
/// they go one way, and turns where it is when they turn.
#[test]
fn a_swipe_goes_one_way() {
    let mut r = Reader::open("swipe");
    let down = r.swipe("d d ddd dddd l ddddd dddddd l dddddd ddddd ddd l ddd dd dd l d d l d d d l d d l d");
    assert!(down.is_sorted(), "a swipe down: {down:?}");
    assert_eq!(r.top, 49);
    let up = r.swipe("u uu uuu r uuu uuu r uu uu r uu u r u u r u u r u");
    assert!(up.is_sorted_by(|a, b| a >= b), "a swipe up from there: {up:?}");
    assert_eq!(r.top, 49 - 24);
    // And back in the middle of one, all in the same moment.
    let turn = r.swipe("ddddduuuuuuuu");
    assert_eq!((r.top, turn.len()), (22, 2), "{turn:?}");
}

/// What comes in can be cut anywhere, also after the first byte of a report. That is
/// no Escape, and what follows no `[`, which goes back to the heading before.
#[test]
fn a_report_that_is_cut() {
    let mut r = Reader::open("cut");
    r.swipe("dddddddddd dddddddddd dddddddddd");
    r.send("\x1b[<65;900;700M\x1b");
    std::thread::sleep(Duration::from_millis(5));
    r.send("[<65;900;700M");
    let seen = r.look();
    assert!(seen.iter().all(|t| *t > 30), "{seen:?}");
    assert_eq!(r.top, 32);
}

/// Each step is a few KB, or its way through a multiplexer is what he waits for.
#[test]
fn a_step_is_small() {
    let mut r = Reader::open("step");
    let steps = r.swipe("d d d d d d d d d d d d d d d d d d d d").len() - 1;
    assert!(r.bytes < steps * 6000, "{} bytes for {steps} steps", r.bytes);
    // At the end of the page what is left of a swipe changes nothing, and draws nothing.
    r.swipe("uuuuuuuuuuuuu uuuuuuuuuuuu");
    assert_eq!((r.top, r.swipe("u u u u u")), (0, vec![0]));
}
