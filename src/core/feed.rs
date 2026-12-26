// Programs that stay connected (`ph feed`) and what each shows in ph while it does: what it
// sets is not saved, and goes with the connection. Not here: the connection (server.rs, stream.rs).
use super::Core;
use super::views::id_of;
use crate::layout::PaneId;
use crate::plug;
use crate::proto::{self, Reply, Req, frame};
use crate::stream::{self, Sub};
use std::os::unix::net::UnixStream;

pub(super) struct Feed {
    sub: Sub,
    /// Empty for one that only listens.
    name: String,
    /// What its entry in the sidebar says at the right, if it has one.
    entry: Option<String>,
    /// What it says on the status line, while ph has nothing to say there.
    line: String,
}

/// What a program says, as a row can show it.
fn short(s: &str, most: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(most).collect()
}

impl Core {
    /// The first request of a connection. One of each name, so that two never fight over a line.
    pub(super) fn begin_feed(&mut self, r: &Req, conn: Option<(u64, UnixStream)>) -> Option<Reply> {
        let Some((id, sock)) = conn else { return Some(Reply::err("feed needs a connection")) };
        if !r.name.is_empty() && self.feeds.iter().any(|f| f.name == r.name) {
            return Some(Reply::err(format!("a feed {} is connected already", r.name)));
        }
        let Some(sub) = stream::start(id, None, sock, self.cfg.client_buffer, usize::MAX) else { return Some(Reply::err("cannot start stream")) };
        sub.push(&frame(b'J', &serde_json::to_vec(&Reply { ok: true, v: proto::PROTO, ..Default::default() }).unwrap_or_default()));
        self.feeds.push(Feed { sub, name: r.name.clone(), entry: None, line: String::new() });
        None
    }

    /// Each one after it. Only what is wrong is answered.
    pub(super) fn feed(&mut self, id: u64, r: Result<Box<Req>, String>) {
        let Some(f) = self.feeds.iter_mut().find(|f| f.sub.id == id) else { return };
        let done = r.and_then(|r| match r.op.as_str() {
            _ if f.name.is_empty() => Err("a feed without a name only listens".into()),
            "entry" => {
                f.entry = Some(short(&r.text, 12));
                Ok(())
            }
            "status" => {
                f.line = short(&r.text, 60);
                Ok(())
            }
            other => Err(format!("a feed has no op {other:?}")),
        });
        if let Err(e) = done {
            let e = frame(b'J', &serde_json::to_vec(&Reply::err(e)).unwrap_or_default());
            // One that has read nothing for 8 MB is not there.
            if !self.feeds.iter().any(|f| f.sub.id == id && f.sub.push(&e)) {
                self.feed_gone(id);
            }
        }
    }

    pub(super) fn feed_gone(&mut self, id: u64) {
        if let Some(i) = self.feeds.iter().position(|f| f.sub.id == id) {
            self.feeds.remove(i).sub.close();
        }
    }

    /// What they say on the status line, each after its name.
    pub(super) fn feed_lines(&self) -> Vec<(String, String)> {
        self.feeds.iter().filter(|f| !f.line.is_empty()).map(|f| (f.name.clone(), f.line.clone())).collect()
    }

    // ---- its entry in the sidebar ----

    /// The entries by name, each with the number of its line and what it says.
    pub(super) fn feed_entries(&self) -> Vec<(PaneId, String, String)> {
        let mut all: Vec<_> = self.feeds.iter().filter_map(|f| Some((id_of(&format!("feed {}", f.name)), f.name.clone(), f.entry.clone()?))).collect();
        all.sort_by(|a, b| a.1.cmp(&b.1));
        all
    }

    pub(super) fn feed_of(&self, id: PaneId) -> Option<String> {
        self.feed_entries().into_iter().find(|e| e.0 == id).map(|e| e.1)
    }

    /// Enter on it opens the view of the plugin with that name.
    pub(super) fn press_feed(&mut self, name: &str) {
        let opened = plug::read(&self.dir().unwrap_or_default(), name).and_then(|p| self.open_plugin(&p));
        if let Err(e) = opened {
            self.say(name, e);
        }
    }
}
