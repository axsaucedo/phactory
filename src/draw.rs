// Drawing the screen a client sees: a grid of cells made from each pane's
// terminal plus our chrome (tab bar, a box per pane, the status line), and
// the bytes that move the client's terminal from the last frame to this one.
//
// The chrome is complete in cells: this is what shows in iTerm2, in
// tmux and in Ghostty without our shader. For a client whose Ghostty runs the
// shader the same cells go out without the tiles behind tabs and the status
// line, since the shader draws those (fx.rs says where they are).
//
// The chrome colours are reserved "key" colours. Pane colours that land near
// a key are nudged off it, so program output never looks like chrome. Every
// state is a shape as well as a colour, and there is an ASCII set.
use crate::fx;
use crate::layout::Rect;
use crate::look::{self, Look, Rgb, bright, cycle, mix};
use crate::screen::sgr;
use crate::vt::{CellWide, Coordinate, Point, Style, StyleColor, Terminal};

pub const K_ACTIVE: (u8, u8, u8) = (43, 183, 253);
pub const K_BLOCKED: (u8, u8, u8) = (251, 183, 41);
pub const K_DONE: (u8, u8, u8) = (41, 201, 121);
pub const K_POPUP: (u8, u8, u8) = (197, 141, 251);
const KEYS: [(u8, u8, u8); 4] = [K_ACTIVE, K_BLOCKED, K_DONE, K_POPUP];
const GREY: (u8, u8, u8) = (88, 88, 92);
const DIM: (u8, u8, u8) = (150, 150, 150);
const BRIGHT: (u8, u8, u8) = (230, 230, 230);
/// A pane that is not live (scrolled back, in copy mode): tmux's yellow,
/// kept off the reserved keys so a shader never takes it for "blocked".
pub const MODE: (u8, u8, u8) = (240, 200, 90);

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Cell {
    pub s: String, // "" is a blank
    pub st: Style,
    pub wide: bool, // the next cell is its tail and is not drawn
}

pub type Grid = Vec<Vec<Cell>>;

pub fn grid(cols: u16, rows: u16) -> Grid {
    vec![vec![Cell::default(); cols as usize]; rows as usize]
}

pub fn rgb(c: (u8, u8, u8)) -> StyleColor {
    StyleColor::Rgb(c.0, c.1, c.2)
}

fn fg(c: (u8, u8, u8)) -> Style {
    Style { fg_color: rgb(c), ..Default::default() }
}

/// A program colour within 2 steps of a key moves 3 steps away from it.
fn sanitise(c: StyleColor) -> StyleColor {
    let StyleColor::Rgb(r, g, b) = c else { return c };
    let near = |k: &(u8, u8, u8)| r.abs_diff(k.0) <= 2 && g.abs_diff(k.1) <= 2 && b.abs_diff(k.2) <= 2;
    if !KEYS.iter().any(near) {
        return c;
    }
    let n = |v: u8| if v < 128 { v + 3 } else { v - 3 };
    StyleColor::Rgb(n(r), n(g), n(b))
}

/// What a pane shows at one moment.
pub struct Drawn {
    pub cells: Grid,
    /// The program's cursor, and whether it wants it seen.
    pub cursor: (u16, u16, bool),
}

/// Every cell of what a pane shows: its viewport, which is the live screen
/// unless the owner scrolled back.
pub fn read_pane(t: &Terminal) -> Drawn {
    let (cols, rows) = (t.cols().unwrap_or(0), t.rows().unwrap_or(0));
    let mut out = grid(cols, rows);
    let mut buf = ['\0'; 16];
    for (y, row) in out.iter_mut().enumerate() {
        for (x, c) in row.iter_mut().enumerate() {
            let Ok(r) = t.grid_ref(Point::Viewport(Coordinate { x: x as u16, y: y as u32 })) else { continue };
            let mut st = r.style().unwrap_or_default();
            st.fg_color = sanitise(st.fg_color);
            st.bg_color = sanitise(st.bg_color);
            c.st = st;
            match r.wide().unwrap_or(CellWide::Narrow) {
                CellWide::SpacerTail | CellWide::SpacerHead => continue,
                CellWide::Wide => c.wide = true,
                CellWide::Narrow => {}
            }
            if r.has_text().unwrap_or(false) {
                let n = r.graphemes(&mut buf).unwrap_or(0);
                c.s = buf[..n].iter().collect();
            }
        }
    }
    Drawn { cells: out, cursor: (t.cursor_x().unwrap_or(0), t.cursor_y().unwrap_or(0), t.cursor_visible().unwrap_or(true)) }
}

