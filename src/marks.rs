// The logo of the tool that runs in a pane, which says the pane's state where a
// small mark did: a picture in two cells, or in one where there is no room. It
// goes to the terminal once, through the kitty graphics protocol, and placeholder
// characters in a row say where it is. So to the rest of ph a logo is text.
// SPIKE agent-logos-2. Not here: where logos stand (draw.rs, core/list.rs), and
// the light that runs over the one of a working agent (the shader).
use crate::draw::{self, Brush, Cell, STATES, fg, state_color};
use crate::look::{self, Rgb, mix};
use crate::vt::{Style, StyleColor};
use std::fmt::Write;

/// By number: these three, and any other program that tells ph its state.
const TOOLS: [&str; 4] = ["claude", "codex", "copilot", "other"];
const COLOUR: [Rgb; 4] = [(236, 122, 84), (214, 224, 244), (158, 128, 255), (170, 170, 180)];
/// For a terminal that has no pictures.
const CHARS: [char; 4] = ['◆', '▣', '⇑', '›'];
const PLACE: char = '\u{10EEEE}';
/// More agents than this in a tab, and those that need the owner least are a number.
const MOST: usize = 6;

/// The number of a picture is the colour of its characters: red says that it is
/// one of ours, green and blue which.
/// Green: 64, narrow 8, how the state is shown 2 bits, our own shape 1.
/// Blue: under a popup 128, the turn of a working one 2 bits, state 3, tool 2.
pub type Id = (u8, u8);
const OURS: u8 = 80;

pub fn of(agent: Option<&str>) -> usize {
    TOOLS[..3].iter().position(|t| Some(*t) == agent).unwrap_or(3)
}

/// The mark of an agent's state and the blank after it, as wide as a logo; not
/// `wide`, one cell.
pub fn text(b: &Brush, tool: usize, state: &str, wide: bool) -> (String, Style) {
    if !b.logos() {
        return (format!("{}{}", b.mark(state), if wide { " " } else { "" }), b.state(state));
    }
    let n = STATES.iter().position(|s| *s == state).unwrap_or(0);
    let turn = if state == "working" { [0, 1, 2, 1][b.spin % 4] } else { 0 };
    let green = 64 | (!wide as usize) << 3 | b.look.get(look::STATES) << 1 | (b.look.choice(look::TOOLS) == "own") as usize;
    // The marks on the characters count: the first row, column 0 and 1.
    let chars = format!("{PLACE}\u{305}\u{305}{}", if wide { format!("{PLACE}\u{305}\u{30D}") } else { String::new() });
    (chars, fg((OURS, green as u8, (turn << 5 | n << 2 | tool) as u8)))
}

/// Of many agents in a tab those that need the owner most, in the order of the
/// panes, and how many more there are.
pub fn few(all: Vec<(&'static str, usize)>) -> (Vec<(&'static str, usize)>, usize) {
    let more = if all.len() > MOST { all.len() - MOST } else { 0 };
    let mut at: Vec<usize> = (0..all.len()).collect();
    at.sort_by_key(|i| std::cmp::Reverse(draw::rank(all[*i].0)));
    at.truncate(MOST);
    at.sort();
    (at.into_iter().map(|i| all[i]).collect(), more)
}

/// The picture that a cell is part of.
pub fn id(c: &Cell) -> Option<Id> {
    match c.st.fg_color {
        StyleColor::Rgb(OURS, g, b) if c.ch == PLACE && g & 0xf0 == 64 => Some((g, b)),
        _ => None,
    }
}

/// The cell as it is under a popup drawn in cells.
pub fn under(c: &Cell) -> Option<Cell> {
    let (g, b) = id(c)?;
    Some(Cell { st: Style { fg_color: StyleColor::Rgb(OURS, g, b | 128), ..c.st }, ..c.clone() })
}

/// What a picture shows: its tool, the colour of its state, whether that is one
/// at rest, and how bright it is.
fn parts((_, b): Id) -> (usize, Rgb, bool, f32) {
    let state = STATES[(b >> 2 & 7).min(6) as usize];
    let light = [1.0, 0.8, 0.6, 0.8][(b >> 5 & 3) as usize] * if b & 128 != 0 { 0.4 } else { 1.0 };
    (b as usize & 3, if state == "idle" { (150, 150, 162) } else { state_color(state) }, state == "idle", light)
}

