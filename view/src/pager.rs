// The page on the whole terminal, to read: scroll, search, follow links, select and
// copy, leave notes. It is pictures, made only for what is near the view. What they
// cannot do is done here from the map that the renderer gives of its text.
use crate::md::{self, Md};
use crate::page::*;
use crate::term::{self, In, ROWS, Size, Tty, b64};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
struct Tint(f64, f64, f64, f64, Rgb, f32);

struct Strip {
    id: u32,
    /// The colours that lie over it.
    tints: Vec<Tint>,
}

struct View {
    tty: Tty,
    doc: Md,
    file: PathBuf,
    /// The page itself, if it did not come from the file.
    source: Option<String>,
    theme: Theme,
    size: Size,
    /// The first row in view.
    top: i64,
    strips: BTreeMap<i64, Strip>,
    next: u32,
    tmp: PathBuf,
    /// Files whose picture is gone, once the terminal has surely read them.
    old: Vec<(Instant, PathBuf)>,
    /// What goes out after the next frame: pictures that it no longer shows.
    after: String,
    /// The last frame, as it was sent.
    last: String,
    sel: Option<(Spot, Spot)>,
    /// Where the button went down, on the page.
    press: Option<(f64, f64)>,
    clicked: (Option<Instant>, u32),
    /// Where he clicked last, on the page.
    pointed: Option<(f64, f64)>,
    query: String,
    found: Vec<(Spot, Spot)>,
    hit: usize,
    /// What is being typed: `/` a search, `c` a note.
    ask: Option<(char, String)>,
    /// The blocks with a note, and the file that the notes go to.
    notes: Vec<(PathBuf, u32)>,
    notes_file: Option<PathBuf>,
    back: Vec<(PathBuf, i64)>,
    says: String,
}

fn open_doc(file: &Path, source: Option<&str>, theme: Theme, size: Size) -> Result<Md, String> {
    let read;
    let source = match source {
        Some(s) => s,
        None => {
            read = md::source(file)?;
            &read
        }
    };
    let dir = file.parent().unwrap_or(Path::new("."));
    Md::new(source, dir, size.cols * size.cell.0, size.unit(), theme).ok_or("no colours on this system".into())
}

impl View {
    fn load(&mut self, file: &Path) -> Result<(), String> {
        self.doc = open_doc(file, None, self.theme, self.size)?;
        self.file = file.into();
        self.forget();
        (self.sel, self.found, self.pointed) = (None, Vec::new(), None);
        self.go(0);
        Ok(())
    }

    /// The window or the letters have another size: the page is laid out anew,
    /// and what was at the top stays there.
    fn resize(&mut self, size: Size) -> Result<(), String> {
        let y = self.top as f64 * self.size.cell.1 as f64;
        let line = self.doc.map.runs.iter().find(|r| r.at.y >= y).map(|r| r.line);
        (self.size, self.sel, self.pointed) = (size, None, None);
        self.forget();
        self.last.clear();
        self.doc = open_doc(&self.file, self.source.as_deref(), self.theme, size)?;
        if !self.found.is_empty() {
            self.found = self.doc.map.find(&self.query);
        }
        match line.filter(|_| self.top > 0) {
            Some(l) => self.go_to_line(l, 0),
            None => self.go(0),
        }
        Ok(())
    }

    /// Bring a line of the source to the top, or so many rows below it.
    fn go_to_line(&mut self, line: u32, below: i64) {
        let runs = &self.doc.map.runs;
        let at = runs.iter().rfind(|r| r.line > 0 && r.line <= line).map_or(0, |r| r.line);
        if let Some(y) = runs.iter().find(|r| r.line == at).map(|r| r.at.y) {
            self.go((y / self.size.cell.1 as f64) as i64 - below);
        }
    }

    /// Every picture is old.
    fn forget(&mut self) {
        for (_, s) in std::mem::take(&mut self.strips) {
            self.drop_strip(s.id);
        }
    }

    fn drop_strip(&mut self, id: u32) {
        self.after += &term::delete(id);
        self.old.push((Instant::now(), self.tmp.join(format!("{id}.rgba"))));
    }

    /// Rows for the page: the last one says where we are.
    fn shown(&self) -> i64 {
        (self.size.rows as i64 - 1).max(1)
    }

    fn total(&self) -> i64 {
        (self.doc.map.height / self.size.cell.1 as f64).ceil() as i64
    }

    fn go(&mut self, to: i64) {
        self.top = to.min(self.total() - self.shown()).max(0);
    }

    /// Bring a place of the page into view, a third down if it is not.
    fn reveal(&mut self, y: f64) {
        let row = (y / self.size.cell.1 as f64) as i64;
        if row < self.top + 1 || row >= self.top + self.shown() - 2 {
            self.go(row - self.shown() / 3);
        }
    }

