// The overview: every tab with its panes, who waits for the owner first. One
// list of rows, shown on demand in a popup (C-a w) with the end of the selected
// pane's screen beside it, or all the time in the sidebar (C-a g), there between a
// few fixed entries that open something else. Not here:
// where the two are in the window (core.rs) and in the frame (render.rs), and what
// the other lists in the same popup have in them (views.rs).
use super::pane::Pane;
use super::popup::LIST;
use super::render::folder_name;
use super::views::{What, rule, rule_ink};
use super::Core;
use crate::draw::{self, Brush, Grid};
use crate::fx;
use crate::input::{self, Ev, MouseEv};
use crate::layout::{self, PaneId, Rect};
use crate::look::{self, mix};
use crate::rows::{self, Filter, Row};
use crate::vt::{Key, Mods, Style, columns};
use std::time::{Duration, Instant};

/// In a narrower window there is no sidebar: two panes beside it would each
/// have less than 40 columns.
const WIDE: u16 = 110;
/// How often the times in the list are made anew while nothing else happens.
const AGES: Duration = Duration::from_secs(20);
/// The popup shows the selected pane beside the list from this width on.
const BOTH: i32 = 70;
/// A pane deeper down than this is not moved in further.
const DEEP: usize = 4;

/// The entries that are always in the sidebar, over the list and under it: a sign,
/// the name, and the key after C-a that does the same. A picture for each would need
/// five new shapes and a character for where there are none, and these say as much.
const ENTRIES: [(&str, &str, &str); 5] = [("+", "New", "Space"), ("@", "Automations", "a"), ("/", "Projects", ""), ("=", "Settings", "S"), ("?", "Keys", "?")];
/// So many of them are at the top.
const TOP: usize = 3;
const AUTOMATIONS: usize = 1;
/// In a sidebar of fewer rows they scroll with the list, or it would have none.
const SHORT: i32 = 14;

/// An entry has a number like a pane's, from the end: no pane gets that far.
fn entry_id(i: usize) -> PaneId {
    fx::SIDE - 1 - i as PaneId
}

fn entry(id: PaneId) -> Option<usize> {
    (0..ENTRIES.len()).find(|i| entry_id(*i) == id)
}

/// An entry by its name, for the snapshot.
pub(super) fn entry_name(id: PaneId) -> Option<String> {
    entry(id).map(|i| ENTRIES[i].1.to_lowercase())
}

/// What the sidebar shows under the line to type in: what stays at the top, what
/// scrolls, what stays at the bottom. Between them is a line.
struct Zones {
    head: Vec<Line>,
    body: Vec<Line>,
    foot: Vec<Line>,
}

impl Zones {
    /// The row where the body begins, and how many it has of `h`.
    fn body(&self, h: i32) -> (i32, usize) {
        let with_rule = |l: &[Line]| if l.is_empty() { 0 } else { l.len() as i32 + 1 };
        let from = 1 + with_rule(&self.head);
        (from, (h - from - with_rule(&self.foot)).max(0) as usize)
    }

    /// Each line in view with its row; `top` is the first of the body.
    fn placed(&self, h: i32, top: usize) -> Vec<(i32, &Line)> {
        let (from, room) = self.body(h);
        let at = |from: i32| move |(i, l)| (from + i as i32, l);
        let body = self.body.iter().skip(top).take(room).enumerate().map(at(from));
        self.head.iter().enumerate().map(at(1)).chain(body).chain(self.foot.iter().enumerate().map(at(h - self.foot.len() as i32))).collect()
    }
}

/// The list that has the keys, in the popup or in the sidebar.
#[derive(Default)]
pub(super) struct List {
    /// The pane selected, or in a view the number of its line (`views::id_of`).
    pub(super) at: PaneId,
    pub(super) filter: String,
    /// What it lists: panes, or one of the views.
    pub(super) what: What,
    /// In a view: he types in its filter, and a question that waits for a yes.
    pub(super) typing: bool,
    pub(super) ask: Option<String>,
}

/// A line of the list as drawn: whose it is, and what a click on it means.
#[derive(Clone, Default, PartialEq)]
pub(super) struct Line {
    pub(super) tab: usize,
    pub(super) pane: Option<PaneId>,
    pub(super) text: Vec<(String, Style)>,
    pub(super) right: Vec<(String, Style)>,
    /// How strongly it stands on the theme's colour: selected, in front, or not.
    pub(super) wash: u8,
}