/// Search matches in copy mode: tmux's cyan, off the reserved keys.
pub const MATCH: (u8, u8, u8) = (90, 190, 210);

/// Colour columns a..=b of row `dy` of the pane at `r` as a selection or a
/// match: dark text on `bg`.
pub fn paint(g: &mut Grid, r: Rect, dy: i32, a: i32, b: i32, bg: (u8, u8, u8)) {
    let Some(row) = g.get_mut((r.y + dy) as usize).filter(|_| dy >= 0 && dy < r.h) else { return };
    for x in a.max(0)..=b.min(r.w - 1) {
        if let Some(c) = row.get_mut((r.x + x) as usize) {
            c.st.fg_color = rgb((20, 20, 24));
            c.st.bg_color = rgb(bg);
            c.st.inverse = false;
        }
    }
}

/// Copy a pane's cells into the frame at `r`.
pub fn blit(g: &mut Grid, cells: &Grid, r: Rect) {
    for (y, row) in cells.iter().enumerate().take(r.h.max(0) as usize) {
        let Some(out) = g.get_mut((r.y + y as i32) as usize) else { break };
        for (x, c) in row.iter().enumerate().take(r.w.max(0) as usize) {
            let fx = (r.x + x as i32) as usize;
            if fx < out.len() {
                out[fx] = c.clone();
                if c.wide && (x + 1 >= r.w as usize || fx + 1 >= out.len()) {
                    out[fx] = Cell { st: c.st, ..Default::default() }; // a wide char cut by the edge
                }
            }
        }
    }
}

/// Write `s` at x,y in one style; returns the column after it. Clipped at `max_x`.
pub fn put(g: &mut Grid, x: i32, y: i32, s: &str, st: Style, max_x: i32) -> i32 {
    let mut x = x;
    let Some(row) = g.get_mut(y.max(0) as usize).filter(|_| y >= 0) else { return x };
    for ch in s.chars() {
        if x >= max_x.min(row.len() as i32) {
            break;
        }
        if x >= 0 {
            row[x as usize] = Cell { s: if ch == ' ' { String::new() } else { ch.to_string() }, st, wide: false };
        }
        x += 1;
    }
    x
}

/// How a pane's program ended and how to close the pane, on the row under
/// its last text, or over the last row when the screen is full.
pub fn ended(g: &mut Grid, cells: &Grid, r: Rect, exit: &str) {
    let how = match exit.strip_prefix("sig").and_then(|n| n.parse().ok()) {
        Some(n) => format!("ended by a signal ({})", crate::pty::signal_name(n)),
        None => format!("ended with status {exit}"),
    };
    let text = cells.iter().rposition(|row| row.iter().any(|c| !c.s.is_empty()));
    let y = text.map_or(0, |y| y as i32 + 1).min(r.h - 1);
    let line = format!("{:<w$}", format!("{how}, C-a x closes"), w = r.w.max(0) as usize);
    put(g, r.x, r.y + y, &line, Style { bold: true, ..fg(state_color("error")) }, r.x + r.w);
}

// ---- states ----

/// The six states of ADR-003 plus "none", a shell at its prompt.
pub const STATES: [&str; 7] = ["blocked", "error", "done", "working", "unknown", "idle", "none"];

/// A state's colour with the light of its own range in it, at `k` of the way:
/// amber to gold, green to mint, red to coral. The shader's turn within it.
fn state_hue(st: &str, k: f32) -> Rgb {
    let to = match st {
        "blocked" => (255, 214, 72),
        "done" => (108, 255, 158),
        "error" => (255, 128, 128),
        _ => return state_color(st),
    };
    mix(state_color(st), to, k)
}

/// How urgent a state is on a tab: blocked first, never unknown as idle.
pub fn rank(st: &str) -> usize {
    STATES.len() - STATES.iter().position(|s| *s == st).unwrap_or(STATES.len() - 1)
}

