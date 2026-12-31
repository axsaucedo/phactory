// Codex asks about hooks that are new or changed, and says how many and not which. What each one runs stands behind its "Review hooks", so ph
// opens that, reads them one by one and puts them on the card (dialog.rs). From there no key leads back to the question: Escape goes on
// without the trust. So ph stays on that page, whose own keys trust all or none, as Codex 0.180.0 draws it, seen on 31 December 2026.
// None of the keys here answers anything. A yes is pressed only after ph has read them all once more.
// Codex cuts a command after 3 rows. ph's own hook is longer than that in most panes, so its rest comes from the command line of that Codex.
// Rejected: to make the pane wider for the reading, which would do for any hook, but changes sizes under whoever comes to it. And to read the hooks from Codex's files, since they also come from its command line, from plugins and from the project.
use super::Core;
use super::answers::Effect;
use super::dialog::{Shown, secret};
use super::tell::HIS;
use crate::clock::Instant;
use crate::input;
use crate::layout::PaneId;
use crate::permit;
use crate::proc;
use crate::screen::screen_text;
use crate::told;
use std::time::Duration;

/// How often the screen is looked at while ph reads there, how long one key may take, and all of the reading. The Floor waits 60 s to hear of a yes.
pub(super) const STEP: Duration = Duration::from_millis(150);
const TAKES: Duration = Duration::from_secs(8);
const READS: Duration = Duration::from_secs(40);
/// More than this nobody reads on a card, nor how many there may be.
const LONGEST: usize = 6000;
const MOST: usize = 12;

const LIST: &str = "t trust all · enter review · esc close";
/// The same page once nothing is new any more. Its column "Review" is gone then.
const DONE: &str = "enter details · esc close";
const UNREADABLE: &str = "ph couldn't read the hooks again, so your yes pressed nothing. Answer in the tab.";
const THERE: &str = "You were in its tab, so your yes pressed nothing. Answer there.";
const LONGER: &str = "Codex shows only the start of the long command. ph took the rest from how this Codex was started.";
const CHANGED: &str = "A hook has changed since this card was made, so your yes pressed nothing. Read it again and answer.";

pub(super) enum Page {
    /// The question itself, with the mark at "Review hooks".
    Asks,
    /// Each event with its name, how many of its hooks are new, and whether the mark is there. How many are new in all, and whether there are more rows.
    List(Vec<(String, usize, bool)>, usize, bool),
    /// The hooks of one event: whether each is new and has the mark, and all that the page says of the marked one. None if it is not whole.
    Hooks(String, Vec<(bool, bool)>, String),
    /// Nothing is new there any more.
    Trusted,
}

