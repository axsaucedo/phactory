// The renderer: Markdown laid out into a picture, with no browser and no
// HTML. pulldown-cmark reads it, Core Text measures, breaks and draws the lines,
// Core Graphics the boxes. It makes a list of things to draw once, and any strip
// of it on demand. Not here: HTML,
// which it shows as it is written, and maths.
use crate::page::*;
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use objc2_core_text::*;
use crate::code::Lines;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::path::{Path, PathBuf};
use std::ptr;

// A part of this one, since it draws with its lines, its fonts and its map.
#[path = "mermaid.rs"]
mod mermaid;

#[derive(Clone, Copy, PartialEq, Default)]
struct Style {
    bold: bool,
    italic: bool,
    code: bool,
    strike: bool,
    dim: bool,
    link: Option<usize>,
    /// A colour of its own, in a block of code.
    ink: Option<Rgb>,
}

type Text = Vec<(String, Style)>;
/// A row of a table: its line in the source, and its cells.
type Row = (u32, Vec<Text>);
/// Size, bold, italic, code.
type Face = (u32, bool, bool, bool);

/// A line that has been broken and measured: its text, height above and below
/// the base line, and where the pieces with a style of their own are.
struct Line {
    ct: CFRetained<CTLine>,
    text: Vec<char>,
    xs: Vec<f64>,
    styles: Vec<Style>,
    up: f64,
    down: f64,
}

enum Draw {
    /// A line of text; `rainbow` for the title.
    Text(CFRetained<CTLine>, f64, f64, bool),
    Fill(Rect, Rgb, f64),
    Frame(Rect, Rgb, f64),
    Image(CFRetained<CGImage>, Rect),
    Diagram(mermaid::Diagram),
}

pub struct Md {
    draws: Vec<(f64, f64, Draw)>,
    pub map: Map,
    width: usize,
    theme: Theme,
    /// Pixels of the screen in one of the numbers below, 2 on a Retina display.
    u: f64,
    y: f64,
    block: u32,
    line: u32,
    fonts: Vec<(Face, CFRetained<CTFont>)>,
    dir: PathBuf,
    /// The block of code we read has a fence.
    fenced: bool,
    /// Whoever shows the page can move a wide diagram sideways.
    moves: bool,
    space: CFRetained<CGColorSpace>,
}

const SIZE: f64 = 15.0;

impl Md {
    pub fn new(source: &str, dir: &Path, width: usize, u: f64, theme: Theme, moves: bool) -> Option<Md> {
        let space = CGColorSpace::new_device_rgb()?;
        let mut m = Md { draws: Vec::new(), map: Map::default(), width, theme, u, y: 18.0 * u, block: 0, line: 0, fonts: Vec::new(), dir: dir.into(), fenced: false, moves, space };
        m.read(source);
        m.map.height = m.y + 24.0 * u;
        Some(m)
    }

    // ---- reading ----