pub fn state_color(st: &str) -> (u8, u8, u8) {
    match st {
        "working" => (79, 163, 255),
        "blocked" => K_BLOCKED,
        "done" => K_DONE,
        "idle" => (138, 138, 138),
        "error" => (255, 92, 92),
        "unknown" => (180, 140, 255),
        _ => (108, 108, 108),
    }
}

/// The mark for a state (`Brush::mark` turns the one for working).
fn mark(st: &str, ascii: bool) -> &'static str {
    match (st, ascii) {
        ("working", false) => "◐",
        ("blocked", false) => "▲",
        ("done", false) => "●",
        ("idle", false) => "○",
        ("error", false) => "✕",
        ("unknown", _) => "?",
        (_, false) => "·",
        ("working", true) => "*",
        ("blocked", true) => "!",
        ("done", true) => "+",
        ("idle", true) => "o",
        ("error", true) => "x",
        (_, true) => ".",
    }
}

/// The face on the pane border, one per state.
pub fn face(st: &str, ascii: bool) -> &'static str {
    match (st, ascii) {
        ("working", false) => "(•ᴗ•)",
        ("blocked", false) => "(°□°)",
        ("done", false) => "(^ᴗ^)",
        ("idle", false) => "(-ᴗ-)",
        ("error", false) => "(×_×)",
        ("unknown", false) => "(•_•)?",
        (_, false) => "(•ᴗ•)",
        ("working", true) => "(o.o)",
        ("blocked", true) => "(O_O)",
        ("done", true) => "(^.^)",
        ("idle", true) => "(-.-)",
        ("error", true) => "(x_x)",
        ("unknown", true) => "(o_o)?",
        (_, true) => "(o.o)",
    }
}

// ---- chrome ----

pub struct TabView {
    pub name: String,
    pub marks: Vec<&'static str>, // shown state of each pane
    pub active: bool,
    /// A pane fills the tab (`C-a z`): a Z after the name, as tmux.
    pub zoom: bool,
}

pub struct PaneView {
    pub bx: Rect, // the box, border included
    pub focused: bool,
    /// How much of the light round the pane in front it has, 0 to 1: in cells
    /// it fades from one pane to the next.
    pub lit: f32,
    pub state: &'static str,
    pub prog: String,
    pub folder: String,
    pub msg: String,
    /// Shown on the right of the top border when the pane is not live.
    pub mode: String,
}

/// How the chrome is drawn for one kind of client.
#[derive(Clone, Copy)]
pub struct Brush {
    pub ascii: bool,
    /// The client's shader draws what stands behind the letters.
    pub shader: bool,
    pub look: Look,
    /// Which quarter the working mark shows.
    pub spin: usize,
}

/// Selected text as a window shows it: from and to in reading order, between
/// the first and last column of its pane.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Picked {
    pub from: (i32, i32),
    pub to: (i32, i32),
    pub cols: (i32, i32),
    /// The drag ended at its start.
    pub back: bool,
    /// It was copied: how far the light has run through it, 0 to 1.
    pub copied: Option<f32>,
}

impl Brush {
    /// The mark for a state. In cells the half circle of a working agent
    /// turns; with the shader it stands still, since the shader moves.
    fn mark(&self, st: &str) -> &'static str {
        match (st, self.ascii) {
            ("working", false) => ["◐", "◓", "◑", "◒"][self.spin % 4],
            ("working", true) => ["*", "/", "-", "\\"][self.spin % 4],
            _ => mark(st, self.ascii),
        }
    }

    /// The colour of a state's letters. The shader gives those that need the
    /// owner their hues, and needs them at full brightness for that.
    fn state(&self, st: &str) -> Style {
        let hues = self.shader && matches!(st, "blocked" | "error" | "done");
        fg(if hues { bright(state_color(st)) } else { state_color(st) })
    }

    /// The turning colours at `k` turns. In cells they stand still.
    fn at(&self, k: f32) -> Rgb {
        cycle(self.look.theme(), k)
    }

    /// Give the letters from column `a` to `b` the turning colours.
    fn colour(&self, g: &mut Grid, a: i32, b: i32, y: i32) {
        for x in a..b {
            if let Some(c) = cell(g, x, y) {
                c.st.fg_color = rgb(bright(self.at((x - a) as f32 / 22.0)));
                c.st.bold = true;
            }
        }
    }
}

