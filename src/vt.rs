// What ph adds to `libghostty-vt`, the community's safe wrapper of Ghostty's C
// emulator library: a terminal set up as ph wants it, ph's small cell style,
// which rows of a screen changed, and text, keys and pastes in one call each.
// The wrapper owns every C object and all the `unsafe`; there is none here.
use libghostty_vt::render::{CellIteration, CellIterator, RowIterator};
use libghostty_vt::screen::{Cell, CellContentTag};
use libghostty_vt::{RenderState, color, fmt, key, paste as pasting, selection::Selection, style, unicode};

pub use libghostty_vt::effect;
pub use libghostty_vt::error::Result;
pub use libghostty_vt::fmt::Format;
pub use libghostty_vt::grid_ref::{GridRef, TrackedGridRef};
pub use libghostty_vt::key::{Key, Mods};
pub use libghostty_vt::mode::Mode;
pub use libghostty_vt::point::{Coordinate, Point, Space};
pub use libghostty_vt::report::SizeReportSize;
pub use libghostty_vt::screen::CellWide;
pub use libghostty_vt::terminal::ScrollViewport;

pub type Terminal = libghostty_vt::Terminal<'static>;

/// A terminal that counts characters in clusters (🗑️ is one, two columns wide), also after a
/// reset. As Ghostty itself, which the library is not by default: a pane and the
/// window it is drawn in must agree on what a character takes.
pub fn terminal(cols: u16, rows: u16) -> Result<Terminal> {
    let mut t = Terminal::new(cols, rows)?;
    t.set_default_mode(Mode::GRAPHEME_CLUSTER, true)?;
    Ok(t)
}

/// Runs what a callback does. A panic stops here: the wrapper lets it end the
/// process, and one bad report must not cost every pane.
pub fn caught<T: Default>(f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_default()
}

pub fn alt_screen(t: &Terminal) -> bool {
    t.active_screen().is_ok_and(|s| s == libghostty_vt::screen::Screen::Alternate)
}

pub fn kitty_flags(t: &Terminal) -> u8 {
    t.kitty_keyboard_flags().map_or(0, |f| f.bits())
}

/// The default foreground, background and cursor colours and the 256
/// colour palette, as programs that ask for them should be told: the
/// owner's own terminal's (`None` leaves a colour as it is).
pub fn set_colors(t: &mut Terminal, fg: Option<(u8, u8, u8)>, bg: Option<(u8, u8, u8)>, cursor: Option<(u8, u8, u8)>, palette: &[(u8, u8, u8); 256]) -> Result<()> {
    let rgb = |c: (u8, u8, u8)| color::Rgb { r: c.0, g: c.1, b: c.2 };
    if let Some(c) = fg {
        t.set_default_fg_color(rgb(c))?;
    }
    if let Some(c) = bg {
        t.set_default_bg_color(rgb(c))?;
    }
    if let Some(c) = cursor {
        t.set_default_cursor_color(rgb(c))?;
    }
    t.set_default_color_palette(color::Palette((*palette).map(rgb)))?;
    Ok(())
}

// ---- cells ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StyleColor { #[default] None, Palette(u8), Rgb(u8, u8, u8) }

/// The part of the wrapper's style that ph draws. A window has thousands of
/// these, and the wrapper's default is a call into C.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Style {
    pub fg_color: StyleColor,
    pub bg_color: StyleColor,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub blink: bool,
    pub inverse: bool,
    pub invisible: bool,
    pub strikethrough: bool,
    pub underline: bool,
}

impl From<style::StyleColor> for StyleColor {
    fn from(c: style::StyleColor) -> StyleColor {
        match c {
            style::StyleColor::None => StyleColor::None,
            style::StyleColor::Palette(i) => StyleColor::Palette(i.0),
            style::StyleColor::Rgb(c) => StyleColor::Rgb(c.r, c.g, c.b),
        }
    }
}

