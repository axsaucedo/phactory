// A click on a link to a file, which opens the file in the reader beside the pane.
// Not here: how a link gets into the frame (draw.rs), what the mouse does else
// (keys.rs), and what shows which kind of file (view.rs).
use super::keys::CLICK_TIME;
use super::{Core, Msg};
use crate::clock::Instant;
use crate::input::MouseEv;
use crate::layout::PaneId;
use crate::proc;
use crate::vt::{Coordinate, Point};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A press on a link to a file, kept from the program until it is known whether it is a click.
pub(super) struct Held {
    press: MouseEv,
    pane: PaneId,
    folder: String,
    file: PathBuf,
    line: u32,
    /// Not if the press brought him to the pane: then a click does only that.
    opens: bool,
}

impl Core {
    /// What the mouse did. A press that is held is over with what comes next: let go on its
    /// cell it was a click. With anything else it goes where it would have gone, and that after it.
    pub(super) fn mouse(&mut self, m: MouseEv) {
        if let Some(h) = self.held.take() {
            let left = m.b & !32 == 0 && (m.x, m.y) == (h.press.x, h.press.y);
            if left && !m.press {
                if h.opens {
                    self.open_file(h);
                }
                return;
            }
            if left && m.b == 32 {
                self.held = Some(h);
                return;
            }
            self.point(h.press, false);
        }
        self.point(m, true);
    }

    /// Hold a press on this cell of a pane, if a link there leads to a file.
    pub(super) fn hold(&mut self, press: MouseEv, pane: PaneId, x: u16, row: u16, opens: bool) -> bool {
        let Some(p) = self.panes.get(&pane) else { return false };
        let mut uri = Vec::new();
        if let Ok(r) = p.term.grid_ref(Point::Screen(Coordinate { x, y: p.top() + row as u32 })) {
            r.uri(&mut uri);
        }
        if uri.is_empty() {
            return false;
        }
        let folder = self.fg_info(p).cwd;
        let Some((file, line)) = file_of(&uri, &folder) else { return false };
        self.held = Some(Held { press, pane, folder, file, line, opens });
        true
    }

    /// `ph view` does it, as it would from the pane, in a process of its own: it asks this thread.
    fn open_file(&mut self, h: Held) {
        // The second of two quick clicks on a cell is not a second page.
        let (now, at) = (Instant::now(), (h.press.x, h.press.y));
        if self.opened_file.is_some_and(|(t, was)| now - t < CLICK_TIME && was == at) {
            return;
        }
        self.opened_file = Some((now, at));
        let (Some(p), Ok(ph), Some(dir)) = (self.panes.get(&h.pane), std::env::current_exe(), self.dir()) else { return };
        let mut cmd = Command::new(ph);
        cmd.args(["view", "--split", "--line", &h.line.to_string()]).arg(&h.file).stdin(Stdio::null());
        cmd.env("PH_DIR", dir).env("PH_SOCK", &self.cfg.sock_path).env("PH_PANE", &p.name).env("PH_CLICK", "1").env_remove("PH_PLUGIN");
        if Path::new(&h.folder).is_dir() {
            cmd.current_dir(&h.folder);
        }
        let child = cmd.stdout(Stdio::null()).stderr(Stdio::piped()).spawn();
        if let Ok(c) = &child {
            self.pages.retain(|p| proc::start_time(p.0).is_some());
            self.pages.push((c.id() as i32, h.pane));
        }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let why = match child.and_then(|c| c.wait_with_output()) {
                Ok(o) if o.status.success() => return,
                Ok(o) => String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or_default().to_string(),
                Err(e) => e.to_string(),
            };
            let _ = tx.send(Msg::Say("not opened", why));
        });
    }
}

/// The file on this Mac that a link leads to, and the line it names, or 0. A path that is no
/// `file:` address is one from the folder of the pane's program.
fn file_of(uri: &[u8], folder: &str) -> Option<(PathBuf, u32)> {
    let uri = std::str::from_utf8(uri).ok()?;
    let path = match uri.strip_prefix("file:") {
        Some(p) => match p.strip_prefix("//") {
            Some(p) => p.strip_prefix("localhost").unwrap_or(p),
            None => p,
        },
        None if uri.contains("://") => return None,
        None => uri,
    };
    // What is left of an address with a host begins with that.
    if path.is_empty() || uri.starts_with("file:") && !path.starts_with('/') {
        return None;
    }
    let is = |path: &str| {
        let name = decoded(path);
        let file = Path::new(folder).join(OsStr::from_bytes(&name));
        (!name.iter().any(u8::is_ascii_control) && file.is_file()).then_some(file)
    };
    // The whole of it first: a name may end in what looks like a line.
    is(path).map(|f| (f, 0)).or_else(|| {
        let (path, line) = path.rsplit_once('#').or_else(|| path.rsplit_once(':'))?;
        Some((is(path)?, line.trim_start_matches('L').parse().ok()?))
    })
}

/// `%20` and the like as the bytes they stand for.
fn decoded(path: &str) -> Vec<u8> {
    let (mut rest, mut out) = (path.as_bytes(), Vec::new());
    while let [c, after @ ..] = rest {
        let hex = |i: usize| after.get(i).and_then(|c| (*c as char).to_digit(16));
        let byte = hex(0).zip(hex(1)).filter(|_| *c == b'%').map(|(h, l)| (h * 16 + l) as u8);
        out.push(byte.unwrap_or(*c));
        rest = if byte.is_some() { &after[2..] } else { after };
    }
    out
}
