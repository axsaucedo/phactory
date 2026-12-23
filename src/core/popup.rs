// The popup: an ordinary pane that floats over the tab in front, is drawn last
// and takes the keys while it is open. It is in no tab, so nothing under it is
// resized or told. Not here: how it is drawn (render.rs, draw.rs) and which
// keys and clicks close it (keys.rs).
use super::{Core, size};
use crate::layout::{self, PaneId, Rect};
use crate::proto::Req;

pub(super) struct Popup {
    pub(super) id: PaneId,
    /// What its top edge says in place of its program and folder.
    pub(super) title: String,
    pub(super) shape: Shape,
    pub(super) kind: Kind,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    /// `ph popup`.
    Asked,
    /// One of ph's own, by the key after C-a that opens and closes it.
    Own(char),
    /// Something to read, once: the first key closes it.
    Note,
}

/// Where it floats, in percent: its size, of the window between tab bar and status line, and
/// where the room it leaves goes (0 none before it, 50 half, 100 all).
#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub(super) size: (i32, i32),
    pub(super) at: (i32, i32),
}

const CENTRED: Shape = Shape { size: (80, 80), at: (50, 50) };
/// A list with what is known of the selected line beside it.
pub(super) const LIST: Shape = Shape { size: (90, 86), at: (50, 50) };
/// A zoomed pane: nearly all, with the tab it is of in view round it.
const ZOOMED: Shape = Shape { size: (94, 92), at: (50, 50) };
/// The least it takes of the window, if the window has that.
const LEAST: (i32, i32) = (20, 5);

impl Shape {
    fn read(r: &Req) -> Result<Shape, String> {
        let pair = |s: &str, or: (i32, i32), least: i32| match s.replace('%', "").split_once(['x', ',']) {
            _ if s.is_empty() => Ok(or),
            Some((a, b)) => match (a.trim().parse(), b.trim().parse()) {
                (Ok(a), Ok(b)) if (least..=100).contains(&a) && (least..=100).contains(&b) => Ok((a, b)),
                _ => Err(format!("{s:?} is not two shares of the window in percent, like 80x60")),
            },
            None => Err(format!("{s:?} is not two shares of the window in percent, like 80x60")),
        };
        Ok(Shape { size: pair(&r.size, CENTRED.size, 1)?, at: pair(&r.at, CENTRED.at, 0)? })
    }

    pub(super) fn rect(&self, a: Rect) -> Rect {
        let part = |all: i32, share: i32, least: i32| (all * share / 100).clamp(least.min(all), all);
        let (w, h) = (part(a.w, self.size.0, LEAST.0), part(a.h, self.size.1, LEAST.1));
        Rect { x: a.x + (a.w - w) * self.at.0 / 100, y: a.y + (a.h - h) * self.at.1 / 100, w, h }
    }
}

fn ph() -> String {
    std::env::current_exe().map_or("ph".into(), |p| p.to_string_lossy().into_owned())
}

impl Core {
    /// The popup and its box.
    pub(super) fn popup_box(&self) -> Option<(PaneId, Rect)> {
        // Some keep their size in cells when the window changes.
        let shape = |p: &Popup| match p.kind {
            Kind::Own(' ') => self.quick_shape(),
            Kind::Note => self.cells(56, 12),
            _ => p.shape,
        };
        self.popup.as_ref().map(|p| (p.id, shape(p).rect(self.area_all())))
    }

    /// The box of a zoomed pane.
    pub(super) fn zoom_box(&self) -> Rect {
        ZOOMED.rect(self.area())
    }

    /// The zoomed pane of the tab in front, which floats over its tab. It is the
    /// same pane, so its program is told the size; the others keep theirs.
    pub(super) fn zoomed(&self) -> Option<(PaneId, Rect)> {
        let z = self.tabs.get(self.cur)?.zoom?;
        Some((z, self.zoom_box()))
    }

