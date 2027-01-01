// The threads of the talk with the phantom. The window of that talk has them, with their names, pins and order, and says
// them on its feed (feed.rs): ph shows them in the sidebar, and hands it what `ph thread` and the keys there ask for. So they
// are kept in one place only, and go from here with that window. Not here: the lines and keys of the sidebar (list.rs).
use super::Core;
use super::feed::short;
use super::list::{Line, span};
use super::views::id_of;
use crate::clock::{self, Instant};
use crate::draw::{self, Brush};
use crate::layout::PaneId;
use crate::look;
use crate::proto::{Reply, Req, ThreadSaid, frame};
use crate::state::State;
use crate::vt::Style;
use serde_json::{Value, json};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

/// So long the window has to say what came of something. It answers at once, unless it hangs.
const PATIENCE: Duration = Duration::from_secs(5);
const MOST: usize = 1000;
/// Letters of a thread that are kept to search in, the last ones.
const WORDS: usize = 200_000;
const NONE: &str = "no window with threads is open. The chat window of the phantom has them";

#[derive(Clone, Default)]
pub(super) struct Thread {
    id: String,
    name: String,
    state: State,
    since: i64,
    /// Its place among the pinned ones, or 0.
    pin: usize,
    hue: usize,
    open: bool,
    text: String,
}

/// Whoever ran `ph thread` and waits for what came of it.
type Waits = SyncSender<Option<Reply>>;

pub(super) struct Talk {
    threads: Vec<Thread>,
    /// So many can be pinned.
    pins: usize,
    /// The pane that the window is in, by its name.
    pane: String,
    /// What it was asked and has not answered: nobody waits for what came from a key.
    asked: Vec<(u64, Instant, Option<Waits>)>,
    next: u64,
    /// Goes up with each change, so that the sidebar is drawn anew only then.
    pub(super) news: u64,
}

impl Talk {
    /// It ends, so what it was asked has no answer any more.
    pub(super) fn gone(self) {
        self.asked.into_iter().filter_map(|a| a.2).for_each(|r| _ = r.send(Some(Reply::err("the window with the threads has closed, and has not said whether it was done"))));
    }
}

fn line_id(thread: &str) -> PaneId {
    id_of(&format!("thread {thread}"))
}

impl Core {
    pub(super) fn talk(&self) -> Option<&Talk> {
        self.feeds.iter().find_map(|f| f.talk.as_ref())
    }

    /// `threads` of a feed: all there are. One without `text` keeps the words that it had.
    pub(super) fn feed_threads(&mut self, i: usize, r: &Req) -> Result<(), String> {
        if self.feeds.iter().enumerate().any(|(n, f)| n != i && f.talk.is_some()) {
            return Err("another window has the threads".into());
        }
        if r.threads.len() > MOST {
            return Err(format!("at most {MOST} threads"));
        }
        let had = self.feeds[i].talk.take();
        let words = |t: &ThreadSaid| match &t.text {
            Some(w) => w.chars().skip(w.chars().count().saturating_sub(WORDS)).map(|c| if c.is_control() { ' ' } else { c }).collect(),
            None => had.iter().flat_map(|h| &h.threads).find(|h| h.id == t.id).map_or(String::new(), |h| h.text.clone()),
        };
        let one = |t: &ThreadSaid| Thread { id: short(&t.id, 60), name: short(&t.name, 60), state: State::of(&t.state).unwrap_or(State::Idle), since: t.since, pin: t.pin, hue: t.hue, open: t.open, text: words(t) };
        let mut threads: Vec<Thread> = r.threads.iter().filter(|t| !t.id.is_empty()).map(one).collect();
        // The pinned ones in the order of their lines, then the others by when somebody last wrote in them.
        threads.sort_by_key(|t| (if t.pin == 0 { usize::MAX } else { t.pin }, -t.since));
        let (asked, next, news) = had.map_or((vec![], 1, 0), |h| (h.asked, h.next, h.news));
        let pane = self.feeds[i].pane.clone();
        self.feeds[i].talk = Some(Talk { threads, pins: r.a.max(0) as usize, pane, asked, next, news: news + 1 });
        Ok(())
    }

