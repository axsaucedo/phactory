// ph-view FILE: read Markdown or HTML as a page, in a pane of ph (or a Ghostty).
// The page is pictures (kitty graphics, placeholder characters), made only for
// what is near the view. What the pictures cannot do, selecting, links, search
// and notes, is done here from the map that the renderer gives of its text.
//   --webkit   Markdown through WebKit too, to compare
// PH_VIEW_NOTES: a file for the notes. PH_VIEW_OPEN: what opens a link, for open.
// PH_VIEW_LOG: a file for times. PH_VIEW_THEME: three colours, rrggbb,rrggbb,rrggbb.
mod md;
mod page;
mod web;

use base64::Engine;
use page::*;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The first rows of a picture, by the character that names them.
const ROW: [char; 8] = ['\u{305}', '\u{30D}', '\u{30E}', '\u{310}', '\u{312}', '\u{33D}', '\u{33E}', '\u{33F}'];
/// Rows in a strip. Small, since one is made anew for each change of a selection.
const ROWS: i64 = ROW.len() as i64;

enum Doc {
    Md(Box<md::Md>),
    Web(Box<web::Web>),
}

impl Doc {
    fn map(&self) -> &Map {
        match self {
            Doc::Md(m) => &m.map,
            Doc::Web(w) => &w.map,
        }
    }
    fn strip(&self, top: f64, height: usize) -> Vec<u8> {
        match self {
            Doc::Md(m) => m.strip(top, height),
            Doc::Web(w) => w.strip(top, height),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Tint(f64, f64, f64, f64, Rgb, f32);

struct Strip {
    id: u32,
    /// As it was drawn, before any colour was laid over it.
    base: Vec<u8>,
    tints: Vec<Tint>,
}

struct Note {
    block: u32,
    line: u32,
    quote: String,
    text: String,
}

enum In {
    Key(String),
    Mouse(u32, f64, f64, bool),
}

struct View {
    doc: Doc,
    file: PathBuf,
    webkit: bool,
    theme: Theme,
    cols: usize,
    rows: i64,
    cell: (usize, usize),
    top: i64,
    strips: BTreeMap<i64, Strip>,
    next: u32,
    tmp: PathBuf,
    /// Files whose picture is gone, once the terminal has surely read them.
    old: Vec<(Instant, PathBuf)>,
    /// What goes out after the next frame: pictures that it no longer shows.
    after: String,
    sel: Option<(Spot, Spot)>,
    press: Option<(f64, f64)>,
    clicked: (Option<Instant>, u32),
    /// Where he clicked last, on the page.
    pointed: Option<(f64, f64)>,
    found: Vec<(Spot, Spot)>,
    hit: usize,
    /// What is being typed: `/` a search, `c` a note.
    ask: Option<(char, String)>,
    notes: Vec<Note>,
    back: Vec<(PathBuf, i64)>,
    says: String,
    /// The keys go to a box of the page.
    typing: bool,
    log: Option<std::fs::File>,
    began: Instant,
}

fn b64(s: impl AsRef<[u8]>) -> String {
    base64::engine::general_purpose::STANDARD.encode(s)
}

fn out(s: &str) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(s.as_bytes());
    let _ = o.flush();
}

fn open_doc(file: &Path, webkit: bool, theme: Theme, width: usize, height: usize, u: f64) -> Result<Doc, String> {
    let is = |e: &[&str]| file.extension().is_some_and(|x| e.iter().any(|e| x.eq_ignore_ascii_case(e)));
    if is(&["html", "htm"]) {
        return Ok(Doc::Web(Box::new(web::Web::new(file, None, width, height, u)?)));
    }
    let source = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if webkit {
        return Ok(Doc::Web(Box::new(web::Web::new(file, Some(&web::html(&source)), width, height, u)?)));
    }
    let dir = file.parent().unwrap_or(Path::new("/"));
    md::Md::new(&source, dir, width, u, theme).map(|m| Doc::Md(Box::new(m))).ok_or("no colour space".into())
}

impl View {
    fn log(&mut self, what: &str, since: Instant) {
        if let Some(f) = &mut self.log {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            let _ = writeln!(f, "{now:.4} {:9.2} {what} {:.2} ms", self.began.elapsed().as_secs_f64() * 1000.0, since.elapsed().as_secs_f64() * 1000.0);
        }
    }

    /// Pixels of the screen in a point: the page follows the size of his font.
    fn unit(cell: (usize, usize)) -> f64 {
        cell.1 as f64 / 16.5
    }

    fn load(&mut self, file: &Path, top: i64) -> Result<(), String> {
        self.doc = open_doc(file, self.webkit, self.theme, self.cols * self.cell.0, self.shown() as usize * self.cell.1, Self::unit(self.cell))?;
        self.file = file.into();
        self.forget();
        (self.sel, self.found, self.typing) = (None, Vec::new(), false);
        self.go(top);
        Ok(())
    }

    /// Every picture is old.
    fn forget(&mut self) {
        for (_, s) in std::mem::take(&mut self.strips) {
            self.drop_strip(s.id);
        }
    }

    fn drop_strip(&mut self, id: u32) {
        self.after += &format!("\x1b_Ga=d,d=I,i={id},q=2\x1b\\");
        self.old.push((Instant::now(), self.tmp.join(format!("{id}.rgba"))));
    }

    /// Rows for the page: the last one says where we are.
    fn shown(&self) -> i64 {
        (self.rows - 1).max(1)
    }

    fn total(&self) -> i64 {
        (self.doc.map().height / self.cell.1 as f64).ceil() as i64
    }

    fn go(&mut self, to: i64) {
        self.top = to.min(self.total() - self.shown()).max(0);
    }

    /// Bring a place of the page into view, a third down if it is not.
    fn reveal(&mut self, y: f64) {
        let row = (y / self.cell.1 as f64) as i64;
        if row < self.top + 1 || row >= self.top + self.shown() - 2 {
            self.go(row - self.shown() / 3);
        }
    }

    /// The colours that lie over a strip.
    fn tints(&self, n: i64) -> Vec<Tint> {
        let (from, high) = (n as f64 * (ROWS as usize * self.cell.1) as f64, (ROWS as usize * self.cell.1) as f64);
        let map = self.doc.map();
        let mut all = Vec::new();
        let mut add = |r: Rect, c: Rgb, a: f32| {
            if r.y < from + high && r.y + r.h > from {
                all.push(Tint(r.x, r.y, r.w, r.h, c, a));
            }
        };
        for n in &self.notes {
            for r in map.runs.iter().filter(|r| r.block == n.block) {
                add(r.at, self.theme.lead[2], 0.16);
                add(Rect { x: r.at.x - 10.0, w: 4.0, ..r.at }, self.theme.lead[2], 1.0);
            }
        }
        for (i, f) in self.found.iter().enumerate() {
            for r in map.rects(f.0, f.1) {
                add(r, (240, 200, 90), if i == self.hit { 0.55 } else { 0.25 });
            }
        }
        if let Some((a, b)) = self.sel {
            for r in map.rects(a, b) {
                add(r, self.theme.lead[0], 0.40);
            }
        }
        all
    }

    /// Have a strip as it should look now. What to send for it, if anything.
    fn strip(&mut self, n: i64) -> String {
        let high = ROWS as usize * self.cell.1;
        let wide = self.cols * self.cell.0;
        let tints = self.tints(n);
        if self.strips.get(&n).is_some_and(|s| s.tints == tints) {
            return String::new();
        }
        let t = Instant::now();
        let base = match self.strips.remove(&n) {
            Some(s) => {
                self.drop_strip(s.id);
                s.base
            }
            None => {
                let b = self.doc.strip(n as f64 * high as f64, high);
                self.log("drew a strip in", t);
                b
            }
        };
        let id = self.next;
        self.next += 1;
        let file = self.tmp.join(format!("{id}.rgba"));
        let ok = if tints.is_empty() {
            std::fs::write(&file, &base)
        } else {
            let mut px = base.clone();
            for t in &tints {
                tint(&mut px, wide, n as f64 * high as f64, &Rect { x: t.0, y: t.1, w: t.2, h: t.3 }, t.4, t.5);
            }
            std::fs::write(&file, px)
        };
        if let Err(e) = ok {
            self.says = format!("cannot write a picture: {e}");
        }
        self.strips.insert(n, Strip { id, base, tints });
        format!("\x1b_Ga=t,t=f,f=32,s={wide},v={high},i={id},q=2;{}\x1b\\\x1b_Ga=p,U=1,i={id},c={},r={ROWS},q=2\x1b\\", b64(file.to_string_lossy().as_bytes()), self.cols)
    }

    fn draw(&mut self) {
        let t = Instant::now();
        let mut s = String::new();
        for n in self.top.div_euclid(ROWS)..=(self.top + self.shown() - 1).div_euclid(ROWS) {
            s += &self.strip(n);
        }
        s += "\x1b[?2026h\x1b[?25l";
        for y in 0..self.shown() {
            let (n, r) = ((self.top + y).div_euclid(ROWS), (self.top + y).rem_euclid(ROWS));
            let id = self.strips.get(&n).map_or(0, |s| s.id);
            s += &format!("\x1b[{};1H\x1b[38;2;{};{};{}m\u{10EEEE}{}\u{305}{}", y + 1, id >> 16 & 255, id >> 8 & 255, id & 255, ROW[r as usize], "\u{10EEEE}".repeat(self.cols - 1));
        }
        s += &self.status();
        s += "\x1b[?2026l";
        s += &std::mem::take(&mut self.after);
        out(&s);
        self.log("frame", t);
        let now = Instant::now();
        self.old.retain(|(at, f)| {
            let keep = now.duration_since(*at) < Duration::from_secs(2);
            if !keep {
                let _ = std::fs::remove_file(f);
            }
            keep
        });
    }

    fn status(&self) -> String {
        let mut left = String::new();
        let mut cursor = String::new();
        if let Some((k, t)) = &self.ask {
            let what: String = self.about().map_or(String::new(), |a| a.1.chars().take(30).collect());
            left = if *k == '/' { format!("/ {t}") } else { format!("note on \"{what}\": {t}") };
            cursor = format!("\x1b[{};{}H\x1b[?25h", self.rows, left.chars().count() + 2);
        } else if self.typing {
            left += "typing into the page, esc stops";
        } else if !self.says.is_empty() {
            left += &self.says;
        } else {
            left += "/ search  ] [ heading  c note  drag copies  q close";
        }
        let part = (self.top * 100 / (self.total() - self.shown()).max(1)).min(100);
        let right = format!("{part}% ");
        let left: String = left.chars().take(self.cols.saturating_sub(right.len() + 2)).collect();
        let gap = self.cols.saturating_sub(left.chars().count() + right.len() + 1);
        format!("\x1b[{};1H\x1b[0m\x1b[38;2;143;138;163m {left}{}{right}\x1b[0m{cursor}", self.rows, " ".repeat(gap))
    }

    /// With nothing to do: make a strip that is about to be needed, and let go
    /// of those far away. False if there was nothing to make.
    fn ahead(&mut self) -> bool {
        let (a, b) = (self.top.div_euclid(ROWS), (self.top + self.shown() - 1).div_euclid(ROWS));
        let page = b - a + 1;
        let far: Vec<i64> = self.strips.keys().copied().filter(|n| *n < a - 2 * page || *n > b + 2 * page).collect();
        for n in far {
            if let Some(s) = self.strips.remove(&n) {
                self.drop_strip(s.id);
            }
        }
        let last = (self.total() - 1).div_euclid(ROWS);
        let want = (1..=page).flat_map(|i| [b + i, a - i]).find(|n| (0..=last).contains(n) && !self.strips.contains_key(n));
        let s = want.map_or(String::new(), |n| self.strip(n)) + &std::mem::take(&mut self.after);
        if !s.is_empty() {
            out(&s);
        }
        want.is_some()
    }

    // ---- what he does ----

    fn copy(&mut self) {
        if let Some((a, b)) = self.sel {
            let t = self.doc.map().text(a, b);
            if !t.is_empty() {
                out(&format!("\x1b]52;c;{}\x1b\\", b64(&t)));
                self.says = format!("copied {} characters", t.chars().count());
                self.log(&format!("copied {t:?}"), Instant::now());
            }
        }
    }

    fn search(&mut self, what: &str) {
        self.found = self.doc.map().find(what);
        let y = self.top as f64 * self.cell.1 as f64;
        let runs = &self.doc.map().runs;
        self.hit = self.found.iter().position(|f| runs[f.0.0].at.y >= y).unwrap_or(0);
        self.show_hit();
    }

    fn show_hit(&mut self) {
        let Some(f) = self.found.get(self.hit) else {
            self.says = "not found".into();
            return;
        };
        self.says = format!("{} of {}  n next  N previous", self.hit + 1, self.found.len());
        let y = self.doc.map().runs[f.0.0].at.y;
        self.reveal(y);
    }

    fn follow(&mut self, to: &str) {
        let (path, name) = to.split_once('#').unwrap_or((to, ""));
        if path.contains("://") || path.starts_with("mailto:") {
            self.outside(to);
            return;
        }
        let from = (self.file.clone(), self.top);
        if !path.is_empty() {
            let next = self.file.parent().unwrap_or(Path::new("/")).join(path.replace("%20", " "));
            if !next.extension().is_some_and(|e| ["md", "html", "htm", "markdown"].iter().any(|x| e == *x)) {
                self.outside(&next.to_string_lossy());
                return;
            }
            if let Err(e) = self.load(&next, 0) {
                self.says = e;
                return;
            }
            self.says = format!("{}  backspace goes back", next.file_name().unwrap_or_default().to_string_lossy());
        }
        self.back.push(from);
        if let Some(y) = self.doc.map().anchors.iter().find(|a| a.0 == name).map(|a| a.1).filter(|_| !name.is_empty()) {
            self.go((y / self.cell.1 as f64) as i64 - 1);
        }
    }

    fn outside(&mut self, what: &str) {
        let with = std::env::var("PH_VIEW_OPEN").unwrap_or("open".into());
        let ok = std::process::Command::new(&with).arg(what).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
        self.says = match ok {
            Ok(_) => format!("opened {what}"),
            Err(e) => format!("cannot run {with}: {e}"),
        };
    }

    fn heading(&mut self, on: bool) {
        let h = self.cell.1 as f64;
        let here = (self.top + 1) as f64 * h;
        let all = &self.doc.map().headings;
        let to = if on { all.iter().find(|y| **y > here + h) } else { all.iter().rev().find(|y| **y < here - h) };
        if let Some(y) = to.copied() {
            self.go((y / h) as i64 - 1);
        }
    }

    /// What a note is about: what is selected, else the block he clicked last,
    /// else what the search is at, else the first in view. The run, and its text.
    fn about(&self) -> Option<(usize, String)> {
        let map = self.doc.map();
        if let Some((a, b)) = self.sel {
            return Some((a.0.min(b.0), map.text(a, b)));
        }
        let top = self.top as f64 * self.cell.1 as f64;
        let seen = |y: f64| y >= top && y < top + (self.shown() * self.cell.1 as i64) as f64;
        let clicked = self.pointed.filter(|p| seen(p.1)).and_then(|p| map.spot(p.0, p.1));
        let found = || self.found.get(self.hit).map(|f| f.0).filter(|f| seen(map.runs[f.0].at.y));
        let i = clicked.or_else(found).or_else(|| map.spot(0.0, top))?.0;
        let of = |r: &Run| r.block == map.runs[i].block;
        let (a, b) = (map.runs.iter().position(of)?, map.runs.iter().rposition(of)?);
        Some((i, map.text((a, 0), (b, map.runs[b].text.len()))))
    }

    fn note(&mut self, text: String) {
        let Some((i, quote)) = self.about() else { return };
        let run = &self.doc.map().runs[i];
        self.says = if run.line > 0 { format!("noted at line {}", run.line) } else { "noted".into() };
        self.notes.push(Note { block: run.block, line: run.line, quote, text });
        self.sel = None;
    }

    fn mouse(&mut self, b: u32, x: f64, y: f64, press: bool) {
        if b & 64 != 0 {
            self.go(self.top + if b & 1 == 0 { -2 } else { 2 });
            return;
        }
        let page_y = y + self.top as f64 * self.cell.1 as f64;
        if b & 3 != 0 {
            return;
        }
        if b & 32 != 0 {
            let Some(from) = self.press else { return };
            // Past the edge the page goes on.
            let end = (self.shown() * self.cell.1 as i64) as f64;
            if y < 2.0 {
                self.go(self.top - 1);
            } else if y >= end - 2.0 {
                self.go(self.top + 1);
            }
            if self.sel.is_none() && (x - from.0).hypot(page_y - from.1) < 6.0 {
                return;
            }
            let map = self.doc.map();
            self.sel = map.spot(from.0, from.1).zip(map.spot(x, page_y));
            return;
        }
        if press {
            self.press = Some((x, page_y));
            let again = self.clicked.0.is_some_and(|t| t.elapsed() < Duration::from_millis(400));
            self.clicked = (Some(Instant::now()), if again { self.clicked.1 + 1 } else { 1 });
            (self.sel, self.says) = (None, String::new());
            return;
        }
        let Some(from) = self.press.take() else { return };
        self.pointed = Some(from);
        if self.sel.is_some() {
            self.copy();
            return;
        }
        if self.clicked.1 > 1 {
            // Two clicks take a word, three the line.
            if let Some((i, c)) = self.doc.map().spot(from.0, from.1) {
                let t = &self.doc.map().runs[i].text;
                let (mut a, mut b) = (0, t.len());
                if self.clicked.1 == 2 {
                    a = t[..c].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
                    b = c + t[c..].iter().position(|c| c.is_whitespace()).unwrap_or(t.len() - c);
                }
                self.sel = Some(((i, a), (i, b)));
                self.copy();
            }
            return;
        }
        if let Some(to) = self.doc.map().link(from.0, from.1).map(String::from) {
            self.follow(&to);
        } else if let Doc::Web(w) = &mut self.doc {
            let t = Instant::now();
            let did = w.click(from.0, from.1);
            self.typing = did == "edit";
            self.changed();
            self.log("a click in the page took", t);
        }
    }

    /// The page may look different now.
    fn changed(&mut self) {
        if let Doc::Web(w) = &mut self.doc {
            let copied = w.changed();
            if !copied.is_empty() {
                out(&format!("\x1b]52;c;{}\x1b\\", b64(&copied)));
                self.says = format!("the page copied {} characters", copied.chars().count());
            }
        }
        self.forget();
        (self.found, self.sel) = (Vec::new(), None);
        self.go(self.top);
    }

    /// False when he is done.
    fn key(&mut self, k: &str) -> bool {
        if self.typing {
            if k == "\x1b" {
                self.typing = false;
            } else if let Doc::Web(w) = &self.doc {
                let t = Instant::now();
                w.key(k);
                self.changed();
                self.log("a key in the page took", t);
            }
            return true;
        }
        if let Some((what, mut text)) = self.ask.take() {
            match k {
                "\x1b" => self.found.clear(),
                "\r" if what == 'c' => {
                    if !text.trim().is_empty() {
                        self.note(text);
                    }
                    return true;
                }
                "\r" => {}
                "\x7f" => {
                    text.pop();
                    self.ask = Some((what, text.clone()));
                }
                k if !k.starts_with(|c: char| c.is_control()) => {
                    text += k;
                    self.ask = Some((what, text.clone()));
                }
                _ => self.ask = Some((what, text.clone())),
            }
            if what == '/' && k != "\x1b" {
                let t = Instant::now();
                if text.is_empty() { self.found.clear() } else { self.search(&text) }
                self.log("search took", t);
            }
            return true;
        }
        self.says.clear();
        let page = self.shown() - 2;
        match k {
            "q" | "\x03" => return false,
            "\x1b" => (self.sel, self.found) = (None, Vec::new()),
            "j" | "\x1b[B" => self.go(self.top + 2),
            "k" | "\x1b[A" => self.go(self.top - 2),
            " " | "f" | "\x1b[6~" => self.go(self.top + page),
            "b" | "\x1b[5~" => self.go(self.top - page),
            "d" => self.go(self.top + page / 2),
            "u" => self.go(self.top - page / 2),
            "g" | "\x1b[H" => self.go(0),
            "G" | "\x1b[F" => self.go(i64::MAX / 2),
            "]" => self.heading(true),
            "[" => self.heading(false),
            "/" => self.ask = Some(('/', String::new())),
            "c" => self.ask = Some(('c', String::new())),
            "y" => self.copy(),
            "n" | "N" if !self.found.is_empty() => {
                let n = self.found.len();
                self.hit = (self.hit + if k == "n" { 1 } else { n - 1 }) % n;
                self.show_hit();
            }
            "\x7f" => {
                if let Some((f, top)) = self.back.pop() {
                    if f != self.file && let Err(e) = self.load(&f, 0) {
                        self.says = e;
                    }
                    self.go(top);
                }
            }
            _ => {}
        }
        true
    }
}

/// Keys and mouse out of what the terminal sends; what is not whole yet stays.
fn events(buf: &mut Vec<u8>) -> Vec<In> {
    let mut all = Vec::new();
    while !buf.is_empty() {
        let n = if buf[0] != 0x1b {
            let n = match buf[0] {
                0xf0.. => 4,
                0xe0.. => 3,
                0xc0.. => 2,
                _ => 1,
            };
            if buf.len() < n {
                break;
            }
            all.push(In::Key(String::from_utf8_lossy(&buf[..n]).into_owned()));
            n
        } else if buf.get(1) == Some(&b'[') {
            let Some(end) = buf[2..].iter().position(|c| (0x40..=0x7e).contains(c)) else { break };
            let s = String::from_utf8_lossy(&buf[..end + 3]).into_owned();
            match s.strip_prefix("\x1b[<") {
                Some(m) => {
                    let v: Vec<f64> = m[..m.len() - 1].split(';').filter_map(|v| v.parse().ok()).collect();
                    if let [b, x, y] = v[..] {
                        all.push(In::Mouse(b as u32, x, y, m.ends_with('M')));
                    }
                }
                None => all.push(In::Key(s)),
            }
            end + 3
        } else {
            all.push(In::Key("\x1b".into()));
            1
        };
        buf.drain(..n);
    }
    all
}

/// What came in within this time.
fn read(ms: i32) -> Option<Vec<u8>> {
    let mut p = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
    // SAFETY: one valid pollfd.
    if unsafe { libc::poll(&mut p, 1, ms) } <= 0 {
        return Some(Vec::new());
    }
    let mut b = [0u8; 4096];
    match std::io::stdin().lock().read(&mut b) {
        Ok(0) | Err(_) => None,
        Ok(n) => Some(b[..n].to_vec()),
    }
}

/// The window in cells, and a cell in pixels as the terminal says it.
fn size() -> (usize, i64, (usize, usize)) {
    // SAFETY: a winsize is plain data that the call fills.
    let mut w: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut w) };
    out("\x1b[16t");
    let mut got = Vec::new();
    let until = Instant::now() + Duration::from_millis(300);
    let mut cell = (16, 33);
    while Instant::now() < until {
        got.extend(read(20).unwrap_or_default());
        let s = String::from_utf8_lossy(&got);
        if let Some((h, w)) = s.find("\x1b[6;").and_then(|i| s[i + 4..].split_once('t')).and_then(|t| t.0.split_once(';')) {
            cell = (w.parse().unwrap_or(16), h.parse().unwrap_or(33));
            break;
        }
    }
    (w.ws_col.max(20) as usize, w.ws_row.max(3) as i64, cell)
}

