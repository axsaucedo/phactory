// What the owner types and points at: the prefix and root bindings, copy
// mode's keys, the mouse, and passing the rest to the focused program.
// Not here: decoding bytes into keys (input.rs) and what a binding then does
// to panes and tabs (core.rs).
use super::Core;
use super::popup::{Kind, LIST};
use super::views::What;
use crate::copy::{Copy, Outcome};
use crate::input::{self, Ev, KeyEv};
use crate::layout::{self, Dir, PaneId};
use crate::look;
use crate::vt::{self, Key, Mode, Mods};
use std::time::{Duration, Instant};

/// Cells a resize key moves a divider, and how long it repeats.
const RESIZE_STEP: i32 = 5;
const REPEAT_TIME: Duration = Duration::from_millis(600);
/// Two clicks closer than this, on the same cell, are a double click.
const CLICK_TIME: Duration = Duration::from_millis(400);
/// How long a selection is still shown after it was copied.
const FLASH: Duration = Duration::from_millis(look::COPY as u64);

/// What a held left button is doing.
#[derive(Clone, Copy)]
pub(super) enum Drag {
    /// Selecting in a pane from (column, screen row); `on` once it moved.
    /// `live`: the pane was live at the press and nobody scrolled it since,
    /// so it is live again at the release.
    Select { pane: PaneId, x: u16, y: u32, on: bool, live: bool },
    /// Moving the divider whose second box starts at `at`, crossing `cross`.
    Border { dir: Dir, at: i32, cross: i32, grab: i32 },
    /// Moving the sidebar's edge, held this many cells right of it.
    Side { grab: i32 },
    /// alt+click on what is a link or a path at (column, row): it opens at the release.
    Link { pane: PaneId, x: i32, y: i32 },
}

impl Core {
    // ---- input from the client's terminal ----

