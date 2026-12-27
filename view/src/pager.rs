// The page on the whole terminal, to read: scroll, search, follow links, select and
// copy, leave notes. It is pictures, made only for what is near the view. What they
// cannot do is done here from the map that the renderer gives of its text.
use crate::field::{Did, Field, fit};
use crate::md::{self, Md};
use crate::page::*;
use crate::term::{self, In, ROWS, Size, Tty, b64};
use std::collections::BTreeMap;
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use unicode_width::UnicodeWidthStr;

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
    /// The page as it was when he opened it, whatever becomes of the file meanwhile, or with
    /// `watch` as it is now.
    source: String,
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
    clicked: (Option<(Instant, f64, f64)>, u32),
    /// Where he clicked last, on the page.
    pointed: Option<(f64, f64)>,
    query: String,
    found: Vec<(Spot, Spot)>,
    hit: usize,
    ask: Option<Ask>,
    /// The blocks with a note, and the file that the notes go to.
    notes: Vec<Block>,
    notes_file: Option<PathBuf>,
    /// How far that file is done, and where it ended when we wrote last. Between the two
    /// is the note that he is writing.
    kept: (u64, u64),
    /// What he had typed into notes that he left with Escape.
    aside: Vec<(Block, String)>,
    /// The link that Enter opens.
    chosen: Option<usize>,
    /// The pages he came from, and where he was.
    back: Vec<(PathBuf, Place)>,
    watch: Option<Watch>,
    /// The command that Tab runs in place of the page.
    other: Option<String>,
    says: String,
}

/// What tells one state of a file from another: when it was written, how long it is and which file.
type Stamp = (std::time::SystemTime, u64, u64);

/// A look at the page's file each half second, which is as often as the reader wakes anyway. Not
/// kqueue: that stays with the old file when an editor puts a new one in its place, so the folder
/// would have to be watched too.
struct Watch {
    /// As it was at the last look, and when it was drawn.
    last: Option<Stamp>,
    drawn: Option<Stamp>,
    at: Instant,
}

impl Watch {
    fn new() -> Watch {
        Watch { last: None, drawn: None, at: Instant::now() }
    }

    /// Whether there is something new, and all of it: two looks must see the same. While the file is
    /// gone or empty somebody is writing it, and the page stays as it was.
    fn changed(&mut self, file: &Path) -> bool {
        if self.at.elapsed() < Duration::from_millis(400) {
            return false;
        }
        self.at = Instant::now();
        let now = std::fs::metadata(file).ok().filter(|m| m.len() > 0).and_then(|m| Some((m.modified().ok()?, m.len(), m.ino())));
        let whole = now.is_some() && now == std::mem::replace(&mut self.last, now);
        whole && now != std::mem::replace(&mut self.drawn, now)
    }
}

/// A block of a page by its number and its text, since a file that changes gives it another number.
struct Block {
    file: PathBuf,
    block: u32,
    text: String,
}

/// Where he is on a page, so that it is found again when the page has changed.
struct Place {
    top: i64,
    /// The lines in view, and how far below its top.
    lines: Vec<(Vec<char>, f64)>,
    /// The link that he is at: where it leads, and which of those that lead there.
    link: Option<(String, usize)>,
}

/// What he types into.
struct Ask {
    field: Field,
    /// What the note is about, or none for a search. Settled when it begins: the page may
    /// move under it, or be laid out anew.
    note: Option<About>,
}

struct About {
    at: Block,
    line: u32,
    quote: String,
}

/// The rows a note has at most. In more it scrolls.
const HIGH: usize = 6;

impl About {
    /// The note in the file: its other lines are set in, as what it is about is.
    fn says(&self, text: &str) -> String {
        let name = std::env::current_dir().ok().and_then(|d| self.at.file.strip_prefix(d).ok()).unwrap_or(&self.at.file);
        format!("{}:{}: {}\n    > {}\n", name.display(), self.line, text.trim().replace('\n', "\n    "), self.quote.replace('\n', "\n    > "))
    }
}

fn open_doc(file: &Path, source: &str, theme: Theme, size: Size) -> Result<Md, String> {
    let dir = file.parent().unwrap_or(Path::new("."));
    Md::new(source, dir, size.cols * size.cell.0, size.unit(), theme, true).ok_or("no colours on this system".into())
}

