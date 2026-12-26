// `ph tell`: a message for the agent in a pane, typed and submitted in one step, with who
// sends it on its first line. It answers once the agent has it, or why not. Not here: the
// words of a yes under the owner's mandate (tell.rs beside main.rs).
use super::Core;
use super::pane::Pane;
use super::requests::{REACTS, one_line};
use crate::clock::Instant;
use crate::input;
use crate::layout::PaneId;
use crate::proto::{Reply, Req};
use crate::vt::{self, Mode};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

/// Between the text and its Enter. Agents take what comes together with a paste for a
/// part of it, and would leave the message in the box.
const PAUSE: Duration = Duration::from_millis(300);

/// For so long after the owner typed in a pane nothing is typed there: he may not be done.
const HIS: Duration = Duration::from_secs(10);

pub(super) struct Tell {
    pane: PaneId,
    text: String,
    /// For a yes: the line of the mandate, and what the session needed him for then.
    yes: Option<(String, String)>,
    step: Step,
    /// When that step is over.
    due: Instant,
    reply: SyncSender<Option<Reply>>,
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
        let named = |p: &Pane| if self.lead() == Some(p.id) { "the lead".into() } else { program(p) };
        let who = self.panes.values().find(|p| p.name == r.from && !r.from.is_empty()).map_or("a program outside of ph".into(), |p| format!("{} (pane {})", named(p), p.name));
        let text = format!("From {who}, not typed by the owner:\n{}", r.text.trim());
        let yes = self.panes.get(&id).filter(|_| !r.yes.is_empty()).map(|p| (r.yes, p.needs.clone()));
        self.tells.push(Tell { pane: id, text, yes, step: Step::Wait, due: Instant::now(), reply });
        self.go_on_telling();
    }

    pub(super) fn tell_due(&self) -> Option<Instant> {
        self.tells.iter().filter(|t| t.step != Step::Wait).map(|t| t.due).min()
    }

    /// Each message as far as it can go now, one after another for one pane.
    pub(super) fn go_on_telling(&mut self) {
        let mut left: Vec<Tell> = Vec::new();
        for mut t in std::mem::take(&mut self.tells) {
            let first = !left.iter().any(|l| l.pane == t.pane);
            match if first { self.step(&mut t) } else { None } {
                Some(answer) => {
                    let _ = t.reply.send(Some(answer.map_or_else(Reply::err, |a| Reply::text(a.into()))));
                }
                None => left.push(t),
            }
        }
        self.tells = left;
    }

    /// The next step of a message, if it is time for it, and what came of it once that is known.
    fn step(&mut self, t: &mut Tell) -> Option<Result<&'static str, String>> {
        let Some(p) = self.panes.get(&t.pane) else { return Some(Err("it was closed".into())) };
        let over = Instant::now() >= t.due;
        match t.step {
            Step::Wait => {
                if let Some(why) = self.keeps_out(p) {
                    return Some(Err(format!("{why}; nothing was typed")));
                }
                // Without bracketed paste each line would be a message of its own.
                let whole = p.term.mode(Mode::BRACKETED_PASTE).unwrap_or(false);
                let text = if whole { t.text.clone() } else { one_line(&t.text) };
                (t.step, t.due) = (Step::Typed { busy: p.state == "working" }, Instant::now() + PAUSE);
                p.input.send(vt::paste(text.as_bytes(), whole));
            }
            Step::Typed { .. } if over && p.at_prompt() => return Some(Err("it asked something just now; the text was typed, but not submitted".into())),
            Step::Typed { busy } if over => {
                let enter = input::named_key("Enter")?;
                let sent = self.type_into(t.pane, false, |p| input::encode_for(&p.term, &enter));
                if !sent.ok {
                    return Some(Err(sent.err));
                }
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
        match self.fg_info(p).agent {
            // It may be at a question, and we would not know. Copilot never says a state.
            Some(_) if p.own.0 == "none" => Some("its agent has not said its state, and may be asking something".into()),
            None if p.own.0 == "none" => Some("no agent runs there (ph send types into any program)".into()),
            _ => None,
        }
    }
}
