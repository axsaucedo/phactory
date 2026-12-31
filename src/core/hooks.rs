// Codex asks about hooks that are new or changed, and says how many and not which. What each one runs stands behind its "Review hooks", so ph
// opens that, reads them one by one and puts them on the card (dialog.rs). From there no key leads back to the question: Escape goes on
// without the trust. So ph stays on that page, whose own keys trust all or none, as Codex 0.180.0 draws it, seen on 31 December 2026.
// None of the keys here answers anything. A yes is pressed only after ph has read them all once more.
// Rejected: to read the hooks from Codex's files, since they also come from its command line, from plugins and from the project.
use super::Core;
use super::answers::Effect;
use super::dialog::{Shown, secret};
use super::tell::HIS;
use crate::clock::Instant;
use crate::input;
use crate::layout::PaneId;
use crate::screen::screen_text;
use std::time::Duration;

/// How often the screen is looked at while ph reads there, and how long one key may take.
pub(super) const STEP: Duration = Duration::from_millis(250);
const TAKES: Duration = Duration::from_secs(8);
/// More than this nobody reads on a card, nor how many there may be.
const LONGEST: usize = 6000;
const MOST: usize = 12;

const LIST: &str = "t trust all · enter review · esc close";
const UNREADABLE: &str = "ph couldn't read the hooks again, so your yes pressed nothing. Answer in the tab.";
const THERE: &str = "You were in its tab, so your yes pressed nothing. Answer there.";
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
        "enter confirm · esc skip" => ["  Hooks need review", "› 1. Review hooks", "  2. Trust all and continue", "  3. Continue without trusting (hooks won't run)"].iter().all(|r| at(r).is_some() && counted).then_some(Page::Asks),
        "t trust · esc back" => {
            let none = || Some(Page::Hooks(String::new(), Vec::new(), String::new()));
            let event = rows[..last].iter().find_map(|r| r.strip_prefix("  ")?.strip_suffix(" hooks").filter(|e| e.chars().all(|c| c.is_ascii_alphabetic())));
            let from = rows.iter().position(|r| r.starts_with("  Event  "));
            let to = from.and_then(|f| Some(f + rows[f..last].iter().position(|r| r.starts_with("  Trust  "))?));
            let (Some(event), Some(from), Some(to)) = (event, from, to) else { return none() };
            let all: Vec<(bool, bool)> = rows[..from].iter().filter_map(|r| cells(r)).filter(|c| c.1.starts_with('[')).map(|(marked, c)| (c.starts_with("[!]"), marked)).collect();
            let text = rows[from..=to].join("\n");
            let whole = rows[from].split_whitespace().nth(1) == Some(event) && text.contains("\n  Command  ") && all.iter().filter(|h| h.1).count() == 1;
            let cut = rows[..=last].iter().any(|r| r.contains('…') || r.trim_start().starts_with(['↑', '↓']));
            if whole && !cut { Some(Page::Hooks(event.into(), all, text)) } else { none() }
        }
        end if end.ends_with("esc close") => {
            let head = at("  Lifecycle hooks from config and enabled plugins.")?;
            let table = head + rows[head..].iter().position(|r| r.split_whitespace().take(4).eq(["Event", "Installed", "Active", "Review"]))?;
            let new = rows[head..table].iter().find_map(|r| r.trim().strip_prefix("⚠ ")?.split_once(' ').filter(|n| n.1.starts_with("hook"))?.0.parse().ok());
            let Some(new) = new.filter(|_| end == LIST) else { return rows[head..table].iter().all(|r| !r.contains("review")).then_some(Page::Trusted) };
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

/// Their yes, until all has been read once more.
struct Given {
    id: String,
    code: String,
    line: String,
}

/// What ph has read of the hooks in a pane.
#[derive(Default)]
pub(super) struct Reading {
    /// The event, which of its hooks, and what its page says.
    seen: Vec<(String, usize, String)>,
    /// How many rows the mark went down in the list, for the way back.
    down: usize,
    /// The screen at which ph pressed something, and when: until it is another one nothing more is pressed.
    pressed: Option<(String, Instant)>,
    /// All of them as the card shows them, once they are read.
    whole: Option<String>,
    /// Why there is no yes, for good: ph could not read all, or the host user came to the pane. Nothing more is pressed then.
    over: bool,
    given: Option<Given>,
    /// One of them cannot stand on a card, so ph goes back to the list and leaves it there.
    unfit: bool,
    trusted: bool,
    changed: bool,
}

enum Step {
    Wait,
    Press(Vec<&'static str>),
    /// All are read, just now.
    Read(String),
    /// It cannot be read, or is no longer there.
    Fail,
}

impl Reading {
    pub(super) fn reads(&self) -> bool {
        !self.over && (self.whole.is_none() || self.given.is_some() || self.trusted)
    }

    fn step(&mut self, screen: &str) -> Step {
        if let Some((was, when)) = &self.pressed {
            if was == screen {
                return if when.elapsed() > TAKES { Step::Fail } else { Step::Wait };
            }
        }
        let Some(page) = page(screen) else {
            // It draws, or it is over.
            let since = self.pressed.as_ref().map_or(TAKES, |p| p.1.elapsed());
            return if since >= TAKES { Step::Fail } else { Step::Wait };
        };
        let go = |from: usize, to: usize| Step::Press(vec![if to < from { "Up" } else { "Down" }; to.abs_diff(from)]);
        match page {
            Page::Trusted if self.trusted => Step::Press(vec!["Escape"]),
            Page::Trusted => Step::Fail,
            _ if self.trusted => if self.pressed.as_ref().is_some_and(|p| p.1.elapsed() < TAKES) { Step::Wait } else { Step::Fail },
            Page::Asks if self.seen.is_empty() && self.given.is_none() => Step::Press(vec!["Enter"]),
            Page::Asks => Step::Fail,
            Page::Hooks(_, all, _) if all.is_empty() || self.unfit => {
                self.unfit = true;
                Step::Press(vec!["Escape"])
            }
            Page::Hooks(event, all, text) => {
                let known = |i: usize| self.seen.iter().any(|s| s.0 == event && s.1 == i);
                let at = all.iter().position(|h| h.1).unwrap_or(0);
                // Its command may have a password in it, and what a card says is kept in files.
                let command = text.split_once("\n  Command  ").map_or("", |t| t.1);
                let joined = command.lines().map(str::trim).collect::<String>();
                if all[at].0 && !known(at) {
                    if secret(command) || secret(&joined) {
                        self.unfit = true;
                        return Step::Press(vec!["Escape"]);
                    }
                    self.seen.push((event, at, text));
                    return self.step_on(&all, at);
                }
                self.step_on_from(&event, &all, at)
            }
            Page::List(events, new, more) => {
                let left = |e: &(String, usize, bool)| self.seen.iter().filter(|s| s.0 == e.0).count() < e.1;
                let at = events.iter().position(|e| e.2).unwrap_or(0);
                if self.unfit || new > MOST || self.seen.len() > new {
                    Step::Fail
                } else if self.seen.len() == new {
                    let all: Vec<&str> = self.seen.iter().map(|s| s.2.as_str()).collect();
                    let head = if new == 1 { "1 hook is new or changed.".into() } else { format!("{new} hooks are new or changed.") };
                    let text = format!("  Hooks need review\n  {head}\n\n{}", all.join("\n\n"));
                    if text.len() > LONGEST { Step::Fail } else { Step::Read(text) }
                } else if left(&events[at]) {
                    Step::Press(vec!["Enter"])
                } else if let Some(to) = (at..events.len()).find(|i| left(&events[*i])) {
                    self.down += to - at;
                    go(at, to)
                } else if more {
                    self.down += events.len() - at;
                    go(at, events.len())
                } else {
                    Step::Fail
                }
            }
        }
    }

    /// To the next new hook of the same event, or back to the list.
    fn step_on(&self, all: &[(bool, bool)], at: usize) -> Step {
        let event = self.seen.last().map_or("", |s| s.0.as_str());
        self.step_on_from(event, all, at)
    }

    fn step_on_from(&self, event: &str, all: &[(bool, bool)], at: usize) -> Step {
        let next = (0..all.len()).find(|i| all[*i].0 && !self.seen.iter().any(|s| s.0 == event && s.1 == *i));
        Step::Press(next.map_or(vec!["Escape"], |to| vec![if to < at { "Up" } else { "Down" }; to.abs_diff(at)]))
    }
}

impl Core {
    /// Goes on with the reading of new hooks, a key at a time, wherever the host user is not. If they come to such a pane, ph lets go of it at
    /// once: it presses nothing more there, and the card has no yes.
    pub(super) fn read_hooks(&mut self) {
        self.permits.hooks.retain(|id, _| self.panes.contains_key(id));
        let codex = |id: &PaneId| self.panes.get(id).is_some_and(|p| p.exit.is_empty() && self.fg_info(p).agent.is_some_and(|a| a.1 == "codex"));
        let asks = self.panes.values().filter(|p| p.at_prompt() && matches!(page(&screen_text(&p.term)), Some(Page::Asks))).map(|p| p.id);
        let all: Vec<PaneId> = asks.chain(self.permits.hooks.keys().copied()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for id in all {
            if !codex(&id) {
                self.permits.hooks.remove(&id);
                continue;
            }
            let screen = screen_text(&self.panes[&id].term);
            let theirs = self.sees(id) || self.panes[&id].typed_lately(HIS).is_some();
            let mut r = match self.permits.hooks.remove(&id) {
                Some(r) => r,
                None if theirs => continue,
                None => Reading::default(),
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
            match r.step(&screen) {
                Step::Wait => {}
                Step::Press(keys) => {
                    let over = r.trusted;
                    if self.press_there(id, &keys).is_err() {
                        self.let_go(&mut r, UNREADABLE);
                    } else if over {
                        continue;
                    }
                    r.pressed = Some((screen, Instant::now()));
                }
                Step::Fail => self.let_go(&mut r, UNREADABLE),
                Step::Read(text) => {
                    let same = r.whole.as_ref() == Some(&text);
                    if let Some(g) = r.given.take() {
                        if same {
                            self.permits.dialogs.iter_mut().filter(|d| d.code == g.code).for_each(|d| d.left = None);
                            match self.press_answer(&g.id, "1", id, &["t"], &g.line, Effect::Left(g.code.clone())) {
                                Ok(()) => (r.trusted, r.pressed) = (true, Some((screen, Instant::now()))),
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

    /// The question with what ph has read, or None while it reads.
    pub(super) fn with_hooks(&self, id: PaneId, d: Shown) -> Option<Shown> {
        match self.permits.hooks.get(&id) {
            Some(r) if r.reads() => None,
            Some(Reading { over: false, whole: Some(text), changed, .. }) => Some(d.read(text, if *changed { CHANGED } else { "" })),
            _ => Some(d.unread()),
        }
    }

    /// Their yes to all of them: ph reads each once more, and presses it only if they are what the card said.
    pub(super) fn trust_hooks(&mut self, id: PaneId, req: &str, code: &str, line: &str) -> Result<(), String> {
        let r = self.permits.hooks.get_mut(&id).filter(|r| !r.over && r.whole.is_some() && !r.reads()).ok_or("ph has not read these hooks; nothing was answered")?;
        // Before anything else: a yes that comes back with an error must not be pressed later.
        self.panes[&id].hears()?;
        r.given = Some(Given { id: req.into(), code: code.into(), line: line.into() });
        r.seen.clear();
        r.changed = false;
        let up = vec!["Up"; std::mem::take(&mut r.down)];
        r.pressed = if up.is_empty() { None } else { Some((screen_text(&self.panes[&id].term), Instant::now())) };
        self.permits.dialogs.iter_mut().filter(|d| d.code == code).for_each(|d| d.given = true);
        self.press_there(id, &up)
    }
}
