// A yes for an action that Claude Code's auto mode has blocked, when its question "Run anyway?" has left the screen because the
// session went on. The action still stands in `/permissions`, on the tab "Recently blocked", where `r` lets Claude try it again,
// once and with no rule; its check looks at it again. ph opens that tab, looks for the very call that the card showed, presses r
// there and closes it. The list shows seven rows of a call, and ctrl+o the next ones, so ph reads all of it first. If that call is not
// there letter by letter, it presses nothing and closes the list. "Always allow", an
// `Enter` on a row and the other tabs are never touched. As Claude Code 2.1.358 draws it, seen on 28 December 2026.
use super::Core;
use crate::clock::Instant;
use crate::input;
use crate::layout::PaneId;
use crate::proto::{Reply, Req};
use crate::screen::screen_text;
use crate::state::State;
use serde_json::json;
use std::sync::mpsc::SyncSender;
use std::time::Duration;

/// All of it, from their key on. Then the list is closed again, and nothing is pressed in it.
const MOST: Duration = Duration::from_secs(8);
const LOOK: Duration = Duration::from_millis(100);
/// Between the command and its Enter, and between r and Escape: what comes together could be taken for one paste.
const PAUSE: Duration = Duration::from_millis(300);

pub(super) struct Visit {
    code: String,
    pane: PaneId,
    /// The rows of the call, as the card has it.
    call: Vec<String>,
    step: Step,
    pub(super) next: Instant,
    until: Instant,
    pub(super) reply: Option<SyncSender<Option<Reply>>>,
}

enum Step {
    /// The command is typed, and its Enter follows.
    Typed,
    /// The list is to come, or more of it: so many calls were looked at, what stood there last, and the rows of this call so far.
    Look { seen: usize, last: (String, usize), got: Vec<String> },
    /// r was pressed, and Escape follows.
    Pressed,
}

/// The rows of a call without the frame they are drawn in, which the question and the list have in different places.
fn call<'a>(rows: impl Iterator<Item = &'a str>) -> Vec<String> {
    rows.map(|r| r.trim_start_matches([' ', '│']).trim_end().to_string()).collect()
}

/// The call in the question that stood on the screen, and so on the card: what is below "Claude says", in its frame. None if Claude
/// Code itself has cut it: then nobody knows what it is.
fn asked(text: &str) -> Option<Vec<String>> {
    let rows: Vec<&str> = text.lines().collect();
    let says = rows.iter().position(|r| r.starts_with("│ Claude says:"))?;
    let call = call(rows[says + 1..].iter().copied().take_while(|r| r.starts_with('│')));
    (call.iter().any(|r| !r.is_empty()) && !call.iter().any(|r| r.contains('…'))).then_some(call)
}

/// Whether what the list has shown so far is this call, letter by letter: None if it is another one, and else whether that is all of
/// it. The two are broken into rows at other places, also within a word, so where a row of either ends a blank or none is the same.
fn same(asked: &[String], shown: &[String]) -> Option<bool> {
    let letters = |rows: &[String]| rows.iter().flat_map(|r| r.chars().map(Some).chain([None])).collect::<Vec<_>>();
    let (a, b) = (letters(asked), letters(shown));
    let blank = |c: Option<&Option<char>>| matches!(c, Some(None | Some(' ')));
    let (mut i, mut j) = (0, 0);
    loop {
        let ends = (i < a.len() && a[i].is_none()) || (j < b.len() && b[j].is_none());
        if ends {
            while blank(a.get(i)) {
                i += 1;
            }
            while blank(b.get(j)) {
                j += 1;
            }
        }
        match (a.get(i), b.get(j)) {
            (all, None) => return Some(all.is_none()),
            (Some(x), Some(y)) if x == y => (i, j) = (i + 1, j + 1),
            // A row that ends right after a blank, or before one.
            (Some(Some(' ')), Some(_)) if j > 0 && b[j - 1].is_none() => i += 1,
            (Some(_), Some(Some(' '))) if i > 0 && a[i - 1].is_none() => j += 1,
            _ => return None,
        }
    }
}

/// The list as it stands there.
struct List {
    /// How many calls it has, and the marked one.
    all: usize,
    marked: String,
    /// The rows of that one that are shown, how many are above them, and whether more follow.
    rows: Vec<String>,
    above: usize,
    more: bool,
}

fn list(screen: &str) -> Option<List> {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let top = rows.iter().rposition(|r| r.trim_start().starts_with("Permissions  Recently blocked"))?;
    let end = rows.iter().rposition(|r| r.contains("r to retry") && r.contains("esc to close")).filter(|i| *i > top)?;
    let rows = &rows[top + 1..end];
    let marked = rows.iter().find(|r| r.trim_start().starts_with('❯') && r.contains('✘'))?;
    // "… +3 lines, +7 above (ctrl+o to see more)", or "… +10 lines above (ctrl+o to see the first lines)".
    let cut = rows.iter().rev().map(|r| r.trim_start()).find(|r| r.starts_with("… +") && r.contains("(ctrl+o"));
    let above = cut.and_then(|c| c.split(" (").next()?.strip_suffix(" above")?.trim_end_matches(" lines").rsplit('+').next()?.parse().ok());
    if cut.is_some_and(|c| c.contains(" above")) && above.is_none() {
        return None;
    }
    let call = call(rows.iter().copied().skip_while(|r| !r.trim_start().starts_with('│')).take_while(|r| r.trim_start().starts_with('│')));
    Some(List { all: rows.iter().filter(|r| r.contains(". ✘")).count(), marked: marked.trim().into(), rows: call, above: above.unwrap_or(0), more: cut.is_some_and(|c| c.contains("to see more")) })
}

