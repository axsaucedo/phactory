// `ph tell`: a message for the agent in a pane, typed and submitted in one step, with who
// sends it on its first line. It answers once the agent has it, or why not, or that it is
// held: until he has sent the line that he may have there. And a yes in the
// owner's name: only the phantom's, under a line of the mandate, which he writes, and in the ledger.
use super::Core;
use super::children::Asked;
use super::comments::Page;
use super::dialog::stands;
use super::feed::short;
use super::pane::Pane;
use super::requests::{REACTS, one_line};
use super::saved::{LATER, set_aside};
use crate::client::PHANTOM;
use crate::state::State;
use crate::clock::{self, Instant};
use crate::input::{self, KeyEv};
use crate::layout::PaneId;
use crate::proto::{Reply, Req};
use crate::pty;
use crate::screen::screen_text;
use crate::vt::{self, Key, Mode, Mods};
use std::os::fd::AsRawFd;
use std::sync::mpsc::SyncSender;
use std::time::Duration;

/// Between the text and its Enter. Agents take what comes together with a paste for a
/// part of it, and would leave the message in the box.
const PAUSE: Duration = Duration::from_millis(300);

/// From so many tokens on it is said what a message to a cold session costs.
const LONG: i64 = 200_000;

/// For so long after the owner typed in a pane nothing is typed there: he may not be done, also
/// when the line he typed is sent. A line that he has not sent keeps it out for as long as it is there.
pub(super) const HIS: Duration = Duration::from_secs(10);

/// When a message of ph's own is tried again, if the owner types there or a question is open.
const AGAIN: Duration = Duration::from_secs(15);

/// How long an agent may take to say that its turn has begun. On a busy Mac 3 s were too few: a sender heard that its message did not
/// arrive, though it had, and sent it twice.
const SLOW: Duration = Duration::from_secs(15);

/// An agent can refuse the Enter and keep the text in its line, as Copilot does while it loads the policy of its account after a start. So
/// often Enter is pressed again while the text stands there, and for so long with one of ph's own, for which nobody else would do it.
pub(super) const ENTER: Duration = Duration::from_secs(3);
const STANDS: Duration = Duration::from_secs(10 * 60);

/// For so long the message of a sender waits for Copilot's line to type in, which is gone for a moment while it starts or a menu closes,
/// counted from when it came: those behind it do not add up to more than `ph tell` waits. And how often ph looks.
const TRIES: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_millis(500);

/// How long a message is held for his line. Then its sender hears that it did not arrive.
const HELD: Duration = Duration::from_secs(30 * 60);

/// Why one that a ph before had is not handed over.
const GONE: &str = "its session is gone";
const LATE: &str = "it waited 30 minutes";
const CUT: &str = "ph stopped while it typed it";

/// How the word of a yes on a card begins (permit.rs). The yes itself is in memory only, so the word of it is not kept either.
const CARD_YES: &str = "From ph: the host user said yes on their card";

pub(super) struct Tell {
    pane: PaneId,
    text: String,
    /// For a yes: what it answers.
    yes: Option<Asked>,
    step: Step,
    /// When that step is over.
    due: Instant,
    /// Until then it waits for a line to type in. Once it is sent: when Enter is pressed again if it stands there still.
    tries: Instant,
    /// It has: a key of his that closed a menu there does not refuse it, and it is held.
    waited: bool,
    /// None for what ph sends itself: it is tried again until it can be typed.
    reply: Option<SyncSender<Option<Reply>>>,
    /// The pane that sent it, which hears of it if it is held and then does not arrive.
    from: Option<PaneId>,
    /// Until his line there is sent, and `due` is when it is given up.
    pub(super) held: bool,
    /// What the Phantom Floor calls it, if it is an answer from there (answers.rs).
    id: String,
    /// It is about the comments on this page (comments.rs).
    page: Option<Page>,
    /// `Waiting::until`, or 0 while it was never held or kept.
    until: i64,
    /// Of one that a ph before this one had: the session that it is for.
    back: Option<String>,
    /// What waited and was typed in front of it. It is out of the file once its Enter is sent.
    news: Vec<String>,
    /// Its agent did not take the Enter, and the text stands in the line.
    stands: bool,
    /// The first words of what was typed: of the news in front of it, if there was any.
    begins: String,
}

/// A message that waits, as `tells.json` has it, so that a restart or a crash does not lose it.
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq)]
pub(super) struct Waiting {
    /// The panes by their names.
    pane: String,
    from: String,
    /// The session in `pane`, which after a restart is the only one that gets it.
    session: String,
    text: String,
    held: bool,
    /// It is being typed, or may be: it is never typed again.
    typing: bool,
    /// After a restart it is given up then, in seconds of the epoch: as long after it was first held as one is held at all.
    until: i64,
}

impl Tell {
    /// It holds up no other message now, but for one that is held behind it.
    fn later(&self) -> bool {
        self.reply.is_none() && self.step == Step::Wait && Instant::now() < self.due
    }

    /// From ph itself, which has no answer to wait for.
    fn of_ph(pane: PaneId, text: String) -> Tell {
        Tell { pane, text, yes: None, step: Step::Wait, due: Instant::now(), tries: Instant::now(), waited: false, reply: None, from: None, held: false, id: String::new(), page: None, until: 0, back: None, news: Vec::new(), stands: false, begins: String::new() }
    }
}

/// What a session writes, with `> ` before each line whose first word is "from", as in the line of a sender. Only the first line of a message says
/// who sent it, and ph writes that one.
fn no_sender(text: &str) -> String {
    let lines = text.replace("\r\n", "\n").replace(['\r', '\x0b', '\x0c', '\u{85}', '\u{2028}', '\u{2029}'], "\n");
    let sender = |l: &str| {
        let mut words = l.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
        words.next().is_some_and(|w| w.eq_ignore_ascii_case("from"))
    };
    lines.split('\n').map(|l| if sender(l) { format!("> {l}") } else { l.into() }).collect::<Vec<String>>().join("\n")
}

#[derive(PartialEq)]
enum Step {
    Wait,
    /// The text is there, and Enter follows.
    Typed,
    /// Until its agent says that it began.
    Sent,
}

impl Core {
    /// A message of ph itself, which waits like any other until that session can take it.
    pub(super) fn ph_tells(&mut self, id: PaneId, text: String) {
        self.tells.push(Tell::of_ph(id, text));
    }

    /// What waits for a next message to that pane (`ph tell --later`), in the order in which it was sent.
    fn later_of(&self, pane: &str) -> Vec<String> {
        self.later.iter().filter(|l| l.0 == pane).map(|l| l.1.clone()).collect()
    }