/// The sidebar as last drawn, and what from. `top`: the first line in view.
#[derive(Default)]
pub(super) struct Side {
    from: Option<(Vec<Row>, PaneId, Rect, Brush, usize)>,
    /// How many automations are late and run now.
    late: (usize, usize),
    /// What was typed at its top, if it had the keys.
    typed: Option<String>,
    cells: Grid,
    top: usize,
    shown: PaneId,
    row: Option<fx::RowAt>,
}

pub(super) fn age(since: Instant) -> String {
    span(since.elapsed().as_secs())
}

pub(super) fn span(secs: u64) -> String {
    match secs {
        0..60 => "now".into(),
        s @ 60..3600 => format!("{}m", s / 60),
        s @ 3600..86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}

/// What a pane asks or is doing: its kind of question, and its own words.
pub(super) fn says(p: &Pane, state: &str) -> String {
    let words = [if state == "blocked" { p.kind.as_str() } else { "" }, p.msg.as_str()];
    words.into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(": ")
}

impl Core {
    /// Every pane, by tab, and under each the panes its commands opened, in
    /// whatever tab they are; those that wait come first in theirs, longest first,
    /// and so does one with such a pane under it.
    fn rows(&self, typed: &str) -> Vec<Row> {
        let filter = Filter::new(typed);
        let mut ids = Vec::new();
        self.tabs.iter().for_each(|t| t.root.leaves(&mut ids));
        let rows: Vec<Row> = ids.iter().filter_map(|id| self.panes.get(id)).map(|p| self.row(p)).filter(|r| r.is(&filter)).collect();
        // The next one up that is in the list. A pane is newer than the one that
        // opened it, so this ends.
        let above = |r: &Row| {
            let mut up = self.panes[&r.id].by;
            while up > 0 && !rows.iter().any(|q| q.id == up) {
                up = self.panes.get(&up).map_or(0, |p| p.by);
            }
            up
        };
        let above: Vec<PaneId> = rows.iter().map(above).collect();
        let mut out = Vec::new();
        for tab in 0..self.tabs.len() {
            self.rows_under(0, Some(tab), 0, &rows, &above, &mut out);
        }
        out
    }

    /// The rows under pane `up` (0: under none, in `tab`), with all that is under them.
    /// Returns since when the first of them waits, if one does.
    fn rows_under(&self, up: PaneId, tab: Option<usize>, depth: usize, rows: &[Row], above: &[PaneId], out: &mut Vec<Row>) -> Option<Instant> {
        let mut all: Vec<(Option<Instant>, Vec<Row>)> = Vec::new();
        for (r, _) in rows.iter().zip(above).filter(|(r, a)| **a == up && tab.is_none_or(|t| t == r.tab)) {
            let mut under = vec![Row { depth, ..r.clone() }];
            let waits = self.rows_under(r.id, None, depth + 1, rows, above, &mut under);
            all.push((r.waits.then(|| self.panes[&r.id].waiting).into_iter().chain(waits).min(), under));
        }
        all.sort_by_key(|(w, _)| (w.is_none(), *w)); // stable: the others stay in the order of the layout
        let first = all.first().and_then(|a| a.0);
        out.extend(all.into_iter().flat_map(|a| a.1));
        first
    }

    /// What a list shows of a pane.
    pub(super) fn row(&self, p: &Pane) -> Row {
        let fg = p.fg.clone().unwrap_or_else(|| self.fg_info(p));
        let state = Self::shown(p, &fg);
        let tab = self.tab_of(p.id);
        let tab_name = tab.map(|t| self.tabs[t].name.clone()).unwrap_or_default();
        let folder = folder_name(&fg.cwd);
        let agent = fg.agent.map_or("", |a| a.1).to_string();
        let named = p.agent.as_ref().map(|a| a.name.clone()).unwrap_or_default();
        let name = if agent.is_empty() { fg.prog.clone() } else { [named, p.auto.clone(), tab_name.clone()].into_iter().find(|n| !n.is_empty()).unwrap_or(folder.clone()) };
        Row {
            tab: tab.unwrap_or(usize::MAX),
            tab_name,
            id: p.id,
            pane: p.name.clone(),
            front: tab == Some(self.cur) && self.front() == Some(p.id),
            agent,
            name,
            folder,
            path: fg.cwd,
            temporary: p.temp.is_some(),
            depth: 0,
            state: state.into(),
            waits: p.waits(),
            says: says(p, state),
            age: Some(age(p.since)).filter(|a| !matches!(state, "none" | "unknown") && (p.waits() || a != "now")).unwrap_or_default(),
            program: fg.prog,
        }
    }

    // ---- opening and closing ----

    /// The columns the sidebar takes from the panes.
    pub(super) fn side_width(&self) -> i32 {
        let on = self.fx.look.on(look::SIDEBAR) && self.ui_cols >= WIDE;
        if on { self.fx.look.get(look::WIDTH).min(self.ui_cols as usize / 2) as i32 } else { 0 }
    }

    /// The sidebar's edge goes to this column, by the mouse or a key.
    pub(super) fn set_side_width(&mut self, to: i32) {
        let mut look = self.fx.look;
        look.set_width(to.clamp(0, self.ui_cols as i32 / 2) as usize);
        self.set_look(look);
    }

    fn side_box(&self) -> Option<Rect> {
        let a = self.area();
        (a.x > 0).then_some(Rect { x: 0, w: a.x, ..a })
    }

    /// The box of the list in a popup, while that is open.
    pub(super) fn list_box(&self) -> Option<Rect> {
        self.list.as_ref().map(|_| LIST.rect(self.area_all()))
    }

    /// C-a w: the list in a popup, or away with it. Who has waited longest is
    /// selected, so Enter alone goes there.
    pub(super) fn toggle_list(&mut self) {
        let open = self.list.as_ref().is_some_and(|l| l.what == What::Panes);
        self.close_popup();
        if !open && self.front().is_some() {
            let oldest = self.panes.values().filter(|p| p.waits() && Some(p.id) != self.front()).min_by_key(|p| p.waiting).map(|p| p.id);
            self.list = oldest.or(self.front()).map(|at| List { at, ..Default::default() });
        }
    }

    fn set_side(&mut self, on: bool) {
        let mut look = self.fx.look;
        let _ = look.change(if on { "sidebar=on" } else { "sidebar=off" });
        self.set_look(look);
    }

    /// C-a g: to the sidebar, which comes if it is not there, and from inside it
    /// away with it. Where there is no room for one, the popup.
    pub(super) fn toggle_side(&mut self) {
        if self.ui_cols < WIDE {
            return self.toggle_list();
        }
        let inside = self.side_keys.is_some() && self.list.is_none();
        self.close_popup();
        self.set_side(!inside);
        if !inside {
            self.enter_side();
        }
    }

    fn enter_side(&mut self) {
        self.side_keys = self.front().map(|at| List { at, ..Default::default() });
    }

    /// The sidebar is in the round of C-h and C-l like one more pane at the
    /// left: C-h from the leftmost pane and C-l from the rightmost go into it.
    pub(super) fn move_to_side(&mut self, from: PaneId, dir: u8) -> bool {
        let goes = matches!(dir, b'L' | b'R') && self.side_width() > 0 && self.next_to(from, dir, false).is_none();
        if goes {
            self.enter_side();
        }
        goes
    }

    /// And out of it: C-l to the leftmost pane, C-h round to the rightmost. If
    /// there are some above each other, to the one level with the pane in front.
    fn leave_side(&mut self, dir: u8) {
        let Some(front) = self.front() else { return };
        let back = if dir == b'L' { b'R' } else { b'L' };
        let there = self.next_to(front, back, false).is_none(); // in front is the one at that edge
        let to = if there { None } else { self.next_to(front, dir, true) };
        self.jump(to.or(Some(front)));
    }

    /// The list that takes the keys now.
    pub(super) fn keyed(&mut self) -> Option<&mut List> {
        self.list.as_mut().or(self.side_keys.as_mut())
    }

    /// When the times in a list that shows are due.
    pub(super) fn ages_due(&self) -> Option<Instant> {
        (self.ui.iter().any(|c| c.pane.is_none()) && (self.list.is_some() || self.side_width() > 0)).then(|| self.aged + AGES)
    }

    // ---- keys and the mouse ----

    /// A key while a list has them. False if it is none of the list's and goes
    /// on to ph's keys without a prefix. In the popup what is typed filters,
    /// so only arrows, C-j and C-k move there; in the sidebar j and k do too, as
    /// long as nothing is typed in its line, and C-j and C-k then go from zone to zone.
    pub(super) fn list_key(&mut self, e: &Ev) -> bool {
        if self.list.as_ref().is_some_and(|l| l.what != What::Panes) {
            return self.view_key(e);
        }
        let popup = self.list.is_some();
        let short = matches!(e, Ev::Key(k) if self.fx.look.on(look::DIRECT) && super::keys::direct(k).is_some());
        let Some(l) = self.keyed() else { return false };
        match e {
            Ev::Paste(b) => l.filter.extend(String::from_utf8_lossy(b).chars().filter(|c| !c.is_control())),
            Ev::Key(k) => {
                let zone = (!popup && l.filter.is_empty() && k.mods == Mods::CTRL).then_some(k.cp);
                let j = if popup || !l.filter.is_empty() { Mods::CTRL } else { k.mods };
                let step = match (k.key, k.cp) {
                    (Key::ArrowDown, _) => 1,
                    (Key::ArrowUp, _) => -1,
                    (_, 'j') if k.mods == j => 1,
                    (_, 'k') if k.mods == j => -1,
                    _ => 0,
                };
                if let Some(c @ ('j' | 'k')) = zone {
                    self.zone_step(c == 'j');
                } else if step != 0 {
                    self.list_step(step);
                } else if k.key == Key::Escape {
                    (self.list, self.side_keys) = (None, None);
                    self.mark_seen();
                } else if k.key == Key::Enter {
                    let at = self.list_at();
                    self.jump(at);
                } else if short {
                    return false; // the same as after C-a
                } else if k.mods == Mods::ALT && ('1'..='9').contains(&k.cp) || k.mods == Mods::CTRL && (k.key == Key::PageUp || k.key == Key::PageDown) {
                    return false; // to another tab, which closes it
                } else if !popup && k.mods == Mods::CTRL && (k.cp == 'h' || k.cp == 'l') {
                    self.leave_side(if k.cp == 'h' { b'L' } else { b'R' });
                } else {
                    input::edit_line(&mut l.filter, k);
                }
            }
            _ => {}
        }
        true
    }

    /// What can be selected, in order.
    fn stops(&self, l: &List) -> Vec<PaneId> {
        if l.what != What::Panes {
            let mut all: Vec<PaneId> = self.view_lines(l, 0, BOTH, &self.brush()).iter().filter_map(|l| l.pane).collect();
            all.dedup();
            return all;
        }
        let mut all: Vec<PaneId> = self.rows(&l.filter).iter().map(|r| r.id).collect();
        if self.list.is_none() {
            let typed = !l.filter.is_empty();
            let named = (0..ENTRIES.len()).filter(|i| fits(*i, &l.filter)).map(entry_id);
            // Filtered it is one list, the entries first.
            let (head, foot): (Vec<_>, Vec<_>) = named.partition(|id| typed || entry(*id) < Some(TOP));
            all = head.into_iter().chain(all).chain(foot).collect();
        }
        all
    }

    /// C-j and C-k in the sidebar: to the first entry at the top, the pane in front,
    /// or the first at the bottom.
    fn zone_step(&mut self, down: bool) {
        let zone = match self.list_at().and_then(entry) {
            Some(i) if i < TOP => 0,
            Some(_) => 2,
            None => 1,
        };
        let to = match (zone, down) {
            (0, true) | (2, false) => self.front(),
            (1, false) => Some(entry_id(0)),
            (1, true) => Some(entry_id(TOP)),
            _ => None,
        };
        if let (Some(to), Some(l)) = (to, &mut self.side_keys) {
            l.at = to;
        }
    }

    /// What is selected, or the first there is if a filter has hidden it.
    pub(super) fn list_at(&self) -> Option<PaneId> {
        let l = self.list.as_ref().or(self.side_keys.as_ref())?;
        let all = self.stops(l);
        // The pane it was on is gone: the first pane, before any entry.
        let pane = || all.iter().find(|id| l.filter.is_empty() && entry(**id).is_none());
        all.iter().find(|id| **id == l.at).or_else(pane).or(all.first()).copied()
    }

    pub(super) fn list_step(&mut self, by: i32) {
        let Some(at) = self.list_at() else { return };
        let Some(l) = self.list.as_ref().or(self.side_keys.as_ref()) else { return };
        let all = self.stops(l);
        let i = all.iter().position(|id| *id == at).unwrap_or(0) as i32;
        let to = all[(i + by).clamp(0, all.len() as i32 - 1) as usize];
        if let Some(l) = self.keyed() {
            l.at = to;
        }
    }

    fn jump(&mut self, to: Option<PaneId>) {
        if let Some(i) = to.and_then(entry) {
            match input::named_key(ENTRIES[i].2) {
                Some(k) => self.binding(&Ev::Key(k)),
                None => self.toggle_popup('P', "project", "projects", LIST),
            }
        } else if let Some(id) = to {
            (self.list, self.side_keys) = (None, None);
            self.focus_pane(id);
        }
    }

    /// The mouse in the list's popup or in the sidebar; true if it was there.
    /// A click goes to the pane, or to the tab; the wheel moves.
    pub(super) fn list_mouse(&mut self, m: &MouseEv, click: bool, wheel: bool) -> bool {
        let popup = self.list_box();
        let Some(bx) = popup.or(self.side_box()).filter(|b| b.has(m.x, m.y)) else { return false };
        let up = m.b & 1 == 0;
        if wheel && m.b & 2 == 0 {
            if popup.is_some() {
                self.list_step(if up { -1 } else { 1 });
            } else {
                self.side.top = if up { self.side.top.saturating_sub(1) } else { self.side.top + 1 };
            }
        }
        if click {
            let r = layout::inner(bx, self.pad());
            let hit = match (popup, &self.list) {
                (Some(_), Some(l)) => {
                    let (r, _) = split(r, &l.what);
                    let sel = self.list_at().unwrap_or(0);
                    let lines = self.lines_of(l, sel, r.w, &self.brush());
                    let top = scroll(&lines, sel, room(r, &l.what), 0);
                    usize::try_from(m.y - r.y - 2 + top as i32).ok().and_then(|y| lines.get(y).cloned()).filter(|_| m.x < r.x + r.w && m.y >= r.y)
                }
                _ => self.side_zones(&self.rows(self.side_typed()), 0, r, &self.brush()).placed(r.h, self.side.top).into_iter().find(|(y, _)| *y == m.y - r.y).map(|(_, l)| l.clone()),
            };
            if self.list.as_ref().is_some_and(|l| l.what != What::Panes) {
                if let Some(id) = hit.and_then(|l| l.pane) {
                    self.view_click(id);
                }
                return true;
            }
            match hit.map(|l| (l.tab, l.pane)) {
                Some((_, Some(id))) => self.jump(Some(id)),
                Some((tab, None)) => {
                    let to = self.tabs.get(tab).map(|t| t.active);
                    self.jump(to);
                }
                None => {}
            }
        }
        true
    }

    // ---- drawing ----

    /// How cells are drawn that no one sees: only their number matters.
    fn brush(&self) -> Brush {
        Brush { ascii: false, shader: false, look: self.fx.look, spin: 0 }
    }

    fn lines_of(&self, l: &List, at: PaneId, w: i32, b: &Brush) -> Vec<Line> {
        if l.what == What::Panes { lines(&self.rows(&l.filter), at, w, b) } else { self.view_lines(l, at, w, b) }
    }

    fn side_typed(&self) -> &str {
        self.side_keys.as_ref().map_or("", |l| &l.filter)
    }

    fn side_zones(&self, rows: &[Row], at: PaneId, r: Rect, b: &Brush) -> Zones {
        let typed = self.side_typed();
        let (plain, lead) = (draw::fg(draw::NAME), draw::fg(b.look.theme()[0]));
        let line = |i: usize| {
            let (on, (sign, name, _)) = (entry_id(i) == at, ENTRIES[i]);
            let ink = if on { draw::fg(draw::BRIGHT) } else { plain };
            let right = if i == AUTOMATIONS { self.auto_counts(r.w, b) } else { Vec::new() };
            Line { pane: Some(entry_id(i)), text: vec![(format!(" {sign} "), if on { ink } else { lead }), (format!(" {name}"), ink)], right, wash: if on { 2 } else { 0 }, ..Default::default() }
        };
        let some = |from: usize, to: usize| (from..to).filter(|i| fits(*i, typed)).map(line).collect::<Vec<_>>();
        let (head, body, foot) = (some(0, TOP), lines(rows, at, r.w, b), some(TOP, ENTRIES.len()));
        let alone = |body| Zones { head: Vec::new(), body, foot: Vec::new() };
        match (typed.is_empty(), r.h < SHORT) {
            (true, false) => Zones { head, body, foot },
            (true, true) => alone([head, body, foot].concat()),
            _ => alone([head, foot, body].concat()),
        }
    }

    /// The sidebar's box and cells. They are made again only if something in
    /// them is new: every key that is echoed asks for them.
    pub(super) fn side_cells(&mut self, brush: &Brush) -> Option<(Rect, Grid, Option<fx::RowAt>)> {
        let bx = self.side_box()?;
        let r = layout::inner(bx, self.pad());
        let at = self.side_keys.as_ref().and_then(|_| self.list_at()).unwrap_or(0);
        let typed = self.side_keys.as_ref().map(|l| l.filter.clone());
        let rows = self.rows(self.side_typed());
        let late = self.auto_late();
        let shown = if at > 0 { at } else { self.front().unwrap_or(0) };
        let same = |s: &Side| s.from.as_ref().is_some_and(|f| f.0 == rows && (f.1, f.2, f.3, f.4) == (at, r, *brush, s.top)) && s.typed == typed && s.late == late;
        if !same(&self.side) {
            let zones = self.side_zones(&rows, at, r, brush);
            // What is selected, or in front, is in view when that changes, and
            // the wheel moves away from it.
            let (_, h) = zones.body(r.h);
            let top = if shown != self.side.shown { scroll(&zones.body, shown, h, self.side.top) } else { self.side.top };
            let top = top.min(zones.body.len().saturating_sub(h));
            let mut g = draw::grid(r.w as u16, r.h as u16);
            let seen = zones.placed(r.h, top);
            if let Some(t) = &typed {
                search_line(&mut g, t, "type to search", r.w, brush);
            }
            for (y, l) in &seen {
                l.draw(&mut g, *y, 0, r.w, brush);
            }
            let rules = [(&zones.head, zones.head.len() as i32 + 1), (&zones.foot, r.h - zones.foot.len() as i32 - 1)];
            for (_, y) in rules.into_iter().filter(|(l, _)| !l.is_empty()) {
                draw::put(&mut g, 1, y, &rule(r.w - 2, brush), rule_ink(brush), r.w - 1);
            }
            if seen.is_empty() {
                draw::put(&mut g, 3, 1, "nothing matches", draw::fg(draw::DIM), r.w);
            }
            let row = lit(seen.iter().copied(), shown).map(|(y, h)| fx::RowAt { y: r.y + y, h, w: r.w, popup: false, strong: at > 0 });
            // Equal rows stay the same rows, so that only new ones are sent on.
            for (new, had) in g.iter_mut().zip(&self.side.cells).filter(|(new, had)| new == had) {
                *new = had.clone();
            }
            self.side = Side { from: Some((rows, at, r, *brush, top)), late, typed, cells: g, top, shown, row };
        }
        Some((bx, self.side.cells.clone(), self.side.row))
    }

    /// The popup's cells, the column of the cursor in the filter if he types there,
    /// and the rows of what is selected.
    pub(super) fn list_cells(&self, r: Rect, brush: &Brush) -> (Grid, Option<i32>, Option<fx::RowAt>) {
        let mut g = draw::grid(r.w.max(0) as u16, r.h.max(0) as u16);
        let Some(l) = &self.list else { return (g, None, None) };
        let (left, right) = split(Rect { x: 0, y: 0, ..r }, &l.what);
        let (lead, dim) = (brush.look.theme()[0], draw::fg(draw::DIM));
        let view = l.what != What::Panes;
        let end = search_line(&mut g, &l.filter, if view && !l.typing { "/ to filter" } else { "type to filter" }, left.w, brush);
        let end = Some(end).filter(|_| !view || l.typing);
        let at = self.list_at();
        let all = self.lines_of(l, at.unwrap_or(0), left.w, brush);
        let h = room(left, &l.what);
        // The shader's lit row is at most 63 columns wide, so this one stands on cells.
        let cells = Brush { shader: brush.shader && l.what.beside(), ..*brush };
        if l.what == What::Settings && !l.typing && l.filter.is_empty() {
            self.view_head(&mut g, left);
        }
        let top = scroll(&all, at.unwrap_or(0), h, 0);
        let seen = &all[top.min(all.len())..(top + h).min(all.len())];
        for (y, line) in seen.iter().enumerate() {
            line.draw(&mut g, y as i32 + 2, 0, left.w, &cells);
        }
        let row = lit((2..).zip(seen), at.unwrap_or(0)).filter(|_| l.what.beside()).map(|(y, h)| fx::RowAt { y: r.y + y, h, w: left.w, popup: true, strong: true });
        if all.is_empty() {
            draw::put(&mut g, 3, 2, if view && l.filter.is_empty() { l.what.empty() } else { "nothing matches" }, dim, left.w);
        }
        if view {
            self.view_foot(&mut g, l, left, brush);
        }
        if right.w <= 0 || !view && at.is_none() {
            return (g, end, row);
        }
        for y in (0..r.h).filter(|_| !brush.shader) {
            draw::put(&mut g, right.x - 2, y, if brush.ascii { "|" } else { "│" }, draw::fg(mix((0, 0, 0), lead, 0.35)), r.w);
        }
        if view {
            self.view_beside(&mut g, l, at.unwrap_or(0), right, brush);
            return (g, end, row);
        }
        let Some(p) = at.and_then(|id| self.panes.get(&id)) else { return (g, end, row) };
        let fg = p.fg.clone().unwrap_or_default();
        let state = Self::shown(p, &fg);
        let x = draw::put(&mut g, right.x, 0, &fg.prog, Style { bold: true, ..draw::fg(draw::BRIGHT) }, r.w);
        let home = std::env::var("HOME").unwrap_or_default();
        let folder = fg.cwd.strip_prefix(&home).filter(|_| !home.is_empty()).map_or(fg.cwd.clone(), |f| format!("~{f}"));
        // Its end says more than its start.
        let (room, n) = ((r.w - x - 2).max(0) as usize, folder.chars().count());
        let folder = if n > room { format!("…{}", folder.chars().skip(n + 1 - room).collect::<String>()) } else { folder };
        draw::put(&mut g, x + 2, 0, &folder, dim, r.w);
        let mut y = 1;
        if state != "none" {
            let since = if state == "unknown" { String::new() } else { format!(" · {}", age(p.since)) };
            let (sign, st) = brush.sign(fg.agent.map_or("", |a| a.1), state, false);
            let x = draw::put(&mut g, right.x, y, &sign, st, r.w);
            draw::put(&mut g, x, y, &format!("{state}{since}"), brush.state(state), r.w);
            y += 1;
        }
        for line in wrap(&says(p, state), right.w, 8) {
            draw::put(&mut g, right.x, y, &line, draw::fg(draw::BRIGHT), r.w);
            y += 1;
        }
        // The end of its screen, as it looks.
        y += 1;
        let cells = p.drawn.as_ref().map(|d| d.cells.as_slice()).unwrap_or_default();
        let used = cells.iter().rposition(|row| row.iter().any(|c| c.ch != '\0')).map_or(0, |i| i + 1);
        let last = &cells[used.saturating_sub((r.h - y).max(0) as usize)..used];
        draw::blit(&mut g, last, Rect { x: right.x, y, w: right.w, h: (r.h - y).max(0) });
        (g, end, row)
    }
}

/// The line at the top that he types in; the column of the cursor.
fn search_line(g: &mut Grid, typed: &str, hint: &str, w: i32, b: &Brush) -> i32 {
    let x = draw::put(g, 1, 0, if b.ascii { "> " } else { "› " }, Style { bold: true, ..draw::fg(b.look.theme()[0]) }, w);
    if !typed.is_empty() {
        return draw::put(g, x, 0, typed, draw::fg(draw::BRIGHT), w);
    }
    draw::put(g, x, 0, hint, draw::fg(draw::GREY), w);
    x
}

/// The rows of `at` among those in view: the first and how many. In cells they
/// stand on a wash; the shader draws that, and lets it glide to the next.
fn lit<'a>(seen: impl Iterator<Item = (i32, &'a Line)>, at: PaneId) -> Option<(i32, i32)> {
    let mut of = seen.filter(|(_, l)| l.pane == Some(at));
    let (first, _) = of.next()?;
    Some((first, 1 + of.count() as i32))
}

