// What has become of each answer that the host user gave on the Phactory Floor: one for the phantom (`floor` in lead.rs) and one that
// is typed into a session (`enter` in tell.rs). The Floor names each by an id of its own, so it can send one again when it heard
// nothing, and nothing arrives twice. The file phantom/answers.json has it, for the Floor to read and for the next ph.
// It says what became of an answer and never whose word it is: any program can write into it, so that stays in memory (`Lead::typed`).
use super::Core;
use crate::clock::{self, Instant};
use crate::proto::Req;
use crate::plug::sha256;
use crate::state::State;
use crate::{disk, notes};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// So many are kept. One that is still on its way is kept however many there are, or it could arrive twice.
const KEPT: usize = 50;
/// When the file is tried again, if it could not be written.
const AGAIN: Duration = Duration::from_secs(1);

const SENDING: &str = "sending";
const ARRIVED: &str = "arrived";
const READ: &str = "read";
const ENTERED: &str = "entered";
const NOT_ENTERED: &str = "not entered";
const NOT_KNOWN: &str = "not known";

/// The phantom was told that nothing in it is a yes. The Floor can ask for one more key, and send it anew.
const NO_PROOF: &str = "without proof that you typed it";

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Answer {
    /// Empty from a program that names none.
    id: String,
    /// The session that it is typed into, empty for one to the phantom.
    pane: String,
    /// The SHA-256 of the words, to know them again: they themselves stand in no more files than they have to.
    sum: String,
    state: String,
    /// Why it is not entered or not known, or what is missing in one that is read.
    why: String,
    /// In ms since 1970: when it came, and since when it is in that state.
    arrived: i64,
    since: i64,
    /// While it is being sent: how many with these words stood in the phantom's file before it.
    stood: usize,
    /// How many stand before it that the phantom has not read.
    before: usize,
}

impl Answer {
    fn is(&mut self, state: &str, why: &str) {
        (self.state, self.why, self.since) = (state.into(), why.into(), clock::millis());
    }

    /// Nothing more will come of it.
    fn over(&self) -> bool {
        ![SENDING, ARRIVED].contains(&self.state.as_str())
    }
}

/// What the phantom does: `work`, `rest`, `asks` for something, or empty if ph does not know. And since when, in ms.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Phantom {
    does: String,
    since: i64,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub(super) struct Answers {
    phantom: Phantom,
    answers: Vec<Answer>,
    /// The file says all of this.
    #[serde(skip)]
    wrote: bool,
    #[serde(skip)]
    again: Option<Instant>,
}

/// How often the words with this checksum stand in the file that the phantom's hook reads.
fn stand(dir: &str, sum: &str) -> usize {
    let all = std::fs::read_to_string(format!("{dir}/phantom/page-comments.txt")).unwrap_or_default();
    notes::each(&all).iter().filter(|c| sha256(c.trim_end().as_bytes()) == sum).count()
}

impl Answers {
    /// As the last ph left it. What it was doing just then is looked up or said to be not known, and never done again.
    pub(super) fn load(dir: Option<String>) -> Answers {
        let Some(dir) = dir else { return Answers::default() };
        let path = format!("{dir}/phantom/answers.json");
        let mut all: Answers = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                eprintln!("ph: cannot read {path}: {e}");
                Answers::default()
            }),
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    eprintln!("ph: cannot read {path}: {e}");
                }
                Answers::default()
            }
        };
        all.phantom = Phantom::default();
        // One that did not come into the phantom's file was never sent, and the Floor sends it again.
        all.answers.retain(|a| a.state != SENDING || stand(&dir, &a.sum) > a.stood);
        for a in &mut all.answers {
            if a.state == SENDING {
                a.is(ARRIVED, "");
            } else if a.state == ARRIVED && !a.pane.is_empty() {
                a.is(NOT_KNOWN, "ph stopped while it was typed");
            }
        }
        all
    }

    pub(super) fn due(&self) -> Option<Instant> {
        self.again
    }
}

