// `ph tell`: a message for the agent in a pane, typed and submitted in one step, with who
// sends it on its first line. It answers once the agent has it, or why not. Not here: the
// words of a yes under the owner's mandate (tell.rs beside main.rs).
use super::Core;
use super::pane::Pane;
use super::requests::{REACTS, one_line};
use crate::clock::Instant;
use crate::input::{self, KeyEv};
use crate::layout::PaneId;
use crate::proto::{Reply, Req};
use crate::vt::{self, Key, Mode, Mods};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

/// Between the text and its Enter. Agents take what comes together with a paste for a
/// part of it, and would leave the message in the box.
const PAUSE: Duration = Duration::from_millis(300);

/// For so long after the owner typed in a pane nothing is typed there: he may not be done, also
/// when the line he typed is sent. A line that he has not sent keeps it out for as long as it is there.
const HIS: Duration = Duration::from_secs(10);

/// When a message of ph's own is tried again, if the owner types there or a question is open.
const AGAIN: Duration = Duration::from_secs(15);

pub(super) struct Tell {
    pane: PaneId,
    text: String,
    /// For a yes: what the session needed him for then.
    yes: Option<String>,
    step: Step,
    /// When that step is over.
    due: Instant,
    /// None for what ph sends itself: it is tried again until it can be typed.
    reply: Option<SyncSender<Option<Reply>>>,
}

#[derive(PartialEq)]
enum Step {
    Wait,
    /// The text is there, and Enter follows. The agent worked then, or not.
    Typed { busy: bool },
    /// Until its agent says that it began.
    Sent,
}

impl Core {
    pub(super) fn tell(&mut self, r: Req, reply: SyncSender<Option<Reply>>) {
        let Some(id) = self.pane_by_name(&r.pane).filter(|_| !r.pane.is_empty()) else {
            let _ = reply.send(Some(Reply::err(format!("no such pane {}", r.pane))));
            return;
        };
        // In a shell the program in front is this very ph.
        let program = |p: &Pane| self.fg_info(p).agent.map_or_else(|| p.argv.first().and_then(|a| a.rsplit('/').next()).unwrap_or("a program").to_string(), |a| a.1.into());
        let named = |p: &Pane| if self.lead() == Some(p.id) { "the phantom".into() } else { program(p) };
        let who = self.panes.values().find(|p| p.name == r.from && !r.from.is_empty()).map_or("a program outside of ph".into(), |p| format!("{} (pane {})", named(p), p.name));
        let text = format!("From {who}, not typed by the owner:\n{}", r.text.trim());
        let yes = self.panes.get(&id).filter(|_| !r.yes.is_empty()).map(|p| p.needs.clone());
        self.tells.push(Tell { pane: id, text, yes, step: Step::Wait, due: Instant::now(), reply: Some(reply) });
        self.go_on_telling();
    }

    /// `ph done` of a session that another one started: that one is told, unless it waits for it anyway. If it is gone, or no agent, the
    /// phantom hears of it as of every end, and so it does for what it started itself.
    pub(super) fn tell_starter(&mut self, id: PaneId, proof: &str) {
        let Some(p) = self.panes.get(&id) else { return };
        let Some(to) = self.panes.get(&p.by).filter(|s| self.lead() != Some(s.id) && s.own.0 != "none" && !self.waits_for(&s.name, id)) else { return };
        let text = format!("From ph: the session in pane {}, which you started, is done: {proof}\nCheck the proof before you go on with it.", p.name);
        self.tells.push(Tell { pane: to.id, text, yes: None, step: Step::Wait, due: Instant::now(), reply: None });
        self.go_on_telling();
    }

    pub(super) fn tell_due(&self) -> Option<Instant> {
        let his = self.panes.values().filter_map(|p| p.telling);
        self.tells.iter().filter(|t| t.step != Step::Wait || t.reply.is_none()).map(|t| t.due).chain(his).min()
    }

    /// Each message as far as it can go now, one after another for one pane.
    pub(super) fn go_on_telling(&mut self) {
        let mut left: Vec<Tell> = Vec::new();
        for mut t in std::mem::take(&mut self.tells) {
            // One that is to be tried again holds nothing up.
            let later = |t: &Tell| t.reply.is_none() && t.step == Step::Wait && Instant::now() < t.due;
            let first = !later(&t) && !left.iter().any(|l| l.pane == t.pane && !later(l));
            match if first { self.step(&mut t) } else { None } {
                Some(Err(_)) if t.reply.is_none() && t.step == Step::Wait && self.panes.get(&t.pane).is_some_and(|p| p.own.0 != "none") => {
                    t.due = Instant::now() + AGAIN;
                    left.push(t);
                }
                Some(answer) => {
                    if let Some(reply) = t.reply {
                        let _ = reply.send(Some(answer.map_or_else(Reply::err, |a| Reply::text(a.into()))));
                    }
                }
                None => left.push(t),
            }
        }
        self.tells = left;
        // The message is sent: now what he typed meanwhile.
        for p in self.panes.values_mut().filter(|p| p.telling.is_some_and(|t| Instant::now() >= t)) {
            p.telling = None;
            std::mem::take(&mut p.later).into_iter().for_each(|b| p.input.send(b));
        }
    }