    /// The first `n` are with their agent, or their pane is gone. Says whether there were any.
    fn drop_later(&mut self, pane: &str, mut n: usize) -> bool {
        let had = self.later.len();
        self.later.retain(|l| l.0 != pane || n == 0 || {
            n -= 1;
            false
        });
        let any = had != self.later.len();
        if any {
            self.keep_later();
        }
        any
    }

    /// Its turn has begun: what waits for it goes along, as a message to one that works does. Typed once the host user's own line is through.
    pub(super) fn later_goes_along(&mut self, id: PaneId) {
        if self.later.iter().any(|l| l.0 == self.name_of(Some(id))) && !self.tells.iter().any(|t| t.pane == id && t.text.is_empty()) {
            self.tells.push(Tell { held: true, due: Instant::now() + HELD, ..Tell::of_ph(id, String::new()) });
        }
    }

    /// It has ended its turn, so that a message would begin a new one. Not at a question, nor before it has said its state, nor
    /// while `ph stop` holds its turn, nor while it waits in ph for an answer, which this may be: with an open `ph needs`, or a `ph wait` for the one that sends it.
    fn rests(&self, id: PaneId, from: Option<PaneId>) -> bool {
        let Some(p) = self.panes.get(&id) else { return false };
        let waits = p.stopped.as_ref().is_some_and(|s| s.worked) || !p.needs.is_empty() || from.is_some_and(|f| self.waits_for_end(&p.name, f));
        p.exit.is_empty() && !waits && !p.at_prompt() && p.state != State::Working && matches!(p.own.0, State::Done | State::Idle | State::Error)
    }

    /// The size of the talk in a pane, if it is long and no cache has it any more.
    fn cold(&self, id: PaneId) -> Option<String> {
        let p = self.panes.get(&id)?;
        let a = p.agent.as_ref()?;
        let talk = crate::cache::of(&a.agent, &a.store, &a.id, &self.fg_info(p).cwd)?;
        (talk.tokens > LONG && talk.minutes() == Some(0)).then(|| talk.size())
    }

    /// The pane is closed: nobody is woken for what waited for it.
    pub(super) fn later_gone(&mut self, pane: &str) {
        if self.drop_later(pane, usize::MAX) {
            self.log(serde_json::json!({"op": "tell", "by": "gone", "pane": pane}));
        }
    }