    /// Whether any of it was for us. What only went to a program changes
    /// neither the screen nor the layout until the program answers.
    pub(super) fn input_events(&mut self, evs: Vec<Ev>) -> bool {
        let mut passed = 0;
        let all = evs.len();
        // "Attach to one pane" sends everything to that pane; only C-a d
        // and C-a C-a are bound there.
        let only = self.from.and_then(|id| self.ui.iter().find(|c| c.sub.id == id)).and_then(|c| c.pane);
        for e in evs {
            self.come_back(); // the last one may have closed what floated
            if only.is_none() && matches!(e, Ev::Key(_) | Ev::Paste(_)) && self.popup.as_ref().is_some_and(|p| p.kind == Kind::Note) {
                self.close_popup();
                if !matches!(&e, Ev::Key(k) if k.is('a', Mods::CTRL)) {
                    continue; // C-a goes on to what it begins
                }
            }
            if only.is_none() && self.rename.is_some() && matches!(e, Ev::Key(_) | Ev::Paste(_)) {
                self.rename_key(&e);
                continue;
            }
            if self.prefix {
                self.prefix = false;
                if only.is_some() {
                    match &e {
                        Ev::Key(k) if k.is('d', Mods::empty()) => self.detach_from(),
                        Ev::Key(k) if k.is('a', Mods::CTRL) => self.type_key(only, k),
                        _ => self.unhandled += 1,
                    }
                } else {
                    self.binding(&e);
                }
                continue;
            }
            if let Ev::Key(k) = &e {
                if k.is('a', Mods::CTRL) {
                    self.prefix = true;
                    self.repeat = None;
                    continue;
                }
                // In the sidebar j and k move again at once: only its width repeats.
                if only.is_none() && self.side_keys.is_some() && matches!(resize_dir(k), Some(b'L' | b'R')) && self.repeated(k) {
                    continue;
                }
                if only.is_none() && self.keyed().is_some() && self.list_key(&e) {
                    continue;
                }
                // Only while it is in the popup and has a folder to move: else it is
                // the program's.
                if only.is_none() && k.is('o', Mods::CTRL) && self.popup.as_ref().is_some_and(|p| p.kind == Kind::Quick && self.panes.get(&p.id).is_some_and(|p| p.temp.is_some())) {
                    self.move_folder();
                    continue;
                }
                if only.is_none() && (self.repeated(k) || self.root_binding(k)) {
                    continue;
                }
            }
            self.repeat = None;
            if matches!(e, Ev::Paste(_)) && only.is_none() && self.keyed().is_some() {
                self.list_key(&e);
                continue;
            }
            if let Ev::Mouse(m) = e {
                if only.is_none() {
                    self.mouse(m);
                }
                continue;
            }
            if let Ev::Focus(on) = e {
                self.term_focus = on;
                if !on {
                    self.came_to = None;
                } else {
                    self.check_power();
                    self.mark_seen();
                }
                // The pane under a popup too: it is in front when that closes.
                let under = self.front().filter(|f| only.is_none() && self.focus() != Some(*f));
                for p in only.or(self.focus()).into_iter().chain(under).filter_map(|id| self.panes.get(&id)) {
                    if p.term.mode(Mode::FOCUS_EVENTS).unwrap_or(false) {
                        p.input.send(if on { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() });
                    }
                }
                continue;
            }
            let over = only.is_none() && self.popup.is_some();
            let escape = over && matches!(&e, Ev::Key(k) if k.key == Key::Escape && k.mods.is_empty()) && self.escape_closes();
            let Some(p) = only.or(self.focus()).and_then(|id| self.panes.get_mut(&id)) else {
                self.unhandled += 1;
                continue;
            };
            if p.copy.is_some() {
                // Copy mode takes every key; nothing reaches the program.
                if let Ev::Key(k) = &e {
                    let mut top = p.top() as i64;
                    let was = top;
                    let Some(c) = p.copy.as_mut() else { continue };
                    match c.key(&p.term, k, &mut top, p.rows as u32) {
                        Outcome::Stay => {
                            if top != was {
                                p.show(Some(top));
                            }
                            p.follow_copy();
                        }
                        Outcome::Leave => p.copy = None,
                        Outcome::Copied(text) => {
                            // As the mouse's: it stays for a moment, if the
                            // live screen has it.
                            let text = p.copy.as_ref().map_or(String::new(), |c| p.copied(c, text));
                            p.sel = p.copy.take().map(Copy::picked);
                            self.leave = Some((p.id, Instant::now() + FLASH));
                            self.clip = Some(text.clone().into_bytes());
                            self.buffer = text;
                        }
                    }
                    if p.copy.is_none() {
                        p.show(None);
                    }
                }
                continue;
            }
            // Scrolled back: Escape only goes back to live. Anything else
            // typed goes to the program too, as in a terminal.
            let held = p.hold.is_some();
            if held && matches!(e, Ev::Key(_) | Ev::Paste(_)) {
                let back = only.is_none() && p.back().is_some() && matches!(&e, Ev::Key(k) if k.key == Key::Escape && k.mods.is_empty());
                p.show(None);
                if back {
                    continue;
                }
            }
            if escape {
                self.close_top();
                continue;
            }
            if !p.exit.is_empty() {
                continue; // an ended pane takes no input
            }
            // ADR-003: typing from the owner's own client may go anywhere.
            self.fx.typed();
            self.notify.seen(p.id);
            p.quit = false;
            // fzf in a popup of ph's own knows ctrl+i only as Tab, and would type
            // what a terminal that tells them apart sends.
            let fzf = over && p.term.kitty_flags().unwrap_or(0) == 0 && self.popup.as_ref().is_some_and(|p| matches!(p.kind, Kind::Own(_)));
            match e {
                Ev::Key(k) if fzf && k.is('i', Mods::CTRL) => p.input.send(b"\t".to_vec()),
                Ev::Key(k) => {
                    if k.key == Key::Enter && k.mods.is_empty() {
                        self.notify.asked(p.id);
                    }
                    p.input.send(input::encode_for(&p.term, &k));
                }
                Ev::Paste(text) => {
                    let bracketed = p.term.mode(Mode::BRACKETED_PASTE).unwrap_or(false);
                    p.input.send(paste(&text, bracketed));
                }
                _ => self.unhandled += 1,
            }
            passed += !held as usize;
        }
        self.come_back();
        passed < all
    }

    /// Typing a tab's new name takes every key, as a search does. The name it
    /// has is only shown at first: typing starts a new one, Tab takes it to
    /// edit, and Enter keeps it. C-u is an empty name, the folder's.
    fn rename_key(&mut self, e: &Ev) {
        let Some((id, mut name)) = self.rename.take() else { return };
        let Some(ti) = self.tab_of(id) else { return }; // closed meanwhile
        match e {
            Ev::Key(k) if k.key == Key::Enter => {
                if let Some(name) = name {
                    self.rename_tab(ti, &name);
                }
                return;
            }
            Ev::Key(k) if k.key == Key::Escape => return,
            Ev::Key(k) if k.key == Key::Tab => {
                name.get_or_insert(self.name_now(id));
            }
            Ev::Key(k) => {
                let mut typed = name.clone().unwrap_or_default();
                input::edit_line(&mut typed, k);
                if name.is_some() || !typed.is_empty() || k.is('u', Mods::CTRL) {
                    name = Some(typed);
                }
            }
            Ev::Paste(b) => name.get_or_insert_default().extend(String::from_utf8_lossy(b).chars().filter(|c| !c.is_control())),
            _ => {}
        }
        self.rename = Some((id, name));
    }