    /// `ph popup`. One at a time: a second is refused, since whoever asks for
    /// it cannot know what the owner is doing in the first.
    pub(super) fn request_popup(&mut self, r: &Req) -> Result<PaneId, String> {
        let shape = Shape::read(r)?;
        if let Some(p) = &self.popup {
            return Err(format!("a popup is open ({}); one at a time", self.panes.get(&p.id).map_or("", |p| &p.name)));
        }
        if self.list.is_some() {
            return Err("the overview is open; one popup at a time".into());
        }
        self.open_popup(r.argv.clone(), &r.cwd, &r.title, shape)
    }

    pub(super) fn open_popup(&mut self, argv: Vec<String>, cwd: &str, title: &str, shape: Shape) -> Result<PaneId, String> {
        let Some(front) = self.front() else { return Err("there is no tab to open a popup over".into()) };
        let cwd = if cwd.is_empty() { self.panes.get(&front).map(|p| self.fg_info(p).cwd).unwrap_or_default() } else { cwd.into() };
        let explicit = !argv.is_empty();
        let argv = if explicit { argv } else { self.cfg.default_argv.clone() };
        let (id, name) = self.fresh("");
        let r = layout::inner(shape.rect(self.area_all()), self.pad());
        self.start_pane(id, name, argv.clone(), argv, cwd, size(r))?;
        if let Some(p) = self.panes.get_mut(&id) {
            p.explicit = explicit;
        }
        self.popup = Some(Popup { id, title: title.chars().filter(|c| !c.is_control()).collect(), shape, kind: Kind::Asked });
        Ok(id)
    }

    /// `C-a f`: a command of ph's own in a popup, or away with it. It is told
    /// the pane in front, since what is picked in it opens next to that.
    pub(super) fn toggle_popup(&mut self, key: char, command: &str, title: &str, shape: Shape) {
        let again = self.popup.as_ref().is_some_and(|p| p.kind == Kind::Own(key));
        self.close_popup();
        if again {
            return;
        }
        let front = self.front().and_then(|f| self.panes.get(&f)).map(|p| p.name.clone()).unwrap_or_default();
        match self.open_popup(vec![ph(), command.into(), "--pane".into(), front], "", title, shape) {
            Ok(_) => self.popup.iter_mut().for_each(|p| p.kind = Kind::Own(key)),
            Err(e) => self.say(&format!("C-a {}", if key == ' ' { "Space".into() } else { key.to_string() }), e),
        }
    }

    /// The quick prompt is a box to type in: about 84 by 18 cells whatever the
    /// window, a little above the middle.
    pub(super) fn quick_shape(&self) -> Shape {
        self.cells(84, 18)
    }

    fn cells(&self, w: i32, h: i32) -> Shape {
        let a = self.area_all();
        let part = |want: i32, all: i32| (want * 100 / all.max(1)).clamp(1, 100);
        Shape { size: (part(w, a.w).min(94), part(h, a.h).min(94)), at: (50, 40) }
    }

    /// He attached with a window that has the shader of another ph. The line at
    /// the bottom that says so went unseen.
    pub(super) fn shader_note(&mut self) {
        if self.popup.is_none()
            && self.list.is_none()
            && self.open_popup(vec![ph(), "shader-note".into()], "", "shader", self.cells(56, 12)).is_ok()
            && let Some(p) = &mut self.popup
        {
            p.kind = Kind::Note;
        }
    }

    /// Whatever floats goes, and the keys leave the sidebar.
    pub(super) fn close_popup(&mut self) {
        if self.list.take().is_some() | self.side_keys.take().is_some() {
            self.mark_seen();
        }
        if let Some(p) = &self.popup {
            self.close_pane(p.id);
        }
    }

    /// Escape closes it, unless its program has a use for the key: one that
    /// drew itself a screen of its own (an editor, fzf) or that asked for keys
    /// by name (an agent). One that has ended has no use for any.
    pub(super) fn escape_closes(&self) -> bool {
        let Some(p) = self.popup.as_ref().and_then(|p| self.panes.get(&p.id)) else { return false };
        !p.exit.is_empty() || !(p.term.alt_screen().unwrap_or(false) || p.term.kitty_flags().unwrap_or(0) > 0)
    }
}