/// The background of a cell with no text that was erased while a
/// background was set. The library keeps it in the cell itself, and the
/// cell's style says nothing of it.
fn erased_bg(cell: Cell) -> StyleColor {
    match cell.content_tag() {
        Ok(CellContentTag::BgColorPalette) => cell.bg_color_palette().map_or(StyleColor::None, |i| StyleColor::Palette(i.0)),
        Ok(CellContentTag::BgColorRgb) => cell.bg_rgb_color().map_or(StyleColor::None, |c| StyleColor::Rgb(c.r, c.g, c.b)),
        _ => StyleColor::None,
    }
}

/// A cell's style out of the wrapper's, with an erased cell's background.
fn style(cell: Cell, s: Option<style::Style>) -> Style {
    let s = s.map_or_else(Style::default, |s| Style {
        fg_color: s.fg_color.into(),
        bg_color: s.bg_color.into(),
        bold: s.bold, italic: s.italic, faint: s.faint, blink: s.blink, inverse: s.inverse, invisible: s.invisible, strikethrough: s.strikethrough,
        underline: s.underline != style::Underline::None,
    });
    if s.bg_color == StyleColor::None { Style { bg_color: erased_bg(cell), ..s } } else { s }
}

pub fn style_at(r: &GridRef) -> Result<Style> {
    Ok(style(r.cell()?, Some(r.style()?)))
}

/// Where the link (OSC 8) that the cell is part of leads, as the program
/// wrote it, any bytes, into `b`. Empty if there is none.
pub fn uri_at(r: &GridRef, b: &mut Vec<u8>) {
    b.resize(b.capacity().max(256), 0);
    let mut n = r.hyperlink_uri(b);
    if let Err(libghostty_vt::Error::OutOfSpace { required }) = n {
        b.resize(required, 0);
        n = r.hyperlink_uri(b);
    }
    b.truncate(n.unwrap_or(0));
}

// ---- what a frame has to read again ----

/// Which rows of a terminal's viewport changed since the last look, and what
/// is in them. The library marks rows as it writes to them and forgets the
/// marks when they are read, so a terminal has one reader. A new one is told
/// of every row.
pub struct Changes {
    state: RenderState<'static>,
    rows: RowIterator<'static>,
    cells: CellIterator<'static>,
}

impl Changes {
    pub fn new() -> Result<Changes> {
        Ok(Changes { state: RenderState::new()?, rows: RowIterator::new()?, cells: CellIterator::new()? })
    }

    /// Hand every row that changed to `f`, with its place in the viewport.
    pub fn read(&mut self, t: &Terminal, mut f: impl FnMut(usize, RowCells)) -> Result<()> {
        let seen = self.state.update(t)?;
        let mut rows = self.rows.update(&seen)?;
        while let Some((y, row)) = rows.next_dirty() {
            // Copied, since the wrapper gives them one after the other and `repeats` looks back.
            let raw = row.cells_raw()?.collect();
            let linked = row.raw_row()?.has_hyperlink()?;
            f(y.into(), RowCells { raw, cells: self.cells.update(row)?, linked, y, t });
        }
        seen.clean()
    }
}

/// The cells of one row, for as long as `Changes::read` shows them.
pub struct RowCells<'a> {
    raw: Vec<Cell>,
    cells: CellIteration<'static, 'a>,
    /// Some cell may be part of a link. A row that never had one says no.
    pub linked: bool,
    y: u16,
    t: &'a Terminal,
}

