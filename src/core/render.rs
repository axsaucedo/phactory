// Drawing for the attached clients: when a frame goes out, to whom, and what
// is on it. Not here: how a box, the tab bar or a row diff is drawn (draw.rs),
// or anything that changes a pane or the layout.
use super::Core;
use super::pane::{Fg, Pane};
use crate::draw::{self, Cursor, Grid};
use crate::input::Decoder;
use crate::layout::{self, PaneId};
use crate::proto::frame;
use crate::stream::Sub;
use std::time::{Duration, Instant};

/// Over this many bytes not yet read by a client, frames wait: the client
/// gets one fresh frame when it catches up instead of every one in between.
pub(super) const CLIENT_BEHIND: usize = 256 << 10;
/// The shortest time between two frames sent: 125 a second, more than a
/// screen shows, and short enough not to be felt.
pub(super) const FRAME: Duration = Duration::from_millis(8);

/// An attached client: the daemon draws the whole screen for it and it only
/// writes what it gets. With `pane` set it is "attach to one pane": that
/// pane's own output passed straight through, no chrome.
pub(super) struct Client {
    pub(super) sub: Sub,
    pub(super) dec: Decoder,
    pub(super) ascii: bool,
    pub(super) pane: Option<PaneId>,
    pub(super) prev: Grid,
    pub(super) cursor: Option<Cursor>,
    /// The window title last sent.
    pub(super) title: String,
}

impl Core {
    // ---- drawing ----