/// What stands on the screen, or None if it is anything else or not whole.
pub(super) fn page(screen: &str) -> Option<Page> {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let last = rows.iter().rposition(|r| !r.is_empty())?;
    let at = |row: &str| rows.iter().position(|r| *r == row).filter(|_| rows.iter().filter(|r| **r == row).count() == 1);
    let cells = |r: &str| r.strip_prefix("› ").or(r.strip_prefix("  ")).map(|c| (r.starts_with('›'), c.to_string()));
    let counted = rows.iter().any(|r| r.trim().ends_with("new or changed."));
    match rows[last].trim() {
        // The page of an event without hooks, which the host user can open. It is none of ph's to read, and what was read stays for the list.
        "esc back" if at("  No hooks installed for this event.").is_some() => Some(Page::Hooks(String::new(), Vec::new(), String::new())),
        "enter confirm · esc skip" => ["  Hooks need review", "› 1. Review hooks", "  2. Trust all and continue", "  3. Continue without trusting (hooks won't run)"].iter().all(|r| at(r).is_some() && counted).then_some(Page::Asks),
        "t trust · esc back" => {
            let none = || Some(Page::Hooks(String::new(), Vec::new(), String::new()));
            let event = rows[..last].iter().enumerate().find_map(|(i, r)| r.strip_prefix("  ")?.strip_suffix(" hooks").filter(|e| e.chars().all(|c| c.is_ascii_alphabetic())).map(|e| (i, e)));
            let from = rows.iter().position(|r| r.starts_with("  Event  "));
            let to = from.and_then(|f| Some(f + rows[f..last].iter().position(|r| r.starts_with("  Trust  "))?));
            let (Some((head, event)), Some(from), Some(to)) = (event, from, to) else { return none() };
            let all: Vec<(bool, bool)> = rows[..from].iter().filter_map(|r| cells(r)).filter(|c| c.1.starts_with('[')).map(|(marked, c)| (c.starts_with("[!]"), marked)).collect();
            let text = rows[from..=to].join("\n");
            let whole = rows[from].split_whitespace().nth(1) == Some(event) && text.contains("\n  Command  ") && all.iter().filter(|h| h.1).count() == 1;
            // Codex shows 3 rows of a command, and … at the end of the third if there is more. That one stays in the text (whole()).
            let long = rows[from..to].iter().position(|r| r.starts_with("  Command  ")).map(|c| from + c + 2).filter(|r| *r < to && rows[*r].starts_with("            ") && rows[*r].matches('…').count() == 1 && rows[*r].ends_with('…'));
            let cut = rows[head..=last].iter().enumerate().filter(|(i, _)| Some(head + i) != long).any(|(_, r)| r.contains('…') || r.ends_with("...") || r.trim_start().starts_with(['↑', '↓']));
            if whole && !cut { Some(Page::Hooks(event.into(), all, text)) } else { none() }
        }
        end if end.ends_with("esc close") => {
            let head = at("  Lifecycle hooks from config and enabled plugins.")?;
            let table = head + rows[head..].iter().position(|r| r.split_whitespace().take(3).eq(["Event", "Installed", "Active"]))?;
            let review = rows[table].split_whitespace().nth(3) == Some("Review");
            let new = rows[head..table].iter().find_map(|r| r.trim().strip_prefix("⚠ ")?.split_once(' ').filter(|n| n.1.starts_with("hook"))?.0.parse().ok());
            let Some(new) = new.filter(|_| review && end == LIST) else { return (!review && end == DONE && rows[head..table].iter().all(|r| !r.contains("review"))).then_some(Page::Trusted) };
            let event = |r: &&str| {
                let (marked, c) = cells(r)?;
                let w: Vec<&str> = c.split_whitespace().collect();
                Some((w.first()?.to_string(), w.get(3)?.parse().ok()?, marked)).filter(|_| w[1].parse::<usize>().is_ok())
            };
            let events: Vec<_> = rows[table..last].iter().filter_map(event).collect();
            let more = rows[table..last].iter().any(|r| r.trim() == "↓");
            (events.iter().filter(|e| e.2).count() == 1).then_some(Page::List(events, new, more))
        }
        _ => None,
    }
}

/// The page of ph's own hook where its command is cut, with the whole command, as this Codex was started with it. All other rows have to be those of
/// that hook, each at its place, so that no word of a stranger's can stand for its source. Any other one stays cut, and has no yes.
fn whole(text: &str, own: Option<String>) -> Option<String> {
    let own = own?;
    let rows: Vec<&str> = text.lines().collect();
    let [event, matcher, source, one, two, three, mode, timeout, trust] = rows[..] else { return None };
    let fits = [event, matcher, source, mode] == ["  Event     PreToolUse", "  Matcher   ^Bash$", "  Source    Session flags - /<session-flags>/config.toml", "  Mode      Sync"];
    let fits = fits && timeout == format!("  Timeout   {}s", permit::HOLD) && trust.starts_with("  Trust     ");
    let bare = |s: &str| s.split_whitespace().collect::<String>();
    let seen = bare(one.strip_prefix("  Command   ")?) + &bare(two.strip_prefix("            ")?) + &bare(three.strip_prefix("            ")?.strip_suffix('…')?);
    // At least to the name of what it runs.
    (fits && seen.contains("hook--readcodex") && bare(&own).starts_with(&seen)).then(|| [event, matcher, source, &format!("  Command   {own}"), mode, timeout, trust].join("\n"))
}

/// Their yes, until all has been read once more.
struct Given {
    id: String,
    code: String,
    line: String,
}