static RESIZED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_signal(s: libc::c_int) {
    let what = if s == libc::SIGWINCH { &RESIZED } else { &STOP };
    what.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn theme() -> Theme {
    let mut lead = [(176, 112, 255), (0, 176, 255), (255, 94, 135)];
    for (c, h) in lead.iter_mut().zip(std::env::var("PH_VIEW_THEME").unwrap_or_default().split(',')) {
        if let Ok(v) = u32::from_str_radix(h, 16) {
            *c = ((v >> 16) as u8, (v >> 8) as u8, v as u8);
        }
    }
    Theme { lead }
}

fn main() {
    let began = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let webkit = args.iter().any(|a| a == "--webkit");
    let Some(file) = args.iter().find(|a| !a.starts_with("--")) else { return eprintln!("usage: ph-view [--webkit] FILE") };
    let file = match std::fs::canonicalize(file) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("ph-view: {file}: {e}");
            std::process::exit(1);
        }
    };
    // SAFETY: plain calls on our own terminal, and handlers that only set a flag.
    let saved = unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        libc::tcgetattr(0, &mut t);
        let mut raw = t;
        libc::cfmakeraw(&mut raw);
        libc::tcsetattr(0, libc::TCSANOW, &raw);
        for s in [libc::SIGWINCH, libc::SIGHUP, libc::SIGTERM] {
            libc::signal(s, on_signal as *const () as libc::sighandler_t);
        }
        t
    };
    out("\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1006h\x1b[?1016h");
    let r = run(&file, webkit, began);
    out("\x1b[?1016l\x1b[?1006l\x1b[?1002l\x1b[?25h\x1b[?1049l");
    // SAFETY: as it was before.
    unsafe { libc::tcsetattr(0, libc::TCSANOW, &saved) };
    if let Err(e) = r {
        eprintln!("ph-view: {e}");
        std::process::exit(1);
    }
}