    /// Into `later.json`, so that a restart or a crash loses none. By a rename, so that the file is whole.
    pub(super) fn keep_later(&self) {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let Some(dir) = self.dir() else { return };
        let (path, tmp) = (format!("{dir}/{LATER}"), format!("{dir}/{LATER}.tmp"));
        let put = || {
            if self.later.is_empty() {
                return std::fs::remove_file(&path);
            }
            let mut f = std::fs::OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(&tmp)?;
            f.write_all(&serde_json::to_vec(&self.later)?)?;
            std::fs::rename(&tmp, &path)
        };
        if let Err(e) = put().or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) {
            eprintln!("ph: {path}: {e}");
        }
    }

    /// Those of the ph before, for the panes that are back.
    pub(super) fn load_later(&mut self) {
        let Some(dir) = self.dir() else { return };
        let file = format!("{dir}/{LATER}");
        let Ok(b) = std::fs::read(&file) else { return };
        self.later = serde_json::from_slice(&b).unwrap_or_else(|e| {
            eprintln!("ph: cannot read {file}: {e}");
            set_aside(&file);
            Vec::new()
        });
        let gone: Vec<String> = self.later.iter().filter(|l| !self.panes.values().any(|p| p.name == l.0)).map(|l| l.0.clone()).collect();
        gone.iter().for_each(|pane| self.later_gone(pane));
    }

    /// `ph tell --later`: it wakes nobody. For the phantom it stands in `.post`, marked, and for every other agent it waits until
    /// its next turn, and goes before the message that begins that one.
    fn keep_for_later(&mut self, id: PaneId, from: Option<PaneId>, text: String) -> Result<(), String> {
        let p = self.panes.get(&id).ok_or("it was closed")?;
        if !p.exit.is_empty() {
            return Err("its program has ended".into());
        }
        let agent = self.fg_info(p).agent;
        if p.own.0 == State::None && p.agent.is_none() && agent.is_none() {
            return Err("no agent runs there (ph send types into any program)".into());
        }
        let pane = p.name.clone();
        if self.lead() == Some(id) && agent.is_some_and(|a| a.1 == "claude") {
            if let Err(e) = self.post(&[(&text, true)]) {
                return Err(format!("it could not be written ({e})"));
            }
        } else {
            self.later.push((pane.clone(), text));
            self.keep_later();
        }
        let from = self.name_of(from);
        self.log(serde_json::json!({"op": "tell", "by": "later", "pane": pane, "from": from}));
        Ok(())
    }

    pub(super) fn tell(&mut self, r: Req, reply: SyncSender<Option<Reply>>) {
        let Some(id) = self.pane_by_name(&r.pane).filter(|_| !r.pane.is_empty()) else {
            let _ = reply.send(Some(self.refuse("tell", &r.pane, "", format!("no such pane {}", r.pane))));
            return;
        };
        // In a shell the program in front is this very ph.
        let program = |p: &Pane| self.fg_info(p).agent.map_or_else(|| p.argv.first().and_then(|a| a.rsplit('/').next()).map_or("a program".into(), |a| a.replace(|c: char| !c.is_alphanumeric() && !"-_.".contains(c), "_")), |a| a.1.into());
        let named = |p: &Pane| if self.lead() == Some(p.id) { "the phantom".into() } else { program(p) };
        let from = self.panes.values().find(|p| p.name == r.from && !r.from.is_empty());
        let says = if r.claims { "a program that says it is " } else { "" };
        let who = match from {
            Some(p) => format!("{says}{} (pane {})", named(p), p.name),
            None if r.from.starts_with(super::asks::CHECK) => r.from.clone(),
            None if r.claims => format!("{says}of pane {}, which has closed", r.from),
            None => "a program outside of ph".into(),
        };
        let from = from.map(|p| p.id);
        if !r.yes.is_empty() && self.copilot_shows(id) {
            let _ = reply.send(Some(self.yes_to_copilot(&r, id, from).map_or_else(|why| self.refuse("tell", &r.pane, &r.yes, why), Reply::text)));
            return;
        }
        let said = if r.yes.is_empty() { Ok(r.text.trim().into()) } else { self.allowed(&r, id, from) };
        let said = match said {
            Ok(said) => said,
            Err(e) => {
                let _ = reply.send(Some(self.refuse("tell", &r.pane, &r.yes, format!("{e}; nothing was sent"))));
                return;
            }
        };
        let text = format!("From {who}, {}\n{}", crate::told::NOT_TYPED, no_sender(&said));
        if r.state == "later" {
            let kept = if r.yes.is_empty() { self.keep_for_later(id, from, text) } else { Err("a yes is not held for later".into()) };
            let _ = reply.send(Some(kept.map_or_else(|why| self.refuse("tell", &r.pane, "", why), |()| Reply::text("later".into()))));
            return;
        }
        // Who sends it says whether it is worth a turn. Not asked for what a command of a plugin sends, as `ph work give`.
        if r.yes.is_empty() && r.state != "wake" && r.plugin.is_empty() && self.rests(id, from) {
            let cost = self.cold(id).map(|size| format!(" It is cold with {size} tokens, and a turn reads all of that anew, so a new session with a short brief may cost less.")).unwrap_or_default();
            let why = format!("{} rests, nothing was sent.{cost} Add --wake if it has to act now, or --later if it can wait until its next turn.", r.pane);
            let _ = reply.send(Some(self.refuse("tell", &r.pane, "", why)));
            return;
        }
        let yes = self.panes.get(&id).filter(|_| !r.yes.is_empty()).map(|p| Asked::Need(p.needs.clone()));
        // A yes is for what is asked now, so it does not wait.
        let tries = Instant::now() + if r.yes.is_empty() { TRIES } else { Duration::ZERO };
        self.tells.push(Tell { yes, tries, reply: Some(reply), from, ..Tell::of_ph(id, text) });
        self.go_on_telling();
    }

    /// The request `enter`: the host user's answer on a card of the Phantom Floor, for the session in a pane. It goes in as their own
    /// line, since it is one: the card showed it, and their key there sent it. With `ready` it only says that ph can do this.
    /// One with the `id` of an earlier one is never typed again, whatever became of that: a yes that goes in twice is worse than one that is asked again.
    pub(super) fn enter(&mut self, r: Req, reply: SyncSender<Option<Reply>>) {
        if r.text == "ready" {
            let _ = reply.send(Some(self.floor_of(&r).map_or_else(Reply::err, |_| Reply::ok())));
            return;
        }
        if !r.id.is_empty() {
            let new = self.floor_of(&r).and_then(|_| self.answer_comes(&r, &r.pane, &format!("{} {} {}", r.text, r.name, String::from_utf8_lossy(&r.data))));
            let said = match new {
                Ok(None) => None,
                Ok(Some(before)) => Some(Reply::text(before)),
                Err(e) => Some(self.refuse("enter", &r.pane, "", format!("{e}; nothing was typed"))),
            };
            if said.is_some() {
                let _ = reply.send(said);
                return;
            }
        }
        match self.line_of_card(&r) {
            // As a yes: never held for later, and what it answers is over once it is taken.
            Ok((id, text, asked)) => {
                self.keep_whose(&r, true, true);
                self.tells.push(Tell { yes: Some(asked), reply: Some(reply), id: r.id, ..Tell::of_ph(id, text) });
                self.go_on_telling();
            }
            Err(e) => {
                self.answer_entered(&r.id, Err(&e), false);
                let _ = reply.send(Some(self.refuse("enter", &r.pane, "", format!("{e}; nothing was typed"))));
            }
        }
    }

    /// Where the answer goes, all that is typed and the question that it ends, once it is sure that it can be, that a key of theirs sent it, and that the ledger has it.
    fn line_of_card(&mut self, r: &Req) -> Result<(PaneId, String, Asked), String> {
        self.by_their_key(r)?;
        let id = self.pane_by_name(&r.pane).filter(|_| !r.pane.is_empty()).ok_or(format!("no such pane {}", r.pane))?;
        // The name of a pane that is closed can be that of another one now.
        self.learn(id);
        if !r.session.is_empty() && self.panes[&id].session() != r.session {
            return Err(format!("another session than the one that asked is in pane {} now", r.pane));
        }
        let said = std::str::from_utf8(&r.data).map_err(|_| "the answer is no text")?;
        // A paste could be left by the one, and a line that begins with the other is a command of the agent and no answer.
        if said.trim() != said || said.is_empty() || said.contains(|c: char| c.is_control() && c != '\n') || said.starts_with(['/', '!', '#', '&']) {
            return Err("the answer is empty, begins with / ! # or &, or has signs that do not show".into());
        }
        if !["yes", "no"].contains(&r.text.as_str()) || r.name.is_empty() || !r.name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
            return Err("it needs yes or no, and the name of its card".into());
        }
        // The Floor shows what waited some seconds ago. What comes without an id is a comment to a dialog that is over, and no answer.
        let p = &self.panes[&id];
        let asked = if r.name == r.pane && !r.id.is_empty() { self.still_asks(p, &r.title)? } else { Asked::Need(p.needs.clone()) };
        if let Some(why) = self.keeps_out(p, false) {
            return Err(why);
        }
        let card = if r.name == r.pane { "the card of this session".into() } else { format!("card {}", r.name) };
        self.ledger(&format!("{}, {} on {card} of the Phantom Floor (\"{}\"), by keys from a terminal window, typed there: {}", r.pane, r.text, one_line(&r.title), serde_json::json!(said)))?;
        Ok((id, format!("{said}\n(Given by the host user with their own key on {card} of the Phantom Floor.)"), asked))
    }

    /// Line `r.yes` of the mandate, if it is the phantom that says yes, and the host user lets it.
    pub(super) fn mandate_line(&self, r: &Req, from: Option<PaneId>) -> Result<String, String> {
        if r.claims || from.is_none() || from != self.lead() {
            return Err("only the phantom says yes in the host user's name, from its own pane".into());
        }
        let n = &r.yes;
        let mandate = format!("{}/mandate.md", self.dir().ok_or("ph has no folder with a mandate")?);
        let all = std::fs::read_to_string(&mandate).map_err(|e| format!("cannot read the mandate, {mandate}: {e}"))?;
        let who = all.lines().find_map(|l| l.trim().strip_prefix("**Who:**")).unwrap_or("").to_lowercase();
        // A name with a hyphen is one word: a session "phantom-floor" is not the phantom.
        if !who.split(|c: char| !c.is_alphanumeric() && c != '-').any(|w| w == PHANTOM) {
            return Err(format!("the Who line of {mandate} does not name \"the phantom\", so the phantom may say yes to nothing; only the host user changes that"));
        }
        let number = n.bytes().all(|b| b.is_ascii_digit());
        let line = all.lines().find_map(|l| l.trim().strip_prefix(n.as_str())?.strip_prefix(". ")).filter(|_| number);
        line.map(String::from).ok_or_else(|| format!("{mandate} has no line {n:?}"))
    }

    /// The first numbered line of the mandate that has these words, and its number, for the phantom alone.
    pub(super) fn mandate_with(&self, r: &Req, words: &str) -> Option<(String, String)> {
        let from = self.pane_by_name(&r.from);
        let line = |n: i32| self.mandate_line(&Req { yes: n.to_string(), claims: r.claims, ..Default::default() }, from).ok().map(|l| (n.to_string(), l));
        (1..100).filter_map(line).find(|l| l.1.contains(words))
    }

    /// The words of a yes under line `r.yes` of the mandate, once the ledger has it: the session
    /// that gets it looks there, and counts a yes without a line in it for nothing.
    fn allowed(&self, r: &Req, to: PaneId, from: Option<PaneId>) -> Result<String, String> {
        let one = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        let (line, n, dir) = (self.mandate_line(r, from)?, &r.yes, self.dir().unwrap_or_default());
        let need = self.panes.get(&to).filter(|p| !p.needs.is_empty()).map_or(String::new(), |p| format!(" for \"{}\"", one(&p.needs)));
        self.ledger(&format!("{} asked{need}, {} said yes: {} (line {n}: {})", r.pane, r.from, one(&r.text), one(&line)))?;
        Ok(format!("Yes, under line {n} of the host user's mandate: \"{line}\"\n{}\nDo not rely on this message: read line {n} yourself in {dir}/mandate.md, and go on only if it covers what you asked for. The yes is noted in {dir}/mandate-ledger.md.", r.text.trim()))
    }

    /// One more line in the ledger, with the time of the clock, in UTC.
    pub(super) fn ledger(&self, what: &str) -> Result<(), String> {
        use std::io::Write;
        let path = format!("{}/mandate-ledger.md", self.dir().unwrap_or_default());
        let mut buf = [0u8; 32];
        // SAFETY: gmtime_r fills a tm we own, and strftime writes at most the size it is given.
        let n = unsafe {
            let (t, mut tm) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
            libc::gmtime_r(&t, &mut tm);
            libc::strftime(buf.as_mut_ptr().cast(), buf.len(), c"%Y-%m-%d %H:%M:%S UTC".as_ptr(), &tm)
        };
        // One thing is one line, whatever words a program put into it. The words themselves stay as they are.
        let line = format!("- {}: {}\n", String::from_utf8_lossy(&buf[..n]), what.replace(|c: char| c.is_control() || "\u{2028}\u{2029}".contains(c), " "));
        std::fs::OpenOptions::new().create(true).append(true).open(&path).and_then(|mut f| f.write_all(line.as_bytes())).map_err(|e| format!("cannot write {path}: {e}"))
    }

    /// `ph done` of a session that another one started: that one is told, unless it waits for it anyway. If it is gone, or no agent, the
    /// phantom hears of it as of every end, and so it does for what it started itself.
    pub(super) fn tell_starter(&mut self, id: PaneId, proof: &str) {
        let Some(p) = self.panes.get(&id) else { return };
        let Some(to) = self.panes.get(&p.by).filter(|s| self.lead() != Some(s.id) && s.own.0 != State::None && !self.waits_for(&s.name, id)) else { return };
        let text = format!("From ph: the session in pane {}, which you started, is done: {proof}\nCheck the proof before you go on with it.", p.name);
        self.tells.push(Tell::of_ph(to.id, text));
        self.go_on_telling();
    }

    /// Its session has said its first state, so what waits for that waits no longer. Not a held one: its `due` is when it is given up.
    pub(super) fn tell_again(&mut self, id: PaneId) {
        self.tells.iter_mut().filter(|t| t.pane == id && !t.held && t.later()).for_each(|t| t.due = Instant::now());
    }

    pub(super) fn tell_due(&self) -> Option<Instant> {
        let his = self.panes.values().filter_map(|p| p.telling);
        // A held one goes on by the time since his keys.
        let (now, held) = (Instant::now(), self.tells.iter().filter(|t| t.held && t.step == Step::Wait).filter_map(|t| self.panes.get(&t.pane)));
        let keys = held.flat_map(|p| [p.typed.map(|t| t + PAUSE), p.typed.map(|t| t + HIS), p.asked.map(|t| t + PAUSE), p.asked.map(|t| t + HIS)]).flatten().filter(|t| *t > now);
        self.tells.iter().filter(|t| t.step != Step::Wait || t.reply.is_none() || t.due > now).map(|t| if t.step == Step::Sent { t.due.min(t.tries) } else { t.due }).chain(his).chain(keys).min()
    }

    /// What has to be there after a restart: every message that nobody waits for and that its agent does not have yet. Not a yes, which
    /// must not come late, not an answer from the Floor, and not what says that a page has comments.
    fn still_waiting(&mut self) -> Vec<Waiting> {
        let mut kept = Vec::new();
        for i in 0..self.tells.len() {
            let t = &self.tells[i];
            if t.text.is_empty() || t.reply.is_some() || t.yes.is_some() || !t.id.is_empty() || t.page.is_some() || t.step == Step::Sent || t.text.starts_with(CARD_YES) {
                continue;
            }
            let session = t.back.clone().unwrap_or_else(|| self.panes.get(&t.pane).and_then(|p| p.agent.as_ref()).map_or(String::new(), |a| a.id.clone()));
            let (pane, from) = (self.name_of(Some(t.pane)), self.name_of(t.from));
            let t = &mut self.tells[i];
            if t.until == 0 {
                t.until = clock::epoch() + HELD.as_secs() as i64;
            }
            kept.push(Waiting { pane, from, session, text: t.text.clone(), held: t.held, typing: t.step == Step::Typed, until: t.until });
        }
        kept
    }

    /// Into the file, if it is not what is there already. Not while ph stops, when the panes close one by one.
    pub(super) fn keep_waiting(&mut self) {
        if self.shutting.is_some() {
            return;
        }
        let now = self.still_waiting();
        if now != self.waiting_kept && self.save_waiting(&now) {
            self.waiting_kept = now;
        }
    }

    /// Before anything of it reaches a pane: the file says that it may have, so that a ph that is killed now does not type it again.
    fn about_to_type(&mut self, t: &Tell) {
        let pane = self.name_of(Some(t.pane));
        let mut kept = self.waiting_kept.clone();
        let Some(w) = kept.iter_mut().find(|w| !w.typing && w.pane == pane && w.text == t.text) else { return };
        w.typing = true;
        // Without the mark there must be no file: a message that is lost can be sent again.
        if !self.save_waiting(&kept) {
            self.save_waiting(&[]);
        }
        self.waiting_kept = kept;
    }

    /// Those of the ph before, ahead of what this one has to say. Of one that was being typed nobody knows what came of it.
    pub(super) fn take_back(&mut self, waiting: Vec<Waiting>) {
        let mut back = Vec::new();
        for w in waiting {
            // An empty name means the pane in front to pane_by_name.
            let named = |n: &str| self.pane_by_name(n).filter(|_| !n.is_empty());
            // A held one is looked at until it is given up, any other now and then.
            let due = Instant::now() + if w.held { Duration::from_secs((w.until - clock::epoch()).max(0) as u64) } else { Duration::ZERO };
            let t = Tell { from: named(&w.from), held: w.held, until: w.until, back: Some(w.session), due, ..Tell::of_ph(named(&w.pane).unwrap_or(0), w.text) };
            if w.typing {
                back.extend(self.not_arrived(&Tell { step: Step::Sent, ..t }, CUT));
            } else {
                back.push(t);
            }
        }
        self.tells.splice(0..0, back);
        self.keep_waiting();
    }

    /// Why one of the ph before is not handed over any more: only the session that it was for gets it, and not for good.
    fn way_gone(&self, t: &Tell) -> Option<&'static str> {
        let session = t.back.as_ref().filter(|_| t.step == Step::Wait)?;
        if clock::epoch() >= t.until && !self.is_stopped(t.pane) {
            return Some(LATE);
        }
        let pane = self.panes.get(&t.pane);
        match pane.and_then(|p| p.agent.as_ref()).filter(|a| !a.id.is_empty()) {
            Some(a) if a.id == *session => None,
            // ph may learn the id only once the agent is back.
            None if pane.is_some_and(|p| p.resuming && p.exit.is_empty()) => None,
            _ => Some(GONE),
        }
    }

    /// Its sender hears of one that is given up.
    fn not_arrived(&self, t: &Tell, why: &str) -> Option<Tell> {
        let (pane, text) = (self.name_of(Some(t.pane)), one_line(t.text.split_once('\n').map_or("", |t| t.1)));
        let pane = if pane.is_empty() { "a pane".into() } else { format!("pane {pane}") };
        let came = if t.step == Step::Sent { "may have arrived; look before you send it again" } else { "did not arrive, and is given up" };
        t.from.map(|from| Tell::of_ph(from, format!("From ph: your message to {pane} {came}: {why}. It began: {}", short(&text, 80))))
    }

    /// Each message as far as it can go now, one after another for one pane.
    pub(super) fn go_on_telling(&mut self) {
        let mut left: Vec<Tell> = Vec::new();
        for mut t in std::mem::take(&mut self.tells) {
            if let Some(why) = self.way_gone(&t) {
                left.extend(self.not_arrived(&t, why));
                continue;
            }
            // Its time counts only from `ph go` on (`waits_anew`), also for one that waits behind another.
            if t.held && t.step == Step::Wait && self.is_stopped(t.pane) {
                t.due = Instant::now() + HELD;
            }
            // One that is to be tried again holds nothing up.
            // Typed now it would be joined to ph's own that stands there, and its sender does not wait 10 minutes to hear that.
            let behind = t.reply.is_some() && t.yes.is_none() && left.iter().any(|l| l.pane == t.pane && l.stands && l.reply.is_none());
            let first = (t.held || !t.later()) && !left.iter().any(|l| l.pane == t.pane && (!l.later() || t.held && l.held));
            let answer = if behind { Some(Err("a message of ph stands in its line, and its agent does not take it yet".into())) } else if first { self.step(&mut t) } else { None };
            if let Some(page) = t.page.take() {
                left.extend(self.tell_page(t, page, answer));
                continue;
            }
            // A held one waits also for a session that is on its way back after a start of ph.
            let coming = self.panes.get(&t.pane).is_some_and(|p| p.resuming && p.exit.is_empty() && t.step == Step::Wait);
            // Or for one that is there and says no state yet, or none for a moment, as at the end of a question at its start.
            let known = t.step == Step::Wait && self.panes.get(&t.pane).is_some_and(|p| p.agent.is_some() && p.exit.is_empty());
            // Refused now, but its agent is there and may take it later.
            let agent = self.panes.get(&t.pane).filter(|p| p.own.0 != State::None && t.step == Step::Wait);
            match answer {
                Some(Err(_)) if t.held && (agent.is_some() || coming || known) && Instant::now() < t.due => left.push(t),
                Some(Err(why)) if t.held => left.extend(self.not_arrived(&t, &why)),
                // Also if its session is still on its way back after a start of ph: that is told as soon as it is there (`tell_again`).
                Some(Err(_)) if t.reply.is_none() && (agent.is_some() || coming || known) => {
                    t.due = Instant::now() + AGAIN;
                    left.push(t);
                }
                // Behind one that is held it is held too, or it would arrive before it.
                Some(Err(_)) if t.yes.is_none() && agent.is_some_and(|p| !p.at_prompt() && (p.unsent() || p.stopped.is_some() || self.is_compacting(p.id) || self.stands_back(p) || t.waited && p.typed_lately(HIS).is_some() || left.iter().any(|l| (l.held || behind) && l.pane == t.pane))) => {
                    if let Some(reply) = t.reply.take() {
                        let _ = reply.send(Some(Reply::text("held".into())));
                    }
                    // The 30 minutes of one that a ph before had go on from when they began.
                    if t.back.is_none() {
                        t.until = clock::epoch() + HELD.as_secs() as i64;
                    }
                    (t.held, t.due) = (true, Instant::now() + Duration::from_secs((t.until - clock::epoch()).max(0) as u64));
                    let (pane, from) = (self.name_of(Some(t.pane)), self.name_of(t.from));
                    self.log(serde_json::json!({"op": "tell", "by": "held", "pane": pane, "from": from}));
                    left.push(t);
                }
                Some(answer) => {
                    // One of ph's own that a question caught between its text and its Enter: nobody waits for it, so the phantom hears of it.
                    if let Err(why) = &answer && t.reply.is_none() && t.id.is_empty() && t.step == Step::Typed && self.lead() != Some(t.pane) {
                        let of = short(&one_line(&t.text), 200);
                        let text = format!("From ph: a message of mine stands in the box of pane {} and is not sent: {why}. It says: {of}", self.name_of(Some(t.pane)));
                        eprintln!("ph: {text}");
                        left.extend(self.lead().map(|lead| Tell::of_ph(lead, text)));
                    }
                    self.answer_entered(&t.id, answer.as_ref().map(|_| ()).map_err(String::as_str), t.step != Step::Wait);
                    if let Err(why) = &answer && t.yes.is_some() {
                        let pane = self.name_of(Some(t.pane));
                        let pane = if pane.is_empty() { "a pane that is closed" } else { pane.as_str() };
                        if let Err(e) = self.ledger(&format!("{pane} did not get the yes above: {why}")) {
                            eprintln!("ph: {e}");
                        }
                    }
                    if let Some(reply) = t.reply {
                        let pane = self.name_of(Some(t.pane));
                        let _ = reply.send(Some(answer.map_or_else(|why| self.refuse("tell", &pane, "", why), |a| Reply::text(a.into()))));
                    }
                }
                None => left.push(t),
            }
        }
        self.tells = left;
        self.keep_waiting();
        // The message is sent: now what he typed meanwhile.
        // Never into Claude Code's list, while ph is at it.
        let visited = self.permits.visit.as_ref().map(|v| v.pane);
        let mut lost = None;
        for p in self.panes.values_mut().filter(|p| Some(p.id) != visited && p.telling.is_some_and(|t| Instant::now() >= t)) {
            p.telling = None;
            for b in std::mem::take(&mut p.later) {
                match p.no_room(&b) {
                    None => p.his(b),
                    // What of his line is there is not known any more.
                    why => (lost, p.line) = (why, None),
                }
            }
        }
        if let Some(why) = lost {
            self.say("not typed", why);
        }
    }

    /// A message of ph's own, tried again until it can be typed.
    pub(super) fn tell_from_ph(&mut self, pane: PaneId, text: String) {
        self.tells.push(Tell::of_ph(pane, text));
        self.go_on_telling();
    }

    /// Before what is held for that pane.
    pub(super) fn tell_first(&mut self, pane: PaneId, text: String, due: Instant) {
        self.tells.insert(0, Tell { due, ..Tell::of_ph(pane, text) });
    }

    /// What waits for a session that was stopped is given up as late as if it had come just now.
    pub(super) fn waits_anew(&mut self, id: PaneId) {
        for t in self.tells.iter_mut().filter(|t| t.pane == id && t.step == Step::Wait) {
            t.until = clock::epoch() + HELD.as_secs() as i64;
            if t.held {
                t.due = Instant::now() + HELD;
            }
        }
    }

    pub(super) fn tell_of_page(&mut self, pane: PaneId, text: String, page: Page) {
        self.tells.push(Tell { page: Some(page), ..Tell::of_ph(pane, text) });
        self.go_on_telling();
    }

    /// The same for the comments on a page: held for his line or a question for as long as any message, and then his to see to.
    fn tell_page(&mut self, mut t: Tell, mut page: Page, answer: Option<Result<&'static str, String>>) -> Option<Tell> {
        let agent = self.panes.get(&t.pane).is_some_and(|p| p.own.0 != State::None) && t.step == Step::Wait;
        match answer {
            Some(Ok(_)) => {
                self.page_arrived(page);
                return None;
            }
            Some(Err(why)) if agent && (!t.held || Instant::now() < t.due) => {
                self.page_on_its_way(&mut page, Some(&why));
                if !t.held {
                    (t.held, t.due) = (true, Instant::now() + HELD);
                }
            }
            Some(Err(why)) => {
                self.undelivered(page, &why);
                return None;
            }
            None if t.step != Step::Wait => self.page_on_its_way(&mut page, None),
            None => {}
        }
        t.page = Some(page);
        Some(t)
    }

    /// `ph send` typed `data` in a pane: `he`, or another session, whose own text is no line of
    /// his. An Enter ends the line. Nothing of that if it did not go in.
    pub(super) fn sent_to(&mut self, id: PaneId, data: Vec<u8>, he: bool, hand: bool) -> Reply {
        let asked = self.panes.get(&id).is_some_and(Pane::at_prompt); // it answers that, and then it asks no more
        if !hand && !asked {
            let name = self.name_of(Some(id));
            // Without its line to type in Copilot has a reason of its own (`no_line`), which type_into gives.
            if self.asks_on_screen(id) && !self.no_line(id) {
                return Reply::err(format!("{name} asks the host user something on its screen, and only their keyboard answers there; ph tell reaches it"));
            }
            if self.begins_a_command(id, &data) {
                return Reply::err(format!("C-x begins a command of Claude Code in {name}, and only the host user's keyboard does that"));
            }
        }
        let enter = data.ends_with(b"\r") || data == b"\x1b[13u";
        let sent = self.type_into(id, he, hand, |_| data);
        if sent.ok
            && !asked
            && (enter || he)
            && let Some(p) = self.panes.get_mut(&id)
        {
            p.line = enter.then(String::new);
        }
        sent
    }

    /// The next step of a message, if it is time for it, and what came of it once that is known.
    fn step(&mut self, t: &mut Tell) -> Option<Result<&'static str, String>> {
        let Some(p) = self.panes.get(&t.pane) else { return Some(Err("it was closed".into())) };
        let now = Instant::now();
        let over = now >= t.due;
        let again = t.step == Step::Sent && now >= t.tries;
        if again {
            t.tries = now + ENTER;
        }
        match t.step {
            // Enter was sent there just now, and what follows at once would be joined to that line.
            Step::Wait if t.held && p.asked.is_some_and(|a| a.elapsed() < PAUSE) => return None,
            Step::Wait if t.reply.is_some() && !over => return None,
            // One of a ph before waits until its agent is at rest.
            Step::Wait if t.back.is_some() && p.state == State::Working => {
                if !t.held {
                    t.due = now + AGAIN;
                }
                return None;
            }
            // Not at a question that ph knows, nor behind a line of his: that is refused at once, or held.
            Step::Wait if !t.held && now < t.tries && !p.at_prompt() && !p.unsent() && self.no_line(t.pane) && !stands(&p.term) => (t.due, t.waited) = (t.tries.min(now + LOOK), true),
            // Only what waits for its next turn: it goes along with one, and never begins one.
            Step::Wait if t.text.is_empty() && (p.state != State::Working || self.later_of(&p.name).is_empty()) => return Some(Ok("later")),
            Step::Wait => {
                let why = self.keeps_out(p, t.held);
                let pane = p.name.clone();
                // What waited for a next message goes before this one. Not before a yes, or the host user's own line.
                let mut waits = if t.yes.is_none() && t.id.is_empty() { self.later_of(&pane) } else { Vec::new() };
                let hook = t.yes.is_none() && self.by_hook(p);
                let why = if hook { why.map(|w| super::reason(&w, std::slice::from_ref(&p.msg))) } else { why };
                // What does not fit with it stays, the newest first: it never keeps a real message out.
                while !hook && !waits.is_empty() && p.input.full(waits.iter().map(|w| w.len() + 2).sum::<usize>() + t.text.len() + 20).is_some() {
                    waits.pop();
                }
                if t.text.is_empty() && waits.is_empty() {
                    return Some(Err("there is no room for it now".into()));
                }
                // For the hook each is a line of its own, and typed they are one message.
                let all = waits.iter().chain([&t.text]).map(String::as_str).filter(|m| !m.is_empty()).collect::<Vec<_>>().join("\n\n");
                // With room for the marks of a paste and the Enter, or that would be left out.
                let why = if hook { why } else { why.or_else(|| p.input.full(all.len() + 20)) };
                if let Some(why) = why.as_ref().filter(|_| !hook) {
                    let late = if t.yes.is_some() && p.unsent() { ", and a yes is not held for later" } else { "" };
                    return Some(Err(format!("{why}{late}; nothing was typed")));
                }
                // Without bracketed paste each line would be a message of its own.
                let whole = p.term.mode(Mode::BRACKETED_PASTE).unwrap_or(false);
                self.about_to_type(t);
                if hook {
                    // Refused as one that cannot be typed: with no answer a sender waits for ever, and ph's own would be tried again at once.
                    let lines: Vec<(&str, bool)> = waits.iter().map(|w| (w.as_str(), true)).chain([(t.text.as_str(), false)]).filter(|m| !m.0.is_empty()).collect();
                    if let Err(e) = self.post(&lines) {
                        return Some(Err(format!("the phantom's messages cannot be written ({e}); nothing was typed")));
                    }
                    self.drop_later(&pane, waits.len());
                    let (pane, from) = (self.name_of(Some(t.pane)), self.name_of(t.from));
                    self.log(serde_json::json!({"op": "tell", "by": "hook", "pane": pane, "from": from, "why": why}));
                    return Some(Ok("taken"));
                }
                let text = if whole { all } else { one_line(&all) };
                t.begins = text.lines().next().unwrap_or_default().chars().take(24).collect();
                (t.step, t.due) = (Step::Typed, now + PAUSE);
                // They stay in the file until their Enter: after a crash in between they may come twice, and none is lost.
                t.news = waits;
                self.panes.entry(t.pane).and_modify(|p| {
                    p.input.send(vt::paste(text.as_bytes(), whole));
                    p.telling = Some(now + PAUSE);
                });
            }
            Step::Typed if over && (p.at_prompt() || self.no_line(t.pane)) => {
                self.panes.entry(t.pane).and_modify(|p| p.line = None); // the next message would be joined to it
                return Some(Err("it asked something just now; the text was typed, but not submitted".into()));
            }
            Step::Typed if over => {
                // As it is at the Enter: a turn may have begun since the text was typed, and then no other is reported for this one.
                let busy = p.state == State::Working;
                let enter = input::named_key("Enter")?;
                let sent = self.type_into(t.pane, false, false, |p| input::encode_for(&p.term, &enter));
                if !sent.ok {
                    self.panes.entry(t.pane).and_modify(|p| p.line = None); // as above
                    return Some(Err(format!("the text was typed, but not submitted, since its Enter was not: {}", sent.err)));
                }
                self.drop_later(&self.name_of(Some(t.pane)), std::mem::take(&mut t.news).len());
                // As before the Enter: agents take what comes together with it for one paste.
                self.panes.entry(t.pane).and_modify(|p| p.telling = Some(now + PAUSE));
                if busy {
                    // It has it when this turn ends (set_status).
                    if let Some(p) = self.panes.get_mut(&t.pane).filter(|_| t.yes.is_some()) {
                        p.yes = t.yes.take();
                    }
                    return Some(Ok("queued"));
                }
                // Where nobody waits for the answer there is time for an agent on a busy Mac. And Copilot had a message and began 10 s
                // after its sender had heard that it did not get it.
                let slow = t.reply.is_none() || self.panes.get(&t.pane).is_some_and(|p| self.fg_info(p).agent.is_some_and(|a| a.1 == "copilot"));
                (t.step, t.due, t.tries) = (Step::Sent, Instant::now() + if slow { SLOW } else { REACTS }, Instant::now() + ENTER);
            }
            // Its agent did not take the Enter: again, but never at a question, nor with what the host user has typed there since.
            Step::Sent if again && p.state != State::Working && !p.at_prompt() && p.has_in_line(&t.begins) && (!over || t.reply.is_none() && !t.stands) => {
                if !t.stands {
                    let pane = p.name.clone();
                    self.log(serde_json::json!({"op": "tell", "by": "enter again", "pane": pane}));
                    (t.stands, t.due) = (true, if t.reply.is_none() { now + STANDS } else { t.due });
                }
                if let Some(p) = self.panes.get(&t.pane).filter(|p| self.keeps_out(p, false).is_none() && !stands(&p.term)) {
                    let enter = input::encode_for(&p.term, &input::named_key("Enter")?);
                    self.type_into(t.pane, false, false, |_| enter);
                }
            }
            // It has said another state since. A question is of a turn that has begun, and the message may still stand above it as what was sent.
            Step::Sent if p.asked.is_none() && (p.state == State::Working || p.at_prompt() || !p.has_in_line(&t.begins)) => {
                self.answered(t.pane, t.yes.take());
                return Some(Ok("taken"));
            }
            Step::Sent if over => {
                if p.has_in_line(&t.begins) {
                    self.panes.entry(t.pane).and_modify(|p| p.line = None); // as above
                }
                return Some(Err("the text was typed and submitted, but its agent has not begun a turn; ph read shows what is there".into()));
            }
            _ => {}
        }
        None
    }

    /// The phantom that is Claude Code has a hook that waits behind each turn (lead/wait.rs), and that hands over what sessions tell it, so
    /// that only the host user's words stand in their chat. Not at a question or in a pane that is not ready: that is told to the sender as for any other pane.
    fn by_hook(&self, p: &Pane) -> bool {
        let ready = p.exit.is_empty() && !p.unopened && !p.at_prompt() && p.own.0 != State::None;
        ready && self.lead() == Some(p.id) && self.fg_info(p).agent.is_some_and(|a| a.1 == "claude")
    }

    /// Puts a message where that hook finds it. A file, so that a restart loses none.
    fn post(&self, messages: &[(&str, bool)]) -> Result<(), String> {
        use std::io::Write;
        let dir = self.dir().ok_or("ph has no folder of its own")?;
        // With the mark `later` one begins no turn (lead/wait.rs).
        let lines: String = messages.iter().map(|(text, later)| format!("{}\n", serde_json::json!({"t": crate::clock::epoch(), "text": text, "later": later}))).collect();
        let put = || {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}/{PHANTOM}/.post"))?;
            f.lock()?;
            f.write_all(lines.as_bytes())
        };
        put().map_err(|e: std::io::Error| e.to_string())
    }

    /// A message for that pane waits, or is being typed there.
    pub(super) fn is_telling(&self, id: PaneId) -> bool {
        self.tells.iter().any(|t| t.pane == id)
    }

    /// Why nothing may be typed in a pane now. One that was `held` for his line goes right after it, once a
    /// turn goes on. An Enter that began none may have opened a menu, and then it waits as any other.
    pub(super) fn keeps_out(&self, p: &Pane, held: bool) -> Option<String> {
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
        if self.stands_back(p) {
            return Some("its agent is stopped, and another program has the terminal".into());
        }
        if self.no_line(p.id) {
            return Some("the line to type in is not on its screen, so it may be asking the host user something".into());
        }
        let rest = if held && p.state == State::Working { PAUSE } else { HIS };
        if let Some(why) = p.typed_lately(rest) {
            return Some(why);
        }
        if p.unsent() {
            return Some("the host user may have a line there that they have not sent".into());
        }
        match self.fg_info(p).agent {
            // It may be at a question, and we would not know.
            Some(_) if p.own.0 == State::None => Some("its agent has not said its state, and may be asking something".into()),
            _ if p.stopped.is_some() => Some("it is stopped until ph go".into()),
            _ if self.is_compacting(p.id) => Some("it is being compacted".into()),
            None if p.own.0 == State::None => Some("no agent runs there (ph send types into any program)".into()),
            _ => None,
        }
    }
}