impl Core {
    /// An answer comes in, for `pane` or for the phantom, and the file has it before anything is done with it. If one with this id
    /// came before, nothing is to be done: this says what became of it.
    pub(super) fn answer_comes(&mut self, r: &Req, pane: &str, text: &str) -> Result<Option<String>, String> {
        if r.id.len() > 64 || !r.id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
            return Err("an id has up to 64 letters, digits and - _ .".into());
        }
        let sum = sha256(text.as_bytes());
        if let Some(a) = self.answers.answers.iter().find(|a| a.id == r.id && !a.id.is_empty()) {
            if a.pane != pane || a.sum != sum {
                return Err(format!("the id {} stands for another answer already", r.id));
            }
            return Ok(Some(if a.why.is_empty() { a.state.clone() } else { format!("{}: {}", a.state, a.why) }));
        }
        let dir = self.dir().ok_or("ph has no folder for it")?;
        let now = clock::millis();
        let (state, stood) = if pane.is_empty() { (SENDING, stand(&dir, &sum)) } else { (ARRIVED, 0) };
        self.answers.answers.push(Answer { id: r.id.clone(), pane: pane.into(), sum, state: state.into(), arrived: now, since: now, stood, ..Answer::default() });
        if let Err(e) = self.write_answers() {
            self.answers.answers.pop();
            return Err(e);
        }
        Ok(None)
    }

    /// The last one that came is in the phantom's file, or could not be written there and then it never came.
    pub(super) fn answer_sent(&mut self, there: bool) {
        if !there {
            self.answers.answers.pop();
        } else if let Some(a) = self.answers.answers.last_mut() {
            a.is(ARRIVED, "");
        }
        self.answers_changed();
    }

    /// The phantom's hook puts these words into its turn, as theirs or not. Of two with the same words the first one goes first.
    pub(super) fn answer_read(&mut self, text: &str, typed: bool) {
        let sum = sha256(text.as_bytes());
        if let Some(a) = self.answers.answers.iter_mut().find(|a| a.pane.is_empty() && a.state == ARRIVED && a.sum == sum) {
            a.is(READ, if typed { "" } else { NO_PROOF });
            self.answers_changed();
        }
    }

    /// What came of one that was to be typed. An error once something was typed leaves open whether the session has it.
    pub(super) fn answer_entered(&mut self, id: &str, came: Result<(), &str>, typed: bool) {
        if let Some(a) = self.answers.answers.iter_mut().find(|a| a.id == id && !id.is_empty()) {
            match came {
                Ok(()) => a.is(ENTERED, ""),
                Err(why) => a.is(if typed { NOT_KNOWN } else { NOT_ENTERED }, why),
            }
            self.answers_changed();
        }
    }

    /// What the phantom does goes into the file too, for as long as a program of the host user's stands beside it.
    pub(super) fn see_to_answers(&mut self) {
        if self.lead.panel.is_empty() || self.panel().or(self.lead.away).is_none() {
            return;
        }
        let does = match self.lead().map_or(State::None, |id| self.panes[&id].state) {
            State::Working => "work",
            State::Done | State::Idle | State::Error => "rest",
            State::Blocked => "asks",
            State::Unknown | State::None => "",
        };
        if does != self.answers.phantom.does {
            self.answers.phantom = Phantom { does: does.into(), since: clock::millis() };
            self.answers.wrote = false;
        }
        if !self.answers.wrote && self.answers.again.is_none_or(|t| Instant::now() >= t) {
            self.answers_changed();
        }
    }

    /// Something has happened already and cannot be taken back, so a file that cannot be written now is written later.
    fn answers_changed(&mut self) {
        self.answers.wrote = false;
        if let Err(e) = self.write_answers() {
            eprintln!("ph: {e}");
            self.answers.again = Some(Instant::now() + AGAIN);
        }
    }

    /// Whole or not at all: the Floor reads it whenever it changes.
    fn write_answers(&mut self) -> Result<(), String> {
        let dir = self.dir().ok_or("ph has no folder for it")?;
        let all = &mut self.answers;
        while all.answers.len() > KEPT && let Some(i) = all.answers.iter().position(Answer::over) {
            all.answers.remove(i);
        }
        let mut before = 0;
        for a in &mut all.answers {
            a.before = 0;
            if a.pane.is_empty() && !a.over() {
                a.before = before;
                before += 1;
            }
        }
        let (file, tmp) = (format!("{dir}/phantom/answers.json"), format!("{dir}/phantom/answers.json.tmp"));
        std::fs::write(&tmp, serde_json::json!(all).to_string()).and_then(|()| std::fs::rename(&tmp, &file)).map_err(|e| format!("cannot write {file}: {e}"))?;
        (all.wrote, all.again) = (true, None);
        disk::soon(&file);
        Ok(())
    }
}