impl View {
    fn load(&mut self, file: &Path) -> Result<(), String> {
        let source = md::source(file)?;
        self.doc = open_doc(file, &source, self.theme, self.size)?;
        (self.file, self.source) = (file.into(), source);
        self.forget();
        (self.sel, self.found, self.pointed, self.chosen) = (None, Vec::new(), None, None);
        self.watch = self.watch.take().map(|_| Watch::new());
        self.find_blocks();
        self.go(0);
        Ok(())
    }

    /// The file has changed: the page is laid out anew, and where he was, what he searches and what
    /// he writes stay.
    fn reload(&mut self) -> Result<(), String> {
        let Ok(source) = md::source(&self.file) else { return Ok(()) };
        if source == self.source {
            return Ok(());
        }
        let high = self.size.cell.1 as f64;
        let place = self.place(self.chosen);
        let below = |v: &View, f: &(Spot, Spot)| v.doc.map.runs[f.0.0].at.y - v.top as f64 * high;
        let hit = self.found.get(self.hit).map(|f| below(self, f));
        self.doc = open_doc(&self.file, &source, self.theme, self.size)?;
        self.source = source;
        self.forget();
        (self.sel, self.press, self.pointed) = (None, None, None);
        self.back_to(&place);
        self.find_blocks();
        if hit.is_some() || matches!(&self.ask, Some(Ask { note: None, .. })) {
            self.found = self.doc.map.find(&self.query);
            // The one he was at is the one that stands where it stood.
            let far = |f: &(Spot, Spot)| (below(self, f) - hit.unwrap_or(0.0)).abs();
            self.hit = (0..self.found.len()).min_by(|a, b| far(&self.found[*a]).total_cmp(&far(&self.found[*b]))).unwrap_or(0);
            self.says = if self.found.is_empty() { "not found".into() } else { self.which_hit() };
        }
        Ok(())
    }

    fn place(&self, link: Option<usize>) -> Place {
        let high = self.size.cell.1 as f64;
        let (from, to) = (self.top as f64 * high, (self.top + self.shown()) as f64 * high);
        let lines = self.doc.map.runs.iter().filter(|r| r.at.y >= from && r.at.y < to).map(|r| (r.text.clone(), r.at.y - from)).collect();
        let links = &self.doc.map.links;
        let link = link.and_then(|i| Some((links.get(i)?.to.clone(), links[..i].iter().filter(|l| l.to == links[i].to).count())));
        Place { top: self.top, lines, link }
    }

    /// To a place from before. Where most of the lines that were in view are now, not counting any that
    /// the page has twice: one line may have gone, or moved to another part.
    fn back_to(&mut self, was: &Place) {
        let high = self.size.cell.1 as f64;
        let runs = &self.doc.map.runs;
        let mut tops = Vec::new();
        for (text, below) in &was.lines {
            let mut same = runs.iter().filter(|r| r.text == *text);
            if let (Some(r), None) = (same.next(), same.next()) {
                tops.push(((r.at.y - below) / high).round() as i64);
            }
        }
        let most = tops.iter().rev().max_by_key(|t| tops.iter().filter(|o| o == t).count()).copied();
        // He who is at the top reads what is new there.
        self.go(if was.top == 0 { 0 } else { most.unwrap_or(was.top) });
        self.chosen = was.link.as_ref().and_then(|(to, n)| (0..self.doc.map.links.len()).filter(|i| self.doc.map.links[*i].to == *to).nth(*n));
    }

    /// Find the blocks again that have a note or get one. One whose text is gone has no mark, and its note stays.
    fn find_blocks(&mut self) {
        let writes = self.ask.as_mut().and_then(|a| a.note.as_mut());
        let (writes, line) = writes.map(|a| (&mut a.at, &mut a.line)).unzip();
        let mut of: Vec<(&mut Block, Option<&mut u32>)> = self.notes.iter_mut().chain(self.aside.iter_mut().map(|a| &mut a.0)).map(|b| (b, None)).collect();
        of.extend(writes.map(|b| (b, line)));
        of.retain(|b| b.0.file == self.file);
        if of.is_empty() {
            return;
        }
        let all = self.doc.map.blocks();
        for (b, line) in of {
            let now = all.iter().filter(|n| n.2 == b.text).min_by_key(|n| n.0.abs_diff(b.block));
            b.block = now.map_or(u32::MAX, |n| n.0);
            if let Some((line, now)) = line.zip(now) {
                *line = now.1;
            }
        }
    }