fn cell(g: &mut Grid, x: i32, y: i32) -> Option<&mut Cell> {
    g.get_mut(usize::try_from(y).ok()?)?.get_mut(usize::try_from(x).ok()?)
}

/// The columns of a tab, and those of its number and name.
#[derive(Clone, Copy)]
pub struct TabCols {
    pub from: i32,
    pub to: i32,
    pub name: (i32, i32),
}

/// Row 0: each tab's number and name and one mark per agent pane. The name of
/// the tab in front is bold in the turning colours, and its state stays on
/// the marks; any other tab that needs the owner has its name in that colour.
/// Every tab style takes the same columns.
pub fn tab_bar(g: &mut Grid, tabs: &[TabView], b: &Brush) -> Vec<TabCols> {
    let w = g.first().map_or(0, |r| r.len()) as i32;
    let mut out = Vec::new();
    let mut lit = Vec::new();
    let mut x = 0;
    for (i, t) in tabs.iter().enumerate() {
        let roll = t.marks.iter().copied().max_by_key(|s| rank(s)).unwrap_or("none");
        let news = matches!(roll, "blocked" | "error" | "done");
        let base = fg(if t.active { BRIGHT } else { DIM });
        let from = x;
        x = put(g, x, 0, " ", base, w);
        let n0 = x;
        let name: String = t.name.chars().take(20).collect();
        x = put(g, x, 0, &format!("{} {name}", i + 1), if news && !t.active { b.state(roll) } else { base }, w);
        let name = (n0, x);
        if t.active {
            b.colour(g, n0, x, 0);
        }
        if t.zoom {
            x = put(g, x, 0, " Z", fg(MODE), w);
        }
        if t.marks.iter().any(|m| *m != "none") {
            x = put(g, x, 0, " ", base, w);
        }
        for m in t.marks.iter().filter(|m| **m != "none") {
            x = put(g, x, 0, b.mark(m), b.state(m), w);
        }
        x = put(g, x, 0, " ", base, w);
        if news && !t.active && (!b.shader || i >= fx::MAX_TABS) {
            lit.push(((from, x), roll));
        }
        out.push(TabCols { from, to: x, name });
        x += 1;
        if x >= w {
            break;
        }
    }
    if !b.shader && b.look.choice(look::TABS) == "wave" {
        tab_wave(g, b);
    }
    for (span, state) in lit {
        tab_cells(g, span, Some(state), b);
    }
    out
}

/// A tab in cells alone, in the turning colours for the one in front and in
/// its state's for one with news. TRIAL: `line` underlines it, `pill` is a
/// tile, `slant` a tile with a leaning end, and in `wave` the tab in front is
/// raised out of the line that `tab_wave` drew under all of them.
pub fn tab_cells(g: &mut Grid, (from, to): (i32, i32), news: Option<&str>, b: &Brush) {
    let style = b.look.choice(look::TABS);
    let front = news.is_none();
    let tile = matches!(style, "pill" | "slant") || (style == "wave" && front);
    let at = |x: i32| {
        let u = (x - from) as f32 / (to - from).max(1) as f32;
        let c = news.map_or_else(|| b.at(u * 0.6), |st| state_hue(st, u));
        (c, rgb(mix((0, 0, 0), c, if front { 0.36 } else { 0.20 })))
    };
    for x in from..to {
        let Some(cell) = cell(g, x, 0) else { return };
        cell.st.underline = !tile;
        if tile {
            cell.st.bg_color = at(x).1;
        } else if cell.s.is_empty() {
            cell.st.fg_color = rgb(mix((0, 0, 0), at(x).0, 0.85));
        }
    }
    if style == "slant" && !b.ascii && let Some(c) = cell(g, to, 0).filter(|c| c.s.is_empty()) {
        *c = Cell { s: "◤".into(), st: Style { fg_color: at(to).1, ..Default::default() }, wide: false };
    }
}

/// TRIAL, tabs=wave: one quiet line under the whole bar.
fn tab_wave(g: &mut Grid, b: &Brush) {
    let quiet = rgb(mix(GREY, b.look.theme()[0], 0.3));
    for c in g.first_mut().into_iter().flatten() {
        c.st.underline = true;
        if c.s.is_empty() {
            c.st.fg_color = quiet;
        }
    }
}