    /// The name the tab of this pane has.
    pub(super) fn name_now(&self, id: PaneId) -> String {
        self.tab_of(id).map(|ti| self.tabs[ti].name.clone()).unwrap_or_default()
    }

    /// C-a K, and C-o in the popup: pick the folder that a temporary session
    /// moves to.
    fn move_folder(&mut self) {
        let about = self.running().or(self.front());
        if about.and_then(|id| self.panes.get(&id)).is_some_and(|p| p.temp.is_some()) {
            self.toggle_popup('K', "move-to", "move to a folder", self.quick_shape());
        } else {
            self.say("cannot move it", "only a temporary session has a folder of its own to move".into());
        }
    }

    /// A key as the program in `pane` (or the focused one) expects it.
    fn type_key(&mut self, pane: Option<PaneId>, k: &KeyEv) {
        if let Some(p) = pane.or(self.focus()).and_then(|id| self.panes.get(&id)).filter(|p| p.exit.is_empty()) {
            p.input.send(input::encode_for(&p.term, k));
        }
    }

    fn detach_from(&mut self) {
        if let Some(id) = self.from {
            self.client_gone(id);
        }
    }

    fn log_key(&mut self, prefix: &str, k: &KeyEv) {
        let key = if k.text.is_empty() && k.cp != '\0' { k.cp.to_string() } else if k.text.is_empty() { format!("{:?}", k.key) } else { k.text.clone() };
        let e = serde_json::json!({"op": "key", "prefix": prefix, "key": key, "mods": format!("{:?}", k.mods), "from": format!("client {}", self.from.unwrap_or(0))});
        self.log(e);
    }

    fn root_binding(&mut self, k: &KeyEv) -> bool {
        let bound = self.root_binding_do(k);
        if bound {
            self.log_key("", k);
        }
        bound
    }

    /// Keys bound without the prefix: C-h/j/k/l move between panes, M-1..9
    /// pick a tab, C-PageUp/C-PageDown the previous and next tab.
    fn root_binding_do(&mut self, k: &KeyEv) -> bool {
        let dir = match k.cp {
            'h' => Some(b'L'),
            'j' => Some(b'D'),
            'k' => Some(b'U'),
            'l' => Some(b'R'),
            '\\' => Some(b'P'),
            _ => None,
        };
        if k.mods == Mods::CTRL
            && let Some(d) = dir
            && self.popup.is_none() // nothing is beside it: its program gets them
            && let Some(f) = self.focus()
        {
            // Vim or Neovim anywhere in the focused pane's foreground job
            // gets the key itself, as with vim-tmux-navigator; it moves
            // between its own splits and calls `ph move` at its edge.
            if self.panes.get(&f).is_some_and(|p| self.fg_job(p).iter().any(|(_, n)| is_vim(n))) {
                return false;
            }
            if self.move_to_side(f, d) {
                return true;
            }
            let to = if d == b'P' { self.last.filter(|l| *l != f && self.tab_of(*l) == Some(self.cur)) } else { self.neighbour(f, d) };
            if let Some(id) = to {
                self.focus_pane(id);
            }
            return true;
        }
        if k.mods == Mods::ALT && ('1'..='9').contains(&k.cp) {
            self.close_popup();
            self.switch_tab(k.cp as i64 - '0' as i64, 0);
            return true;
        }
        if k.mods == Mods::CTRL && (k.key == Key::PageUp || k.key == Key::PageDown) {
            self.close_popup();
            self.switch_tab(0, if k.key == Key::PageUp { -1 } else { 1 });
            return true;
        }
        false
    }

    /// A key of ph's by its name ("C-a s", "C-l"), as if he had pressed it on
    /// what was in front before the palette he picked it in.
    pub(super) fn press(&mut self, spec: &str) -> bool {
        let keys: Option<Vec<KeyEv>> = spec.split(' ').map(input::named_key).collect();
        let Some(keys) = keys else { return false };
        if self.popup.as_ref().is_some_and(|p| matches!(p.kind, Kind::Own('f' | '?'))) {
            self.close_top();
        }
        // The window he typed in last, or one he has not typed in yet.
        self.from = self.ui.iter().max_by_key(|c| (Some(c.sub.id) == self.typist, c.used)).map(|c| c.sub.id);
        let was = self.unhandled;
        let known = match &keys[..] {
            [a, k] if a.is('a', Mods::CTRL) => {
                self.binding(&Ev::Key(k.clone()));
                self.unhandled == was
            }
            [k] => self.root_binding(k),
            _ => false,
        };
        self.from = None;
        known
    }