/// Whether an entry has a name that begins as typed. Not anywhere in it, or a few
/// letters of a pane's name would find an entry before the pane.
fn fits(i: usize, typed: &str) -> bool {
    ENTRIES[i].1.to_lowercase().starts_with(&typed.trim().to_lowercase())
}

/// The popup's inside as the list and what is beside it, if there is room.
fn split(r: Rect, what: &What) -> (Rect, Rect) {
    let w = if r.w < BOTH || !what.beside() { r.w } else { (r.w * 42 / 100).min(52) };
    (Rect { w, ..r }, Rect { x: r.x + w + 3, w: (r.w - w - 3).max(0), ..r })
}

/// The rows for lines under the filter. A view has one for its keys at the end.
fn room(r: Rect, what: &What) -> usize {
    (r.h - if *what == What::Panes { 2 } else { 4 }).max(0) as usize
}

/// The first line to show of `lines` in `h` rows, so that the one of `at` is in
/// view with its tab's name; `top` if it is with that.
fn scroll(lines: &[Line], at: PaneId, h: usize, top: usize) -> usize {
    let of = |l: &Line| l.pane == Some(at);
    let (Some(a), Some(b)) = (lines.iter().position(of), lines.iter().rposition(of)) else { return top };
    let a = if a > 0 && lines[a - 1].pane.is_none() { a - 1 } else { a };
    top.max((b + 1).saturating_sub(h)).min(a)
}