/// What has to stand there after a key of ph's, before the next one goes out: another key at the same page could answer it.
enum Want {
    List,
    /// The list with the mark at this event, or at one that is none of these.
    At(String),
    Beyond(Vec<String>),
    /// The page of this event, with the mark at this one.
    Hooks(String, usize),
    Trusted,
    Gone,
}

impl Want {
    fn met(&self, page: &Page) -> bool {
        let marked = |events: &[(String, usize, bool)]| events.iter().find(|e| e.2).map(|e| e.0.clone()).unwrap_or_default();
        match (self, page) {
            (Want::List, Page::List(..)) | (Want::Trusted, Page::Trusted) => true,
            (Want::At(e), Page::List(events, ..)) => marked(events) == *e,
            (Want::Beyond(old), Page::List(events, ..)) => !old.contains(&marked(events)),
            // One that is not whole says so itself, and has no event.
            (Want::Hooks(e, i), Page::Hooks(event, all, _)) => all.is_empty() || event == e && all.get(*i).is_some_and(|h| h.1),
            _ => false,
        }
    }
}

/// What ph has read of the hooks in a pane.
#[derive(Default)]
pub(super) struct Reading {
    /// The event, which of its hooks, and what its page says.
    seen: Vec<(String, usize, String)>,
    /// How many rows the mark went down in the list, and the event where it began, for the way back.
    down: usize,
    top: String,
    /// What the last key leads to, and when it went out.
    pressed: Option<(Want, Instant)>,
    /// The last look. Only a screen that stands there twice counts: a frame may be drawn by half.
    last: String,
    began: Option<Instant>,
    /// How many new hooks the list says that the event has whose page is open.
    says: usize,
    /// All of them as the card shows them, once they are read.
    whole: Option<String>,
    /// Why there is no yes, for good: ph could not read all, or the host user came to the pane. Nothing more is pressed then.
    over: bool,
    given: Option<Given>,
    /// One of them cannot stand on a card, so ph goes back to the list and leaves it there.
    unfit: bool,
    trusted: bool,
    changed: bool,
    /// Codex cuts one of them, and ph had the rest from its command line.
    longer: bool,
}

enum Step {
    Wait,
    Press(Vec<&'static str>, Want),
    /// All are read, just now.
    Read(String),
    /// It cannot be read, or is no longer there.
    Fail,
}

impl Reading {
    pub(super) fn reads(&self) -> bool {
        !self.over && (self.whole.is_none() || self.given.is_some() || self.trusted)
    }