/// What a pane's top edge holds, for the shader: the cells of the label from
/// the third one on, those of the note on the right, and the name's columns.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Title {
    pub label: i32,
    pub note: i32,
    pub name: (i32, i32),
}

/// A box on all four sides, rounded, with the pane's label on the top edge.
pub fn pane_box(g: &mut Grid, p: &PaneView, brush: &Brush) -> Title {
    let b = p.bx;
    if b.w < 2 || b.h < 2 {
        return Title::default();
    }
    let ascii = brush.ascii;
    let news = matches!(p.state, "blocked" | "error" | "done");
    let line = fg(if news && !p.focused { state_color(p.state) } else { GREY });
    let [tl, tr, bl, br, h, v] = if ascii { ["+", "+", "+", "+", "-", "|"] } else { ["╭", "╮", "╰", "╯", "─", "│"] };
    let right = b.x + b.w;
    let mid = h.repeat((b.w - 2) as usize);
    put(g, b.x, b.y, &format!("{tl}{mid}{tr}"), line, right);
    put(g, b.x, b.y + b.h - 1, &format!("{bl}{mid}{br}"), line, right);
    for y in b.y + 1..b.y + b.h - 1 {
        put(g, b.x, y, v, line, right);
        put(g, right - 1, y, v, line, right);
    }
    if news && !p.focused {
        dye(g, b, |line, u| mix(line, state_hue(p.state, 1.0), u));
    }
    if p.lit > 0.0 {
        // The line round the pane in front: the reserved active colour at the
        // corners, and the theme's leading one between them.
        let own = brush.look.theme()[0];
        dye(g, b, |line, u| mix(line, mix(K_ACTIVE, own, u.sqrt()), p.lit));
    }
    // Label: " (•ᴗ•) ▲ blocked · claude · proj · message "
    let text = fg(if p.focused { BRIGHT } else { DIM });
    let st = brush.state(p.state);
    let end = right - 2;
    let sep = if ascii { " - " } else { " · " };
    // A pane with no agent (a shell, an editor) has no face and no mark.
    let mut x = put(g, b.x + 2, b.y, " ", text, end);
    if p.state != "none" {
        x = put(g, x, b.y, face(p.state, ascii), st, end);
        x = put(g, x, b.y, &format!(" {} {}", brush.mark(p.state), p.state), st, end);
        x = put(g, x, b.y, sep, text, end);
    }
    let n0 = x;
    let name: Vec<&str> = [&p.prog, &p.msg, &p.folder].into_iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
    x = put(g, x, b.y, &name.join(sep), text, end);
    let name = (n0, x);
    if p.focused {
        brush.colour(g, n0, x, b.y);
    }
    x = put(g, x, b.y, " ", text, end);
    let mut note = 0;
    if !p.mode.is_empty() {
        note = p.mode.chars().count() as i32 + 2;
        put(g, (end - note).max(b.x + 1), b.y, &format!(" {} ", p.mode), Style { bold: true, ..fg(MODE) }, end);
    }
    Title { label: x - b.x - 2, note, name }
}

/// Colour a box's line anew: from the colour a cell has and how far it is from
/// the corners, 0 at them to 1 half way between.
fn dye(g: &mut Grid, b: Rect, colour: impl Fn(Rgb, f32) -> Rgb) {
    let (w, h) = ((b.w - 1).max(1) as f32, (b.h - 1).max(1) as f32);
    let mut dye = |x: i32, y: i32, u: f32| {
        if let Some(c) = cell(g, x, y) {
            let line = if let StyleColor::Rgb(r, g, b) = c.st.fg_color { (r, g, b) } else { GREY };
            c.st.fg_color = rgb(colour(line, (u * std::f32::consts::PI).sin().max(0.0)));
        }
    };
    for i in 0..b.w {
        dye(b.x + i, b.y, i as f32 / w);
        dye(b.x + i, b.y + b.h - 1, i as f32 / w);
    }
    for i in 1..b.h - 1 {
        dye(b.x, b.y + i, i as f32 / h);
        dye(b.x + b.w - 1, b.y + i, i as f32 / h);
    }
}

/// While a tab is renamed. The first two only until something is typed.
pub const RENAME_HINTS: [(&str, &str); 4] = [("Tab", "edit this name"), ("C-u", "its folder's name"), ("Enter", "accept"), ("Esc", "cancel")];