    /// The window or the letters have another size: the page is laid out anew,
    /// and what was at the top stays there.
    fn resize(&mut self, size: Size) -> Result<(), String> {
        let y = self.top as f64 * self.size.cell.1 as f64;
        let line = self.doc.map.runs.iter().find(|r| r.at.y >= y).map(|r| r.line);
        (self.size, self.sel, self.pointed) = (size, None, None);
        self.forget();
        self.last.clear();
        self.doc = open_doc(&self.file, &self.source, self.theme, size)?;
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

    /// Move the wide diagrams in view sideways, or the one with this run of the page until it shows.
    fn slide(&mut self, by: i64, show: Option<usize>) {
        let (wide, high) = (self.size.cell.0 as f64, self.size.cell.1 as f64);
        let from = self.top as f64 * high;
        for r in self.doc.slide(from, from + self.shown() as f64 * high, by as f64 * wide, show) {
            let strip = |y: f64| (y / high) as i64 / ROWS as i64;
            for n in strip(r.y)..=strip(r.y + r.h) {
                if let Some(s) = self.strips.remove(&n) {
                    self.drop_strip(s.id);
                }
            }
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
        for n in self.notes.iter().filter(|n| n.file == self.file) {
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
        for r in self.chosen.iter().filter_map(|i| map.links.get(*i)).flat_map(|l| &l.at) {
            for (r, c, a) in chosen(*r, &self.theme) {
                add(r, c, a);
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
        let (foot, cursor) = self.foot();
        for y in 0..self.size.rows - foot.len() {
            let y = y as i64;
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
        for (i, row) in foot.iter().enumerate() {
            frame += &format!("\x1b[{};1H\x1b[0m{row}\x1b[0m\x1b[K", self.size.rows - foot.len() + i + 1);
        }
        if let Some((y, x)) = cursor {
            frame += &format!("\x1b[{};{}H\x1b[?25h", self.size.rows - foot.len() + y + 1, x + 1);
        }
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

    /// The columns of the field he types into.
    fn wide(&self) -> usize {
        self.size.cols.saturating_sub(4).max(8)
    }

    /// The rows under the page, the cursor in them: where we are, or what he types.
    fn foot(&mut self) -> (Vec<String>, Option<(usize, usize)>) {
        let (cols, wide) = (self.size.cols, self.wide());
        let grey = "\x1b[38;2;143;138;163m";
        let part = (self.top * 100 / (self.total() - self.shown()).max(1)).min(100);
        let line = |left: &str, right: &str| {
            let left = fit(left, cols.saturating_sub(right.len() + 2));
            let gap = cols.saturating_sub(left.width() + right.len() + 1);
            format!("{grey} {left}{}{right}", " ".repeat(gap))
        };
        match &mut self.ask {
            Some(Ask { field, note: Some(about) }) => {
                let what: String = about.quote.chars().take(30).map(|c| if c.is_control() { ' ' } else { c }).collect();
                let (rows, (y, x)) = field.show(wide, HIGH.min(self.size.rows.saturating_sub(2)).max(1));
                let keys = "Enter keeps it  alt+Enter new line  Escape leaves ";
                let head = format!("note on \"{what}\":");
                let keys = if head.width() + keys.len() + 4 < cols { keys } else { "" };
                (std::iter::once(line(&head, keys)).chain(rows.into_iter().map(|r| format!("  {r}"))).collect(), Some((y + 1, x + 2)))
            }
            Some(Ask { field, .. }) => {
                let (rows, (_, x)) = field.show(wide.saturating_sub(6).max(2), 1);
                (vec![line(&format!("/ {}", rows[0]), &format!("{part}% "))], Some((0, x + 3)))
            }
            None => {
                let keys = format!("{}{}space b page  / search  drag copies  {}q close", if self.other.is_some() { "Tab switches  " } else { "" }, if self.doc.map.links.is_empty() { "] [ heading  " } else { "\u{2193} \u{2191} link  Enter opens  " }, if self.notes_file.is_some() { "c note  " } else { "" });
                (vec![line(if self.says.is_empty() { &keys } else { &self.says }, &format!("{part}% "))], None)
            }
        }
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

    fn which_hit(&self) -> String {
        format!("{} of {}  n next  N previous", self.hit + 1, self.found.len())
    }

    fn show_hit(&mut self) {
        let Some(f) = self.found.get(self.hit) else {
            self.says = "not found".into();
            return;
        };
        self.says = self.which_hit();
        let run = f.0.0;
        self.reveal(self.doc.map.runs[run].at.y);
        self.slide(0, Some(run));
    }

    /// To the next link, or the one before, if that is in view, and else the page moves on. After the
    /// one he is at, or if that is out of view, from the edge that he comes from.
    fn step(&mut self, on: bool) {
        let (from, links) = (self.top as f64 * self.size.cell.1 as f64, &self.doc.map.links);
        let to = from + (self.shown() * self.size.cell.1 as i64) as f64;
        let seen = |i: &usize| links[*i].at.first().is_some_and(|r| r.y >= from && r.y + r.h <= to);
        let next = match (self.chosen.filter(seen), on) {
            (Some(i), true) => (i + 1..links.len()).find(|i| !links[*i].at.is_empty()).filter(seen),
            (Some(i), false) => (0..i).rev().find(|i| !links[*i].at.is_empty()).filter(seen),
            (None, true) => (0..links.len()).find(seen),
            (None, false) => (0..links.len()).rev().find(seen),
        };
        match next {
            Some(i) => (self.chosen, self.says) = (Some(i), format!("{}  Enter opens", links[i].to)),
            None => self.go(self.top + if on { 2 } else { -2 }),
        }
    }

    /// The link that he is at, while it is in view.
    fn at_link(&self) -> Option<usize> {
        let from = self.top as f64 * self.size.cell.1 as f64;
        let to = from + (self.shown() * self.size.cell.1 as i64) as f64;
        self.chosen.filter(|i| self.doc.map.links[*i].at.iter().any(|r| r.y + r.h > from && r.y < to))
    }

    fn follow(&mut self, link: usize) {
        let to = self.doc.map.links[link].to.clone();
        let to = to.as_str();
        let (path, name) = to.split_once('#').unwrap_or((to, ""));
        if path.contains("://") || path.starts_with("mailto:") {
            self.outside(to);
            return;
        }
        let from = (self.file.clone(), self.place(Some(link)));
        if !path.is_empty() {
            let next = self.file.parent().unwrap_or(Path::new("/")).join(path.replace("%20", " "));
            if !next.extension().is_some_and(|e| ["md", "markdown"].iter().any(|x| e == *x)) {
                self.outside(&next.to_string_lossy());
                return;
            }
            // One name for one file, whatever way leads to it: his notes hang on that.
            let next = std::fs::canonicalize(&next).unwrap_or(next);
            if let Err(e) = self.load(&next) {
                // As the link has it: a whole path would leave no room for what is wrong.
                self.says = e.replace(&*next.to_string_lossy(), path);
                return;
            }
            self.says = format!("{}  Backspace goes back", next.file_name().unwrap_or_default().to_string_lossy());
        }
        self.back.push(from);
        if let Some(y) = self.doc.map.anchors.iter().find(|a| a.0 == name).map(|a| a.1).filter(|_| !name.is_empty()) {
            self.go((y / self.size.cell.1 as f64) as i64 - 1);
        }
    }

    /// The terminal as it was before the page.
    fn leave(&mut self) {
        self.forget();
        let after = std::mem::take(&mut self.after);
        self.tty.write(&(after + END));
    }

    /// The other program in place of the page, and the page as it was once that ends. It does not run beside the page, so
    /// it costs nothing while he reads.
    fn switch(&mut self) {
        let Some(command) = self.other.clone() else {
            self.says = "Tab has no second view to show".into();
            return;
        };
        self.leave();
        let done = self.tty.lend(&command);
        self.tty.write(BEGIN);
        self.last.clear();
        // The window may have another size by now.
        RESIZED.store(true, Relaxed);
        self.says = match done {
            Ok(s) if s.success() => String::new(),
            Ok(s) => format!("the second view ended with {s}"),
            Err(e) => format!("the second view did not start: {e}"),
        };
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

    /// Bring the notes file up to date: `text` in place of the note that was being
    /// written. At each letter, and not at the end: whoever waits may read it as the page
    /// goes, and then what he had written is in it.
    fn write(&mut self, text: &str, done: bool) {
        let (from, to) = self.kept;
        let Some(file) = self.notes_file.as_ref().filter(|_| !text.is_empty() || to > from) else { return };
        let put = || {
            let mut f = std::fs::File::options().create(true).write(true).truncate(false).open(file)?;
            let len = f.metadata()?.len();
            // Somebody else wrote too: what is there is not ours to take back.
            let from = if len == to { from } else { len };
            f.set_len(from)?;
            f.seek(SeekFrom::Start(from))?;
            f.write_all(text.as_bytes())?;
            Ok((from, from + text.len() as u64))
        };
        match put() {
            Ok((from, to)) => self.kept = (if done { to } else { from }, to),
            Err::<_, std::io::Error>(e) => self.says = format!("cannot keep the note: {e}"),
        }
    }

    fn note(&mut self, about: About, text: &str) {
        self.says = if about.line > 0 { format!("noted at line {}", about.line) } else { "noted".into() };
        if let Some(name) = self.notes_file.as_ref().and_then(|f| f.file_name()) {
            self.says += &format!(" in {}", name.to_string_lossy());
        }
        self.write(&about.says(text), true);
        self.notes.push(about.at);
        self.sel = None;
    }

    /// What a key did to the field he types into.
    fn typed(&mut self, did: Did) {
        let Some(Ask { field, note }) = self.ask.take() else { return };
        let empty = field.text.trim().is_empty();
        match (did, note) {
            (Did::Enter, Some(about)) if !empty => self.note(about, &field.text),
            (Did::Edited, Some(about)) => {
                let text = if empty { String::new() } else { about.says(&format!("(unfinished) {}", field.text.trim())) };
                self.write(&text, false);
                self.ask = Some(Ask { field, note: Some(about) });
            }
            // Escape can be a slip, and it can be meant: he need not say which.
            (_, Some(about)) => {
                self.write("", false);
                if !empty {
                    self.says = "not noted: c on the same place has your text again".into();
                    self.aside.push((about.at, field.text));
                }
            }
            (Did::Leave, None) => {
                self.found.clear();
                self.says.clear();
            }
            (did, None) => {
                if field.text.is_empty() {
                    self.found.clear();
                } else if matches!(did, Did::Enter) || field.text != self.query || self.found.is_empty() {
                    self.search(&field.text);
                }
                if matches!(did, Did::Edited) {
                    self.ask = Some(Ask { field, note: None });
                }
            }
        }
    }

    /// Text and never keys. With nothing to put it into it is nothing.
    fn paste(&mut self, text: &str) {
        if let Some(a) = &mut self.ask {
            a.field.insert(text);
            self.typed(Did::Edited);
        }
    }

    fn mouse(&mut self, b: u32, x: f64, y: f64, press: bool) {
        if b & 64 != 0 {
            // A row for each: a terminal has turned the fingers' way into rows.
            self.go(self.top + if b & 1 == 0 { -1 } else { 1 });
            return;
        }
        let page_y = y + self.top as f64 * self.size.cell.1 as f64;
        // While he writes a note a click is no reason to lose it, or to have it about
        // something else.
        if b & 3 != 0 || self.ask.as_ref().is_some_and(|a| a.note.is_some()) {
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
            self.sel = map.spot(from.0, from.1).zip(map.spot(x, page_y)).map(|(a, b)| map.between(a, b));
            return;
        }
        if press {
            self.press = Some((x, page_y));
            // Two quick clicks at two places are not two on a word.
            let again = self.clicked.0.is_some_and(|(t, a, b)| t.elapsed() < Duration::from_millis(400) && (x - a).hypot(page_y - b) < 12.0);
            self.clicked = (Some((Instant::now(), x, page_y)), if again { self.clicked.1 + 1 } else { 1 });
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
        if let Some(link) = self.doc.map.link(from.0, from.1) {
            self.follow(link);
        }
    }

    /// False when he is done.
    fn key(&mut self, k: &str) -> bool {
        let wide = self.wide();
        if let Some(a) = &mut self.ask {
            let did = a.field.key(k, wide);
            self.typed(did);
            return true;
        }
        self.says.clear();
        let page = self.shown() - 2;
        match k {
            "q" | "\x03" => return false,
            "\x1b" => (self.sel, self.found, self.chosen) = (None, Vec::new(), None),
            "j" => self.go(self.top + 2),
            "k" => self.go(self.top - 2),
            "\x1b[B" => self.step(true),
            "\x1b[A" => self.step(false),
            "\t" => self.switch(),
            "\r" => {
                if let Some(link) = self.at_link() {
                    self.follow(link);
                }
            }
            " " | "f" | "\x1b[6~" => self.go(self.top + page),
            "b" | "\x1b[5~" => self.go(self.top - page),
            "d" | "\x04" => self.go(self.top + page / 2),
            "u" | "\x15" => self.go(self.top - page / 2),
            "h" | "\x1b[D" => self.slide(-8, None),
            "l" | "\x1b[C" => self.slide(8, None),
            "g" | "\x1b[H" => self.go(0),
            "G" | "\x1b[F" => self.go(i64::MAX / 2),
            "]" => self.heading(true),
            "[" => self.heading(false),
            "/" => self.ask = Some(Ask { field: Field::new(String::new(), false), note: None }),
            "c" if self.notes_file.is_none() => self.says = "nobody waits for notes (--notes FILE)".into(),
            "c" => match self.about() {
                Some((i, quote)) => {
                    let (block, line) = (self.doc.map.runs[i].block, self.doc.map.runs[i].line);
                    let was = self.aside.iter().position(|a| a.0.file == self.file && a.0.block == block).map(|i| self.aside.remove(i).1);
                    let text = self.doc.map.blocks().into_iter().find(|b| b.0 == block).map_or(String::new(), |b| b.2);
                    self.ask = Some(Ask { field: Field::new(was.unwrap_or_default(), true), note: Some(About { at: Block { file: self.file.clone(), block, text }, line, quote }) });
                    self.press = None;
                    self.typed(Did::Edited);
                }
                None => self.says = "nothing here to leave a note on".into(),
            },
            "y" => self.copy(),
            "n" | "N" if !self.found.is_empty() => {
                let n = self.found.len();
                self.hit = (self.hit + if k == "n" { 1 } else { n - 1 }) % n;
                self.show_hit();
            }
            "\x7f" => {
                if let Some((f, place)) = self.back.pop() {
                    if f != self.file && let Err(e) = self.load(&f) {
                        self.says = e;
                        return true;
                    }
                    self.back_to(&place);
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
    // Ctrl+C is a key here. As a signal it is for the program that Tab runs, and must not end the page behind it.
    if s != libc::SIGINT {
        if s == libc::SIGWINCH { &RESIZED } else { &STOP }.store(true, Relaxed);
    }
}

/// The screen of its own, the mouse in pixels, pastes and kitty keys, and all of it back.
const BEGIN: &str = "\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1006h\x1b[?1016h\x1b[?2004h\x1b[>1u";
const END: &str = "\x1b[<u\x1b[?2004l\x1b[?1016l\x1b[?1006l\x1b[?1002l\x1b[?25h\x1b[?1049l";

/// How to show a page.
pub struct How {
    /// The line of the source that comes into view first.
    pub line: u32,
    pub notes: Option<PathBuf>,
    /// Follow the file as it changes.
    pub watch: bool,
    /// What Tab shows in place of the page, until it ends.
    pub other: Option<String>,
}

/// Show a page until he closes it.
pub fn read(mut tty: Tty, file: &Path, source: String, how: How, theme: Theme, size: Size) -> Result<(), String> {
    for s in [libc::SIGWINCH, libc::SIGHUP, libc::SIGTERM, libc::SIGINT] {
        // SAFETY: the handler only sets a flag.
        unsafe { libc::signal(s, on_signal as *const () as libc::sighandler_t) };
    }
    let doc = open_doc(file, &source, theme, size)?;
    let tmp = std::env::temp_dir().join(format!("ph-view-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    tty.write(BEGIN);
    let mut v = View {
        tty, doc, file: file.into(), source, theme, size, top: 0, strips: BTreeMap::new(), next: 1, tmp, old: Vec::new(), after: String::new(), last: String::new(), sel: None, press: None,
        clicked: (None, 0), pointed: None, query: String::new(), found: Vec::new(), hit: 0, ask: None, notes: Vec::new(), notes_file: how.notes, kept: (0, 0), aside: Vec::new(), chosen: None, back: Vec::new(), says: String::new(),
        watch: how.watch.then(Watch::new), other: how.other,
    };
    if how.line > 1 {
        v.go_to_line(how.line, v.shown() / 3);
    }
    let end = v.run();
    v.leave();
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
            if self.watch.as_mut().is_some_and(|w| w.changed(&self.file)) {
                self.reload()?;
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
                    In::Paste(t) => self.paste(&t),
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