    fn read(&mut self, source: &str) {
        let starts: Vec<usize> = std::iter::once(0).chain(source.match_indices('\n').map(|n| n.0 + 1)).collect();
        let line_of = |at: usize| starts.partition_point(|s| *s <= at) as u32;
        let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
        let mut st = Style::default();
        let mut text: Text = Vec::new();
        let (left, right) = (30.0 * self.u, self.width as f64 - 30.0 * self.u);
        // How far in, the numbers of the lists we are in, and what stands before
        // the next block: a point, a number, a tick.
        let (mut x, mut lists, mut mark): (f64, Vec<Option<u64>>, Option<String>) = (left, Vec::new(), None);
        let mut quotes: Vec<f64> = Vec::new();
        let mut code: Option<(String, String)> = None;
        let mut table: Option<(Vec<Alignment>, Vec<Row>)> = None;
        let mut image: Option<(String, usize)> = None;
        for (e, at) in Parser::new_ext(source, options).into_offset_iter() {
            let line = line_of(at.start);
            if table.is_none() {
                self.line = line;
            }
            match e {
                Event::Start(t) => match t {
                    Tag::Strong => st.bold = true,
                    Tag::Emphasis => st.italic = true,
                    Tag::Strikethrough => st.strike = true,
                    Tag::Link { dest_url, .. } => {
                        self.map.links.push(Link { to: dest_url.to_string(), at: Vec::new() });
                        st.link = Some(self.map.links.len() - 1);
                    }
                    Tag::Image { dest_url, .. } => image = Some((dest_url.to_string(), text.len())),
                    // An item's own words come before a list inside of it.
                    Tag::List(first) => {
                        self.paragraph(&mut text, x, right, &mut mark, 0.35);
                        lists.push(first);
                        x += 26.0 * self.u;
                    }
                    Tag::Item => {
                        mark = Some(match lists.last_mut() {
                            Some(Some(n)) => {
                                *n += 1;
                                format!("{}.", *n - 1)
                            }
                            _ => ["•", "◦", "▪"][(lists.len() - 1).min(2)].into(),
                        });
                    }
                    Tag::BlockQuote(_) => {
                        quotes.push(self.y);
                        x += 18.0 * self.u;
                        st.dim = true;
                    }
                    Tag::CodeBlock(kind) => {
                        self.paragraph(&mut text, x, right, &mut mark, 0.35);
                        self.fenced = matches!(kind, CodeBlockKind::Fenced(_));
                        code = Some((if let CodeBlockKind::Fenced(l) = kind { l.to_string() } else { String::new() }, String::new()));
                    }
                    Tag::Table(a) => table = Some((a, Vec::new())),
                    Tag::TableHead | Tag::TableRow => table.iter_mut().for_each(|t| t.1.push((line, Vec::new()))),
                    _ => {}
                },
                Event::End(t) => match t {
                    TagEnd::Strong => st.bold = false,
                    TagEnd::Emphasis => st.italic = false,
                    TagEnd::Strikethrough => st.strike = false,
                    TagEnd::Link => st.link = None,
                    TagEnd::Image => {
                        if let Some((src, from)) = image.take() {
                            let alt: Text = text.drain(from..).collect();
                            if table.is_some() || !self.image(&src, x, right) {
                                text.push(("[picture: ".into(), Style { dim: true, ..st }));
                                text.extend(alt);
                                text.push(("]".into(), Style { dim: true, ..st }));
                            }
                        }
                    }
                    TagEnd::Paragraph => self.paragraph(&mut text, x, right, &mut mark, if lists.is_empty() { 1.0 } else { 0.35 }),
                    TagEnd::Item => {
                        self.paragraph(&mut text, x, right, &mut mark, 0.35);
                        mark = None;
                    }
                    TagEnd::List(_) => {
                        lists.pop();
                        x -= 26.0 * self.u;
                        if lists.is_empty() {
                            self.y += 9.0 * self.u;
                        }
                    }
                    TagEnd::BlockQuote(_) => {
                        x -= 18.0 * self.u;
                        st.dim = false;
                        if let Some(from) = quotes.pop() {
                            let bar = Rect { x: x + 2.0 * self.u, y: from, w: 3.0 * self.u, h: self.y - from - 12.0 * self.u };
                            self.fill(bar, self.theme.lead[0], 1.5 * self.u);
                        }
                    }
                    TagEnd::Heading(level) => self.heading(std::mem::take(&mut text), level, x, right),
                    TagEnd::CodeBlock => {
                        if let Some((language, c)) = code.take() {
                            // As GitHub does, by the first word after the fence.
                            let drawn = language.split_whitespace().next() == Some("mermaid");
                            if let Err(why) = if drawn { self.diagram(&c, x, right) } else { Ok(()) } {
                                self.small(&format!("not drawn: {why}"), (255, 190, 120), x, right);
                                self.y += 6.0 * self.u;
                                self.code(&language, &c, x, right);
                            } else if !drawn {
                                self.code(&language, &c, x, right);
                            }
                        }
                    }
                    TagEnd::TableCell => {
                        if let Some(row) = table.as_mut().and_then(|t| t.1.last_mut()) {
                            row.1.push(std::mem::take(&mut text));
                        }
                    }
                    TagEnd::Table => {
                        if let Some((a, rows)) = table.take() {
                            self.table(&a, &rows, x, right);
                        }
                    }
                    _ => {}
                },
                Event::Text(t) => match &mut code {
                    Some(c) => c.1.push_str(&t),
                    None => text.push((t.to_string(), st)),
                },
                Event::Code(t) => text.push((t.to_string(), Style { code: true, ..st })),
                Event::SoftBreak => text.push((" ".into(), st)),
                Event::HardBreak => text.push(("\u{2028}".into(), st)),
                // We do not know HTML, so we show it as it stands, but for a break.
                Event::InlineHtml(t) if t.starts_with("<br") => text.push(("\u{2028}".into(), st)),
                Event::Html(t) | Event::InlineHtml(t) => text.push((t.trim_end().to_string(), Style { dim: true, ..st })),
                Event::Rule => {
                    self.fill(Rect { x, y: self.y + 6.0 * self.u, w: right - x, h: self.u }, LINE, 0.0);
                    self.y += 24.0 * self.u;
                }
                Event::TaskListMarker(done) => mark = Some(if done { "☑" } else { "☐" }.into()),
                _ => {}
            }
        }
        self.paragraph(&mut text, x, right, &mut mark, 1.0);
    }

