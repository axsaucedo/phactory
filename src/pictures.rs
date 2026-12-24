// Pictures that the programs in panes send by the kitty graphics protocol, kept
// for the terminals of those who watch. Only pictures that placeholder
// characters stand for: ph moves, covers and clips those like text, while any
// other lands where the cursor of the whole window is, so it is dropped. Not
// here: ph's own logos (marks.rs), and which client has got what (render.rs).
use crate::marks::PLACE;
use std::sync::atomic::{AtomicU32, Ordering};

/// The longest command: the protocol has 4096 bytes of data in one at most.
const LONGEST: usize = 8 << 10;
/// Most that one pane may have kept, so that no program can fill the daemon.
/// What it names by a file counts as the name.
const MOST: usize = 64 << 20;
/// Our numbers are 0x60_0000 to 0x7f_ffff. None is a logo's, whose red is 80.
const FIRST: u32 = 0x60_0000;
static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Picture {
    /// The number the program gave it, and ours, which no other pane has.
    theirs: u32,
    pub ours: u32,
    /// The commands that make a terminal show it, whole ones up to `ready`.
    bytes: Vec<u8>,
    ready: usize,
}

impl Picture {
    /// What a terminal that has the first `had` bytes still lacks.
    pub fn rest(&self, had: usize) -> &[u8] {
        &self.bytes[had.min(self.ready)..self.ready]
    }
    pub fn ready(&self) -> usize {
        self.ready
    }
}

#[derive(Default)]
pub struct Pictures {
    /// A command that is still coming in: one can take many reads.
    apc: Vec<u8>,
    /// Pieces of the last picture follow.
    open: bool,
    pub all: Vec<Picture>,
}

impl Pictures {
    /// Look for commands in what a program prints. Nearly nothing for one that
    /// sends none.
    pub fn feed(&mut self, mut b: &[u8]) {
        while let Some(&c) = b.first() {
            if self.apc.is_empty() {
                let Some(at) = b.iter().position(|c| *c == 0x1b) else { return };
                b = &b[at..];
            } else if self.apc.len() < 3 && c != b"\x1b_G"[self.apc.len()] {
                self.apc.clear();
                continue;
            }
            self.apc.push(b[0]);
            b = &b[1..];
            if self.apc.ends_with(b"\x1b\\") {
                let apc = std::mem::take(&mut self.apc);
                self.command(&apc[3..apc.len() - 2]);
            } else if self.apc.len() > LONGEST {
                self.apc.clear();
                self.open = false;
            }
        }
    }

    fn command(&mut self, c: &[u8]) {
        let end = c.iter().position(|c| *c == b';').unwrap_or(c.len());
        let Ok(head) = std::str::from_utf8(&c[..end]) else { return };
        let keys: Vec<(&str, &str)> = head.split(',').filter_map(|k| k.split_once('=')).collect();
        let key = |k: &str| keys.iter().find(|x| x.0 == k).map(|x| x.1);
        let more = key("m") == Some("1");
        let id = key("i").and_then(|i| i.parse::<u32>().ok()).filter(|i| *i > 0);
        if self.open && id.is_none() && key("a").is_none() {
            if let Some(p) = self.all.last_mut() {
                p.add(&format!("q=2,m={}", more as u8), &c[end..], !more);
            }
            self.open = more;
            self.limit();
            return;
        }
        let placed = key("U") == Some("1");
        match (key("a").unwrap_or("t"), id) {
            ("t", Some(id)) => self.new_picture(id, &keys, &c[end..], more),
            ("T", Some(id)) if placed => self.new_picture(id, &keys, &c[end..], more),
            ("p", Some(id)) if placed => {
                if let Some(p) = self.all.iter_mut().find(|p| p.theirs == id) {
                    p.add(&p.named(&keys), b"", true);
                }
            }
            ("d", id) => match (key("d").unwrap_or("a"), id) {
                ("a" | "A", _) => self.all.clear(),
                ("i" | "I", Some(id)) => self.all.retain(|p| p.theirs != id),
                _ => {}
            },
            _ => {}
        }
    }

    fn new_picture(&mut self, theirs: u32, keys: &[(&str, &str)], data: &[u8], more: bool) {
        self.all.retain(|p| p.theirs != theirs);
        let ours = FIRST + NEXT.fetch_add(1, Ordering::Relaxed) % FIRST_TO_LAST;
        let mut p = Picture { theirs, ours, bytes: Vec::new(), ready: 0 };
        p.add(&p.named(keys), data, !more);
        self.all.push(p);
        self.open = more;
        self.limit();
    }

    fn limit(&mut self) {
        while self.all.iter().map(|p| p.bytes.len()).sum::<usize>() > MOST {
            self.all.remove(0);
            self.open &= !self.all.is_empty();
        }
    }

    /// Give the placeholders in a pane's rows our numbers. One that names no
    /// picture is a blank, or it could show that of another pane.
    pub fn place(&self, rows: &mut crate::draw::Grid) {
        use crate::vt::StyleColor;
        for row in rows.iter_mut().filter(|r| r.iter().any(|c| c.ch == PLACE)) {
            for c in std::rc::Rc::make_mut(row).iter_mut().filter(|c| c.ch == PLACE && !crate::draw::is_logo(c)) {
                let id = match c.st.fg_color {
                    StyleColor::Rgb(r, g, b) => u32::from_be_bytes([0, r, g, b]),
                    StyleColor::Palette(i) => i as u32,
                    StyleColor::None => 0,
                };
                match self.all.iter().find(|p| p.theirs == id) {
                    Some(p) => {
                        let [_, r, g, b] = p.ours.to_be_bytes();
                        (c.st.fg_color, c.st.underline) = (StyleColor::Rgb(r, g, b), false);
                    }
                    None => (c.ch, c.more) = ('\0', None),
                }
            }
        }
    }
}

const FIRST_TO_LAST: u32 = 0x20_0000;

/// Whether a colour is one of our numbers.
pub fn is_ours(c: (u8, u8, u8)) -> bool {
    (FIRST..FIRST + FIRST_TO_LAST).contains(&u32::from_be_bytes([0, c.0, c.1, c.2]))
}

/// Take a picture away from a terminal.
pub fn delete(ours: u32) -> String {
    format!("\x1b_Ga=d,d=I,i={ours},q=2\x1b\\")
}

impl Picture {
    /// The program's keys with our number, and no answer asked for: it would
    /// come to the client, as typing.
    fn named(&self, keys: &[(&str, &str)]) -> String {
        let rest: String = keys.iter().filter(|k| !matches!(k.0, "i" | "I" | "q" | "p")).map(|(k, v)| format!(",{k}={v}")).collect();
        format!("i={},q=2{rest}", self.ours)
    }

    fn add(&mut self, keys: &str, data: &[u8], whole: bool) {
        for part in [b"\x1b_G", keys.as_bytes(), data, b"\x1b\\"] {
            self.bytes.extend_from_slice(part);
        }
        if whole {
            self.ready = self.bytes.len();
        }
    }
}