    /// After C-a and a resize key, more resize keys within a moment resize
    /// again without the prefix, as tmux's `bind -r`.
    fn repeated(&mut self, k: &KeyEv) -> bool {
        if self.repeat.is_some_and(|t| Instant::now() < t) && resize_dir(k).is_some() {
            self.binding(&Ev::Key(k.clone()));
            return true;
        }
        false
    }

    /// The folder the focused pane's program is in now (not where it started).
    fn here(&self) -> String {
        self.focus().and_then(|id| self.panes.get(&id)).map(|p| self.fg_info(p).cwd).unwrap_or_default()
    }

    fn resize_side(&mut self, d: u8) {
        let now = self.side_width();
        match d {
            b'L' if now > 0 => self.set_side_width(now - RESIZE_STEP),
            b'R' if now > 0 => self.set_side_width(now + RESIZE_STEP),
            _ => {}
        }
    }

    pub(super) fn binding(&mut self, e: &Ev) {
        let Ev::Key(k) = e else {
            self.unhandled += 1;
            return;
        };
        self.log_key("C-a", k);
        self.back = None; // a key goes where it says
        let none = Mods::empty();
        let k: &KeyEv = k;
        // A quick prompt's agent in the popup goes where a new pane would.
        if self.running().is_some() {
            match k.text.as_str() {
                "s" => return self.take_out(Some(Dir::H)),
                "i" => return self.take_out(Some(Dir::V)),
                "c" | "!" => return self.take_out(None),
                _ => {}
            }
        }
        // Keys that go somewhere else than the popup, which is most of them,
        // close it and act as if it had not been there.
        if ["s", "i", "c", ",", "z", "!", "{", "}", "N", "n", "p"].contains(&k.text.as_str()) || (k.mods == none && ('1'..='9').contains(&k.cp)) {
            self.close_popup();
        }
        // In the sidebar the resize keys are about its width, the one size it has.
        if self.side_keys.is_some() && self.list.is_none() && let Some(d) = resize_dir(k) {
            self.resize_side(d);
            self.repeat = Some(Instant::now() + REPEAT_TIME);
            return;
        }
        // The overview has no use for the others that are about a pane.
        if self.keyed().is_some() && !["w", "g", "d", "f", "?", " ", "a", "S", "P"].contains(&k.text.as_str()) {
            self.close_popup();
            return;
        }
        let f = self.focus();
        if let Some(d) = resize_dir(k) {
            if let Some(id) = f
                && let Some(ti) = self.tab_of(id)
            {
                let (want, sign) = match d {
                    b'L' => (Dir::H, -1),
                    b'R' => (Dir::H, 1),
                    b'U' => (Dir::V, -1),
                    _ => (Dir::V, 1),
                };
                let boxes = self.tab_boxes(ti);
                if !self.tabs[ti].root.resize(id, want, RESIZE_STEP * sign, &boxes) {
                    self.resize_side(d); // no pane beside it: its one edge that can move
                }
                self.relayout();
            }
            self.repeat = Some(Instant::now() + REPEAT_TIME);
        } else if k.is('s', none) || k.is('i', none) || k.is('c', none) {
            let (at, dir) = match k.cp {
                's' => (f, Dir::H),
                'i' => (f, Dir::V),
                _ => (None, Dir::H),
            };
            let here = self.here();
            if (k.cp != 'c' && at.is_none()) || self.open(at, dir, "", Vec::new(), &here, &[]).is_err() {
                self.unhandled += 1;
            }
        } else if k.is('x', none) && f.is_some() {
            self.discard(f.unwrap_or_default());
        } else if k.text == "K" {
            self.move_folder();
        } else if k.is('d', none) {
            self.detach_from();
        } else if (k.is('[', none) || (k.key == Key::PageUp && k.mods == none)) && f.is_some() {
            // C-a [ enters copy mode where the view is; C-a PageUp also goes
            // a page up, as tmux's default `copy-mode -u`.
            if let Some(p) = f.and_then(|id| self.panes.get_mut(&id))
                && p.copy.is_none()
            {
                let top = p.top();
                p.copy = Some(Copy::enter(&p.term, top, p.hold.is_some()));
                p.show(Some(top as i64));
                let mut top = top as i64;
                if k.key == Key::PageUp
                    && let Some(c) = p.copy.as_mut()
                {
                    c.key(&p.term, k, &mut top, p.rows as u32);
                    p.show(Some(top));
                }
            }
        } else if k.is(',', none) && f.is_some() {
            self.rename = f.map(|id| (id, None));
        } else if k.is('z', none) && f.is_some() {
            // C-a z: the focused pane floats over the tab, and again back.
            if let Some(t) = self.tabs.get_mut(self.cur) {
                t.zoom = if t.zoom.is_some() { None } else { Some(t.active) };
            }
            self.relayout();
        } else if k.text == "!" && f.is_some() {
            if self.move_pane(f.unwrap_or_default(), 0, Dir::H).is_err() {
                self.unhandled += 1;
            }
        } else if (k.text == "{" || k.text == "}") && f.is_some() {
            // With one pane in the tab there is nothing to change places with: the key
            // is known and does nothing, where the command says why.
            let _ = self.swap_pane(f.unwrap_or_default(), k.text == "{");
        } else if k.is('f', none) {
            self.toggle_popup('f', "finder", "find", LIST);
        } else if k.text == "?" {
            self.toggle_popup('?', "keys", "keys", LIST);
        } else if k.is(' ', none) {
            if self.running().is_some() {
                self.close_popup();
            } else {
                self.toggle_popup(' ', "quick", "quick prompt", self.quick_shape());
            }
        } else if k.is('w', none) {
            self.toggle_list();
        } else if k.is('a', none) {
            self.toggle_view(What::Autos, "");
        } else if k.text == "S" {
            self.toggle_view(What::Settings, "");
        } else if k.text == "P" {
            self.toggle_popup('P', "project", "projects", LIST);
        } else if k.is('g', none) {
            self.toggle_side();
        } else if k.text == "N" {
            self.next_needy();
        } else if k.is('n', none) {
            self.switch_tab(0, 1);
        } else if k.is('p', none) {
            self.switch_tab(0, -1);
        } else if k.is('a', Mods::CTRL) {
            self.type_key(None, k); // C-a C-a: a literal C-a for the program
        } else if k.mods == none && ('1'..='9').contains(&k.cp) {
            self.switch_tab(k.cp as i64 - '0' as i64, 0);
        } else {
            self.unhandled += 1;
        }
    }

