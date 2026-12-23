// The socket's requests: one arm per op, `ph wait`, and the state snapshot.
// Not here: framing and connections (server.rs), and the work behind an op,
// which is a method in the file it belongs to.
use super::pane::{Fg, Pane};
use super::popup::Kind;
use super::render::Client;
use super::saved::is_shell;
use super::{Core, Msg};
use crate::draw;
use crate::fx::{self, Win};
use crate::input::{self, Decoder};
use crate::layout::{self, Dir, PaneId, Rect};
use crate::look;
use crate::marks;
use crate::proto::{self, Reply, Req, frame};
use crate::pty;
use crate::screen;
use crate::stream;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

/// A `ph wait`: the pane, the states that end it, text that ends it once
/// on the pane's screen, the deadline, where to reply.
pub(super) type Wait = (PaneId, Vec<String>, String, Option<Instant>, SyncSender<Option<Reply>>);

impl Core {
    /// `ph wait`: reply now if the pane is already in one of the states,
    /// else when it reports one, closes, or the timeout passes.
    pub(super) fn wait(&mut self, r: &Req, reply: SyncSender<Option<Reply>>) {
        let Some(id) = self.pane_by_name(&r.pane) else {
            let _ = reply.send(Some(Reply::err(format!("no such pane {}", r.pane))));
            return;
        };
        let want: Vec<String> = r.state.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        if want.is_empty() && r.text.is_empty() {
            let _ = reply.send(Some(Reply::err("say what to wait for: --state done or --text TEXT")));
            return;
        }
        let deadline = (r.timeout_ms > 0).then(|| Instant::now() + Duration::from_millis(r.timeout_ms as u64));
        self.waits.push((id, want, r.text.clone(), deadline, reply));
        self.end_waits();
    }

    pub(super) fn end_waits(&mut self) {
        let now = Instant::now();
        let mut waits = std::mem::take(&mut self.waits);
        waits.retain(|(id, want, text, deadline, reply)| {
            let wants = |s: &str| want.iter().any(|w| w == s);
            // The state `ph ls` shows. What runs in the pane matters, and is
            // looked up, only if it has not reported.
            let shown = |p: &Pane| match p.state.as_str() {
                "none" if wants("none") || wants("unknown") => Self::shown(p, &self.fg_info(p)),
                _ => Self::shown(p, &Fg::default()),
            };
            let rep = match self.panes.get(id) {
                None => Some(Reply::err("the pane closed")),
                Some(p) if wants(shown(p)) => Some(Reply::text(shown(p).into())),
                // Done stays true once he has seen it, or whoever waits for
                // it would miss it whenever he is watching.
                Some(p) if p.state == "done" && wants("done") => Some(Reply::text("done".into())),
                Some(p) if !text.is_empty() && screen::screen_text(&p.term).contains(text.as_str()) => Some(Reply::text(text.clone())),
                Some(_) if deadline.is_some_and(|d| now >= d) => Some(Reply::err("timed out")),
                Some(_) => None,
            };
            match rep {
                Some(r) => {
                    let _ = reply.send(Some(r));
                    false
                }
                None => true,
            }
        });
        self.waits = waits;
    }

    // ---- requests ----

    fn pane_by_name(&self, name: &str) -> Option<PaneId> {
        if name.is_empty() {
            return self.focus();
        }
        self.panes.values().find(|p| p.name == name).map(|p| p.id)
    }