    /// The colours that lie over a strip.
    fn tints(&self, n: i64) -> Vec<Tint> {
        let (from, high) = (n as f64 * (ROWS * self.size.cell.1) as f64, (ROWS * self.size.cell.1) as f64);
        let map = &self.doc.map;
        let mut all = Vec::new();
        let mut add = |r: Rect, c: Rgb, a: f32| {
            if r.y < from + high && r.y + r.h > from {
                all.push(Tint(r.x, r.y, r.w, r.h, c, a));
            }
        };
        for (_, block) in self.notes.iter().filter(|n| n.0 == self.file) {
            for r in map.runs.iter().filter(|r| r.block == *block) {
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
                add(r, PICKED, UNDER);
            }
        }
        all
    }

    /// Have a strip as it should look now. What to send for it, if anything.
    fn strip(&mut self, n: i64) -> String {
        let (wide, high) = (self.size.cols * self.size.cell.0, ROWS * self.size.cell.1);
        let tints = self.tints(n);
        if self.strips.get(&n).is_some_and(|s| s.tints == tints) {
            return String::new();
        }
        if let Some(s) = self.strips.remove(&n) {
            self.drop_strip(s.id);
        }
        let top = n as f64 * high as f64;
        let mut px = self.doc.strip(top, high, true);
        for t in &tints {
            tint(&mut px, wide, top, &Rect { x: t.0, y: t.1, w: t.2, h: t.3 }, t.4, t.5);
        }
        let id = self.next;
        self.next += 1;
        // In a file, so that what passes the picture on has only its name to keep.
        let file = self.tmp.join(format!("{id}.rgba"));
        if let Err(e) = std::fs::write(&file, px) {
            self.says = format!("cannot write a picture: {e}");
        }
        self.strips.insert(n, Strip { id, tints });
        format!("\x1b_Ga=T,U=1,t=f,f=32,s={wide},v={high},i={id},c={},r={ROWS},q=2;{}\x1b\\", self.size.cols, b64(file.to_string_lossy().as_bytes()))
    }