    /// `own`: the whole command of the hook that ph gave this Codex.
    fn step(&mut self, screen: &str, own: &dyn Fn() -> Option<String>) -> Step {
        let twice = std::mem::replace(&mut self.last, screen.into()) == screen;
        let late = self.pressed.as_ref().is_some_and(|p| p.1.elapsed() > TAKES) || self.began.get_or_insert_with(Instant::now).elapsed() > READS;
        let wait = if late { Step::Fail } else { Step::Wait };
        let Some(page) = page(screen).filter(|p| twice && self.pressed.as_ref().is_none_or(|w| w.0.met(p))) else { return wait };
        if late {
            return Step::Fail;
        }
        match page {
            Page::Trusted if self.trusted => Step::Press(vec!["Escape"], Want::Gone),
            Page::Asks if self.pressed.is_none() && self.given.is_none() => Step::Press(vec!["Enter"], Want::List),
            Page::Trusted | Page::Asks => Step::Fail,
            Page::Hooks(event, all, text) => {
                let at = all.iter().position(|h| h.1).unwrap_or(0);
                let cut = text.contains('…');
                let text = if cut { whole(&text, own().filter(|_| all.len() == 1)).unwrap_or_default() } else { text };
                self.unfit |= text.is_empty();
                self.longer |= cut;
                // Its command may have a password in it, and what a card says is kept in files.
                let command = text.split_once("\n  Command  ").map_or("", |t| t.1);
                let joined = command.lines().map(str::trim).collect::<String>();
                self.unfit |= all.iter().filter(|h| h.0).count() != self.says || secret(command) || secret(&joined);
                let known = |seen: &[(String, usize, String)], i: usize| seen.iter().any(|s| s.0 == event && s.1 == i);
                if !self.unfit && all[at].0 && !known(&self.seen, at) {
                    self.seen.push((event.clone(), at, text));
                }
                match (0..all.len()).find(|i| all[*i].0 && !known(&self.seen, *i)).filter(|_| !self.unfit) {
                    Some(to) => Step::Press(vec![if to < at { "Up" } else { "Down" }; to.abs_diff(at)], Want::Hooks(event, to)),
                    None => Step::Press(vec!["Escape"], Want::List),
                }
            }
            Page::List(events, new, more) => {
                let left = |e: &(String, usize, bool)| self.seen.iter().filter(|s| s.0 == e.0).count() < e.1;
                let at = events.iter().position(|e| e.2).unwrap_or(0);
                if self.top.is_empty() {
                    self.top = events[at].0.clone();
                }
                if self.unfit || new > MOST || self.seen.len() > new {
                    Step::Fail
                } else if self.seen.len() == new {
                    let all: Vec<&str> = self.seen.iter().map(|s| s.2.as_str()).collect();
                    let head = if new == 1 { "1 hook is new or changed.".into() } else { format!("{new} hooks are new or changed.") };
                    let text = format!("  Hooks need review\n  {head}\n\n{}", all.join("\n\n"));
                    if text.len() > LONGEST { Step::Fail } else { Step::Read(text) }
                } else if left(&events[at]) {
                    self.says = events[at].1;
                    // The mark begins at the first one there.
                    Step::Press(vec!["Enter"], Want::Hooks(events[at].0.clone(), 0))
                } else if let Some(to) = (at..events.len()).find(|i| left(&events[*i])) {
                    self.down += to - at;
                    Step::Press(vec!["Down"; to - at], Want::At(events[to].0.clone()))
                } else if more {
                    self.down += events.len() - at;
                    Step::Press(vec!["Down"; events.len() - at], Want::Beyond(events.into_iter().map(|e| e.0).collect()))
                } else {
                    Step::Fail
                }
            }
        }
    }
}

impl Core {
    /// Goes on with the reading of new hooks, a key at a time, wherever the host user is not. If they come to such a pane, ph lets go of it at
    /// once: it presses nothing more there, and the card has no yes.
    pub(super) fn read_hooks(&mut self) {
        let asks = self.panes.values().filter(|p| p.at_prompt() && matches!(page(&screen_text(&p.term)), Some(Page::Asks))).map(|p| p.id);
        let all: Vec<PaneId> = asks.chain(self.permits.hooks.keys().copied()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for id in all {
            if !self.panes.get(&id).is_some_and(|p| p.exit.is_empty() && self.fg_info(p).agent.is_some_and(|a| a.1 == "codex")) {
                if let Some(mut r) = self.permits.hooks.remove(&id) {
                    self.let_go(&mut r, UNREADABLE);
                }
                continue;
            }
            let screen = screen_text(&self.panes[&id].term);
            let theirs = self.they_are_at(id);
            let mut r = match self.permits.hooks.remove(&id) {
                // What was read counts for its list alone, also that ph let go of it. The question itself is a new one, but for a reading that
                // never came further than that.
                Some(r) if r.over && r.top.is_empty() || r.reads() || !matches!(page(&screen), Some(Page::Asks)) => r,
                _ if theirs => continue,
                _ => Reading::default(),
            };
            if theirs && r.reads() {
                self.let_go(&mut r, THERE);
            }
            if !r.reads() {
                // It is kept for as long as one of those pages is there.
                if page(&screen).is_some() {
                    self.permits.hooks.insert(id, r);
                }
                continue;
            }
            let own = || self.fg_info(&self.panes[&id]).agent.and_then(|a| told::codex_whole(&proc::argv(a.0)));
            match r.step(&screen, &own) {
                Step::Wait => {}
                Step::Press(keys, want) => {
                    if self.press_there(id, &keys).is_err() {
                        self.let_go(&mut r, UNREADABLE);
                    } else if matches!(want, Want::Gone) {
                        continue;
                    }
                    r.pressed = Some((want, Instant::now()));
                }
                Step::Fail => self.let_go(&mut r, UNREADABLE),
                Step::Read(text) => {
                    let same = r.whole.as_ref() == Some(&text);
                    if let Some(g) = r.given.take() {
                        if same {
                            self.permits.dialogs.iter_mut().filter(|d| d.code == g.code).for_each(|d| d.left = None);
                            match self.press_answer(&g.id, "1", id, &["t"], &g.line, Effect::Left(g.code.clone())) {
                                Ok(()) => (r.trusted, r.pressed, r.began) = (true, Some((Want::Trusted, Instant::now())), None),
                                Err(e) => {
                                    self.permits.dialogs.iter_mut().filter(|d| d.code == g.code).for_each(|d| (d.given, d.failed) = (false, e.clone()));
                                    self.answer_entered(&g.id, Err(&e), false);
                                }
                            }
                        } else {
                            self.not_pressed(&g, CHANGED);
                            r.changed = true;
                        }
                    }
                    r.whole = Some(text);
                }
            }
            self.permits.hooks.insert(id, r);
        }
    }

    fn let_go(&mut self, r: &mut Reading, why: &str) {
        r.over = true;
        if let Some(g) = r.given.take() {
            self.not_pressed(&g, why);
        }
    }

    /// Nothing comes of their yes, and the Floor hears why. What stands there now gets a card of its own.
    fn not_pressed(&mut self, g: &Given, why: &str) {
        self.permits.dialogs.retain(|d| d.code != g.code);
        self.answer_entered(&g.id, Err(why), false);
    }

    /// They see that pane, or typed there a moment ago.
    fn they_are_at(&self, id: PaneId) -> bool {
        self.sees(id) || self.panes[&id].typed_lately(HIS).is_some()
    }

    fn press_there(&mut self, id: PaneId, keys: &[&'static str]) -> Result<(), String> {
        self.panes[&id].hears()?;
        for k in keys.iter().filter_map(|k| input::named_key(k)) {
            let sent = self.type_into(id, false, true, |p| input::encode_for(&p.term, &k));
            if !sent.ok {
                return Err(sent.err);
            }
        }
        Ok(())
    }

    /// What the card says where it shows more of a command than the page.
    pub(super) fn longer(&self, id: PaneId) -> &'static str {
        if self.permits.hooks.get(&id).is_some_and(|r| r.longer && !r.over) { LONGER } else { "" }
    }

    /// The question with what ph has read, or None while it reads.
    pub(super) fn with_hooks(&self, id: PaneId, d: Shown) -> Option<Shown> {
        match self.permits.hooks.get(&id) {
            Some(r) if r.reads() => None,
            Some(Reading { over: false, whole: Some(text), changed, .. }) if d.trusts_all() => Some(d.read(text, if *changed { CHANGED } else { "" })),
            _ => Some(d.unread()),
        }
    }

    /// Their yes to all of them: ph reads each once more, and presses it only if they are what the card said.
    pub(super) fn trust_hooks(&mut self, id: PaneId, req: &str, code: &str, line: &str) -> Result<(), String> {
        let r = self.permits.hooks.get(&id).filter(|r| !r.over && r.whole.is_some() && !r.reads()).ok_or("ph has not read these hooks; nothing was answered")?;
        let (up, top) = (vec!["Up"; r.down], r.top.clone());
        if self.they_are_at(id) {
            return Err(THERE.into());
        }
        // A yes that comes back with an error is not kept, so it can press nothing later.
        self.press_there(id, &up)?;
        let whole = self.permits.hooks.remove(&id).and_then(|r| r.whole);
        let given = Some(Given { id: req.into(), code: code.into(), line: line.into() });
        self.permits.hooks.insert(id, Reading { whole, given, top: top.clone(), pressed: Some((Want::At(top), Instant::now())), ..Reading::default() });
        self.permits.dialogs.iter_mut().filter(|d| d.code == code).for_each(|d| d.given = true);
        Ok(())
    }
}