impl RowCells<'_> {
    pub fn len(&self) -> usize {
        self.raw.len()
    }

    /// Where the link that cell `x` is part of leads, into `b`. The state has no links, so
    /// this one is asked of the terminal, which has not changed since.
    pub fn uri(&self, x: usize, b: &mut Vec<u8>) {
        b.clear();
        if let Ok(true) = self.raw[x].has_hyperlink()
            && let Ok(r) = self.t.grid_ref(Point::Viewport(Coordinate { x: x as u16, y: self.y.into() }))
        {
            uri_at(&r, b);
        }
    }

    /// Cell `x` has the same text and style as the one before it, though maybe
    /// another link. Most of a row is runs of the same cell, blanks above all.
    pub fn repeats(&self, x: usize) -> bool {
        // A cell with combining characters keeps them elsewhere, so two that
        // differ may look the same here.
        x > 0 && self.raw[x] == self.raw[x - 1] && !matches!(self.raw[x].content_tag(), Ok(CellContentTag::CodepointGrapheme))
    }

    pub fn wide(&self, x: usize) -> CellWide {
        self.raw[x].wide().unwrap_or(CellWide::Narrow)
    }

    pub fn style(&mut self, x: usize) -> Style {
        let cell = self.raw[x];
        let styled = cell.has_styling().unwrap_or(true) && self.cells.select(x as u16).is_ok();
        style(cell, if styled { self.cells.style().ok() } else { None })
    }

    /// The cell's first character, NUL if it has none, and those that
    /// combine with it.
    pub fn text(&mut self, x: usize) -> (char, Option<Box<str>>) {
        let cell = self.raw[x];
        if !matches!(cell.content_tag(), Ok(CellContentTag::CodepointGrapheme)) {
            return (cell.codepoint().unwrap_or('\0'), None);
        }
        let all = self.cells.select(x as u16).and_then(|()| self.cells.graphemes()).unwrap_or_default();
        // More than 16 are cut: no real cluster is this long.
        let more: String = all.iter().take(16).skip(1).collect();
        (all.first().copied().unwrap_or('\0'), (!more.is_empty()).then(|| more.into()))
    }
}

// ---- text, keys and paste ----

/// Format the terminal (or the part between two cells) as plain text or as
/// VT bytes that recreate it. `all_but_palette` restores every piece of
/// state the library knows except the palette (VT only).
pub fn format<'t>(t: &'t Terminal, f: Format, trim: bool, unwrap: bool, all_but_palette: bool, sel: Option<(GridRef<'t>, GridRef<'t>)>) -> Result<Vec<u8>> {
    let mut fm = fmt::Formatter::new(t)?;
    fm.set_format(f)?.set_trim(trim)?.set_unwrap(unwrap)?;
    if f == Format::Vt {
        fm.set_extras(if all_but_palette { fmt::Extras::ALL - fmt::Extras::PALETTE } else { fmt::Extras::NONE })?;
    }
    if let Some((a, b)) = sel {
        fm.set_selection(Some(Selection::new(t, a, b, false)))?;
    }
    Ok(fm.format_alloc(None)?.to_vec())
}

/// A key press encoded for the program in `t`, from its terminal's modes,
/// with macOS Option as Alt. `text` is what the key types ("" for none).
pub fn encode_key(t: &Terminal, key: Key, mods: Mods, consumed: Mods, text: &str, unshifted: char) -> Vec<u8> {
    let mut out = Vec::new();
    let (Ok(mut ev), Ok(mut enc)) = (key::Event::new(), key::Encoder::new()) else { return out };
    ev.set_action(key::Action::Press).set_key(key).set_mods(mods).set_consumed_mods(consumed).set_utf8(Some(text));
    if unshifted != '\0' {
        ev.set_unshifted_codepoint(unshifted);
    }
    enc.set_options_from_terminal(t).set_macos_option_as_alt(key::OptionAsAlt::True);
    let _ = enc.encode_to_vec(&ev, &mut out);
    out
}

/// Text as the program should receive a paste: bracketed if it asked,
/// otherwise with unsafe control bytes made harmless.
pub fn paste(text: &[u8], bracketed: bool) -> Vec<u8> {
    let mut data = text.to_vec();
    let mut out = vec![0u8; data.len() * 2 + 16];
    let n = pasting::encode(&mut data, bracketed, &mut out).unwrap_or(0);
    out.truncate(n);
    out
}