    fn draw(&mut self) {
        let mut s = String::new();
        for n in self.top.div_euclid(ROWS as i64)..=(self.top + self.shown() - 1).div_euclid(ROWS as i64) {
            s += &self.strip(n);
        }
        let new = !s.is_empty() || !self.after.is_empty();
        let mut frame = String::from("\x1b[?2026h\x1b[?25l");
        // The cells of a row with something selected say so too, behind the picture, where nobody sees it:
        // what draws a look for a selection knows from them where to search the picture.
        let picked: Vec<Rect> = self.sel.map_or(Vec::new(), |(a, b)| self.doc.map.rects(a, b));
        let high = self.size.cell.1 as f64;
        for y in 0..self.shown() {
            let (n, r) = ((self.top + y).div_euclid(ROWS as i64), (self.top + y).rem_euclid(ROWS as i64));
            let id = self.strips.get(&n).map_or(0, |s| s.id);
            let from = (self.top + y) as f64 * high;
            let place = term::place(id, r as usize, self.size.cols);
            frame += &format!("\x1b[{};1H", y + 1);
            if picked.iter().any(|p| p.y < from + high && p.y + p.h > from) {
                frame += &format!("\x1b[48;2;{};{};{}m{place}\x1b[49m", PICKED.0, PICKED.1, PICKED.2);
            } else {
                frame += &place;
            }
        }
        frame += &self.status();
        frame += "\x1b[?2026l";
        // At the end of the page the rest of a swipe moves nothing.
        if new || frame != self.last {
            s += &frame;
            s += &std::mem::take(&mut self.after);
            self.tty.write(&s);
            self.last = frame;
        }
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
            cursor = format!("\x1b[{};{}H\x1b[?25h", self.size.rows, left.chars().count() + 2);
        } else if !self.says.is_empty() {
            left += &self.says;
        } else {
            left += "space b page  / search  ] [ heading  drag copies  ";
            left += if self.notes_file.is_some() { "c note  q close" } else { "q close" };
        }
        let part = (self.top * 100 / (self.total() - self.shown()).max(1)).min(100);
        let right = format!("{part}% ");
        let left: String = left.chars().take(self.size.cols.saturating_sub(right.len() + 2)).collect();
        let gap = self.size.cols.saturating_sub(left.chars().count() + right.len() + 1);
        format!("\x1b[{};1H\x1b[0m\x1b[38;2;143;138;163m {left}{}{right}\x1b[0m{cursor}", self.size.rows, " ".repeat(gap))
    }

    /// With nothing to do: make a strip that is about to be needed, and let go
    /// of those far away. False if there was nothing to make.
    fn ahead(&mut self) -> bool {
        let (a, b) = (self.top.div_euclid(ROWS as i64), (self.top + self.shown() - 1).div_euclid(ROWS as i64));
        let page = b - a + 1;
        let far: Vec<i64> = self.strips.keys().copied().filter(|n| *n < a - 2 * page || *n > b + 2 * page).collect();
        for n in far {
            if let Some(s) = self.strips.remove(&n) {
                self.drop_strip(s.id);
            }
        }
        let last = (self.total() - 1).div_euclid(ROWS as i64);
        let want = (1..=page).flat_map(|i| [b + i, a - i]).find(|n| (0..=last).contains(n) && !self.strips.contains_key(n));
        let s = want.map_or(String::new(), |n| self.strip(n)) + &std::mem::take(&mut self.after);
        if !s.is_empty() {
            self.tty.write(&s);
        }
        want.is_some()
    }

    // ---- what he does ----

    fn copy(&mut self) {
        if let Some((a, b)) = self.sel {
            let t = self.doc.map.text(a, b);
            if !t.is_empty() {
                self.tty.write(&format!("\x1b]52;c;{}\x1b\\", b64(&t)));
                self.says = format!("copied {} characters", t.chars().count());
            }
        }
    }

    fn search(&mut self, what: &str) {
        self.query = what.into();
        self.found = self.doc.map.find(what);
        let y = self.top as f64 * self.size.cell.1 as f64;
        let runs = &self.doc.map.runs;
        self.hit = self.found.iter().position(|f| runs[f.0.0].at.y >= y).unwrap_or(0);
        self.show_hit();
    }

    fn show_hit(&mut self) {
        let Some(f) = self.found.get(self.hit) else {
            self.says = "not found".into();
            return;
        };
        self.says = format!("{} of {}  n next  N previous", self.hit + 1, self.found.len());
        let y = self.doc.map.runs[f.0.0].at.y;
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
            if !next.extension().is_some_and(|e| ["md", "markdown"].iter().any(|x| e == *x)) {
                self.outside(&next.to_string_lossy());
                return;
            }
            if let Err(e) = self.load(&next) {
                self.says = e;
                return;
            }
            self.says = format!("{}  Backspace goes back", next.file_name().unwrap_or_default().to_string_lossy());
        }
        self.back.push(from);
        if let Some(y) = self.doc.map.anchors.iter().find(|a| a.0 == name).map(|a| a.1).filter(|_| !name.is_empty()) {
            self.go((y / self.size.cell.1 as f64) as i64 - 1);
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
        let h = self.size.cell.1 as f64;
        let here = (self.top + 1) as f64 * h;
        let all = &self.doc.map.headings;
        let to = if on { all.iter().find(|y| **y > here + h) } else { all.iter().rev().find(|y| **y < here - h) };
        if let Some(y) = to.copied() {
            self.go((y / h) as i64 - 1);
        }
    }

    /// What a note is about: what is selected, else the block he clicked last,
    /// else what the search is at, else the first in view. The run, and its text.
    fn about(&self) -> Option<(usize, String)> {
        let map = &self.doc.map;
        if let Some((a, b)) = self.sel {
            return Some((a.0.min(b.0), map.text(a, b)));
        }
        let top = self.top as f64 * self.size.cell.1 as f64;
        let seen = |y: f64| y >= top && y < top + (self.shown() * self.size.cell.1 as i64) as f64;
        let clicked = self.pointed.filter(|p| seen(p.1)).and_then(|p| map.spot(p.0, p.1));
        let found = || self.found.get(self.hit).map(|f| f.0).filter(|f| seen(map.runs[f.0].at.y));
        let i = clicked.or_else(found).or_else(|| map.spot(0.0, top))?.0;
        let of = |r: &Run| r.block == map.runs[i].block;
        let (a, b) = (map.runs.iter().position(of)?, map.runs.iter().rposition(of)?);
        Some((i, map.text((a, 0), (b, map.runs[b].text.len()))))
    }

    fn note(&mut self, text: String) {
        let Some((i, quote)) = self.about() else { return };
        let run = &self.doc.map.runs[i];
        self.says = if run.line > 0 { format!("noted at line {}", run.line) } else { "noted".into() };
        if let Some(name) = self.notes_file.as_ref().and_then(|f| f.file_name()) {
            self.says += &format!(" in {}", name.to_string_lossy());
        }
        let block = run.block;
        let name = std::env::current_dir().ok().and_then(|d| self.file.strip_prefix(d).ok()).unwrap_or(&self.file);
        let note = format!("{}:{}: {text}\n    > {}\n", name.display(), run.line, quote.replace('\n', "\n    > "));
        // At once, and not at the end: whoever waits may read it as the page goes.
        let to = self.notes_file.as_ref().map(|f| std::fs::File::options().create(true).append(true).open(f).and_then(|mut f| f.write_all(note.as_bytes())));
        if let Some(Err(e)) = to {
            self.says = format!("cannot keep the note: {e}");
        }
        self.notes.push((self.file.clone(), block));
        self.sel = None;
    }

    fn mouse(&mut self, b: u32, x: f64, y: f64, press: bool) {
        if b & 64 != 0 {
            // A row for each: a terminal has turned the fingers' way into rows.
            self.go(self.top + if b & 1 == 0 { -1 } else { 1 });
            return;
        }
        let page_y = y + self.top as f64 * self.size.cell.1 as f64;
        if b & 3 != 0 {
            return;
        }
        if b & 32 != 0 {
            let Some(from) = self.press else { return };
            // Past the edge the page goes on.
            let end = (self.shown() * self.size.cell.1 as i64) as f64;
            if y < 2.0 {
                self.go(self.top - 1);
            } else if y >= end - 2.0 {
                self.go(self.top + 1);
            }
            if self.sel.is_none() && (x - from.0).hypot(page_y - from.1) < 6.0 {
                return;
            }
            let map = &self.doc.map;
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
            if let Some((i, c)) = self.doc.map.spot(from.0, from.1) {
                let t = &self.doc.map.runs[i].text;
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
        if let Some(to) = self.doc.map.link(from.0, from.1).map(String::from) {
            self.follow(&to);
        }
    }

    /// False when he is done.
    fn key(&mut self, k: &str) -> bool {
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
                if text.is_empty() { self.found.clear() } else { self.search(&text) }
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
            "c" if self.notes_file.is_none() => self.says = "nobody waits for notes (--notes FILE)".into(),
            "c" => self.ask = Some(('c', String::new())),
            "y" => self.copy(),
            "n" | "N" if !self.found.is_empty() => {
                let n = self.found.len();
                self.hit = (self.hit + if k == "n" { 1 } else { n - 1 }) % n;
                self.show_hit();
            }
            "\x7f" => {
                if let Some((f, top)) = self.back.pop() {
                    if f != self.file && let Err(e) = self.load(&f) {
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

static RESIZED: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(s: libc::c_int) {
    if s == libc::SIGWINCH { &RESIZED } else { &STOP }.store(true, Relaxed);
}

/// Show a page until he closes it. `line` of the source comes into view first.
pub fn read(mut tty: Tty, file: &Path, source: Option<String>, line: u32, notes_file: Option<PathBuf>, theme: Theme, size: Size) -> Result<(), String> {
    for s in [libc::SIGWINCH, libc::SIGHUP, libc::SIGTERM] {
        // SAFETY: the handler only sets a flag.
        unsafe { libc::signal(s, on_signal as *const () as libc::sighandler_t) };
    }
    let doc = open_doc(file, source.as_deref(), theme, size)?;
    let tmp = std::env::temp_dir().join(format!("ph-view-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    tty.write("\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1006h\x1b[?1016h");
    let mut v = View {
        tty, doc, file: file.into(), source, theme, size, top: 0, strips: BTreeMap::new(), next: 1, tmp, old: Vec::new(), after: String::new(), last: String::new(), sel: None, press: None,
        clicked: (None, 0), pointed: None, query: String::new(), found: Vec::new(), hit: 0, ask: None, notes: Vec::new(), notes_file, back: Vec::new(), says: String::new(),
    };
    if line > 1 {
        v.go_to_line(line, v.shown() / 3);
    }
    let end = v.run();
    v.forget();
    let after = std::mem::take(&mut v.after);
    v.tty.write(&(after + "\x1b[?1016l\x1b[?1006l\x1b[?1002l\x1b[?25h\x1b[?1049l"));
    let _ = std::fs::remove_dir_all(&v.tmp);
    end
}

impl View {
    fn run(&mut self) -> Result<(), String> {
        self.draw();
        let mut ahead = true;
        while !STOP.load(Relaxed) {
            if !self.tty.wait(if ahead { 0 } else { 500 }) {
                break;
            }
            if RESIZED.swap(false, Relaxed) {
                let (size, _) = self.tty.ask();
                self.resize(size)?;
                self.draw();
                ahead = true;
            }
            let events = self.tty.events();
            if events.is_empty() {
                ahead = ahead && self.ahead();
                continue;
            }
            for e in events {
                match e {
                    In::Key(k) if !self.key(&k) => return Ok(()),
                    In::Key(_) => {}
                    In::Mouse(b, x, y, press) => self.mouse(b, x, y, press),
                }
            }
            self.draw();
            ahead = true;
        }
        // Whoever started it can tell this from a page that he closed.
        Err("ended from outside".into())
    }
}
