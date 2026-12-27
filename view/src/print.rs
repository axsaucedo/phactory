// The page into the output, as `cat` or `bat` would: pictures that scroll away with
// the rest, and then we are gone. So what a picture shows goes with it and not in a
// file. The terminal draws it on its own ground. A multiplexer that keeps text for
// copying is told what each row says; a terminal ignores that.
use crate::code::Lines;
use crate::md::Md;
use crate::page::{Map, Run, Theme, drawn};
use crate::term::{self, ROWS, Size, b64};
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use std::io::Write;

/// How much is printed if he does not ask for all: some screens. A picture of 8
/// rows takes about 2 MB in the terminal for as long as it can be scrolled to.
const MOST: usize = 240;
/// Wider than this is hard to read, and in half of his window it would have no room.
const WIDEST: usize = 100;

/// A page as pictures.
pub fn pictures(doc: &str, dir: &std::path::Path, theme: Theme, size: Size, all: bool) -> Result<(), String> {
    let size = Size { cols: size.cols.min(WIDEST), ..size };
    let (wide, high) = (size.cols * size.cell.0, ROWS * size.cell.1);
    let md = Md::new(doc, dir, wide, size.unit(), theme, false).ok_or("no colours on this system")?;
    let rows = (md.map.height / size.cell.1 as f64).ceil() as usize;
    let shown = if all || rows <= MOST + ROWS { rows } else { MOST };
    // Not the numbers of the page printed before, which is still in view. Never 80
    // as the first byte, or what ph takes for its own.
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_micros() as u32) ^ std::process::id() << 10;
    let lines: Vec<&str> = doc.lines().collect();
    let mut out = std::io::stdout().lock();
    for n in 0..shown.div_ceil(ROWS) {
        let id = 0x10_0000 | (seed.wrapping_add(n as u32) & 0xf_ffff);
        let here = ROWS.min(shown - n * ROWS);
        let png = png(md.strip((n * high) as f64, high, false), wide, high).ok_or("cannot make a picture")?;
        let data = b64(png);
        let mut s = String::new();
        let mut head = format!("a=T,U=1,f=100,i={id},c={},r={ROWS},q=2,", size.cols);
        let mut rest = data.as_str();
        while !rest.is_empty() {
            let (part, next) = rest.split_at(rest.len().min(4096)); // the most the protocol takes at once
            s += &format!("\x1b_G{head}m={};{part}\x1b\\", !next.is_empty() as u8);
            (head, rest) = (String::new(), next);
        }
        s += &words(&md.map, &lines, n * ROWS, here, size.cell.1 as f64, id);
        for r in 0..here {
            s += &format!("{}\x1b[39m\n", term::place_each(id, r, size.cols));
        }
        out.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
    }
    if shown < rows {
        let _ = writeln!(out, "\x1b[2m{} more rows, --print --all has them all\x1b[0m", rows - shown);
    }
    out.flush().map_err(|e| e.to_string())
}

/// What each row says, for whoever copies it. A row with no text says nothing. The
/// break before a block that has a blank line before it in the source is in the text,
/// as are those between lines that share a row.
fn words(map: &Map, doc: &[&str], from: usize, rows: usize, high: f64, id: u32) -> String {
    const BREAK: char = '\u{2028}';
    let row_of = |r: &Run| ((r.at.y + r.at.h / 2.0) / high) as usize;
    let mut lines = vec![String::new(); rows];
    for (i, r) in map.runs.iter().enumerate().filter(|(_, r)| (from..from + rows).contains(&row_of(r))) {
        let (line, before) = (&mut lines[row_of(r) - from], i.checked_sub(1).map(|i| &map.runs[i]));
        let beside = before.is_some_and(|b| b.at.y < r.at.y + r.at.h * 0.5 && b.at.x < r.at.x && b.at.y + b.at.h > r.at.y);
        let first = before.is_some_and(|b| b.block != r.block && b.line != r.line);
        if beside {
            *line += "  ";
        } else if !line.is_empty() {
            line.push(BREAK);
        }
        if first && r.line > 1 && doc.get(r.line as usize - 2).is_some_and(|l| l.trim().is_empty()) {
            line.push(BREAK);
        }
        line.extend(r.text.iter().map(|c| drawn(*c)));
    }
    // A command longer than 4 KB may not come through: rather nothing than half.
    let data = b64(lines.join("\n"));
    if data.len() > 4096 { String::new() } else { format!("\x1b_ph;{id};{data}\x1b\\") }
}

pub fn png(mut px: Vec<u8>, w: usize, h: usize) -> Option<Vec<u8>> {
    let space = CGColorSpace::new_device_rgb()?;
    let data = CFMutableData::new(None, 0)?;
    // SAFETY: the context reads `px`, which is that large and lives longer, and the
    // rest are plain calls with objects made here.
    unsafe {
        let ctx = CGBitmapContextCreate(px.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0)?;
        let image = CGBitmapContextCreateImage(Some(&ctx))?;
        let to = objc2_image_io::CGImageDestination::with_data(&data, &CFString::from_static_str("public.png"), 1, None)?;
        to.add_image(&image, None);
        to.finalize().then(|| data.to_vec())
    }
}

/// Where no pictures show: the Markdown as it is written, with some colour.
pub fn text(doc: &str, theme: Theme) {
    let paint = |c: (u8, u8, u8), s: &str| format!("\x1b[38;2;{};{};{}m{s}\x1b[39m", c.0, c.1, c.2);
    let mut code: Option<Lines> = None;
    let mut out = std::io::stdout().lock();
    for l in doc.lines() {
        let fence = l.trim_start().strip_prefix("```");
        let line = match (&mut code, fence) {
            (Some(_), Some(_)) => {
                code = None;
                paint(crate::page::DIM, l)
            }
            (Some(c), None) => c.next(l).iter().map(|(t, c)| c.map_or(t.clone(), |c| paint(c, t))).collect(),
            (None, Some(language)) => {
                code = Some(Lines::new(language, theme.lead[0]));
                paint(crate::page::DIM, l)
            }
            (None, None) if l.starts_with('#') => format!("\x1b[1m{}\x1b[22m", paint(theme.lead[0], l)),
            _ => l.into(),
        };
        if writeln!(out, "{line}").is_err() {
            return; // whoever read it has gone
        }
    }
}