impl Pane {
    /// The host user typed there less than `rest` ago.
    pub(super) fn typed_lately(&self, rest: Duration) -> Option<String> {
        self.typed.filter(|t| t.elapsed() < rest).map(|t| format!("the host user typed there {} seconds ago", t.elapsed().as_secs()))
    }

    /// He may have a line there that he has not sent.
    pub(super) fn unsent(&self) -> bool {
        let shown = || [self.typed, self.asked].into_iter().flatten().all(|t| t.elapsed() >= HIS);
        self.line.as_ref().is_none_or(|l| !l.is_empty()) && !(shown() && self.box_empty())
    }

    /// The same only where ph has seen them type or paste, for a notice that says what is lost.
    pub(super) fn has_typed(&self) -> bool {
        self.drafted && self.unsent()
    }

    /// The input box of Claude Code is on the screen with nothing in it: its mark alone in a row
    /// between two rules, as 2.1.357 draws it. The last such mark, since its talk may quote one.
    fn box_empty(&self) -> bool {
        let text = screen_text(&self.term);
        let rows: Vec<&str> = text.lines().collect();
        let rule = |i: usize| rows.get(i).is_some_and(|r| r.starts_with("───"));
        rows.iter().rposition(|r| r.starts_with('❯')).is_some_and(|i| i > 0 && rows[i].trim() == "❯" && rule(i - 1) && rule(i + 1))
    }