    // ---- text ----

    fn font(&mut self, size: f64, s: Style) -> CFRetained<CTFont> {
        let key = ((size * 10.0) as u32, s.bold, s.italic, s.code);
        if let Some(f) = self.fonts.iter().find(|f| f.0 == key) {
            return f.1.clone();
        }
        let traits = |b: bool, i: bool| {
            let mut t = CTFontSymbolicTraits::empty();
            t.set(CTFontSymbolicTraits::TraitBold, b);
            t.set(CTFontSymbolicTraits::TraitItalic, i);
            t
        };
        // SAFETY: plain calls with valid arguments; a null matrix is none.
        let f = unsafe {
            let plain = if s.code {
                CTFont::with_name(&CFString::from_static_str("Menlo"), size * 0.84, ptr::null())
            } else {
                CTFont::new_ui_font_for_language(CTFontUIFontType::System, size, None).unwrap_or_else(|| CTFont::with_name(&CFString::from_static_str("Helvetica Neue"), size, ptr::null()))
            };
            let all = CTFontSymbolicTraits::TraitBold | CTFontSymbolicTraits::TraitItalic;
            if s.bold || s.italic { plain.copy_with_symbolic_traits(0.0, ptr::null(), traits(s.bold, s.italic), all).unwrap_or(plain) } else { plain }
        };
        self.fonts.push((key, f.clone()));
        f
    }

    fn colour(&self, c: Rgb) -> CFRetained<CGColor> {
        CGColor::new_generic_rgb(c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0, 1.0)
    }