    /// `did` of a feed: what came of what it was asked, or why it was not done (`no`).
    pub(super) fn feed_did(&mut self, i: usize, r: &Req) -> Result<(), String> {
        let talk = self.feeds[i].talk.as_mut().ok_or("say the threads first")?;
        let at = talk.asked.iter().position(|a| a.0 == r.n).ok_or(format!("nothing was asked with n {}", r.n))?;
        let no = short(&r.no, 300);
        match talk.asked.remove(at).2 {
            Some(reply) => _ = reply.send(Some(if no.is_empty() { Reply::text(short(&r.text, 300)) } else { Reply::err(no) })),
            None if !no.is_empty() => self.say("threads", no),
            None => {}
        }
        Ok(())
    }

    /// `side` of a feed: he pressed a key for the list of the threads in that window, so the sidebar shows it and has the keys.
    pub(super) fn feed_side(&mut self, i: usize) -> Result<(), String> {
        let (talk, pane) = (&self.feeds[i].talk, self.focus().and_then(|f| self.panes.get(&f)));
        if talk.is_none() || self.list.is_some() || self.popup.is_some() || self.side_keys.is_some() || pane.is_none_or(|p| p.name != self.feeds[i].pane) {
            return Err("only the window that has the threads and the keys may lead to their list".into());
        }
        if !self.side_threads() {
            self.flip_side();
        }
        self.toggle_side();
        Ok(())
    }

    fn ask_talk(&mut self, what: &[String], reply: Option<Waits>) {
        let Some(f) = self.feeds.iter_mut().find(|f| f.talk.is_some()) else {
            return match reply {
                Some(r) => _ = r.send(Some(Reply::err(NONE))),
                None => self.say("threads", NONE.into()),
            };
        };
        let (id, sub, Some(talk)) = (f.sub.id, &f.sub, &mut f.talk) else { return };
        let n = talk.next;
        talk.next += 1;
        talk.asked.push((n, Instant::now() + PATIENCE, reply));
        if !sub.push(&frame(b'E', json!({"event": "thread", "n": n, "do": what}).to_string().as_bytes())) {
            self.feed_gone(id);
        }
    }

    /// `ph thread`: without words the list.
    pub(super) fn thread(&mut self, r: Req, reply: Waits) {
        if r.argv.is_empty() {
            let all = |t: &Talk| t.threads.iter().map(|t| json!({"id": t.id, "name": t.name, "pin": if t.pin > 0 { json!(t.pin) } else { Value::Null }, "state": t.state.word(), "since": t.since})).collect::<Vec<_>>();
            let _ = reply.send(Some(self.talk().map_or_else(|| Reply::err(NONE), |t| Reply::text(json!(all(t)).to_string()))));
        } else if let Err(e) = self.may(&r, None) {
            let _ = reply.send(Some(self.refuse("thread", "", "", e)));
        } else {
            self.ask_talk(&r.argv, Some(reply));
        }
    }

    pub(super) fn threads_due(&self) -> Option<Instant> {
        self.talk()?.asked.iter().map(|a| a.1).min()
    }

    pub(super) fn threads_late(&mut self, now: Instant) {
        for t in self.feeds.iter_mut().filter_map(|f| f.talk.as_mut()) {
            for (_, _, reply) in t.asked.extract_if(.., |a| a.1 <= now) {
                let _ = reply.map(|r| r.send(Some(Reply::err("the window with the threads does not answer. Look with ph thread whether it was done"))));
            }
        }
    }

    // ---- in the sidebar ----

    /// Which thread a line there is: empty for the main one.
    pub(super) fn thread_at(&self, line: PaneId) -> Option<&str> {
        let talk = self.talk()?;
        if line == line_id("") { Some("") } else { talk.threads.iter().find(|t| line_id(&t.id) == line).map(|t| &*t.id) }
    }

    /// The line of the one that is open in the window.
    pub(super) fn thread_front(&self) -> PaneId {
        line_id(self.talk().and_then(|t| t.threads.iter().find(|t| t.open)).map_or("", |t| &t.id))
    }

    /// By its name, for the snapshot.
    pub(super) fn thread_name(&self, line: PaneId) -> Option<String> {
        let id = self.thread_at(line)?;
        let name = self.talk()?.threads.iter().find(|t| t.id == id).map_or("main", |t| &t.name);
        Some(format!("thread {name}"))
    }