    pub(super) fn request(&mut self, r: Req, conn: Option<(u64, UnixStream)>) -> Option<Reply> {
        let target = if r.pane.is_empty() {
            self.focus()
        } else {
            match self.pane_by_name(&r.pane) {
                Some(id) => Some(id),
                None => return Some(Reply::err(format!("no such pane {}", r.pane))),
            }
        };
        // What is about the layout and names no pane means the one in front:
        // a popup is in no tab.
        let target = if r.pane.is_empty() && matches!(r.op.as_str(), "split" | "resize-pane" | "move-pane" | "move-focus") { self.front() } else { target };
        let need = |t: Option<PaneId>| t.ok_or_else(|| Reply::err("no pane"));
        let rep = match r.op.as_str() {
            "newtab" | "split" => {
                let dir = if r.data == b"v" { Dir::V } else { Dir::H };
                let at = if r.op == "split" { target } else { None };
                if r.op == "split" && at.is_none() {
                    return Some(Reply::err("no pane to split"));
                }
                // Beside the popup is beside what it floats over.
                let at = at.map(|a| if self.tab_of(a).is_some() { a } else { self.front().unwrap_or(a) });
                let (cur, actives) = (self.cur, self.tabs.iter().map(|t| t.active).collect::<Vec<_>>());
                match self.open(at, dir, &r.name, r.argv.clone(), &r.cwd) {
                    Ok(id) => {
                        self.opened(id, &r);
                        // A pane opened by an agent (from a pane) does not take
                        // the owner's focus: his typing stays where it was.
                        if !r.from.is_empty() && !actives.is_empty() {
                            self.cur = cur;
                            for (t, a) in self.tabs.iter_mut().zip(actives) {
                                t.active = a;
                            }
                        }
                        Reply { ok: true, id, text: self.panes[&id].name.clone(), ..Default::default() }
                    }
                    Err(e) => Reply::err(e),
                }
            }
            "popup" => match self.request_popup(&r) {
                Ok(id) => Reply { ok: true, id, text: self.panes[&id].name.clone(), ..Default::default() },
                Err(e) => Reply::err(e),
            },
            "quick" => match self.request_quick(&r) {
                Ok(id) => Reply { ok: true, id, text: self.panes[&id].name.clone(), ..Default::default() },
                Err(e) => Reply::err(e),
            },
            "kill" => match need(target) {
                Ok(id) => {
                    self.discard(id);
                    Reply::ok()
                }
                Err(e) => e,
            },
            "keep" => match need(target) {
                Ok(id) => self.keep(id, &r.name, &r.cwd).map_or_else(Reply::err, Reply::text),
                Err(e) => e,
            },
            "focus" => match need(target) {
                Ok(id) => {
                    self.focus_pane(id);
                    if r.from.is_empty() {
                        self.uncover(id); // he asked, not a pane: with a click on a notification
                    }
                    // Where he sees it, for the click to raise: the window he was in last.
                    let shows = self.ui.iter().filter(|c| !c.tty.is_empty() && c.pane.is_none_or(|p| p == id));
                    Reply::text(shows.max_by_key(|c| c.used).map(|c| c.tty.clone()).unwrap_or_default())
                }
                Err(e) => e,
            },
            "tab" => {
                self.switch_tab(r.a, r.b);
                Reply::ok()
            }
            "ui-size" => {
                if r.cols > 1000 || r.rows > 1000 {
                    Reply::err("window larger than 1000x1000")
                } else {
                    if r.cols > 2 && r.rows > 4 {
                        self.ui_cols = r.cols as u16;
                        self.ui_rows = r.rows as u16;
                        self.relayout();
                    }
                    Reply::ok()
                }
            }
            "resize-pane" => match need(target) {
                Ok(id) => {
                    if r.data.len() == 1 {
                        let (want, sign) = match r.data[0] {
                            b'L' => (Dir::H, -1),
                            b'R' => (Dir::H, 1),
                            b'U' => (Dir::V, -1),
                            b'D' => (Dir::V, 1),
                            _ => return Some(Reply::err("direction must be L, R, U or D")),
                        };
                        if let Some(ti) = self.tab_of(id) {
                            let boxes = self.tab_boxes(ti);
                            let cells = (r.a.clamp(0, 1000) as i32) * sign;
                            self.tabs[ti].root.resize(id, want, cells, &boxes);
                            self.relayout();
                        }
                    }
                    Reply::ok()
                }
                Err(e) => e,
            },
            "input" => {
                let evs = self.dec.feed(&r.data);
                self.input_events(evs);
                Reply::ok()
            }
            "send" => match need(target) {
                Ok(id) => {
                    if let Some(p) = self.panes.get(&id).filter(|p| p.exit.is_empty()) {
                        p.input.send(r.data.clone());
                    }
                    Reply::ok()
                }
                Err(e) => e,
            },
            "key" => match need(target) {
                Ok(id) => {
                    let spec = String::from_utf8_lossy(&r.data).into_owned();
                    match input::named_key(&spec) {
                        None => Reply::err(format!("unknown key {spec:?}")),
                        Some(k) => {
                            if let Some(p) = self.panes.get(&id).filter(|p| p.exit.is_empty()) {
                                p.input.send(input::encode_for(&p.term, &k));
                            }
                            Reply::ok()
                        }
                    }
                }
                Err(e) => e,
            },
            "press" => {
                let spec = String::from_utf8_lossy(&r.data).into_owned();
                if self.press(&spec) { Reply::ok() } else { Reply::err(format!("no key of ph's: {spec:?}")) }
            }
            "attach" => {
                self.clients += 1;
                self.mark_seen();
                Reply::ok()
            }
            "detach" => {
                self.clients = (self.clients - 1).max(0);
                Reply::ok()
            }
            "next-needy" => {
                self.next_needy();
                Reply::ok()
            }
            "redraw" => match need(target) {
                Ok(id) => Reply { ok: true, data: screen::redraw(&self.panes[&id].term), ..Default::default() },
                Err(e) => e,
            },
            "state" => Reply::text(serde_json::to_string(&self.snapshot(r.a == 1)).unwrap_or_default()),
            // What the finder asks at every letter, so only what is known
            // already or quickly looked up, and no screens.
            "panes" => {
                let of = |p: &Pane| {
                    let fg = self.fg_info(p);
                    let shell = pty::foreground(p.master.as_raw_fd()) == Some(p.pid) && (is_shell(&p.argv) || p.argv == self.cfg.default_argv);
                    let a = p.agent.as_ref();
                    serde_json::json!({
                        "pane": p.name, "tab": self.tab_of(p.id).map(|t| t + 1), "focused": self.running().or(self.front()) == Some(p.id), "state": Self::shown(p, &fg),
                        "program": fg.prog, "folder": fg.cwd, "shell": shell, "session": a.map(|a| &a.id), "resume": a.map(|a| &a.resume),
                        "temporary": p.temp.as_ref().map(|t| &t.key), "row": self.row(p),
                    })
                };
                let own = self.popup.as_ref().filter(|p| !matches!(p.kind, Kind::Asked | Kind::Quick)).map(|p| p.id);
                Reply::text(serde_json::Value::Array(self.panes.values().filter(|p| Some(p.id) != own).map(of).collect()).to_string())
            }
            "subscribe" => {
                let Some((sid, sock)) = conn else { return Some(Reply::err("subscribe needs a connection")) };
                let pane = if r.pane.is_empty() { None } else { target };
                let budget = self.cfg.client_buffer;
                let max_frames = if pane.is_none() { r.a.clamp(16, 1 << 20) as usize } else { usize::MAX };
                let Some(sub) = stream::start(sid, pane, sock, budget, max_frames) else {
                    return Some(Reply::err("cannot start stream"));
                };
                let ok = serde_json::to_vec(&Reply { ok: true, v: proto::PROTO, ..Default::default() }).unwrap_or_default();
                sub.push(&frame(b'J', &ok));
                if let Some(id) = pane {
                    sub.push(&frame(b'R', &screen::redraw(&self.panes[&id].term)));
                }
                self.subs.push(sub);
                return None;
            }
            "ui" => {
                let Some((sid, sock)) = conn else { return Some(Reply::err("ui needs a connection")) };
                let pane = if r.pane.is_empty() { None } else { target };
                let Some(sub) = stream::start(sid, None, sock, self.cfg.client_buffer, usize::MAX) else {
                    return Some(Reply::err("cannot start stream"));
                };
                let ok = serde_json::to_vec(&Reply { ok: true, v: proto::PROTO, ..Default::default() }).unwrap_or_default();
                sub.push(&frame(b'J', &ok));
                if let Some(id) = pane {
                    sub.push(&frame(b'R', &screen::redraw(&self.panes[&id].term)));
                } else if r.cols > 2 && r.rows > 4 && r.cols <= 1000 && r.rows <= 1000 {
                    self.ui_cols = r.cols as u16;
                    self.ui_rows = r.rows as u16;
                    self.relayout();
                }
                if let Some(f) = r.facts.clone().filter(|f| !f.is_empty()) {
                    self.facts = f;
                    let ids: Vec<PaneId> = self.panes.keys().copied().collect();
                    for id in ids {
                        self.apply_facts(id);
                    }
                }
                self.logos = marks::Logos::read(&self.dir().unwrap_or_default()); // he may have put them there since
                let dec = Decoder::new(r.kitty);
                // A client from before a reload may be of a build with another shader.
                let ours = r.shader && r.shader_id == fx::shader_id();
                let other = r.other_shader || r.shader && !ours;
                if r.shader && !ours {
                    sub.push(&frame(b'O', fx::RESET));
                }
                if ours && !self.ui.iter().any(|c| c.shader) {
                    self.new_scene();
                }
                let cell = r.facts.as_ref().map_or((0, 0), |f| (f.cell_w, f.cell_h));
                let win = Win { cols: r.cols.clamp(1, 1000) as u16, rows: r.rows.clamp(1, 1000) as u16, cell };
                self.ui.push(Client { sub, tty: r.tty.clone(), used: Instant::now(), dec, ascii: r.ascii, pane, prev: Vec::new(), cursor: None, title: String::new(), shader: ours, other_shader: other, pictures: r.pictures, logos: Default::default(), win, sent: Vec::new() });
                self.clients += 1;
                if pane.is_none() && self.tabs.is_empty() {
                    let _ = self.open(None, Dir::H, "", Vec::new(), &r.cwd); // a first tab, where ph was run
                }
                // What is not set up outside ph (setup.rs) must not stay unseen.
                let app = || self.notify.no_app().then(|| ("notifications".into(), "they are on, but the app that shows them is missing; run ph setup".into()));
                if let Some((key, text)) = r.hint.clone().or_else(app).filter(|_| pane.is_none()) {
                    self.notice = Some((key, text, Instant::now() + Duration::from_secs(10)));
                }
                if other && pane.is_none() {
                    self.shader_note();
                }
                self.term_focus = true;
                self.check_power();
                self.mark_seen();
                return None;
            }
            "move-pane" => match need(target) {
                Ok(id) => {
                    let dir = if r.dir == "v" { Dir::V } else { Dir::H };
                    match self.move_pane(id, r.tab, dir) {
                        Ok(()) => Reply::ok(),
                        Err(e) => Reply::err(e),
                    }
                }
                Err(e) => e,
            },
            "move-focus" => match need(target) {
                // `ph move left` from an editor at its edge: focus the pane
                // next to the asking one, wrapping as the keys do.
                Ok(id) if self.focus() == Some(id) && r.dir.bytes().next().is_some_and(|d| self.move_to_side(id, d.to_ascii_uppercase())) => Reply::text("overview".into()),
                Ok(id) => match r.dir.as_bytes().first().and_then(|d| self.neighbour(id, d.to_ascii_uppercase())) {
                    Some(to) => {
                        self.focus_pane(to);
                        Reply::text(self.panes[&to].name.clone())
                    }
                    None => Reply::err("no pane that way"),
                },
                Err(e) => e,
            },
            "move-tab" => match self.move_tab(r.tab, r.to) {
                Ok(()) => Reply::ok(),
                Err(e) => Reply::err(e),
            },
            "rename-tab" => {
                let n = self.tabs.len();
                if r.tab < 1 || r.tab > n as i64 {
                    Reply::err(format!("tabs are numbered 1 to {n}"))
                } else {
                    self.rename_tab(r.tab as usize - 1, &r.name);
                    Reply::ok()
                }
            }
            "read" => match need(target) {
                Ok(id) => {
                    let t = &self.panes[&id].term;
                    Reply::text(if r.history { screen::history_text(t) } else { screen::screen_text(t) })
                }
                Err(e) => e,
            },
            // `ph look`: change some settings (`text`: glow=high pad=1),
            // or with none only say what they are.
            "look" => {
                let mut look = self.fx.look;
                match look.change(&r.text) {
                    Ok(()) => {
                        self.set_look(look);
                        self.check_power();
                        let other = self.ui.iter().any(|c| c.other_shader);
                        const FIX: &str = "Run ph setup --shader, reload Ghostty's config (cmd+shift+,) and open a new window";
                        let by = match (self.ui.iter().any(|c| c.draws(true)), look.on(look::SHADER)) {
                            _ if self.ui.is_empty() => "no window is attached",
                            (true, true) if other => &format!("Ghostty's shader draws it, but not in every window: one has the shader of another ph. {FIX}"),
                            (true, true) => "Ghostty's shader draws it",
                            (true, false) => "cells draw it: the shader is off",
                            _ if other => &format!("cells draw it: this window has the shader of another ph. {FIX}"),
                            _ => "cells draw it: the shader is not loaded in this terminal (ph setup --ghostty)",
                        };
                        Reply::text(format!("{}\nnow: {by}", look.list(self.fx.power() == Some(true))))
                    }
                    Err(e) => Reply::err(e),
                }
            }
            // `ph notify`: what is set about notifications (`text`: mode=on wait=10
            // changes it), how many went today and where the log is.
            "notify" => match self.notify.request(&r.text) {
                Ok(v) => Reply::text(v.to_string()),
                Err(e) => Reply::err(e),
            },
            "clicked" => {
                self.notify.clicked(&r.text);
                Reply::ok()
            }
            // `id` 1: this daemon came by `ph reload`, and has the panes of the last.
            "version" => Reply { ok: true, id: self.reloaded as u32, ..Default::default() },
            "get-buffer" => Reply { ok: true, text: self.buffer.clone(), ..Default::default() },
            "kill-server" => {
                // Stop on purpose: forget the layout so the next start is empty.
                let _ = std::fs::remove_file(&self.cfg.state_path);
                self.notify.forget();
                self.handle(Msg::Shutdown);
                Reply::ok()
            }
            other => Reply::err(format!("unknown op {other}")),
        };
        Some(rep)
    }