/// A question the status line asks: the answer so far, or, while nothing is
/// `typed`, dimmed, what it is without one.
pub struct Ask<'a> {
    pub what: &'a str,
    pub text: &'a str,
    pub typed: bool,
}

/// Selected text: its letters in the turning colours on a dim wash of the
/// theme's. Once copied, a light runs back through it from where the drag
/// ended and takes the wash along. The shader draws all of that itself; it
/// needs the letters white while they are selected, and as they are after.
pub fn picked(g: &mut Grid, p: &Picked, b: &Brush) {
    let wide = p.cols.1 - p.cols.0 + 1;
    let at = |x: i32, y: i32| (y - p.from.1) * wide + x;
    let (first, last) = (at(p.from.0, p.from.1), at(p.to.0, p.to.1));
    let band = ((last - first + 1) / 6).max(5) as f32;
    let head = p.copied.map(|u| crate::look::ease(u as f64) as f32 * ((last - first + 1) as f32 + band));
    let lead = b.look.theme()[0];
    for y in p.from.1..=p.to.1 {
        for x in p.cols.0..=p.cols.1 {
            let i = at(x, y);
            if i < first || i > last || (b.shader && p.copied.is_some()) {
                continue;
            }
            let Some(c) = cell(g, x, y) else { continue };
            // How far the light still has to go to get here, in cells.
            let ahead = head.map_or(1.0, |h| (if p.back { i - first } else { last - i }) as f32 + 1.0 - h);
            if ahead < -band {
                continue; // it has passed
            }
            let (ink, wash) = if b.shader {
                (rgb((255, 255, 255)), StyleColor::None)
            } else if ahead <= 0.0 && head.is_some_and(|h| h > 0.0) {
                (rgb((20, 10, 30)), rgb(mix(lead, (255, 255, 255), 0.25)))
            } else {
                (rgb(mix(bright(b.at((x + 2 * y) as f32 / 40.0)), (255, 255, 255), 0.35)), rgb(mix((0, 0, 0), lead, 0.30)))
            };
            (c.st.fg_color, c.st.bg_color, c.st.inverse, c.st.faint) = (ink, wash, false, false);
        }
    }
}

/// One piece of the status line, for the shader. `kind`: 1 a key, 3 blocked,
/// 4 done, 5 error (as the states are numbered in fx.rs), 6 the prefix. A
/// segment keeps its `slot` while it is there, so the shader can move it: keys
/// from the first on, the prefix and each state always in the same one.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Seg {
    pub slot: usize,
    pub from: i32,
    pub width: i32,
    pub kind: u32,
}

/// Slots for keys: what the three states leave. A key past them has no cap.
const CAPS: usize = fx::MAX_SEGS - 3;

