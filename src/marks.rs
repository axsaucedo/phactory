// The mark of the tool that runs in a pane, before a session's name: a small
// picture in two cells. It goes to the terminal once, through the kitty
// graphics protocol, and two placeholder characters in a row say where it is.
// So to the rest of ph a mark is text. SPIKE agent-logos-2.
// Not here: where marks stand (draw.rs, core/list.rs), and what the shader does
// with those in the tab bar.
use crate::draw::{Brush, Cell, fg};
use crate::look::{MARKS, Rgb, mix};
use crate::vt::{Style, StyleColor};
use std::fmt::Write;

/// By number: these three, and anything else, which has the neutral one.
const TOOLS: [&str; 4] = ["claude", "codex", "copilot", "shell"];
const COLOUR: [Rgb; 4] = [(236, 122, 84), (214, 224, 244), (158, 128, 255), (138, 138, 150)];
/// For a terminal that has no pictures, and for one that has no Unicode.
const CHARS: [char; 4] = ['◆', '▣', '⇑', '›'];
const ASCII: [char; 4] = ['C', 'X', 'P', '$'];
/// How bright: in front, not in front, under a popup drawn in cells.
const LEVEL: [f32; 3] = [1.0, 0.55, 0.3];

const PLACE: char = '\u{10EEEE}';
/// The number of a picture is the colour of its characters: these two, and
/// which it is.
const ID: (u8, u8) = (80, 72);

pub fn of(agent: Option<&str>) -> usize {
    TOOLS[..3].iter().position(|t| Some(*t) == agent).unwrap_or(3)
}

/// The two cells of a mark, or nothing if marks are off.
pub fn text(tool: usize, front: bool, b: &Brush) -> Option<(String, Style)> {
    let set = b.look.get(MARKS) as u8;
    let level = !front as usize;
    match set {
        0 => None,
        _ if b.ascii => Some((format!("{} ", ASCII[tool]), fg(mix((0, 0, 0), COLOUR[tool], LEVEL[level])))),
        // The marks on the characters count: the first row, column 0 and 1.
        _ => Some((format!("{PLACE}\u{305}\u{305}{PLACE}\u{305}\u{30D}"), fg((ID.0, ID.1, set << 4 | (tool as u8) << 2 | level as u8)))),
    }
}

/// The number of the picture that a cell is part of.
fn number(c: &Cell) -> Option<u8> {
    match c.st.fg_color {
        StyleColor::Rgb(r, g, n) if c.ch == PLACE && (r, g) == ID => Some(n),
        _ => None,
    }
}

pub fn is(c: &Cell) -> bool {
    number(c).is_some()
}

/// The cell as it is under a popup drawn in cells.
pub fn under(c: &Cell) -> Option<Cell> {
    let n = number(c)?;
    Some(Cell { st: Style { fg_color: StyleColor::Rgb(ID.0, ID.1, n & !3 | 2), ..c.st }, ..c.clone() })
}

/// The cell for a terminal without pictures: a character, then a blank.
pub fn plain(c: &Cell) -> Option<Cell> {
    let n = number(c)? as usize;
    let first = c.more.as_deref() == Some("\u{305}\u{305}");
    let colour = mix((0, 0, 0), COLOUR[n >> 2 & 3], LEVEL[(n & 3).min(2)]);
    Some(Cell { ch: if first { CHARS[n >> 2 & 3] } else { '\0' }, more: None, st: Style { fg_color: fg(colour).fg_color, ..c.st }, wide: false })
}

/// A set of pictures at the exact size of two cells, which is what makes them
/// as sharp as the letters. A picture is put in place under the number
/// `line`: that is the colour of the line under a tab in cells, and in these
/// characters the colour of an underline is read as that number.
pub fn upload(set: usize, (cw, ch): (u32, u32), line: Rgb, dir: &str) -> Vec<u8> {
    use base64::Engine;
    let (w, h) = (cw.min(100) as usize * 2, ch.min(200) as usize);
    let mut out = String::new();
    for (tool, name) in TOOLS.iter().enumerate() {
        let own = || draw(w, h, |x, y, r| shape(tool, x, y, r), COLOUR[tool]);
        let px = if set == 2 { file(&format!("{dir}/marks/{name}.pam"), w, h).unwrap_or_else(own) } else { own() };
        for (level, k) in LEVEL.iter().enumerate() {
            let id = (ID.0 as u32) << 16 | (ID.1 as u32) << 8 | (set << 4 | tool << 2 | level) as u32;
            let bytes: Vec<u8> = px.iter().flat_map(|p| [p[0] * k, p[1] * k, p[2] * k, p[3]]).map(|v| v.round() as u8).collect();
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            let mut head = format!("a=t,i={id},f=32,s={w},v={h},");
            let mut rest = data.as_str();
            while !rest.is_empty() {
                let (part, next) = rest.split_at(rest.len().min(4096));
                let _ = write!(out, "\x1b_G{head}q=2,m={};{part}\x1b\\", !next.is_empty() as u8);
                (head, rest) = (String::new(), next);
            }
            let _ = write!(out, "\x1b_Ga=p,U=1,q=2,i={id},p={},c=2,r=1\x1b\\", (line.0 as u32) << 16 | (line.1 as u32) << 8 | line.2 as u32);
        }
    }
    out.into_bytes()
}

/// The middle of a small letter, in cells from the top: as MARKY in the shader.
const MIDDLE: f32 = 0.545;

/// One of our own marks: `shape` says how far a pixel is outside of it.
fn draw(w: usize, h: usize, shape: impl Fn(f32, f32, f32) -> f32, c: Rgb) -> Vec<[f32; 4]> {
    let r = (h as f32 * 0.33).min(w as f32 * 0.42);
    let mid = (w as f32 / 2.0, (h as f32 * MIDDLE).floor());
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
            square((x + y) * s, (y - x) * s, r * 0.80, r * 0.14)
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
    let size = (h as f32 * 0.74).min(w as f32 * 0.9);
    let step = fw.max(fh) as f32 / size;
    let (left, top) = ((w as f32 - fw as f32 / step) / 2.0, (h as f32 * MIDDLE).floor() - fh as f32 / step / 2.0);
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
