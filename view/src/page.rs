// What both renderers give the pager: strips of pixels, and a map that says
// where the text and the links in them are. With the map the pager can select,
// copy, search and follow links without knowing who drew the picture. All
// numbers are pixels of the screen, from the top left of the page.

/// Red, green, blue.
pub type Rgb = (u8, u8, u8);

/// The theme of ph: the three colours that turn, and the grounds under them.
#[derive(Clone, Copy)]
pub struct Theme {
    pub lead: [Rgb; 3],
}

pub const BG: Rgb = (11, 9, 18);
pub const INK: Rgb = (220, 217, 230);
pub const DIM: Rgb = (143, 138, 163);
pub const LINE: Rgb = (42, 35, 64);
/// What is selected stands on exactly this. A terminal that draws a look of its own for a
/// selection can find it in the picture by it.
pub const PICKED: Rgb = (50, 34, 77);

#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn has(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Drawn, and not in the source: what a tab is wide more than one blank, and the blank that an empty line of code has.
pub const NONE: char = '\0';

/// What is drawn for a letter of a run.
pub fn drawn(c: char) -> char {
    if matches!(c, '\n' | '\t' | NONE) { ' ' } else { c }
}

/// One line of text as it stands on the page.
#[derive(Default)]
pub struct Run {
    pub at: Rect,
    /// Its letters as the source has them, one for each that is drawn: a new line, a tab and `NONE` are drawn as blanks.
    pub text: Vec<char>,
    /// Where each character starts, and where the last one ends.
    pub xs: Vec<f64>,
    /// Lines of the same block are one text, broken only to fit.
    pub block: u32,
    /// The line of the source its block starts at, 0 if not known.
    pub line: u32,
}

/// A link, and where its words stand: a place for each line and each style of them.
pub struct Link {
    pub to: String,
    pub at: Vec<Rect>,
}

#[derive(Default)]
pub struct Map {
    pub runs: Vec<Run>,
    pub links: Vec<Link>,
    /// Places that `#name` leads to, and the headings.
    pub anchors: Vec<(String, f64)>,
    pub headings: Vec<f64>,
    pub height: f64,
}

/// A place in the text: a run and a character of it.
pub type Spot = (usize, usize);

impl Map {
    /// The character nearest to a point, for a selection.
    pub fn spot(&self, x: f64, y: f64) -> Option<Spot> {
        let far = |r: &Rect| {
            let dy = if y < r.y { r.y - y } else { (y - r.y - r.h).max(0.0) };
            let dx = if x < r.x { r.x - x } else { (x - r.x - r.w).max(0.0) };
            dy * 1000.0 + dx
        };
        let (i, run) = self.runs.iter().enumerate().min_by(|a, b| far(&a.1.at).total_cmp(&far(&b.1.at)))?;
        let c = run.xs.windows(2).position(|w| x < (w[0] + w[1]) / 2.0).unwrap_or(run.text.len());
        Some((i, c))
    }

    /// What is between two places, without a line at either end of which it has no letter: a drag
    /// that began past the end of a heading is about the text under it.
    pub fn between(&self, a: Spot, b: Spot) -> (Spot, Spot) {
        let (mut a, mut b) = if a <= b { (a, b) } else { (b, a) };
        while a.0 < b.0 && a.1 >= self.runs[a.0].text.len() {
            a = (a.0 + 1, 0);
        }
        while a.0 < b.0 && b.1 == 0 {
            b = (b.0 - 1, self.runs[b.0 - 1].text.len());
        }
        (a, b)
    }

    pub fn link(&self, x: f64, y: f64) -> Option<usize> {
        self.links.iter().position(|l| l.at.iter().any(|r| r.has(x, y)))
    }

    /// Each block with its number, the line it starts at and its text.
    pub fn blocks(&self) -> Vec<(u32, u32, String)> {
        let mut out = Vec::new();
        let mut from = 0;
        for part in self.runs.chunk_by(|a, b| a.block == b.block) {
            let last = from + part.len() - 1;
            out.push((part[0].block, part[0].line, self.text((from, 0), (last, self.runs[last].text.len()))));
            from = last + 1;
        }
        out
    }

    /// The parts of each run between two places, in order.
    fn parts(&self, a: Spot, b: Spot) -> impl Iterator<Item = (&Run, usize, usize)> {
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        self.runs.iter().enumerate().skip(a.0).take((b.0 + 1).saturating_sub(a.0)).map(move |(i, r)| (r, if i == a.0 { a.1 } else { 0 }, if i == b.0 { b.1 } else { r.text.len() }))
    }

    pub fn rects(&self, a: Spot, b: Spot) -> Vec<Rect> {
        self.parts(a, b).filter(|p| p.2 > p.1).map(|(r, from, to)| Rect { x: r.xs[from], w: r.xs[to] - r.xs[from], ..r.at }).collect()
    }