/// The cell for a terminal without pictures: a character in the state's colour,
/// then a blank.
pub fn plain(c: &Cell, id: Id) -> Cell {
    let (tool, colour, _, light) = parts(id);
    let first = c.more.as_deref() == Some("\u{305}\u{305}");
    Cell { ch: if first { CHARS[tool] } else { '\0' }, more: None, st: Style { fg_color: draw::rgb(mix((0, 0, 0), colour, light)), ..c.st }, wide: false }
}

/// A picture at the exact size of its cells, which is what makes it as sharp as
/// the letters. It is put in place under the number `line`: that is the colour
/// of the line under a tab in cells, and in these characters the colour of an
/// underline is read as that number.
pub fn upload(id: Id, (cw, ch): (u32, u32), line: Rgb, dir: &str) -> Vec<u8> {
    use base64::Engine;
    let (tool, state, rest, light) = parts(id);
    let (cells, how) = (if id.0 & 8 == 0 { 2 } else { 1 }, id.0 >> 1 & 3);
    let (w, h) = (cw.min(100) as usize * cells, ch.min(200) as usize);
    let own = || draw(w, h, |x, y, r| shape(tool, x, y, r), COLOUR[tool]);
    let mut px = if id.0 & 1 == 0 { file(&format!("{dir}/marks/{}.pam", TOOLS[tool]), w, h).unwrap_or_else(own) } else { own() };
    match how {
        0 => px.iter_mut().for_each(|p| (p[0], p[1], p[2]) = (state.0 as f32, state.1 as f32, state.2 as f32)),
        _ if rest => px.iter_mut().for_each(|p| (0..3).for_each(|c| p[c] *= 0.5)),
        1 => {
            // A dot at the lower right, clear of the logo.
            let r = (h as f32 * 0.115).max(2.0);
            let half = size(w, h) / 2.0;
            let mid = ((LEFT + half * 2.0 - r * 0.5).min(w as f32 - r), (h as f32 * MIDDLE).floor() + half - r * 0.5);
            for (i, p) in px.iter_mut().enumerate() {
                let d = ((i % w) as f32 + 0.5 - mid.0).hypot((i / w) as f32 + 0.5 - mid.1) - r;
                p[3] *= (d - r * 0.55 + 0.5).clamp(0.0, 1.0);
                if d < 0.5 {
                    *p = [state.0 as f32, state.1 as f32, state.2 as f32, (0.5 - d).clamp(0.0, 1.0) * 255.0];
                }
            }
        }
        _ => {}
    }
    let bytes: Vec<u8> = px.iter().flat_map(|p| [p[0] * light, p[1] * light, p[2] * light, p[3]]).map(|v| v.round() as u8).collect();
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    let n = (OURS as u32) << 16 | (id.0 as u32) << 8 | id.1 as u32;
    let mut out = String::new();
    let mut head = format!("a=t,i={n},f=32,s={w},v={h},");
    let mut rest = data.as_str();
    while !rest.is_empty() {
        let (part, next) = rest.split_at(rest.len().min(4096));
        let _ = write!(out, "\x1b_G{head}q=2,m={};{part}\x1b\\", !next.is_empty() as u8);
        (head, rest) = (String::new(), next);
    }
    let _ = write!(out, "\x1b_Ga=p,U=1,q=2,i={n},p={},c={cells},r=1\x1b\\", (line.0 as u32) << 16 | (line.1 as u32) << 8 | line.2 as u32);
    out.into_bytes()
}

/// How large a logo is in its cells, in pixels.
fn size(w: usize, h: usize) -> f32 {
    (h as f32 * 0.70).min(w as f32 - LEFT)
}

/// It stands at the left of its cells: what they have to spare is the blank
/// between it and the word after it.
const LEFT: f32 = 1.0;

/// The middle of a small letter, in cells from the top: as MARKY in the shader.
const MIDDLE: f32 = 0.545;

