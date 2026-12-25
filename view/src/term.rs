// The terminal: what it can show, what is typed and pointed at in it, and the
// commands of the kitty graphics protocol that give it a picture. All of it goes
// through /dev/tty for what is asked, since a page can come in through a pipe.
use base64::Engine;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

/// Stands for a part of a picture.
pub const PLACE: char = '\u{10EEEE}';
/// The marks that say which row and which column of a picture a cell has, in their
/// order: the first of the 297 that the protocol lists.
#[rustfmt::skip]
const MARKS: [u32; 104] = [
    0x305, 0x30d, 0x30e, 0x310, 0x312, 0x33d, 0x33e, 0x33f, 0x346, 0x34a, 0x34b, 0x34c, 0x350, 0x351, 0x352, 0x357, 0x35b, 0x363, 0x364, 0x365,
    0x366, 0x367, 0x368, 0x369, 0x36a, 0x36b, 0x36c, 0x36d, 0x36e, 0x36f, 0x483, 0x484, 0x485, 0x486, 0x487, 0x592, 0x593, 0x594, 0x595, 0x597,
    0x598, 0x599, 0x59c, 0x59d, 0x59e, 0x59f, 0x5a0, 0x5a1, 0x5a8, 0x5a9, 0x5ab, 0x5ac, 0x5af, 0x5c4, 0x610, 0x611, 0x612, 0x613, 0x614, 0x615,
    0x616, 0x617, 0x657, 0x658, 0x659, 0x65a, 0x65b, 0x65d, 0x65e, 0x6d6, 0x6d7, 0x6d8, 0x6d9, 0x6da, 0x6db, 0x6dc, 0x6df, 0x6e0, 0x6e1, 0x6e2,
    0x6e4, 0x6e7, 0x6e8, 0x6eb, 0x6ec, 0x730, 0x732, 0x733, 0x735, 0x736, 0x73a, 0x73d, 0x73f, 0x740, 0x741, 0x743, 0x745, 0x747, 0x749, 0x74a,
    0x7eb, 0x7ec, 0x7ed, 0x7ee,
];

fn mark(n: usize) -> String {
    MARKS.get(n).and_then(|m| char::from_u32(*m)).map_or(String::new(), String::from)
}

/// Rows in one picture. Few, since in a page one is made anew for each change of a
/// selection, and in print what scrolled away is let go of picture by picture.
pub const ROWS: usize = 8;

pub enum In {
    Key(String),
    /// Button, place in pixels, pressed or let go.
    Mouse(u32, f64, f64, bool),
}

pub struct Tty {
    tty: File,
    saved: libc::termios,
    buf: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Size {
    pub cols: usize,
    pub rows: usize,
    /// A cell in pixels.
    pub cell: (usize, usize),
}

impl Size {
    /// Pixels for one of the numbers a page is laid out in: it follows his font.
    pub fn unit(&self) -> f64 {
        self.cell.1 as f64 / 16.5
    }
}

pub fn b64(s: impl AsRef<[u8]>) -> String {
    base64::engine::general_purpose::STANDARD.encode(s)
}

/// A colour that is the number of a picture.
pub fn number(id: u32) -> String {
    format!("\x1b[38;2;{};{};{}m", id >> 16 & 255, id >> 8 & 255, id & 255)
}

/// The characters for one row of a picture. Those after the first go on from it, and
/// are asked for as a repeat (REP): written out they are 36 KB for each step of a
/// scroll, and a pty is slow.
pub fn place(id: u32, row: usize, cols: usize) -> String {
    format!("{}{PLACE}{}{}{PLACE}\x1b[{}b", number(id), mark(row), mark(0), cols - 2)
}

/// The same with each saying its own column, for a line that may be broken later.
pub fn place_each(id: u32, row: usize, cols: usize) -> String {
    let cells: String = (0..cols).map(|c| format!("{PLACE}{}{}", mark(row), mark(c))).collect();
    number(id) + &cells
}

pub fn delete(id: u32) -> String {
    format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\")
}

impl Tty {
    /// Raw from here until it is dropped.
    pub fn open() -> std::io::Result<Tty> {
        let tty = File::options().read(true).write(true).open("/dev/tty")?;
        // SAFETY: termios is plain data that tcgetattr fills before it is used.
        let saved = unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(tty.as_raw_fd(), &mut t) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            let mut raw = t;
            libc::cfmakeraw(&mut raw);
            raw.c_oflag |= libc::OPOST; // print mode ends its lines as any program
            libc::tcsetattr(tty.as_raw_fd(), libc::TCSANOW, &raw);
            t
        };
        Ok(Tty { tty, saved, buf: Vec::new() })
    }

    pub fn write(&mut self, s: &str) {
        let _ = self.tty.write_all(s.as_bytes());
    }