    /// The text as the source has it: lines that were broken to fit are one again, with nothing between them, since
    /// the blank that a line was broken at is still its last letter. Blocks are a line each, and cells of a row stand in a row.
    pub fn text(&self, a: Spot, b: Spot) -> String {
        let mut out = String::new();
        let mut last: Option<&Run> = None;
        for (r, from, to) in self.parts(a, b) {
            if let Some(l) = last {
                let row = r.block != l.block && r.at.x > l.at.x + l.at.w && r.at.y < l.at.y + l.at.h;
                out.push_str(if row { "\t" } else if r.block != l.block { "\n" } else { "" });
            }
            out.extend(r.text[from..to.max(from)].iter().filter(|c| **c != NONE));
            last = Some(r);
        }
        out.trim_end().to_string()
    }

    /// The word at a place, also where it was broken to fit.
    pub fn word(&self, (i, c): Spot) -> (Spot, Spot) {
        let blank = |s: &Spot| self.runs[s.0].text.get(s.1).is_none_or(|c| drawn(*c) == ' ');
        let block = |j: &usize| self.runs[*j].block == self.runs[i].block;
        let all: Vec<Spot> = (0..self.runs.len()).filter(block).flat_map(|j| (0..self.runs[j].text.len()).map(move |c| (j, c))).collect();
        let at = all.iter().position(|s| *s >= (i, c)).unwrap_or(all.len());
        let from = all[..at].iter().rposition(&blank).map_or(0, |n| n + 1);
        let to = at + all[at..].iter().position(blank).unwrap_or(all.len() - at);
        let end = if to > from { all[to - 1] } else { return ((i, c), (i, c)) };
        (all[from], (end.0, end.1 + 1))
    }

    /// All of the block that a run is of.
    pub fn block(&self, i: usize) -> (Spot, Spot) {
        let of = |r: &Run| r.block == self.runs[i].block;
        let (a, b) = (self.runs.iter().position(of).unwrap_or(i), self.runs.iter().rposition(of).unwrap_or(i));
        ((a, 0), (b, self.runs[b].text.len()))
    }

    /// Every place where the words are, whatever the case, also over the end of
    /// a line. Each as its first and last place.
    pub fn find(&self, what: &str) -> Vec<(Spot, Spot)> {
        let low = |c: char| drawn(c).to_lowercase().next().unwrap_or(c);
        let what: Vec<char> = what.chars().map(low).collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < self.runs.len() && !what.is_empty() {
            let n = self.runs[i..].iter().take_while(|r| r.block == self.runs[i].block).count();
            let (mut text, mut at) = (Vec::new(), Vec::new());
            for (j, r) in self.runs[i..i + n].iter().enumerate() {
                text.extend(r.text.iter().map(|c| low(*c)));
                at.extend((0..r.text.len()).map(|c| (i + j, c)));
            }
            let mut k = 0;
            while k + what.len() <= text.len() {
                if text[k..k + what.len()] == what[..] {
                    let end = at[k + what.len() - 1];
                    out.push((at[k], (end.0, end.1 + 1)));
                    k += what.len();
                } else {
                    k += 1;
                }
            }
            i += n;
        }
        out
    }
}

/// The look of the link that Enter opens: a ground, and a line under it.
pub fn chosen(r: Rect, theme: &Theme) -> [(Rect, Rgb, f32); 2] {
    let c = theme.lead[1];
    [(Rect { x: r.x - 3.0, w: r.w + 6.0, ..r }, c, 0.3), (Rect { x: r.x - 3.0, y: r.y + r.h - 2.0, w: r.w + 6.0, h: 2.0 }, c, 1.0)]
}

/// Lay a colour over part of a strip, `alpha` of 1. With `UNDER` it goes under the letters,
/// which turn white: each ground of a page is darker than what is selected, and each letter
/// is brighter.
pub const UNDER: f32 = -1.0;
pub fn tint(px: &mut [u8], width: usize, top: f64, r: &Rect, c: Rgb, alpha: f32) {
    let height = px.len() / 4 / width.max(1);
    let clip = |v: f64, max: usize| (v.round().max(0.0) as usize).min(max);
    let (x0, x1) = (clip(r.x, width), clip(r.x + r.w, width));
    for y in clip(r.y - top, height)..clip(r.y + r.h - top, height) {
        for p in px[(y * width + x0) * 4..(y * width + x1) * 4].chunks_exact_mut(4) {
            let ink = p[0].max(p[1]).max(p[2]) as f32;
            for (v, c) in p.iter_mut().zip([c.0, c.1, c.2]) {
                let (under, white) = (c.max(*v) as f32, ((ink - 77.0) / 60.0).clamp(0.0, 1.0));
                *v = if alpha == UNDER { under + ((ink * 1.2).min(255.0) - under) * white } else { *v as f32 * (1.0 - alpha) + c as f32 * alpha } as u8;
            }
        }
    }
}