/// Text in the clusters a terminal makes one cell of (or two: 🗑️ is a narrow
/// character and a sign that makes it wide), each with its columns. A control
/// character is on its own and counts as one; a lone combining mark has none.
pub fn clusters(s: &str) -> Vec<(&str, i32)> {
    if s.is_ascii() {
        return (0..s.len()).map(|i| (&s[i..=i], 1)).collect();
    }
    let all: Vec<char> = s.chars().collect();
    let (mut out, mut chars, mut i) = (Vec::with_capacity(all.len()), s.chars(), 0);
    while i < all.len() {
        let (n, w) = if all[i].is_control() { (1, 1) } else { unicode::grapheme_width(&all[i..]) };
        let (n, from) = (n.max(1), chars.as_str());
        chars.nth(n - 1);
        out.push((&from[..from.len() - chars.as_str().len()], w as i32));
        i += n;
    }
    out
}

/// The columns `s` takes.
pub fn columns(s: &str) -> i32 {
    clusters(s).iter().map(|c| c.1).sum()
}

// Not a workflow, on purpose. What ph counts on here (callbacks run only inside
// vt_write, a replaced handler is freed exactly once and only after C points at
// the new one, dropping the terminal frees the last) cannot be seen through the
// socket, and breaking one is memory corruption that a workflow may pass by
// luck. The wrapper keeps these rules now, and this pins them in every version.
#[cfg(test)]
mod tests {
    use super::*;
    use effect::{ProgramStatus, ProgramStatusKind, ProgramStatusState, SemanticPrompt, SemanticPromptKind};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct Log { replies: Vec<u8>, status: Vec<(Vec<u8>, Option<ProgramStatusState>, Option<ProgramStatusKind>)>, prompts: usize }
    struct Fx(Rc<RefCell<Log>>);
    impl effect::OnPtyWrite for Fx {
        fn on_pty_write<'t>(&mut self, _: &'t libghostty_vt::Terminal<'_>, d: &'t [u8]) { self.0.borrow_mut().replies.extend_from_slice(d) }
    }
    impl effect::OnProgramStatus for Fx {
        fn on_program_status<'t>(&mut self, _: &'t libghostty_vt::Terminal<'_>, s: ProgramStatus<'t>) { self.0.borrow_mut().status.push((s.id().to_vec(), s.state().ok(), s.kind().ok())) }
    }
    impl effect::OnSemanticPrompt for Fx {
        fn on_semantic_prompt<'t>(&mut self, _: &'t libghostty_vt::Terminal<'_>, p: SemanticPrompt<'t>) { self.0.borrow_mut().prompts += matches!(p.kind(), Ok(SemanticPromptKind::PromptStart)) as usize }
    }
    fn listen(t: &mut Terminal, log: &Rc<RefCell<Log>>) {
        t.register_effects(Fx(log.clone())).unwrap().with_on_pty_write().unwrap().with_on_program_status().unwrap().with_on_semantic_prompt().unwrap();
    }

    /// One terminal's life through the wrapper: callbacks fire in vt_write
    /// with data copied out, replacing the handler frees the old one, and dropping the terminal
    /// frees the last.
    #[test]
    fn terminal_life() {
        let log = Rc::new(RefCell::new(Log::default()));
        let mut t = terminal(20, 5).unwrap();
        listen(&mut t, &log);
        assert_eq!(Rc::strong_count(&log), 2);
        t.vt_write(b"hi\x1b[6n");
        assert_eq!(log.borrow().replies, b"\x1b[1;3R");
        t.vt_write(b"\x1b]7501;state=blocked:kind=permission\x1b\\\x1b]133;A\x07");
        assert_eq!(log.borrow().status, vec![(vec![], Some(ProgramStatusState::Blocked), Some(ProgramStatusKind::Permission))]);
        assert_eq!(log.borrow().prompts, 1);
        let text = format(&t, Format::Plain, true, false, false, None).unwrap();
        assert_eq!(text, b"hi");
        let log2 = Rc::new(RefCell::new(Log::default()));
        listen(&mut t, &log2);
        assert_eq!(Rc::strong_count(&log), 1);
        drop(t);
        assert_eq!(Rc::strong_count(&log2), 1);
    }
}
