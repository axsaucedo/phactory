// A yes for an action that Claude Code's auto mode has blocked, when its question "Run anyway?" has left the screen because the
// session went on. The action still stands in `/permissions`, on the tab "Recently blocked", where `r` lets Claude try it again,
// once and with no rule; its check looks at it again. ph opens that tab, looks for the very call that the card showed, presses r
// there and closes it. If that call is not there letter by letter, it presses nothing and closes the list. "Always allow", an
// `Enter` on a row and the other tabs are never touched. As Claude Code 2.1.358 draws it, seen on 28 December 2026.
use super::Core;
use super::answers::Effect;
use super::dialog::dialog;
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
    /// What the Floor calls their answer (answers.rs).
    pub(super) id: String,
    pub(super) pane: PaneId,
    /// The call, as the card has it.
    call: String,
    step: Step,
    pub(super) next: Instant,
    until: Instant,
    pub(super) reply: Option<SyncSender<Option<Reply>>>,
}

enum Step {
    /// The command is typed, and its Enter follows.
    Typed,
    /// The list is to come, or another row of it: so many rows were looked at, and what the last one was.
    Look { seen: usize, row: String },
    /// r was pressed, and Escape follows.
    Pressed,
}

/// The lines of a call without the frame they are drawn in, which the question and the list have in different places. A line that is
/// broken goes on in the next row. None if Claude Code itself has cut it: then nobody knows what it is.
fn call<'a>(rows: impl Iterator<Item = &'a str>) -> Option<String> {
    let all = rows.map(|r| r.trim_start_matches([' ', '│']).trim_end()).collect::<Vec<_>>().join(" ");
    (!all.trim().is_empty() && !all.contains('…')).then(|| all.trim().to_string())
}

/// The call in the question that stood on the screen, and so on the card: what is below "Claude says", in its frame.
fn asked(text: &str) -> Option<String> {
    let rows: Vec<&str> = text.lines().collect();
    let says = rows.iter().position(|r| r.starts_with("│ Claude says:"))?;
    call(rows[says + 1..].iter().copied().take_while(|r| r.starts_with('│')))
}

/// The list, if it stands there: how many rows it has, which one is marked, and the call of that one.
fn list(screen: &str) -> Option<(usize, String, Option<String>)> {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let top = rows.iter().rposition(|r| r.trim_start().starts_with("Permissions  Recently blocked"))?;
    let end = rows.iter().rposition(|r| r.contains("r to retry") && r.contains("esc to close")).filter(|i| *i > top)?;
    let rows = &rows[top + 1..end];
    let marked = rows.iter().find(|r| r.trim_start().starts_with('❯') && r.contains('✘'))?;
    let call = call(rows.iter().copied().skip_while(|r| !r.trim_start().starts_with('│')).take_while(|r| r.trim_start().starts_with('│')));
    Some((rows.iter().filter(|r| r.contains(". ✘")).count(), marked.trim().to_string(), call))
}

/// The command stands alone in the input box, the last one on the screen. Claude Code has a no-break space behind its mark.
fn command_typed(screen: &str) -> bool {
    let rows: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let rule = |i: usize| rows.get(i).is_some_and(|r| r.starts_with("───"));
    rows.iter().rposition(|r| r.starts_with('❯')).is_some_and(|i| i > 0 && rows[i][3..].trim() == "/permissions" && rule(i - 1) && rule(i + 1))
}