    // ---- snapshot ----

    fn snapshot(&self, check_redraw: bool) -> serde_json::Value {
        use serde_json::json;
        let rank_old = |m: &str| match m {
            "working" => 1,
            "done" => 2,
            "error" => 3,
            "blocked" => 4,
            _ => 0,
        };
        let of = |p: &Pane, r: Rect, b: Rect, fg: &Fg, shown: &str| {
            let title = String::from_utf8_lossy(p.term.title().unwrap_or(b"")).into_owned();
            let mut v = json!({
                "name": p.name, "x": r.x, "y": r.y, "w": r.w, "h": r.h, "box": [b.x, b.y, b.w, b.h],
                "term_w": p.term.cols().unwrap_or(0), "term_h": p.term.rows().unwrap_or(0),
                "title": title, "state": p.state, "kind": p.kind, "unseen": p.unseen,
                "text": screen::screen_text(&p.term),
                "cursor": format!("{},{}", p.term.cursor_x().unwrap_or(0), p.term.cursor_y().unwrap_or(0)),
                "argv": p.argv, "pid": p.pid, "exit": p.exit, "mode": if p.copy.is_some() { "copy" } else { "" },
                "scroll": p.back().map(|(n, of)| format!("{n}/{of}")).unwrap_or_default(),
                "shown": shown, "prog": fg.prog, "cwd": fg.cwd, "msg": p.msg,
                "session": p.agent.as_ref().map(|a| a.id.clone()).unwrap_or_default(),
                "temporary": p.temp.as_ref().map(|t| t.key.clone()).unwrap_or_default(),
            });
            if check_redraw {
                v["redraw"] = json!(screen::redraw_check(&p.term));
            }
            v
        };
        let mut tabs = Vec::new();
        let focus = self.focus().and_then(|f| self.panes.get(&f)).map(|p| p.name.clone()).unwrap_or_default();
        for (ti, t) in self.tabs.iter().enumerate() {
            let (rs, bs) = (self.rects(ti), self.tab_boxes(ti));
            let mut ids = Vec::new();
            t.root.leaves(&mut ids);
            let mut mark = "";
            let mut roll = "none";
            let mut panes = Vec::new();
            for id in ids {
                let Some(p) = self.panes.get(&id) else { continue };
                let r = rs.get(&id).copied().unwrap_or_default();
                let b = if t.zoom == Some(id) { self.zoom_box() } else { bs.get(&id).copied().unwrap_or_default() };
                let m = if p.state == "blocked" {
                    "blocked"
                } else if p.unseen {
                    p.state.as_str()
                } else if p.state == "working" {
                    "working"
                } else {
                    ""
                };
                if rank_old(m) > rank_old(mark) {
                    mark = m;
                }
                let fg = self.fg_info(p);
                let shown = Self::shown(p, &fg);
                if draw::rank(shown) > draw::rank(roll) {
                    roll = shown;
                }
                panes.push(of(p, r, b, &fg, shown));
            }
            let zoom = t.zoom.and_then(|z| self.panes.get(&z)).map(|p| p.name.clone()).unwrap_or_default();
            tabs.push(json!({"active": ti == self.cur, "mark": mark, "shown": roll, "name": t.name, "panes": panes, "zoom": zoom}));
        }
        let area = self.area();
        let mut s = json!({
            "cols": self.ui_cols, "rows": self.ui_rows, "area": [area.y, area.y + area.h], "focus": focus, "clients": self.clients,
            "subs": self.subs.len(), "drops": self.drops, "unhandled": self.unhandled, "tabs": tabs,
            "looking": self.clients > 0 && self.term_focus,
        });
        // The overview: the columns of the sidebar, and what is selected in it
        // and in the popup while they have the keys.
        let at = |on: bool| self.list_at().filter(|_| on).and_then(|id| self.panes.get(&id)).map(|p| p.name.clone());
        (s["side"], s["side_at"], s["list_at"]) = (json!(area.x), json!(at(self.side_keys.is_some() && self.list.is_none())), json!(at(self.list.is_some())));
        if let Some((p, b)) = self.popup_box().and_then(|(id, b)| Some((self.panes.get(&id)?, b))) {
            let fg = self.fg_info(p);
            s["popup"] = of(p, layout::inner(b, self.pad()), b, &fg, Self::shown(p, &fg));
        }
        if !self.save_err.is_empty() {
            s["save_error"] = json!(self.save_err);
        }
        s
    }
}