    /// `ph send` typed `data` in a pane: `he`, or another session, whose own text is no line of
    /// his. An Enter ends the line.
    pub(super) fn sent_to(&mut self, id: PaneId, data: &[u8], he: bool) {
        let Some(p) = self.panes.get_mut(&id).filter(|p| !p.at_prompt()) else { return };
        if data.ends_with(b"\r") || data == b"\x1b[13u" {
            p.line = Some(String::new());
        } else if he {
            p.line = None;
        }
    }

    /// The next step of a message, if it is time for it, and what came of it once that is known.
    fn step(&mut self, t: &mut Tell) -> Option<Result<&'static str, String>> {
        let Some(p) = self.panes.get(&t.pane) else { return Some(Err("it was closed".into())) };
        let now = Instant::now();
        let over = now >= t.due;
        match t.step {
            Step::Wait => {
                if let Some(why) = self.keeps_out(p) {
                    return Some(Err(format!("{why}; nothing was typed")));
                }
                // Without bracketed paste each line would be a message of its own.
                let whole = p.term.mode(Mode::BRACKETED_PASTE).unwrap_or(false);
                let text = if whole { t.text.clone() } else { one_line(&t.text) };
                (t.step, t.due) = (Step::Typed { busy: p.state == "working" }, now + PAUSE);
                p.input.send(vt::paste(text.as_bytes(), whole));
                self.panes.entry(t.pane).and_modify(|p| p.telling = Some(now + PAUSE));
            }
            Step::Typed { .. } if over && p.at_prompt() => {
                self.panes.entry(t.pane).and_modify(|p| p.line = None); // the next message would be joined to it
                return Some(Err("it asked something just now; the text was typed, but not submitted".into()));
            }
            Step::Typed { busy } if over => {
                let enter = input::named_key("Enter")?;
                let sent = self.type_into(t.pane, false, |p| input::encode_for(&p.term, &enter));
                if !sent.ok {
                    return Some(Err(sent.err));
                }
                // As before the Enter: agents take what comes together with it for one paste.
                self.panes.entry(t.pane).and_modify(|p| p.telling = Some(now + PAUSE));
                if busy {
                    // It has it when this turn ends (set_status).
                    if let Some(p) = self.panes.get_mut(&t.pane).filter(|_| t.yes.is_some()) {
                        p.yes = t.yes.take();
                    }
                    return Some(Ok("queued"));
                }
                (t.step, t.due) = (Step::Sent, Instant::now() + REACTS);
            }
            // It has said another state since.
            Step::Sent if p.asked.is_none() => {
                self.answered(t.pane, t.yes.take());
                return Some(Ok("taken"));
            }
            Step::Sent if over => return Some(Err("the text was typed and submitted, but its agent has not begun a turn; ph read shows what is there".into())),
            _ => {}
        }
        None
    }

    /// Why nothing may be typed in a pane now.
    fn keeps_out(&self, p: &Pane) -> Option<String> {
        if !p.exit.is_empty() {
            return Some("its program has ended".into());
        }
        if p.unopened {
            return Some(p.not_open());
        }
        if p.at_prompt() {
            let asks = [p.kind.as_str(), &p.msg].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(": ");
            return Some(format!("it asks something ({asks})"));
        }
        if let Some(t) = p.typed.filter(|t| t.elapsed() < HIS) {
            return Some(format!("the owner typed there {} seconds ago", t.elapsed().as_secs()));
        }
        if p.line.as_ref().is_none_or(|l| !l.is_empty()) {
            return Some("the owner may have a line there that he has not sent".into());
        }
        match self.fg_info(p).agent {
            // It may be at a question, and we would not know. Copilot never says a state.
            Some(_) if p.own.0 == "none" => Some("its agent has not said its state, and may be asking something".into()),
            None if p.own.0 == "none" => Some("no agent runs there (ph send types into any program)".into()),
            _ => None,
        }
    }
}

impl Pane {
    /// Bytes that he typed: after a message that is being typed there now, and never into it.
    pub(super) fn his(&mut self, b: Vec<u8>) {
        if self.telling.is_some() { self.later.push(b) } else { self.input.send(b) }
    }

    /// What a key of his does to his line. ph sees the keys and not the agent's box, so only what
    /// is sure counts: letters, Backspace after them, and Enter. Any other key may bring text back
    /// (Up, Tab, and Escape, which gives a stopped message back) or clear only a part of it (C-u),
    /// and then there may be a line until his next Enter.
    pub(super) fn his_key(&mut self, k: &KeyEv) {
        // It goes to the question and not into the box.
        if self.at_prompt() {
            return;
        }
        // S-Tab changes the mode of an agent, C-o shows more of its talk.
        if (k.key == Key::Tab && k.mods == Mods::SHIFT) || k.is('o', Mods::CTRL) {
            return;
        }
        let plain = k.mods.is_empty() || k.mods == Mods::SHIFT;
        self.line = match (k.key, self.line.take()) {
            // After a backslash it is a new line, and in the name of a file (@) it picks one.
            (Key::Enter, l) if k.mods.is_empty() => {
                let stays = l.is_some_and(|l| l.ends_with('\\') || l.rsplit(char::is_whitespace).next().is_some_and(|w| w.starts_with('@')));
                (!stays).then(String::new)
            }
            (Key::Backspace, Some(mut l)) if k.mods.is_empty() => {
                l.pop();
                Some(l)
            }
            (_, Some(l)) if plain && !k.text.is_empty() => Some(l + &k.text),
            _ => None,
        };
    }
}