    /// Break a text into lines of a width, at any character if `hard`.
    fn lines(&mut self, text: &Text, size: f64, ink: Rgb, width: f64, hard: bool) -> Vec<Line> {
        let all: String = text.iter().map(|t| t.0.as_str()).collect();
        if all.is_empty() {
            return Vec::new();
        }
        let Some(s) = CFMutableAttributedString::new(None, 0) else { return Vec::new() };
        // One for each unit of UTF-16, which is what Core Text counts in.
        let (mut chars, mut styles): (Vec<(char, isize)>, Vec<Style>) = (Vec::new(), Vec::new());
        let mut n = 0;
        // SAFETY: every range is inside the string, and each attribute has the
        // type its name asks for.
        unsafe {
            CFMutableAttributedString::replace_string(Some(&s), CFRange { location: 0, length: 0 }, Some(&CFString::from_str(&all)));
            for (t, st) in text {
                let from = n;
                for c in t.chars() {
                    chars.push((c, n));
                    styles.push(*st);
                    n += c.len_utf16() as isize;
                }
                let range = CFRange { location: from, length: n - from };
                if range.length == 0 {
                    continue;
                }
                let ink = match st {
                    Style { ink: Some(c), .. } => *c,
                    Style { link: Some(_), .. } => self.theme.lead[1],
                    Style { code: true, .. } => (217, 184, 255),
                    Style { dim: true, .. } => DIM,
                    Style { bold: true, .. } => (255, 255, 255),
                    _ => ink,
                };
                let font = self.font(size, *st);
                let set = |k: &CFString, v: &CFType| CFMutableAttributedString::set_attribute(Some(&s), range, Some(k), Some(v));
                set(kCTFontAttributeName, &font);
                set(kCTForegroundColorAttributeName, &self.colour(ink));
                // Room for the box behind code, on both its sides.
                if st.code && !hard {
                    let (before, after) = (CFNumber::new_f64(3.5 * self.u), CFNumber::new_f64(3.0 * self.u));
                    for (at, kern) in [(from - 1, &before), (n - 1, &after)] {
                        if at >= 0 {
                            CFMutableAttributedString::set_attribute(Some(&s), CFRange { location: at, length: 1 }, Some(kCTKernAttributeName), Some(kern));
                        }
                    }
                }
            }
            let setter = CTTypesetter::with_attributed_string(&s);
            let (mut at, mut c, mut out) = (0, 0, Vec::new());
            while at < n {
                let mut len = if hard { setter.suggest_cluster_break(at, width) } else { setter.suggest_line_break(at, width) };
                len = len.clamp(1, n - at);
                let mut to = c + chars[c..].iter().take_while(|x| x.1 < at + len).count();
                // In the middle of a word that is longer than the line: rather after a mark in it.
                let word = |i: usize| chars.get(i).is_some_and(|x| x.0.is_ascii_alphanumeric());
                if !hard && word(to - 1) && word(to) && let Some(mark) = chars[c..to].iter().rposition(|x| "/-_.".contains(x.0)) {
                    to = c + mark + 1;
                    len = chars[to].1 - at;
                }
                let ct = setter.line(CFRange { location: at, length: len });
                let (mut up, mut down, mut lead) = (0.0, 0.0, 0.0);
                ct.typographic_bounds(&mut up, &mut down, &mut lead);
                let mut xs: Vec<f64> = chars[c..to].iter().map(|x| ct.offset_for_string_index(x.1, ptr::null_mut())).collect();
                xs.push(ct.offset_for_string_index(at + len, ptr::null_mut()));
                out.push(Line { ct, text: chars[c..to].iter().map(|x| if x.0 == '\u{2028}' { '\n' } else { x.0 }).collect(), xs, styles: styles[c..to].to_vec(), up, down });
                (at, c) = (at + len, to);
            }
            out
        }
    }

    /// Put lines on the page, and into the map. Where the last one ends.
    fn set(&mut self, lines: Vec<Line>, x: f64, y: f64, height: f64, rainbow: bool) -> f64 {
        let mut y = y;
        for l in lines {
            let base = y + (height + l.up - l.down) / 2.0;
            // Pieces of one style, for the box of code, the line of a link.
            let mut i = 0;
            while i < l.styles.len() {
                let st = l.styles[i];
                let n = l.styles[i..].iter().take_while(|s| **s == st).count();
                // Without the blank at the end of a broken line.
                let end = if i + n == l.text.len() && l.text[i + n - 1] == ' ' { i + n - 1 } else { i + n };
                let (a, mut b) = (x + l.xs[i], x + l.xs[end]);
                if st.code && i + n < l.text.len() {
                    b -= 3.0 * self.u; // the room after its last character
                }
                let r = Rect { x: a, y, w: b - a, h: height };
                if st.code {
                    let pad = 3.0 * self.u;
                    let r = Rect { x: a - pad, y: base - l.up - 1.0 * self.u, w: b - a + 2.0 * pad, h: l.up + l.down + 2.0 * self.u };
                    self.fill(r, (27, 21, 48), 5.0 * self.u);
                    self.frame(r, LINE, 5.0 * self.u);
                }
                if let Some(link) = st.link {
                    self.map.links[link].at.push(r);
                    self.fill(Rect { y: base + 3.0 * self.u, h: self.u.max(1.0) / 2.0, ..r }, self.theme.lead[1], 0.0);
                }
                if st.strike {
                    self.fill(Rect { y: base - 5.0 * self.u, h: self.u, ..r }, DIM, 0.0);
                }
                i += n;
            }
            let at = Rect { x, y, w: *l.xs.last().unwrap_or(&0.0), h: height };
            self.map.runs.push(Run { at, text: l.text, xs: l.xs.iter().map(|v| v + x).collect(), block: self.block, line: self.line });
            // Letters clip the colours, and two pieces of a line would clip each other.
            let rainbow = rainbow && l.styles.iter().all(|s| *s == l.styles[0]);
            self.draws.push((y - height, y + height * 2.0, Draw::Text(l.ct, x, base, rainbow)));
            y += height;
        }
        y
    }