    /// The state the owner sees for a pane (ADR-003). Done becomes idle
    /// once seen. With no report, a known agent is "unknown" (never idle)
    /// and anything else, a shell or an editor, is "none": no mark at all.
    pub(super) fn shown(p: &Pane, fg: &Fg) -> &'static str {
        match p.state.as_str() {
            "blocked" => "blocked",
            "error" => "error",
            "working" => "working",
            "idle" => "idle",
            "done" if p.unseen => "done",
            "done" => "idle",
            _ if fg.agent.is_some() => "unknown",
            _ => "none",
        }
    }

    /// Draw for every attached client what changed since its last frame.
    /// A client still busy with earlier frames is skipped and gets one
    /// fresh frame when it catches up.
    pub(super) fn render(&mut self) {
        if self.ui.is_empty() {
            (self.bell, self.clip) = (false, None); // nobody to ring or copy for
            return;
        }
        // The first change after a pause is drawn at once, so typing is not
        // held back. Under a flood a frame goes out at most every FRAME, or
        // the program would wait for screens nobody can see.
        if !self.dirty || self.drawn.is_some_and(|t| t.elapsed() < FRAME) {
            return;
        }
        if self.tabs.is_empty() {
            // The last pane closed: like tmux, the clients leave.
            let ids: Vec<u64> = self.ui.iter().filter(|c| c.pane.is_none()).map(|c| c.sub.id).collect();
            for id in ids {
                self.client_gone(id);
            }
        }
        self.dirty = false;
        let ready: Vec<usize> = (0..self.ui.len()).filter(|&i| self.ui[i].pane.is_none()).collect();
        if ready.iter().any(|&i| self.ui[i].sub.queued() > CLIENT_BEHIND) {
            self.dirty = true;
        }
        let ready: Vec<usize> = ready.into_iter().filter(|&i| self.ui[i].sub.queued() <= CLIENT_BEHIND).collect();
        if ready.is_empty() {
            return;
        }
        // Taken only now: a client that is behind gets them when it catches up.
        let bell = std::mem::take(&mut self.bell);
        // Copied text goes to the clipboard of the machine the owner sits
        // at, through his terminal (OSC 52), which also works over ssh where
        // pbcopy would fill the far machine's. Ghostty allows these writes
        // by default (clipboard-write = allow).
        let clip = self.clip.take().map(|t| {
            use base64::Engine;
            format!("\x1b]52;c;{}\x1b\\", base64::engine::general_purpose::STANDARD.encode(t))
        });
        // Asking the system about 22 panes' processes costs more than drawing
        // them, so only panes that printed since the last look are asked.
        let stale: Vec<(PaneId, Fg)> = self.panes.values().filter(|p| p.fg.is_none()).map(|p| (p.id, self.fg_info(p))).collect();
        for (id, fg) in stale {
            if let Some(p) = self.panes.get_mut(&id) {
                p.fg = Some(fg);
            }
        }
        if let Some(t) = self.tabs.get(self.cur) {
            let mut ids = Vec::new();
            t.root.leaves(&mut ids);
            for id in ids {
                if let Some(p) = self.panes.get_mut(&id)
                    && p.cache.is_none()
                {
                    p.cache = Some(draw::read_pane(&p.term));
                }
            }
        }
        let mut frames: [Option<(Grid, Cursor)>; 2] = [None, None];
        let mut dropped = Vec::new();
        for i in ready {
            let ascii = self.ui[i].ascii;
            if frames[ascii as usize].is_none() {
                frames[ascii as usize] = Some(self.compose(ascii));
            }
            let Some((g, c)) = &frames[ascii as usize] else { continue };
            let title = format!("ph · {}", self.tab_title);
            let cl = &mut self.ui[i];
            let mut bytes = draw::diff(&cl.prev, g, cl.cursor.as_ref(), c);
            // The window title names the tab in front; ST, not BEL, ends it.
            if cl.title != title {
                bytes.extend_from_slice(format!("\x1b]2;{title}\x1b\\").as_bytes());
                cl.title = title;
            }
            if bell {
                bytes.push(7);
            }
            if let Some(c) = &clip {
                bytes.extend_from_slice(c.as_bytes());
            }
            if bytes.is_empty() {
                continue;
            }
            if !cl.sub.push(&frame(b'O', &bytes)) {
                dropped.push(cl.sub.id);
            }
            // Only a frame with something in it starts the wait: a key makes
            // an empty one before its echo comes, which must not hold the
            // echo back.
            self.drawn = Some(Instant::now());
            cl.prev = g.clone();
            cl.cursor = Some(Cursor { ..*c });
        }
        self.drop_subs(dropped);
    }

    fn compose(&mut self, ascii: bool) -> (Grid, Cursor) {
        let (cols, rows) = (self.ui_cols, self.ui_rows);
        let mut g = draw::grid(cols, rows);
        let mut tabs = Vec::new();
        let unknown = Fg::default(); // never drawn: render() looked every pane up
        let mut counts = [("blocked", 0), ("error", 0), ("done", 0)];
        for (ti, t) in self.tabs.iter().enumerate() {
            let mut ids = Vec::new();
            t.root.leaves(&mut ids);
            let marks: Vec<&'static str> = ids.iter().filter_map(|id| self.panes.get(id)).map(|p| Self::shown(p, p.fg.as_ref().unwrap_or(&unknown))).collect();
            for m in &marks {
                if let Some(c) = counts.iter_mut().find(|c| c.0 == *m) {
                    c.1 += 1;
                }
            }
            tabs.push(draw::TabView { name: t.name.clone(), marks, active: ti == self.cur, zoom: t.zoom.is_some() });
        }
        self.tab_title = tabs.iter().find(|t| t.active).map(|t| t.name.clone()).unwrap_or_default();
        self.tab_spans = draw::tab_bar(&mut g, &tabs, ascii);
        let mut cursor = Cursor { x: 0, y: 0, visible: false, shape: 0 };
        let mut hints: &[(&str, &str)] = &draw::HINTS;
        let mut prompt: Option<(String, String)> = None;
        if let Some(t) = self.tabs.get(self.cur) {
            for (id, bx) in self.boxes(self.cur) {
                let Some(p) = self.panes.get(&id) else { continue };
                let r = layout::inner(bx);
                let cells = r.w > 0 && r.h > 0; // a small window can leave it none
                if let Some(d) = p.cache.as_ref().filter(|_| cells) {
                    let c = &d.cells;
                    draw::blit(&mut g, c, r);
                    // Scrolled back, the rows are history and all of them show.
                    if !p.exit.is_empty() && p.back().is_none() {
                        draw::ended(&mut g, c, r, &p.exit);
                    }
                }
                let focused = id == t.active;
                for c in p.copy.iter().chain(&p.sel).filter(|_| cells) {
                    let top = p.top();
                    for (dy, a, b) in c.matches(&p.term, top, r.h as u32) {
                        draw::paint(&mut g, r, dy as i32, a as i32, b as i32, draw::MATCH);
                    }
                    if let Some((s, e)) = c.selection(p.cols) {
                        for y in s.1.max(top)..=e.1.min(top + r.h as u32 - 1) {
                            let (a, b) = (if y == s.1 { s.0 } else { 0 }, if y == e.1 { e.0 } else { p.cols - 1 });
                            draw::paint(&mut g, r, (y - top) as i32, a as i32, b as i32, draw::MODE);
                        }
                    }
                    if focused && let Some((d, q)) = &c.prompt {
                        prompt = Some((d.to_string(), q.clone()));
                    }
                }
                let fg = p.fg.as_ref().unwrap_or(&unknown);
                let (prog, folder) = (fg.prog.clone(), folder_name(&fg.cwd));
                let state = Self::shown(p, fg);
                let msg = if state == "blocked" && !p.kind.is_empty() {
                    if p.msg.is_empty() { p.kind.clone() } else { format!("{}: {}", p.kind, p.msg) }
                } else {
                    p.msg.clone()
                };
                let mode = match (p.copy.is_some(), p.back()) {
                    (true, Some((0, _)) | None) => "COPY".to_string(),
                    (true, Some((n, of))) => format!("COPY · {n}/{of} back"),
                    (false, Some((n, of))) => format!("{n}/{of} back · q returns"),
                    (false, None) => String::new(),
                };
                if focused {
                    hints = if p.copy.is_some() { &draw::COPY_HINTS } else if p.back().is_some() { &draw::SCROLL_HINTS } else { &draw::HINTS };
                }
                draw::pane_box(&mut g, &draw::PaneView { bx, focused, state, prog, folder, msg, mode }, ascii);
                if focused && cells {
                    let (cx, cy, on) = p.cache.as_ref().map_or((0, 0, true), |d| (d.cursor.0 as i32, d.cursor.1 as i32, d.cursor.2));
                    // Scrolled back, the program's cursor is somewhere below the view.
                    let vis = p.exit.is_empty() && p.back().is_none() && on;
                    cursor = Cursor { x: r.x + cx.min(r.w - 1), y: r.y + cy.min(r.h - 1), visible: vis, shape: p.shape };
                    // In copy mode the cursor is copy mode's, a steady block.
                    if let Some(c) = &p.copy {
                        let dy = c.y() as i32 - p.top() as i32;
                        cursor = Cursor { x: r.x + (c.x() as i32).min(r.w - 1), y: r.y + dy.clamp(0, r.h - 1), visible: true, shape: 2 };
                    }
                }
            }
        }
        if let Some((_, name)) = &self.rename {
            prompt = Some(("rename tab".into(), name.clone()));
        }
        let said;
        if let Some((text, _)) = self.notice {
            said = [("C-a N", text)];
            hints = &said;
        }
        // Typing a search or a name: the status line is its prompt.
        let (line, typing);
        if let Some((d, q)) = &prompt {
            line = format!("{q}_");
            typing = [(d.as_str(), line.as_str())];
            hints = &typing;
        }
        draw::status_line(&mut g, &counts, self.prefix, hints, ascii);
        (g, cursor)
    }
}

/// The last part of a folder's path, `~` for home: what a new tab is called,
/// and the folder on a pane's border.
pub(super) fn folder_name(cwd: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    if cwd == home { "~".to_string() } else { cwd.rsplit('/').find(|s| !s.is_empty()).unwrap_or("/").to_string() }
}