    /// A click focuses the pane (or picks the tab) under the pointer; the
    /// wheel goes to the pane under the pointer, not the focused one. A pane
    /// gets mouse events only if its program asked for them.
    fn mouse(&mut self, m: input::MouseEv) {
        let (wheel, motion) = (m.b & 64 != 0, m.b & 32 != 0);
        let click = m.press && !wheel && !motion;
        let left = m.b & 3 == 0 && !wheel;
        if click {
            self.end_flash();
        }
        // A drag that started on a divider or in a pane follows the
        // pointer wherever it goes until the button comes up.
        if let Some(d) = self.drag {
            if motion && left {
                self.drag_to(d, m);
                return;
            }
            if !m.press {
                self.drag = None;
                self.drag_end(d);
                return;
            }
        }
        // The sidebar's edge is its line and that of the pane beside it, as between
        // two panes, but not under something that floats there.
        let edge = self.area().x;
        if click && left && edge > 0 && self.popup.is_none() && self.list.is_none() && self.area().y <= m.y && m.y < self.area().y + self.area().h && (m.x == edge - 1 || (m.x == edge && self.zoomed().is_none())) {
            self.drag = Some(Drag::Side { grab: m.x - edge });
            return;
        }
        // A click outside the popup closes it, and one on a tab goes there
        // too. Nothing else that is done outside of it does anything.
        if self.list_mouse(&m, click, wheel) {
            return;
        }
        let listed = self.list.is_some();
        if click {
            self.side_keys = None; // to a pane or a tab
        }
        if listed {
            if !click {
                return;
            }
            self.back = None;
            self.close_popup();
        }
        let area = self.area();
        let over = self.popup_box().or(self.zoomed());
        let mut closed = listed;
        if over.is_some_and(|(_, b)| !b.has(m.x, m.y)) {
            if !click {
                return;
            }
            if self.popup.is_some() {
                self.back = None;
                self.close_top();
                closed = true;
            } else if area.has(m.x, m.y) {
                // Beside a zoomed pane: it goes back to its place.
                self.tabs[self.cur].zoom = None;
                self.relayout();
                return;
            }
        }
        if m.y < area.y {
            if click && let Some(i) = self.tab_spans.iter().position(|(a, b)| m.x >= *a && m.x < *b) {
                self.switch_tab(i as i64 + 1, 0);
                self.pressed = Some(crate::fx::Press::Tab(i));
            }
            return;
        }
        if self.tabs.get(self.cur).is_none() || closed {
            return;
        }
        let Some((id, bx)) = over.or_else(|| self.boxes(self.cur).into_iter().find(|(_, b)| b.has(m.x, m.y))) else { return };
        // A press on a border between two panes grabs the divider, as tmux
        // does with the mouse on, whatever the program asked for.
        if click && left && over.is_none() {
            let edge = if m.x == bx.x && bx.x > area.x {
                Some((Dir::H, m.x, m.y))
            } else if m.x == bx.x + bx.w - 1 && m.x + 1 < area.x + area.w {
                Some((Dir::H, m.x + 1, m.y))
            } else if m.y == bx.y && bx.y > area.y {
                Some((Dir::V, m.y, m.x))
            } else if m.y == bx.y + bx.h - 1 && m.y + 1 < area.y + area.h {
                Some((Dir::V, m.y + 1, m.x))
            } else {
                None
            };
            if let Some((dir, at, cross)) = edge {
                let grab = if dir == Dir::H { m.x } else { m.y };
                self.drag = Some(Drag::Border { dir, at, cross, grab });
                return;
            }
        }
        if click && Some(id) != self.focus() {
            self.focus_pane(id);
        }
        let r = layout::inner(bx, self.pad());
        if r.w < 1 || r.h < 1 {
            return; // squeezed to nothing by a small window: no cell to point at
        }
        // alt+click, whatever the program asked for. On anything else it is the program's.
        if click && left && m.b & 8 != 0 && self.link_at(id, m.x - r.x, m.y - r.y).is_some() {
            self.drag = Some(Drag::Link { pane: id, x: m.x - r.x, y: m.y - r.y });
            return;
        }
        // A left press in a pane whose program did not ask for the mouse:
        // one starts a selection if it drags, two select a word and three a
        // row, copied at once, as tmux's.
        let tracking = self.panes.get(&id).is_some_and(|p| p.term.mouse_tracking().unwrap_or(false));
        if click && left && !tracking && m.x >= r.x && m.y >= r.y && m.x < r.x + r.w && m.y < r.y + r.h {
            let now = Instant::now();
            let again = self.clicks.0.is_some_and(|t| now.duration_since(t) < CLICK_TIME) && (self.clicks.1, self.clicks.2) == (m.x, m.y);
            let n = if again { (self.clicks.3 % 3) + 1 } else { 1 };
            self.clicks = (Some(now), m.x, m.y, n);
            let Some(p) = self.panes.get_mut(&id) else { return };
            let (x, y) = ((m.x - r.x) as u16, p.top() + (m.y - r.y) as u32);
            if n == 1 {
                self.drag = Some(Drag::Select { pane: id, x, y, on: false, live: p.hold.is_none() });
                return;
            }
            let mut c = Copy::mouse(&p.term, p.top(), x, y);
            c.select_word(x, y, n == 3, &p.term);
            p.sel = Some(c);
            self.copy_selection(id);
            return;
        }
        let Some(p) = self.panes.get_mut(&id) else { return };
        // A swipe that is not quite straight mixes sideways reports (66, 67)
        // in. Only a program that asked for the mouse has a use for them.
        let asked = p.term.mouse_tracking().unwrap_or(false);
        if wheel && !asked && m.b & 2 != 0 {
            return;
        }
        // The wheel over a program that did not ask for the mouse scrolls
        // the pane's history, a row a report: Ghostty has already turned the
        // fingers' movement (or a notch) into rows, one report for each.
        if wheel && !asked && !p.term.alt_screen().unwrap_or(false) {
            let d = if m.b & 1 == 0 { -1 } else { 1 };
            let top = p.top() as i64 + d;
            p.show(Some(top));
            let top = p.top();
            if let Some(c) = p.copy.as_mut() {
                c.clamp_rows(top, top + p.rows as u32 - 1, &p.term);
            }
            if let Some(Drag::Select { live, .. }) = &mut self.drag {
                *live = false;
            }
            return;
        }
        let Some(p) = self.panes.get(&id).filter(|p| p.exit.is_empty()) else { return };
        let t = &p.term;
        if t.mouse_tracking().unwrap_or(false) {
            let any = t.mode(Mode::MOUSE_ANY).unwrap_or(false);
            if motion && !(any || t.mode(Mode::MOUSE_BUTTON).unwrap_or(false)) {
                return;
            }
            let (x, y) = ((m.x - r.x).clamp(0, r.w - 1), (m.y - r.y).clamp(0, r.h - 1));
            let cell = (self.facts.cell_w as i32, self.facts.cell_h as i32);
            if cell.0 > 0 && cell.1 > 0 && t.mode(Mode::MOUSE_PIXELS).unwrap_or(false) {
                // The middle of the cell, where the terminal says no more.
                let px = m.px.unwrap_or((m.x * cell.0 + cell.0 / 2, m.y * cell.1 + cell.1 / 2));
                let at = |v: i32, from: i32, n: i32, c: i32| (v - from * c).clamp(0, n * c - 1);
                let (x, y) = (at(px.0, r.x, r.w, cell.0), at(px.1, r.y, r.h, cell.1));
                p.input.send(format!("\x1b[<{};{x};{y}{}", m.b, if m.press { 'M' } else { 'm' }).into_bytes());
                return;
            }
            p.input.send(mouse_bytes(t.mode(Mode::MOUSE_SGR).unwrap_or(false), m.b, x, y, m.press));
        } else if wheel && t.alt_screen().unwrap_or(false) && t.mode(Mode::ALT_SCROLL).unwrap_or(false) {
            let key = if m.b & 1 == 0 { Key::ArrowUp } else { Key::ArrowDown };
            let k = input::KeyEv { key, mods: Mods::empty(), text: String::new(), cp: '\0' };
            p.input.send(input::encode_for(t, &k));
        }
    }