    /// What `begins` so stands in the line to type in and is not sent: behind the last mark of such a line, or at the top of Copilot's box of heavy
    /// strokes. The rest is in the next rows. The talk above has the same words once they are sent, with a later mark below.
    pub(super) fn has_in_line(&self, begins: &str) -> bool {
        let screen = screen_text(&self.term);
        let rows: Vec<&str> = screen.lines().collect();
        let Some(mut i) = rows.iter().rposition(|r| r.starts_with(['❯', '›', '┃'])) else { return false };
        while rows[i].starts_with('┃') && i > 0 && rows[i - 1].starts_with('┃') {
            i -= 1;
        }
        !begins.is_empty() && rows[i].trim_start_matches(['❯', '›', '┃', ' ', '\u{a0}']).starts_with(begins)
    }

    /// Bytes that he typed: after a message that is being typed there now, and never into it.
    pub(super) fn his(&mut self, b: Vec<u8>) {
        if self.telling.is_some() { self.later.push(b) } else { self.input.send(b) }
    }

    /// Why bytes that he types would not go in now. Behind a message it is asked when that is through.
    pub(super) fn no_room(&self, b: &[u8]) -> Option<String> {
        self.input.full(b.len()).filter(|_| self.telling.is_none())
    }

    /// `bytes` are about to be typed here. If they are the first since a restart and Enter alone, the command that ran here before it
    /// (saved.rs) goes in front of them. With anything else it is forgotten. It is not typed before that: what comes next would be
    /// joined to it, and no key takes a line away in every shell and state. It has to stand on the screen still, since a shell can clear
    /// that as it starts and an Enter out of habit must not run what nobody sees, and the shell has to be in front. True if there was one.
    /// Only the keyboard itself (`hand`) runs it. An Enter of anybody else is one at an empty line, and the command waits on: a session
    /// cannot run it, nor take it from them, and theirs can come before macOS has said whose the window is.
    pub(super) fn runs_again(&mut self, bytes: &[u8], hand: bool) -> bool {
        if self.agent.is_none() && !bytes.is_empty() {
            self.held.clear();
        }
        if self.ran.is_empty() || bytes.is_empty() || !hand && bytes == b"\r" {
            return false;
        }
        let ran = std::mem::take(&mut self.ran);
        let bare = |s: &str| s.split_whitespace().collect::<String>(); // it can go over several rows
        let seen = || bare(&screen_text(&self.term)).contains(&bare(&format!("{}: {}", super::saved::ENTER, super::saved::short(&ran))));
        if bytes == b"\r" && super::saved::fits(&ran) && pty::foreground(self.master.as_raw_fd()) == Some(self.pid) && seen() {
            self.input.send(ran.into_bytes());
        }
        true
    }