impl Core {
    /// Their answer to a block whose question has gone. A no presses nothing, since the block stands anyway.
    pub(super) fn answer_blocked(&mut self, r: &Req, id: PaneId, text: &str) -> Result<String, String> {
        let p = self.panes.get(&id).ok_or("its pane is closed; nothing was answered")?;
        let name = p.name.clone();
        if r.data != text.as_bytes() || !["yes", "no"].contains(&r.text.as_str()) {
            return Err("the card does not say letter by letter what is asked; nothing was answered".into());
        }
        let ledger = |what: &str| format!("{name} had an action blocked ({}), {} on its card of the Phactory Floor, by keys from a terminal window, {what}: {}", r.name, r.text, json!(text));
        if r.text == "no" {
            self.ledger(&ledger("nothing pressed, the block stands"))?;
            self.permits.dialogs.retain(|d| d.code != r.name);
            return Ok(format!("{name} has the no"));
        }
        let call = asked(text).ok_or("Claude Code has cut the command on this card, so ph cannot tell that it is the same one; nothing was pressed")?;
        if self.permits.visit.is_some() {
            return Err("ph is at another blocked action just now; nothing was pressed".into());
        }
        if p.state == State::Working {
            return Err(format!("{name} works; once it is at rest your yes can go in; nothing was pressed"));
        }
        if let Some(why) = self.keeps_out(p, false) {
            return Err(format!("{why}; nothing was pressed"));
        }
        self.ledger(&ledger("to be tried again from Claude Code's list of blocked actions"))?;
        let now = Instant::now();
        self.panes[&id].input.send(b"/permissions".to_vec());
        self.permits.visit = Some(Visit { code: r.name.clone(), pane: id, call, step: Step::Typed, next: now + PAUSE, until: now + MOST, reply: None });
        self.keep_keys(id);
        Ok(String::new())
    }

    /// What they type in that pane meanwhile comes after it, and never into the list.
    fn keep_keys(&mut self, id: PaneId) {
        self.panes.entry(id).and_modify(|p| p.telling = Some(Instant::now() + 2 * PAUSE));
    }

    /// The next step at that list, if it is time for it.
    pub(super) fn go_on_visiting(&mut self) {
        let Some(mut v) = self.permits.visit.take() else { return };
        let now = Instant::now();
        if now < v.next {
            self.permits.visit = Some(v);
            return;
        }
        self.keep_keys(v.pane);
        match self.visit(&mut v) {
            None => {
                self.permits.visit = Some(v);
            }
            Some(said) => {
                // One that did not go in keeps its card, with the reason on it: no yes is lost without a word.
                match &said {
                    Ok(_) => self.permits.dialogs.retain(|d| d.code != v.code),
                    Err(why) => self.permits.dialogs.iter_mut().filter(|d| d.code == v.code).for_each(|d| d.failed.clone_from(why)),
                }
                self.log(json!({"pane": self.name_of(Some(v.pane)), "permit": v.code, "answer": if said.is_ok() { "yes" } else { "not pressed" }, "why": said.as_ref().err()}));
                if let Some(reply) = v.reply {
                    let _ = reply.send(Some(said.map_or_else(Reply::err, Reply::text)));
                }
                self.see_to_permits();
            }
        }
    }

    fn visit(&mut self, v: &mut Visit) -> Option<Result<String, String>> {
        let now = Instant::now();
        let Some(p) = self.panes.get(&v.pane).filter(|p| p.exit.is_empty()) else { return Some(Err("its session has ended; nothing was pressed".into())) };
        let name = p.name.clone();
        let screen = screen_text(&p.term);
        let press = |core: &mut Core, key: &str| {
            let k = input::named_key(key);
            k.map(|k| core.type_into(v.pane, false, true, |p| input::encode_for(&p.term, &k)));
        };
        v.next = now + LOOK;
        match &v.step {
            Step::Typed => {
                press(self, "Enter");
                v.step = Step::Look { seen: 0, last: (String::new(), 0), got: Vec::new() };
            }
            Step::Look { seen, last, got } => {
                let here = list(&screen);
                if now >= v.until || here.is_none() && now + Duration::from_secs(3) >= v.until {
                    press(self, "Escape");
                    let there = screen.contains("Recently blocked");
                    if !there {
                        // The command may still stand in its box.
                        self.panes.entry(v.pane).and_modify(|p| p.line = None);
                    }
                    let why = if there { "ph could not read all of Claude Code's list of blocked actions in time" } else { "Claude Code did not show its list of blocked actions" };
                    return Some(Err(format!("{why}; nothing was pressed")));
                }
                let l = here.filter(|l| (l.marked.as_str(), l.above) != (last.0.as_str(), last.1))?;
                // The last rows of a long call are shown with some that were there before.
                let got: Vec<String> = got.iter().take(l.above).cloned().chain(l.rows).collect();
                let last = (l.marked, l.above);
                match same(&v.call, &got) {
                    Some(true) if !l.more => {
                        press(self, "r");
                        (v.step, v.next) = (Step::Pressed, now + PAUSE);
                    }
                    Some(_) if l.more => {
                        press(self, "C-o");
                        v.step = Step::Look { seen: *seen, last, got };
                    }
                    _ if seen + 1 >= l.all => {
                        press(self, "Escape");
                        return Some(Err("that action is no longer among the recently blocked ones, to the letter; nothing was pressed".into()));
                    }
                    _ => {
                        press(self, "Down");
                        v.step = Step::Look { seen: seen + 1, last, got: Vec::new() };
                    }
                }
            }
            // It closes the list, and with that the yes counts.
            Step::Pressed => {
                press(self, "Escape");
                return Some(Ok(format!("{name} may try it again, once")));
            }
        }
        None
    }
}