/// The last row in segments. On the right how many agents need the owner. On
/// the left only what is going on: the prefix, a question with the keys that
/// answer it, or something said for a moment, each on a cap. Most of the time
/// that is nothing, and the row is empty. Returns where the segments are and
/// the cursor's column in the question.
pub fn status_line(g: &mut Grid, counts: &[(&'static str, usize)], prefix: bool, says: &[(&str, &str)], ask: Option<&Ask>, b: &Brush) -> (Vec<Seg>, i32) {
    let Some(y) = g.len().checked_sub(1).map(|y| y as i32) else { return (Vec::new(), 0) };
    let w = g[y as usize].len() as i32;
    let key_bg = mix((16, 16, 20), b.look.theme()[0], 0.18);
    let mut segs = Vec::new();
    let mut keys = 0;
    let mut seg = |g: &mut Grid, x: i32, text: &str, st: Style, kind: u32, bg: Rgb| {
        let to = put(g, x, y, text, if b.shader { st } else { Style { bg_color: rgb(bg), ..st } }, w);
        let slot = match kind {
            3..=5 => fx::MAX_SEGS + 2 - kind as usize,
            6 => CAPS - 1,
            _ => keys,
        };
        keys += (kind == 1) as usize;
        segs.push(Seg { slot, from: x, width: to - x, kind });
        to
    };
    let needs: Vec<(&str, String)> = counts.iter().filter(|c| c.1 > 0).map(|(st, n)| (*st, format!(" {} {n} {st} ", mark(st, b.ascii)))).collect();
    let mut x = 0;
    if prefix {
        let c = b.look.theme()[0];
        x = seg(g, x, " C-a ", Style { bold: true, ..fg(if b.shader { BRIGHT } else { (20, 20, 24) }) }, 6, c) + 1;
    }
    let right = (w - needs.iter().map(|(_, t)| t.chars().count() as i32 + 1).sum::<i32>()).max(x);
    let len = |s: &str| s.chars().count() as i32;
    let mut cursor = 0;
    if let Some(a) = ask {
        x = seg(g, x, &format!(" {} ", a.what), fg(BRIGHT), 1, key_bg);
        let end = put(g, x, y, a.text, fg(if a.typed { BRIGHT } else { GREY }), right - 1);
        cursor = if a.typed { end } else { x };
        x = end + 2;
    }
    for (k, d) in says.iter().take(CAPS - prefix as usize - ask.is_some() as usize) {
        if x + len(k) + len(d) + 3 > right {
            break;
        }
        x = seg(g, x, &format!(" {k} "), fg(BRIGHT), 1, key_bg);
        x = put(g, x, y, &format!("{d}  "), fg(DIM), right);
    }
    let mut x = right;
    for (st, text) in &needs {
        let c = state_color(st);
        x = seg(g, x, text, b.state(st), fx::state_no(st), mix((0, 0, 0), c, 0.25)) + 1;
    }
    (segs, cursor)
}

// ---- bytes for the client's terminal ----

/// The part of a frame that a client's own window shows, blank past the frame:
/// with two windows of different sizes the layout has the size of one of them.
pub fn fit(g: &Grid, cols: u16, rows: u16) -> Grid {
    let mut out = grid(cols, rows);
    for (to, from) in out.iter_mut().zip(g) {
        let n = to.len().min(from.len());
        to[..n].clone_from_slice(&from[..n]);
    }
    out
}

pub struct Cursor {
    pub x: i32,
    pub y: i32,
    pub visible: bool,
    pub shape: u8, // DECSCUSR as the program asked; 0 is the terminal's default
}

/// Bytes that turn `prev` into `next` on the client's terminal: every row
/// that differs is drawn again whole, inside synchronised output so a frame
/// never tears. Empty when nothing changed. With `numbers` the client's
/// palette entries from 16 on are the shader's, so a program's use of one goes
/// out as the true colour it stands for.
pub fn diff(prev: &Grid, next: &Grid, pc: Option<&Cursor>, c: &Cursor, numbers: bool) -> Vec<u8> {
    let plain = |c: StyleColor| match c {
        StyleColor::Palette(i) if numbers && i >= 16 => rgb(fx::xterm(i)),
        c => c,
    };
    let mut out = Vec::new();
    for (y, row) in next.iter().enumerate() {
        if prev.get(y) == Some(row) {
            continue;
        }
        out.extend_from_slice(format!("\x1b[{};1H", y + 1).as_bytes());
        let mut cur: Option<Style> = None;
        let mut skip = false;
        for (x, cell) in row.iter().enumerate() {
            if skip {
                skip = false;
                continue;
            }
            if cur != Some(cell.st) {
                out.extend_from_slice(sgr(&Style { fg_color: plain(cell.st.fg_color), bg_color: plain(cell.st.bg_color), ..cell.st }).as_bytes());
                cur = Some(cell.st);
            }
            if cell.s.is_empty() {
                out.push(b' ');
            } else {
                out.extend_from_slice(cell.s.as_bytes());
                skip = cell.wide && x + 1 < row.len();
            }
        }
        out.extend_from_slice(b"\x1b[0m");
    }
    let moved = pc.is_none_or(|p| (p.x, p.y, p.visible, p.shape) != (c.x, c.y, c.visible, c.shape));
    if out.is_empty() && !moved {
        return out;
    }
    let mut f = b"\x1b[?2026h\x1b[?25l".to_vec();
    f.extend_from_slice(&out);
    if pc.is_none_or(|p| p.shape != c.shape) {
        f.extend_from_slice(format!("\x1b[{} q", c.shape).as_bytes());
    }
    f.extend_from_slice(format!("\x1b[{};{}H", c.y + 1, c.x + 1).as_bytes());
    if c.visible {
        f.extend_from_slice(b"\x1b[?25h");
    }
    f.extend_from_slice(b"\x1b[?2026l");
    f
}