    // ---- blocks ----

    fn paragraph(&mut self, text: &mut Text, x: f64, right: f64, mark: &mut Option<String>, after: f64) {
        if text.is_empty() {
            return;
        }
        let text = std::mem::take(text);
        let height = 23.0 * self.u;
        if let Some(m) = mark.take() {
            let l = self.lines(&vec![(m, Style { dim: true, ..Default::default() })], SIZE * self.u, DIM, 1000.0, false);
            if let Some(l) = l.into_iter().next() {
                let at = x - 8.0 * self.u - l.xs.last().unwrap_or(&0.0);
                self.draws.push((self.y, self.y + height, Draw::Text(l.ct, at, self.y + (height + l.up - l.down) / 2.0, false)));
            }
        }
        self.block += 1;
        let lines = self.lines(&text, SIZE * self.u, INK, right - x, false);
        self.y = self.set(lines, x, self.y, height, false) + 13.0 * self.u * after;
    }

    /// A line of ours about a block, not of the text.
    fn small(&mut self, says: &str, ink: Rgb, x: f64, right: f64) {
        self.block += 1;
        let lines = self.lines(&vec![(says.into(), Style::default())], 12.0 * self.u, ink, right - x, false);
        self.y = self.set(lines, x, self.y, 18.0 * self.u, false);
    }