/// One of our own marks: `shape` says how far a pixel is outside of it.
fn draw(w: usize, h: usize, shape: impl Fn(f32, f32, f32) -> f32, c: Rgb) -> Vec<[f32; 4]> {
    let r = size(w, h) * 0.5;
    let mid = (LEFT + r, (h as f32 * MIDDLE).floor());
    let at = |i: usize| ((i % w) as f32 + 0.5 - mid.0, (i / w) as f32 + 0.5 - mid.1);
    (0..w * h).map(at).map(|(x, y)| {
        let light = mix(c, (255, 255, 255), (0.12 - y / r * 0.12).clamp(0.0, 0.3)); // a little lighter at the top
        [light.0 as f32, light.1 as f32, light.2 as f32, (0.5 - shape(x, y, r)).clamp(0.0, 1.0) * 255.0]
    }).collect()
}

/// Plain figures that no state has and that remind of no company's logo: a
/// diamond, a square in a square, two chevrons, and a prompt.
fn shape(tool: usize, x: f32, y: f32, r: f32) -> f32 {
    let square = |x: f32, y: f32, half: f32, round: f32| {
        let (x, y) = (x.abs() - half + round, y.abs() - half + round);
        x.max(0.0).hypot(y.max(0.0)) + x.max(y).min(0.0) - round
    };
    // A line of width 2w from a to b.
    let line = |a: (f32, f32), b: (f32, f32), w: f32| {
        let (px, py, dx, dy) = (x - a.0 * r, y - a.1 * r, (b.0 - a.0) * r, (b.1 - a.1) * r);
        let u = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (px - dx * u).hypot(py - dy * u) - w * r
    };
    match tool {
        0 => {
            let s = std::f32::consts::FRAC_1_SQRT_2;
            square((x + y) * s, (y - x) * s, r * 0.74, r * 0.14)
        }
        1 => (square(x, y, r * 0.86, r * 0.26).abs() - r * 0.10).min(square(x, y, r * 0.36, r * 0.08)),
        2 => [-0.62f32, 0.14].iter().flat_map(|t| [line((-0.78, t + 0.56), (0.0, *t), 0.14), line((0.78, t + 0.56), (0.0, *t), 0.14)]).fold(f32::MAX, f32::min),
        _ => line((-0.72, -0.52), (-0.16, 0.0), 0.10).min(line((-0.16, 0.0), (-0.72, 0.52), 0.10)).min(line((0.14, 0.56), (0.80, 0.56), 0.10)),
    }
}

/// A picture from a file, made smaller to fit: PAM, which is a few words and
/// then the pixels, so reading it takes no crate.
fn file(path: &str, w: usize, h: usize) -> Option<Vec<[f32; 4]>> {
    let all = std::fs::read(path).ok()?;
    let end = all.windows(7).position(|b| b == b"ENDHDR\n")? + 7;
    let head = std::str::from_utf8(&all[..end]).ok()?;
    let word = |k: &str| head.lines().find_map(|l| l.strip_prefix(k)?.trim().parse::<usize>().ok()).filter(|n| (1..=4096).contains(n));
    let (fw, fh, px) = (word("WIDTH")?, word("HEIGHT")?, &all[end..]);
    if word("DEPTH")? != 4 || word("MAXVAL")? != 255 || px.len() < fw * fh * 4 {
        return None;
    }
    let step = fw.max(fh) as f32 / size(w, h);
    let (left, top) = (LEFT + (size(w, h) - fw as f32 / step) / 2.0, (h as f32 * MIDDLE).floor() - fh as f32 / step / 2.0);
    let span = |i: usize, from: f32, n: usize| {
        let at = |v: f32| ((v - from) * step).round().clamp(0.0, n as f32) as usize;
        at(i as f32)..at(i as f32 + 1.0)
    };
    Some((0..w * h).map(|i| {
        let (mut sum, xs, ys) = ([0f32; 4], span(i % w, left, fw), span(i / w, top, fh));
        for p in ys.clone().flat_map(|y| xs.clone().map(move |x| (y * fw + x) * 4)) {
            let a = px[p + 3] as f32;
            (0..3).for_each(|c| sum[c] += px[p + c] as f32 * a);
            sum[3] += a;
        }
        let (a, n) = (sum[3].max(1.0), (xs.len() * ys.len()).max(1) as f32);
        [sum[0] / a, sum[1] / a, sum[2] / a, sum[3] / n]
    }).collect())
}