/// The rows as lines of `w` columns, one under another moved in: a tab's name, and under it for each pane the
/// logo that says its state, its name, folder if that is not the tab's name, and time, then its words,
/// up to 3 lines of them if it waits.
fn lines(list: &[Row], at: PaneId, w: i32, b: &Brush) -> Vec<Line> {
    let (lead, plain) = (b.look.theme()[0], |c| draw::fg(c));
    let mut out: Vec<Line> = Vec::new();
    let mut tab = usize::MAX;
    for r in list {
        if r.depth == 0 && r.tab != tab {
            if !out.is_empty() {
                out.push(Line { tab, ..Default::default() });
            }
            tab = r.tab;
            let front = list.iter().any(|q| q.tab == tab && q.front);
            let c = if front { look::bright(lead) } else { draw::DIM };
            out.push(Line { tab, pane: None, text: vec![(format!(" {} {}", tab + 1, r.tab_name), Style { bold: true, ..plain(c) })], ..Default::default() });
        }
        let wash = if r.id == at { 2 } else { r.front as u8 };
        let sign = if r.state == "none" { ("  ".into(), Style::default()) } else { b.sign(&r.agent, &r.state, false) };
        let name = plain(if r.front || r.waits || r.id == at { draw::BRIGHT } else { draw::DIM });
        let folder = if r.folder == r.tab_name { String::new() } else { format!("{}{}", if b.ascii { " - " } else { " · " }, r.folder) };
        let folder = if r.temporary { format!("{}temporary{folder}", if b.ascii { " - " } else { " · " }) } else { folder };
        // Under the pane that opened it, not under its own tab's name.
        let folder = if r.tab != tab { format!("{}tab {}{folder}", if b.ascii { " - " } else { " · " }, r.tab + 1) } else { folder };
        let step = "  ".repeat(r.depth.min(DEEP));
        let icon = Some(rows::icon(&r.agent, b.ascii)).filter(|i| !i.is_empty() && !b.logos()).map(|i| format!("{i} ")).unwrap_or_default();
        let state = b.state(&r.state);
        out.push(Line {
            tab,
            pane: Some(r.id),
            text: vec![(format!("  {step}"), state), sign, (icon, plain(lead)), (r.name.clone(), name), (folder, plain(draw::DIM))],
            right: vec![(r.age.clone(), if r.waits { state } else { plain(draw::GREY) })],
            wash,
        });
        let words = plain(if r.waits { draw::BRIGHT } else { draw::DIM });
        for l in wrap(&r.says, w - 5 - step.len() as i32, if r.waits { 3 } else { 1 }) {
            out.push(Line { tab, pane: Some(r.id), text: vec![(format!("    {step}{l}"), words)], right: Vec::new(), wash });
        }
    }
    out
}