    /// The pointer moved with the button held.
    fn drag_to(&mut self, d: Drag, m: input::MouseEv) {
        match d {
            Drag::Side { grab } => self.set_side_width(m.x - grab),
            Drag::Link { .. } => self.drag = None, // he thought better of it
            Drag::Border { dir, at, cross, grab } => {
                let area = self.area();
                let Some(t) = self.tabs.get_mut(self.cur) else { return };
                let to = at + if dir == Dir::H { m.x } else { m.y } - grab;
                if let Some(now) = t.root.drag(area, dir, at, cross, to) {
                    self.drag = Some(Drag::Border { dir, at: now, cross, grab: grab + now - at });
                    self.relayout();
                }
            }
            Drag::Select { pane, x, y, on, mut live } => {
                let over = self.popup_box().filter(|o| o.0 == pane).map(|o| o.1);
                let Some(r) = over.or_else(|| self.tabs.get(self.cur).and_then(|_| self.boxes(self.cur).get(&pane).copied())).map(|b| layout::inner(b, self.pad())).filter(|r| r.w > 0 && r.h > 0) else { return };
                let Some(p) = self.panes.get_mut(&pane) else { return };
                if !on {
                    // The first move starts the selection at the press. The
                    // view is held while the button is down, so output does
                    // not move the text under the pointer.
                    let top = p.top();
                    p.sel = Some(Copy::mouse(&p.term, top, x, y));
                    p.show(Some(top as i64));
                    self.clicks.0 = None; // a press after a drag is a new first click
                }
                // Past the top or bottom edge the view scrolls a row a move.
                let top = p.top() as i64;
                let dy = if m.y < r.y { -1 } else if m.y >= r.y + r.h { 1 } else { 0 };
                if dy != 0 {
                    p.show(Some(top + dy));
                    live = false;
                }
                self.drag = Some(Drag::Select { pane, x, y, on: true, live });
                let top = p.top();
                let row = top + (m.y - r.y).clamp(0, r.h - 1) as u32;
                let col = (m.x - r.x).clamp(0, r.w - 1) as u16;
                if let Some(c) = p.sel.as_mut() {
                    c.move_to(col, row, &p.term);
                }
            }
        }
    }