    /// Enter: the window shows it, and has the keys.
    pub(super) fn open_thread(&mut self, line: PaneId) {
        let Some(id) = self.thread_at(line).map(String::from) else { return };
        let pane = self.talk().and_then(|t| self.panes.values().find(|p| p.name == t.pane)).map(|p| p.id);
        self.ask_talk(&["show".into(), id], None);
        if let Some(pane) = pane {
            self.close_popup();
            self.focus_pane(pane);
        }
    }

    /// `p`: a line of its own, or none any more.
    pub(super) fn pin_thread(&mut self, line: PaneId) {
        let Some(id) = self.thread_at(line).map(String::from) else { return };
        if id.is_empty() {
            return self.say("threads", "the main thread always has its line".into());
        }
        let pinned = self.talk().is_some_and(|t| t.threads.iter().any(|t| t.id == id && t.pin > 0));
        self.ask_talk(&[if pinned { "unpin" } else { "pin" }.into(), id], None);
    }

    /// The main one, those that are pinned under a heading of their own, and the others. With words typed those that have them all, and where.
    pub(super) fn thread_lines(&self, at: PaneId, filter: &str, b: &Brush) -> Vec<Line> {
        let Some(talk) = self.talk() else { return vec![] };
        let (plain, front) = (draw::fg, self.thread_front());
        let bold = |ink| Style { bold: true, ..plain(ink) };
        let head = |name: &str, n: String| Line { head: true, text: vec![(format!(" {name}"), bold(draw::DIM))], right: vec![(n, plain(draw::DIM))], ..Default::default() };
        let row = |t: &Thread| {
            let (id, waits) = (line_id(&t.id), t.state == State::Blocked);
            let wash = if id == at { 2 } else { (id == front) as u8 };
            // Ghostty has the signs of Nerd Fonts built in. Elsewhere one may be missing, so there it is a letter.
            let pin = if t.pin == 0 { "   " } else if b.shader { " \u{f08d} " } else { " p " };
            let ink = if wash > 0 || waits { draw::BRIGHT } else { draw::NAME };
            let text = vec![(pin.into(), plain(look::THEME[t.hue % look::THEME.len()])), (format!("{} ", b.mark(t.state)), b.state(t.state)), (t.name.clone(), bold(ink))];
            Line { pane: Some(id), text, right: vec![(span((clock::epoch() - t.since).max(0) as u64), if waits { b.state(t.state) } else { plain(draw::GREY) })], wash, ..Default::default() }
        };
        let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
        if !words.is_empty() {
            let has = |t: &Thread, w: &String| t.name.to_lowercase().contains(w) || t.id == *w || found(&t.text, w).is_some();
            let all: Vec<&Thread> = talk.threads.iter().filter(|t| words.iter().all(|w| has(t, w))).collect();
            let mut out = vec![head("found", all.len().to_string())];
            for t in all {
                let line = row(t);
                let says = words.iter().find_map(|w| found(&t.text, w)).map(|s| Line { text: vec![(format!("     {s}"), plain(draw::DIM))], right: vec![], ..line.clone() });
                out.push(line);
                out.extend(says);
            }
            return out;
        }
        let id = line_id("");
        let wash = if id == at { 2 } else { (id == front) as u8 };
        let mut out = vec![Line { pane: Some(id), text: vec![("   ".into(), Style::default()), (if b.ascii { "0 " } else { "φ " }.into(), plain(look::THEME[0])), ("Main".into(), bold(draw::BRIGHT))], wash, ..Default::default() }];
        let (pinned, others): (Vec<&Thread>, Vec<&Thread>) = talk.threads.iter().partition(|t| t.pin > 0);
        for (name, all, n) in [("pinned", &pinned, format!("{} of {}", pinned.len(), talk.pins)), ("threads", &others, others.len().to_string())] {
            if !all.is_empty() {
                out.extend([Line::default(), head(name, n)]);
                out.extend(all.iter().map(|t| row(t)));
            }
        }
        out
    }
}

/// Where a word stands last in a text, with the 2 words before it and some after it.
fn found(text: &str, word: &str) -> Option<String> {
    let low = text.to_lowercase();
    let at = low[..low.rfind(word)?].chars().count();
    let all: Vec<char> = text.chars().collect();
    let from = (0..at.min(all.len())).rev().filter(|i| all[*i] == ' ').nth(2).map_or(0, |i| i + 1);
    Some(all[from..].iter().take(80).collect())
}