    fn heading(&mut self, text: Text, level: HeadingLevel, x: f64, right: f64) {
        // Each size is a clear step from the next, and there is more room above a heading
        // than under it, so that it belongs to what follows. From the fourth on it is the
        // size of the text: more sizes than these are hard to tell apart.
        let (size, before, after) = match level {
            HeadingLevel::H1 => (36.0, 4.0, 18.0),
            HeadingLevel::H2 => (25.0, 28.0, 13.0),
            HeadingLevel::H3 => (19.0, 18.0, 8.0),
            _ => (SIZE, 12.0, 5.0),
        };
        let quiet = level > HeadingLevel::H4;
        self.y += before * self.u;
        let words: String = text.iter().map(|t| t.0.as_str()).collect();
        let name: String = words.to_lowercase().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).map(|c| if c == ' ' { '-' } else { c }).collect();
        self.map.anchors.push((name, self.y));
        self.map.headings.push(self.y);
        self.block += 1;
        let bold: Text = text.into_iter().map(|(t, s)| (t, Style { bold: true, dim: quiet || s.dim, ..s })).collect();
        let lines = self.lines(&bold, size * self.u, (255, 255, 255), right - x, false);
        let first = level == HeadingLevel::H1;
        self.y = self.set(lines, x, self.y, size * 1.35 * self.u, first);
        if level == HeadingLevel::H2 {
            self.fill(Rect { x, y: self.y + 5.0 * self.u, w: right - x, h: self.u }, LINE, 0.0);
            self.y += 5.0 * self.u;
        }
        self.y += after * self.u;
    }

    fn code(&mut self, language: &str, code: &str, x: f64, right: f64) {
        let mut colours = Lines::new(language, self.theme.lead[0]);
        // An indented block has no line of its own before its first.
        let fence = self.fenced;
        let pad = 13.0 * self.u;
        let (top, line) = (self.y, self.line);
        let slot = self.draws.len();
        let mut y = top + pad * 0.8;
        for (i, l) in code.trim_end_matches('\n').split('\n').enumerate() {
            self.block += 1;
            self.line = line + fence as u32 + i as u32;
            // What of it is in the source: a tab is four blanks here.
            let mut given = if l.is_empty() { vec![NONE] } else { l.chars().flat_map(|c| if c == '\t' { vec!['\t', NONE, NONE, NONE] } else { vec![c] }).collect() }.into_iter();
            let l = if l.is_empty() { " ".into() } else { l.replace('\t', "    ") };
            let text = colours.next(&l).into_iter().map(|(t, ink)| (t, Style { code: true, ink, ..Default::default() })).collect();
            let lines = self.lines(&text, SIZE * self.u, INK, right - x - 2.0 * pad, true);
            // The box is that of the block, so none behind each line.
            let lines = lines.into_iter().map(|l| Line { styles: vec![Style::default(); l.styles.len()], text: given.by_ref().take(l.text.len()).collect(), ..l }).collect();
            y = self.set(lines, x + pad, y, 19.0 * self.u, false);
        }
        let r = Rect { x, y: top, w: right - x, h: y - top + pad * 0.8 };
        // Under the text, which is on the page already.
        self.draws.insert(slot, (r.y, r.y + r.h, Draw::Frame(r, LINE, 8.0 * self.u)));
        self.draws.insert(slot, (r.y, r.y + r.h, Draw::Fill(r, (21, 16, 36), 8.0 * self.u)));
        self.y = r.y + r.h + 14.0 * self.u;
    }

    fn table(&mut self, align: &[Alignment], rows: &[Row], x: f64, right: f64) {
        let (n, height) = (align.len(), 21.0 * self.u);
        if n == 0 {
            return;
        }
        let pad = (13.0 * self.u).min((right - x) / n as f64 / 4.0);
        // A column wants its longest cell and needs its longest word. What is
        // left after the needs goes to each by how much more it wants.
        let (mut need, mut want) = (vec![0f64; n], vec![0f64; n]);
        for (r, (_, row)) in rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate().take(n) {
                let size = if r == 0 { 12.0 } else { 14.0 } * self.u;
                for l in self.lines(cell, size, INK, 1e6, false) {
                    // Core Text does not count the room after code at the end.
                    let spare = 4.0 * self.u;
                    want[c] = want[c].max(l.xs.last().unwrap_or(&0.0) + spare);
                    let mut from = 0.0;
                    for (i, ch) in l.text.iter().chain(&[' ']).enumerate() {
                        if *ch == ' ' {
                            need[c] = need[c].max(l.xs[i] - from + spare);
                            from = l.xs[(i + 1).min(l.xs.len() - 1)];
                        }
                    }
                }
            }
        }
        let room = right - x - 2.0 * pad * n as f64;
        let least = room / n as f64 / 2.0;
        need.iter_mut().zip(&want).for_each(|(a, w)| *a = a.min(least.max(room / 3.0)).min(*w));
        // The needs may be more than there is: then the longest give way, and break their words.
        let (mut left, mut sorted) = (room, need.clone());
        sorted.sort_by(f64::total_cmp);
        for (i, a) in sorted.iter().enumerate() {
            let share = left / (n - i) as f64;
            if *a > share {
                need.iter_mut().for_each(|a| *a = a.min(share));
                break;
            }
            left -= a;
        }
        let (needs, wants): (f64, f64) = (need.iter().sum(), want.iter().sum());
        let widths: Vec<f64> = if wants <= room {
            want.iter().map(|w| w + (room - wants) * if wants > 0.0 { w / wants } else { 1.0 / n as f64 }).collect()
        } else {
            let more: f64 = need.iter().zip(&want).map(|(a, w)| (w - a).max(0.0)).sum();
            need.iter().zip(&want).map(|(a, w)| a + (room - needs).max(0.0) * (w - a).max(0.0) / more.max(1.0)).collect()
        };
        let top = self.y;
        let slot = self.draws.len();
        let mut grounds = Vec::new();
        for (r, (line, row)) in rows.iter().enumerate() {
            self.line = *line;
            let (from, mut end) = (self.y, self.y);
            let mut cx = x;
            for (c, cell) in row.iter().enumerate().take(n) {
                self.block += 1;
                let cell: Text = if r == 0 { cell.iter().map(|(t, s)| (t.clone(), Style { bold: true, dim: true, ..*s })).collect() } else { cell.clone() };
                let lines = self.lines(&cell, if r == 0 { 12.0 } else { 14.0 } * self.u, INK, widths[c] + self.u, false);
                let wide = lines.iter().map(|l| *l.xs.last().unwrap_or(&0.0)).fold(0.0, f64::max);
                let shift = match align[c] {
                    Alignment::Right => widths[c] - wide,
                    Alignment::Center => (widths[c] - wide) / 2.0,
                    _ => 0.0,
                };
                end = end.max(self.set(lines, cx + pad + shift.max(0.0), from + 8.0 * self.u, height, false));
                cx += widths[c] + 2.0 * pad;
            }
            end = end.max(from + 8.0 * self.u + height) + 8.0 * self.u;
            let ground = Rect { x, y: from, w: right - x, h: end - from };
            if r == 0 {
                grounds.push(Draw::Fill(ground, (23, 17, 40), 9.0 * self.u));
            } else if r % 2 == 0 {
                grounds.push(Draw::Fill(ground, (15, 12, 25), 0.0));
            }
            if r > 0 {
                grounds.push(Draw::Fill(Rect { h: self.u, ..ground }, (28, 23, 48), 0.0));
            }
            self.y = end;
        }
        let r = Rect { x, y: top, w: right - x, h: self.y - top };
        grounds.push(Draw::Frame(r, LINE, 9.0 * self.u));
        let grounds: Vec<_> = grounds.into_iter().map(|d| match &d {
            Draw::Fill(r, ..) | Draw::Frame(r, ..) => (r.y, r.y + r.h, d),
            _ => (0.0, f64::MAX, d),
        }).collect();
        self.draws.splice(slot..slot, grounds);
        self.y += 20.0 * self.u;
    }

    /// A picture from a file beside the document, no wider than the text.
    fn image(&mut self, src: &str, x: f64, right: f64) -> bool {
        let Ok(b) = std::fs::read(self.dir.join(src)) else { return false };
        // SAFETY: the data is copied, and there are no options.
        let image = unsafe { objc2_image_io::CGImageSource::with_data(&CFData::from_bytes(&b), None).and_then(|s| s.image_at_index(0, None)) };
        let Some(image) = image else { return false };
        let (w, h) = (CGImage::width(Some(&image)) as f64, CGImage::height(Some(&image)) as f64);
        let k = ((right - x) / w).min(self.u);
        let r = Rect { x, y: self.y, w: w * k, h: h * k };
        self.draws.push((r.y, r.y + r.h, Draw::Image(image, r)));
        self.y += r.h + 14.0 * self.u;
        true
    }

    // ---- drawing ----

    fn fill(&mut self, r: Rect, c: Rgb, round: f64) {
        self.draws.push((r.y, r.y + r.h, Draw::Fill(r, c, round)));
    }

    fn frame(&mut self, r: Rect, c: Rgb, round: f64) {
        self.draws.push((r.y, r.y + r.h, Draw::Frame(r, c, round)));
    }

    /// The page from `top` on, `height` high, as red, green, blue and alpha. With no
    /// `ground` what is behind the text is left clear.
    pub fn strip(&self, top: f64, height: usize, ground: bool) -> Vec<u8> {
        let (w, h) = (self.width, height as f64);
        let mut px = vec![0u8; w * height * 4];
        // SAFETY: the context writes into `px`, which is that large and lives longer.
        let ctx = unsafe { CGBitmapContextCreate(px.as_mut_ptr().cast(), w, height, 8, w * 4, Some(&self.space), CGImageAlphaInfo::PremultipliedLast.0) };
        let Some(ctx) = ctx else { return px };
        if ground {
            self.paint(&ctx, &Draw::Fill(Rect { x: 0.0, y: top, w: w as f64, h }, BG, 0.0), top, h);
        }
        self.draws.iter().filter(|d| d.1 > top && d.0 < top + h).for_each(|d| self.paint(&ctx, &d.2, top, h));
        drop(ctx);
        px
    }

    /// Draw one thing into a strip that begins at `top` and is `h` high.
    fn paint(&self, ctx: &CGContext, d: &Draw, top: f64, h: f64) {
        let c = Some(ctx);
        // Core Graphics counts from the bottom.
        let rect = |r: &Rect| CGRect { origin: CGPoint { x: r.x, y: h - (r.y - top) - r.h }, size: CGSize { width: r.w, height: r.h } };
        match d {
            Draw::Text(l, x, base, rainbow) => {
                if *rainbow {
                    CGContext::save_g_state(c);
                    CGContext::set_text_drawing_mode(c, CGTextDrawingMode::Clip);
                }
                CGContext::set_text_position(c, *x, h - (base - top));
                // SAFETY: a line and a context, both alive.
                unsafe { l.draw(ctx) };
                if *rainbow {
                    let wide = unsafe { l.typographic_bounds(ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) };
                    self.rainbow(ctx, *x, wide);
                    CGContext::restore_g_state(c);
                }
            }
            Draw::Fill(r, k, round) => {
                CGContext::set_rgb_fill_color(c, k.0 as f64 / 255.0, k.1 as f64 / 255.0, k.2 as f64 / 255.0, 1.0);
                self.path(ctx, rect(r), *round);
                CGContext::fill_path(c);
            }
            Draw::Frame(r, k, round) => {
                CGContext::set_rgb_stroke_color(c, k.0 as f64 / 255.0, k.1 as f64 / 255.0, k.2 as f64 / 255.0, 1.0);
                CGContext::set_line_width(c, self.u / 2.0 + 0.5);
                self.path(ctx, rect(r), *round);
                CGContext::stroke_path(c);
            }
            Draw::Image(i, r) => CGContext::draw_image(c, rect(r), Some(i)),
            Draw::Diagram(d) => self.draw_diagram(ctx, d, top, h),
        }
    }

    fn path(&self, c: &CGContext, r: CGRect, round: f64) {
        let round = round.min(r.size.width / 2.0).min(r.size.height / 2.0).max(0.0);
        // SAFETY: no transform.
        let p = unsafe { CGPath::with_rounded_rect(r, round, round, ptr::null()) };
        CGContext::begin_path(Some(c));
        CGContext::add_path(Some(c), Some(&p));
    }

    /// The three colours of the theme from left to right, where the clip is.
    fn rainbow(&self, c: &CGContext, x: f64, wide: f64) {
        let k: Vec<f64> = self.theme.lead.iter().flat_map(|c| [c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0, 1.0]).collect();
        let at = [0.0, 0.4, 0.8];
        // SAFETY: three colours of four numbers, and three places.
        let g = unsafe { CGGradient::with_color_components(Some(&self.space), k.as_ptr(), at.as_ptr(), 3) };
        let all = CGGradientDrawingOptions::DrawsBeforeStartLocation | CGGradientDrawingOptions::DrawsAfterEndLocation;
        CGContext::draw_linear_gradient(Some(c), g.as_deref(), CGPoint { x, y: 0.0 }, CGPoint { x: x + wide, y: 0.0 }, all);
    }
}

/// The words of a file. One that is not text is no page.
pub fn source(file: &Path) -> Result<String, String> {
    let b = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    if b[..b.len().min(8000)].contains(&0) {
        return Err(format!("{} is not text", file.display()));
    }
    Ok(String::from_utf8_lossy(&b).into_owned())
}

/// A picture's pixels as red, green, blue and alpha, and its size.
#[cfg(test)]
pub fn pixels(file: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: the context writes into `px`, which is that large and lives longer.
    unsafe {
        let image = objc2_image_io::CGImageSource::with_data(&CFData::from_bytes(file), None)?.image_at_index(0, None)?;
        let (w, h) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        let mut px = vec![0u8; w * h * 4];
        let ctx = CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0)?;
        CGContext::draw_image(Some(&ctx), CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: w as f64, height: h as f64 } }, Some(&image));
        drop(ctx);
        Some((px, w, h))
    }
}