/// The list is there, and it is the last thing on the screen.
fn list_in_front(screen: &str) -> bool {
    screen.lines().any(|r| r.trim_start().starts_with("Permissions  Recently blocked")) && screen.trim_end().ends_with("esc to close")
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
        p.hears()?;
        if let Some(why) = self.keeps_out(p, false) {
            return Err(format!("{why}; nothing was pressed"));
        }
        if self.permits.holds(id) || dialog(&screen_text(&p.term)).is_some() {
            return Err("something else asks there now; nothing was pressed".into());
        }
        self.ledger(&ledger("to be tried again from Claude Code's list of blocked actions"))?;
        let now = Instant::now();
        self.panes[&id].input.send(b"/permissions".to_vec());
        self.permits.visit = Some(Visit { code: r.name.clone(), id: r.id.clone(), pane: id, call, step: Step::Typed, next: now + PAUSE, until: now + MOST, reply: None });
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
                self.permits.dialogs.iter_mut().filter(|d| d.code == v.code).for_each(|d| (d.given, d.failed) = (said.is_ok(), said.as_ref().err().cloned().unwrap_or_default()));
                match &said {
                    Ok(_) => {
                        self.answer_pressed(&v.id, v.pane, Effect::GoesOn(v.code.clone()), false);
                        // What they typed there meanwhile goes in now, and the session may work for that.
                        if self.panes.get(&v.pane).is_some_and(|p| !p.later.is_empty()) {
                            self.answers.also_entered(v.pane);
                        }
                    }
                    // Once r was pressed it may have counted.
                    Err(why) => self.answer_entered(&v.id, Err(why), matches!(v.step, Step::Pressed)),
                }
                self.log(json!({"pane": self.name_of(Some(v.pane)), "permit": v.code, "answer": if said.is_ok() { "yes" } else { "not pressed" }}));
                if let Some(reply) = v.reply {
                    let _ = reply.send(Some(said.map_or_else(Reply::err, Reply::text)));
                }
                self.see_to_permits();
            }
        }
    }

    /// The visit ends with no key. What stands in the input box is not known then, so nothing is typed there until it is seen empty.
    /// What the host user typed there meanwhile was for the input box. It never answers what `asks` there now, and never goes into a list
    /// that may still be open.
    fn leave(&mut self, id: PaneId, asks: bool, why: String) -> Option<Result<String, String>> {
        let p = self.panes.get_mut(&id)?;
        p.line = None;
        if !std::mem::take(&mut p.later).is_empty() {
            let name = p.name.clone();
            self.say(&name, format!("{}, so what you typed there just before was not typed", if asks { "asks something now" } else { "was left as it stands" }));
            self.dirty = true;
        }
        Some(Err(why))
    }

    fn visit(&mut self, v: &mut Visit) -> Option<Result<String, String>> {
        let now = Instant::now();
        let Some(p) = self.panes.get(&v.pane).filter(|p| p.exit.is_empty()) else {
            return Some(Err(if matches!(v.step, Step::Pressed) { "r was pressed at that action, and its session has ended since" } else { "its session has ended; nothing was pressed" }.into()));
        };
        let name = p.name.clone();
        let screen = screen_text(&p.term);
        // The screen is read anew for each key, and only what is ph's own to answer gets one.
        let read = p.hears().is_ok();
        let asks = p.at_prompt() || self.permits.holds(v.pane) || dialog(&screen).is_some();
        let ready = if matches!(v.step, Step::Typed) { p.state != State::Working && command_typed(&screen) } else { list_in_front(&screen) };
        if asks || !ready || !read {
            v.next = now + LOOK;
            if !asks && now + Duration::from_secs(3) < v.until {
                return None;
            }
            let why = match (asks, &v.step) {
                (true, _) => "something else asks there now",
                _ if !read => "its program has not read the last key",
                (_, Step::Typed) => "the command does not stand alone in its input box",
                _ => "Claude Code did not show its list of blocked actions",
            };
            let so_far = match v.step {
                Step::Typed => "nothing was pressed, and /permissions may still stand in its input box",
                Step::Pressed => return self.leave(v.pane, asks, format!("r was pressed at that action, but ph did not close the list, since {why}; look in its tab whether it was tried again")),
                _ => "ph pressed nothing more and left the screen as it is",
            };
            return self.leave(v.pane, asks, format!("{why}; {so_far}"));
        }
        let press = |core: &mut Core, key: &str| {
            let k = input::named_key(key);
            k.map(|k| core.type_into(v.pane, false, true, |p| input::encode_for(&p.term, &k)));
        };
        v.next = now + LOOK;
        match &v.step {
            Step::Typed => {
                press(self, "Enter");
                v.step = Step::Look { seen: 0, row: String::new() };
            }
            Step::Look { .. } | Step::Back { .. } | Step::Check { .. } if now >= v.until || list(&screen).is_none() && now + Duration::from_secs(3) >= v.until => {
                press(self, "Escape");
                return Some(Err("ph could not read all of Claude Code's list of blocked actions; nothing was pressed".into()));
            }
            Step::Look { last, got, fit, since } => {
                let l = list(&screen)?;
                let moved = (l.marked.as_str(), l.above) != (last.0.as_str(), last.1);
                let begun = !last.0.is_empty();
                // Below the last one the mark stays, or begins again above.
                let all = begun && got.is_empty() && (!moved && since.elapsed() >= STAYS || moved && l.at <= place(&last.0));
                if all {
                    if place(&last.0) < l.all {
                        press(self, "Escape");
                        return Some(Err("ph could not read all of Claude Code's list of blocked actions; nothing was pressed".into()));
                    }
                    let why = if screen.contains("Recently blocked") { "that action is no longer among the recently blocked ones" } else { "Claude Code did not show its list of blocked actions" };
                    return Some(Err(format!("{why}; nothing was pressed")));
                }
                let (all, marked, call) = here.filter(|h| h.1 != *row)?;
                if call.as_ref() == Some(&v.call) {
                    press(self, "r");
                    (v.step, v.next) = (Step::Pressed, now + PAUSE);
                } else if seen + 1 >= all {
                    press(self, "Escape");
                    return Some(Err("that action is no longer among the recently blocked ones, to the letter; nothing was pressed".into()));
                } else {
                    press(self, "Down");
                    v.step = Step::Look { seen: seen + 1, row: marked };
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