    /// The button came up: the selection is copied. A pane that was live is
    /// live again; one that was scrolled back stays where it is.
    fn drag_end(&mut self, d: Drag) {
        if let Drag::Link { pane, x, y } = d {
            return self.open_link(pane, x, y);
        }
        let Drag::Select { pane, on: true, live, .. } = d else { return };
        self.copy_selection(pane);
        if let Some(p) = self.panes.get_mut(&pane).filter(|_| live) {
            p.show(None);
        }
    }

    /// The link of a cell of a pane, or the word there if it looks like a path or an
    /// address: that is in the cells that are drawn anyway.
    fn link_at(&self, id: PaneId, x: i32, y: i32) -> Option<String> {
        let row = self.panes.get(&id)?.drawn.as_ref()?.cells.get(usize::try_from(y).ok()?)?;
        let x = usize::try_from(x).ok()?;
        if let Some(l) = &row.get(x)?.link {
            return Some(l.split_once(';')?.1.into());
        }
        let part = |c: &crate::draw::Cell| !c.text().is_empty() && !"\"'`()[]{}<>|,;".contains(c.ch);
        let from = row[..=x].iter().rposition(|c| !part(c)).map_or(0, |i| i + 1);
        let word: String = row.get(from..)?.iter().take_while(|c| part(c)).map(|c| c.text()).collect();
        let word = word.trim_end_matches(['.', ':']);
        (from <= x && word.contains('/')).then(|| word.into())
    }