    /// What a key of his does to his line. Only what puts text there makes one: letters, a paste, and
    /// the keys with which an agent brings text back. While all of it is known, the keys that take text
    /// out empty it again. Any other key leaves an empty line empty, but one with text may be changed by
    /// it (Tab completes, an arrow moves where Backspace takes out): then there may be a line until his next Enter.
    pub(super) fn his_key(&mut self, k: &KeyEv) {
        // It goes to the question and not into the box.
        if self.at_prompt() {
            return;
        }
        let plain = k.mods.is_empty() || k.mods == Mods::SHIFT;
        // The letter after C-x names a command of Claude Code.
        if std::mem::replace(&mut self.chord, k.is('x', Mods::CTRL)) && plain && !k.text.is_empty() {
            // Claude Code's own question after a block has its answer.
            self.unblocked |= ["o", "d", "y"].contains(&k.text.as_str());
            return;
        }
        // S-Tab changes the mode of an agent, C-o shows more of its talk.
        if (k.key == Key::Tab && k.mods == Mods::SHIFT) || k.is('o', Mods::CTRL) {
            return;
        }
        let ctrl = |keys: &str| k.mods.contains(Mods::CTRL) && keys.contains(k.cp);
        // Paste, yank, stash, search, editor and undo (C-_, which a plain terminal sends as C-/). And what
        // stops a turn, or goes up from the box, can give back a message that he sent.
        let back = ctrl("vysrg_-/") || self.state == State::Working && (matches!(k.key, Key::Escape | Key::ArrowUp) || ctrl("c"));
        self.drafted |= plain && k.text.chars().any(|c| !c.is_control() && !c.is_whitespace());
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
            _ if back => None,
            (_, Some(_)) if ctrl("uc") => Some(String::new()),
            // Agents differ in what a word is: the least that any of them takes out.
            (_, Some(mut l)) if ctrl("w") => {
                l.truncate(l.trim_end().len());
                let word = l.trim_end_matches(|c: char| c.is_ascii_alphanumeric()).len();
                l.pop(); // at least one, if it ends in a sign
                l.truncate(word.min(l.len()));
                Some(l)
            }
            (_, l) => l.filter(String::is_empty),
        };
        if self.line.as_ref().is_some_and(String::is_empty) {
            self.drafted = false;
        }
    }
}