/// `s` in lines of at most `w` columns, broken between words, the last one cut
/// if there are more than `max`.
pub(super) fn wrap(s: &str, w: i32, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if s.is_empty() || w < 4 {
        return out;
    }
    let mut words = s.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let full = out.len() == max;
        match out.last_mut() {
            Some(l) if columns(l) + 1 + columns(word) <= w => *l += &format!(" {word}"),
            _ if full => {
                let rest = [out.pop().unwrap_or_default(), word.into()].into_iter().chain(words.by_ref().map(String::from)).collect::<Vec<_>>().join(" ");
                out.push(draw::cut(&rest, w, false));
            }
            _ => out.push(word.into()),
        }
    }
    out.iter().map(|l| draw::cut(l, w, false)).collect()
}

impl Line {
    fn draw(&self, g: &mut Grid, y: i32, x: i32, w: i32, b: &Brush) {
        let lead = b.look.theme()[0];
        let right: i32 = self.right.iter().map(|r| columns(&r.0)).sum();
        let end = x + w - if right == 0 { 1 } else { right + 2 };
        let mut at = x;
        for (t, st) in &self.text {
            at = draw::put(g, at, y, &draw::cut(t, end - at, b.ascii), *st, end);
        }
        let mut at = x + w - 1 - right;
        for (t, st) in &self.right {
            at = draw::put(g, at, y, t, *st, x + w - 1);
        }
        if b.shader {
            return;
        }
        if self.wash > 0 {
            draw::wash(g, x, x + w, y, mix((0, 0, 0), lead, if self.wash == 2 { 0.34 } else { 0.14 }));
        }
        if self.wash == 2 {
            draw::put(g, x, y, if b.ascii { "|" } else { "▌" }, Style { bg_color: draw::rgb(mix((0, 0, 0), lead, 0.34)), ..draw::fg(look::bright(lead)) }, x + 1);
        }
    }
}