    /// `ph link` in the folder of the pane, on a thread: a disk can take its time.
    fn open_link(&mut self, id: PaneId, x: i32, y: i32) {
        let (Some(link), Some(p), Ok(ph), Some(dir)) = (self.link_at(id, x, y), self.panes.get(&id), std::env::current_exe(), self.dir()) else { return };
        let mut cmd = std::process::Command::new(ph);
        cmd.args(["link", &link]).env("PH_DIR", dir).env("PH_SOCK", &self.cfg.sock_path).env("PH_PANE", &p.name).current_dir(self.fg_info(p).cwd);
        let tx = self.tx.clone();
        use std::{io::Read, process::Stdio};
        std::thread::spawn(move || {
            // Not its status: the core reaps every child, and may be first.
            let mut said = String::new();
            match cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn() {
                Ok(mut c) => drop(c.stderr.take().map(|mut e| e.read_to_string(&mut said))),
                Err(e) => said = e.to_string(),
            }
            if !said.trim().is_empty() {
                let _ = tx.send(super::Msg::Failed(link, said.trim().into()));
            }
        });
    }

    /// Stop painting the selection that was copied last.
    pub(super) fn end_flash(&mut self) {
        let Some(p) = self.leave.take().and_then(|(id, _)| self.panes.get_mut(&id)) else { return };
        p.sel = None;
        if p.hold.is_some() {
            p.show(Some(p.top() as i64)); // live, if it was scrolled to the bottom meanwhile
        }
        self.dirty = true;
    }

    /// Copy what the mouse selected in a pane, and leave it painted for a
    /// moment so the owner sees what he got.
    fn copy_selection(&mut self, id: PaneId) {
        let Some(p) = self.panes.get(&id) else { return };
        let Some(c) = &p.sel else { return };
        let text = p.copied(c, c.text(&p.term));
        self.clip = Some(text.clone().into_bytes());
        self.buffer = text;
        self.leave = Some((id, Instant::now() + FLASH));
    }
}

/// Vim or Neovim, by process name.
fn is_vim(name: &str) -> bool {
    matches!(name, "vi" | "vim" | "nvim" | "view" | "vimdiff" | "nvimdiff" | "gvim")
}

/// A resize key after the prefix: arrows or h/j/k/l, as L R U D.
fn resize_dir(k: &KeyEv) -> Option<u8> {
    if !k.mods.is_empty() {
        return None;
    }
    match (k.key, k.cp) {
        (Key::ArrowLeft, _) | (_, 'h') => Some(b'L'),
        (Key::ArrowRight, _) | (_, 'l') => Some(b'R'),
        (Key::ArrowUp, _) | (_, 'k') => Some(b'U'),
        (Key::ArrowDown, _) | (_, 'j') => Some(b'D'),
        _ => None,
    }
}

/// A mouse event for a program: SGR if it asked for it, else the old X10
/// form (which cannot carry a cell past 223).
fn mouse_bytes(sgr: bool, b: u32, x: i32, y: i32, press: bool) -> Vec<u8> {
    if sgr {
        return format!("\x1b[<{};{};{}{}", b, x + 1, y + 1, if press { 'M' } else { 'm' }).into_bytes();
    }
    let b = if press { b } else { (b & !3) | 3 };
    let c = |v: i32| (32 + v + 1).clamp(33, 255) as u8;
    vec![0x1b, b'[', b'M', (32 + b).min(255) as u8, c(x), c(y)]
}

fn paste(text: &[u8], bracketed: bool) -> Vec<u8> {
    vt::paste(text, bracketed)
}