fn run(file: &Path, webkit: bool, began: Instant) -> Result<(), String> {
    let (cols, rows, cell) = size();
    let theme = theme();
    let tmp = std::env::temp_dir().join(format!("ph-view-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let log = std::env::var("PH_VIEW_LOG").ok().and_then(|f| std::fs::OpenOptions::new().create(true).append(true).open(f).ok());
    let doc = open_doc(file, webkit, theme, cols * cell.0, (rows - 1).max(1) as usize * cell.1, View::unit(cell));
    let doc = match doc {
        Ok(d) => d,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    let mut v = View {
        doc, file: file.into(), webkit, theme, cols, rows, cell, top: 0, strips: BTreeMap::new(), next: 1, tmp, old: Vec::new(), after: String::new(), sel: None, press: None,
        clicked: (None, 0), pointed: None, found: Vec::new(), hit: 0, ask: None, notes: Vec::new(), back: Vec::new(), says: String::new(), typing: false, log, began,
    };
    v.log("opened", began);
    v.draw();
    v.log("first picture", began);
    let mut buf = Vec::new();
    let mut ahead = true;
    use std::sync::atomic::Ordering::Relaxed;
    while !STOP.load(Relaxed) {
        // WebKit still looks for the text of the page.
        let looking = if let Doc::Web(w) = &mut v.doc { w.looking() } else { false };
        let Some(b) = read(if ahead { 0 } else if looking { 5 } else { 500 }) else { break };
        if RESIZED.swap(false, Relaxed) {
            let at = v.top as f64 / v.total().max(1) as f64;
            (v.cols, v.rows, v.cell) = size();
            let f = v.file.clone();
            v.load(&f, 0)?;
            v.go((at * v.total() as f64) as i64);
            v.draw();
            ahead = true;
            continue;
        }
        if b.is_empty() {
            ahead = ahead && v.ahead();
            continue;
        }
        let t = Instant::now();
        buf.extend(b);
        let mut on = true;
        for e in events(&mut buf) {
            match e {
                In::Key(k) => on = on && v.key(&k),
                In::Mouse(b, x, y, p) => v.mouse(b, x, y, p),
            }
        }
        if !on {
            break;
        }
        v.draw();
        v.log("an event was drawn after", t);
        ahead = true;
    }
    if let Some(f) = std::env::var_os("PH_VIEW_NOTES").filter(|_| !v.notes.is_empty()) {
        let name = std::env::current_dir().ok().and_then(|d| v.file.strip_prefix(d).ok().map(PathBuf::from)).unwrap_or(v.file.clone());
        let text: String = v.notes.iter().map(|n| format!("{}{}: {}\n    > {}\n", name.display(), if n.line > 0 { format!(":{}", n.line) } else { String::new() }, n.text, n.quote.replace('\n', "\n    > "))).collect();
        let _ = std::fs::write(f, text);
    }
    v.forget();
    out(&v.after);
    let _ = std::fs::remove_dir_all(&v.tmp);
    Ok(())
}