    /// Wait for input this long. False when the terminal is gone.
    pub fn wait(&mut self, ms: i32) -> bool {
        // Not poll: on macOS that says at once that /dev/tty is ready, always.
        // SAFETY: a set with one descriptor, which is far below its limit.
        let ready = unsafe {
            let mut set: libc::fd_set = std::mem::zeroed();
            libc::FD_SET(self.tty.as_raw_fd(), &mut set);
            let mut t = libc::timeval { tv_sec: (ms / 1000).into(), tv_usec: ms % 1000 * 1000 };
            libc::select(self.tty.as_raw_fd() + 1, &mut set, std::ptr::null_mut(), std::ptr::null_mut(), &mut t)
        };
        if ready <= 0 {
            return true; // nothing, or a signal
        }
        let mut b = [0u8; 4096];
        match self.tty.read(&mut b) {
            Ok(n) if n > 0 => self.buf.extend_from_slice(&b[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            _ => return false,
        }
        true
    }

    /// The size of the window, and whether the terminal shows pictures that
    /// characters stand for. Device attributes, which every terminal answers, end
    /// the wait for one that answers nothing else.
    pub fn ask(&mut self) -> (Size, bool) {
        self.write("\x1b[16t\x1b_Ga=q,U=1,i=1,s=1,v=1,f=24;AAAA\x1b\\\x1b[c");
        let until = Instant::now() + Duration::from_millis(500);
        let find = |b: &[u8], w: &[u8]| b.windows(w.len()).position(|x| x == w);
        let mut end = None;
        while end.is_none() && Instant::now() < until && self.wait(50) {
            end = find(&self.buf, b"\x1b[?").and_then(|i| self.buf[i..].iter().position(|c| *c == b'c').map(|n| i + n + 1));
        }
        let got = String::from_utf8_lossy(&self.buf[..end.unwrap_or(self.buf.len())]).into_owned();
        self.buf.drain(..end.unwrap_or(self.buf.len()));
        let cell = got.split_once("\x1b[6;").and_then(|t| t.1.split_once('t')).and_then(|t| t.0.split_once(';')).and_then(|(h, w)| Some((w.parse().ok()?, h.parse().ok()?)));
        // SAFETY: a winsize is plain data that the call fills.
        let w = unsafe {
            let mut w: libc::winsize = std::mem::zeroed();
            libc::ioctl(self.tty.as_raw_fd(), libc::TIOCGWINSZ, &mut w);
            w
        };
        let size = Size { cols: w.ws_col.max(20) as usize, rows: w.ws_row.max(3) as usize, cell: cell.filter(|c: &(usize, usize)| c.0 > 0 && c.1 > 0).unwrap_or((16, 33)) };
        (size, got.contains("\x1b_Gi=1;OK"))
    }

    /// Keys and mouse out of what came in. What is not whole yet stays.
    pub fn events(&mut self) -> Vec<In> {
        let mut all = Vec::new();
        let mut waited = false;
        while let Some(&first) = self.buf.first() {
            let n = if first != 0x1b {
                let n = match first {
                    0xf0.. => 4,
                    0xe0.. => 3,
                    0xc0.. => 2,
                    _ => 1,
                };
                if self.buf.len() < n {
                    break;
                }
                all.push(In::Key(String::from_utf8_lossy(&self.buf[..n]).into_owned()));
                n
            } else if self.buf.get(1) == Some(&b'[') {
                let Some(end) = self.buf[2..].iter().position(|c| (0x40..=0x7e).contains(c)) else { break };
                let s = String::from_utf8_lossy(&self.buf[..end + 3]).into_owned();
                match s.strip_prefix("\x1b[<") {
                    Some(m) => {
                        let v: Vec<f64> = m[..m.len() - 1].split(';').filter_map(|v| v.parse().ok()).collect();
                        // No swipe is quite straight, so sideways reports of the wheel (66
                        // and 67) are mixed into it. A page has nowhere to go for them.
                        if let [b, x, y] = v[..] && b as u32 & 66 != 66 {
                            all.push(In::Mouse(b as u32, x, y, m.ends_with('M')));
                        }
                    }
                    None => all.push(In::Key(s)),
                }
                end + 3
            } else if self.buf.len() == 1 && !waited {
                // A report that came in two pieces, or the key: that comes alone.
                waited = true;
                self.wait(100);
                continue;
            } else {
                all.push(In::Key("\x1b".into()));
                1
            };
            waited = false;
            self.buf.drain(..n);
        }
        all
    }
}

impl Drop for Tty {
    fn drop(&mut self) {
        // SAFETY: the termios read from this terminal at the start.
        unsafe { libc::tcsetattr(self.tty.as_raw_fd(), libc::TCSANOW, &self.saved) };
    }
}
