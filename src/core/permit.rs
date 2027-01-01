// The permission questions that Claude Code has handed to ph (permit.rs beside main.rs), and whose answer to one counts: that of
// the Phactory Floor, right after a key of the host user on it. Not that of a session, and not a line in the
// phantom's chat, since what is typed there can be typed by a program. Each question has a code of its own.
use super::Core;
use super::answers::Effect;
use super::dialog::Dialog;
use super::recent::Visit;
use crate::clock::Instant;
use crate::input::Ev;
use crate::layout::PaneId;
use crate::permit::COUNTS;
use crate::told::{NO_MENU, STARTED_BY};
use crate::proto::{Reply, Req};
use crate::vt::{Key, Mods};
use crate::{auto, clock, proc};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

/// More at once go to their own panes: each holds a connection.
const MOST: usize = 50;
/// So many codes are not used again: an old one may still be on the Floor.
const SPENT: usize = 120;
/// So many cards and yeses a session can have at once that do not hold it up.
const EACH: usize = 5;
/// So long a card and a yes stay without their conversation.
const LOST: Duration = Duration::from_secs(60);
/// How often it is looked whether those who asked are still there.
const LOOK: Duration = Duration::from_secs(2);
/// For so many seconds after their yes to Claude Code's own question each one of ph's says why it comes.
const JUST: i64 = 120;

pub(super) struct Ask {
    pub(super) code: String,
    pub(super) pane: PaneId,
    /// The subagent that asks, if one does.
    pub(super) child: String,
    pub(super) words: String,
    /// What the agent says of its command, in its own words.
    pub(super) says: String,
    pub(super) text: String,
    /// Why it comes, if they have just said yes to Claude Code's own question there.
    pub(super) note: String,
    pub(super) since: i64,
    /// Its own menu may stand in the pane.
    pub(super) menu: bool,
    /// The hook that waits, by its pid and when that began.
    pub(super) hook: (i32, Option<u64>),
    /// None if nobody waits for it: the session has its no, and goes on.
    pub(super) reply: Option<SyncSender<Option<Reply>>>,
    /// Then the act and the conversation that it is for.
    pub(super) act: String,
    pub(super) session: String,
    /// Since when ph sees no conversation in its pane.
    pub(super) lost: Option<Instant>,
    /// A plugin: a yes takes these files (bring.rs).
    pub(super) found: Option<super::bring::Found>,
}

/// A yes that no command has used yet. It is only here, in no file, since any program of the host user could write one into that.
struct Yes {
    pane: PaneId,
    act: String,
    session: String,
    text: String,
    /// By both clocks, since one of them stands still while the Mac sleeps.
    at: (Instant, i64),
    /// As with a card.
    lost: Option<Instant>,
}

#[derive(Default)]
pub(super) struct Permits {
    pub(super) asks: Vec<Ask>,
    yeses: Vec<Yes>,
    spent: Vec<String>,
    count: u64,
    /// The program of the Floor that said it can answer: its pane, and the pid that this runs.
    board: Option<(PaneId, i32)>,
    /// What the file for the Floor says.
    wrote: String,
    /// The dialogs on the screens of agents, and when they were looked for (dialog.rs).
    pub(super) dialogs: Vec<Dialog>,
    /// The answers of which keys are still to go.
    pub(super) pressing: Vec<super::dialog::Pressing>,
    pub(super) looked: Option<Instant>,
    /// What ph has read of the new hooks that a Codex asks about (hooks.rs).
    pub(super) hooks: HashMap<PaneId, super::hooks::Reading>,
    /// The words of the question that the phantom read last in a pane, until a key goes there or the turn is over (dialog.rs).
    pub(super) read: HashMap<PaneId, String>,
    /// The list of blocked actions that ph has open in a pane, for a yes (recent.rs).
    pub(super) visit: Option<Visit>,
    /// The letters that the Floor takes after ph's prefix now, as it named them itself. `\r` is Enter.
    letters: String,
    /// The prefix was handed to the Floor, whose buttons glow.
    lent: Option<Lent>,
}

/// In which pane, by which window, and since when.
struct Lent {
    pane: PaneId,
    from: Option<u64>,
    at: Instant,
}

/// What the Floor gets for ph's prefix: `ESC [ N ~` with these, and `SIGN` and the code of a letter for that letter after it. Each says
/// how it is and none switches over, so the Floor cannot get out of step, and no key or paste arrives there as one of them.
const SIGN: u32 = 9000;
const DARK: u32 = SIGN;
const GLOW: u32 = SIGN + 1;

/// So long the Floor's buttons glow with no key after the prefix.
const GLOWS: Duration = Duration::from_secs(5);

impl Permits {
    /// A key went to the pane: whatever its menu asked may have its answer there, and Claude Code does not end the hook then. Where no menu stands a key has answered nothing. What the phantom has read there is over too.
    pub(super) fn over(&mut self, id: PaneId) {
        self.let_go(|a| a.pane == id && a.menu);
        self.read.remove(&id);
    }

    /// With an empty reply, or the hook would take it that ph has gone.
    fn let_go(&mut self, which: impl Fn(&Ask) -> bool) {
        for a in self.asks.extract_if(.., |a| a.reply.is_some() && which(a)) {
            let _ = a.reply.map(|r| r.send(Some(Reply::ok())));
        }
    }

    /// Its turn is over, so nothing of it waits any more, with a menu or without. A subagent can work on.
    pub(super) fn turn_over(&mut self, id: PaneId) {
        self.over(id);
        self.let_go(|a| a.pane == id && a.child.is_empty());
    }

    /// Ctrl+c went to the pane, from whoever. Copilot takes the command back then, but does not end the hook, and stands still until that
    /// ends by itself. The hook takes an empty reply for a no. It takes back too what holds nothing up.
    pub(super) fn stopped(&mut self, id: PaneId) {
        self.asks.retain(|a| a.reply.is_some() || a.pane != id);
        self.yeses.retain(|y| y.pane != id);
        self.let_go(|a| a.pane == id && a.child.is_empty());
    }

    /// The agent goes on from what it asked last. A long question is cut in its report. In other words than ours it is not known.
    pub(super) fn went_on(&mut self, id: PaneId, asked: &str) {
        let start = asked.trim_end_matches(['\u{2026}', '.']);
        self.let_go(|a| a.pane == id && !start.is_empty() && a.words.starts_with(start));
    }

    pub(super) fn due(&self) -> Option<Instant> {
        (!self.asks.is_empty() || !self.yeses.is_empty()).then(|| Instant::now() + LOOK)
    }

    pub(super) fn holds(&self, id: PaneId) -> bool {
        self.asks.iter().any(|a| a.pane == id && a.reply.is_some())
    }

    /// It has asked for something that holds it up no longer, and has not done it yet.
    pub(super) fn owes(&self, id: PaneId) -> bool {
        self.asks.iter().any(|a| a.pane == id && a.reply.is_none()) || self.yeses.iter().any(|y| y.pane == id)
    }

    /// A letter and a number, which stand for this question only.
    pub(super) fn code(&mut self, what: &str) -> String {
        const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz";
        loop {
            self.count += 1;
            let mut h = std::hash::DefaultHasher::new();
            (self.count, what).hash(&mut h);
            let n = h.finish() as usize;
            let code = format!("{}{}", LETTERS[n % LETTERS.len()] as char, 2 + n / LETTERS.len() % 8);
            if !self.spent.contains(&code) && self.asks.iter().all(|a| a.code != code) {
                self.spent.push(code.clone());
                let over = self.spent.len().saturating_sub(SPENT);
                self.spent.drain(..over);
                return code;
            }
        }
    }
}

impl Core {
    /// `ph hook --hold`: the agent in a pane, or its subagent `name`, asks for a permission.
    pub(super) fn permit(&mut self, r: Req, reply: SyncSender<Option<Reply>>) {
        let Some(p) = self.pane_by_name(&r.pane).filter(|_| !r.pane.is_empty()).and_then(|id| self.panes.get(&id)).filter(|p| !r.claims && r.from == p.name) else {
            // No session may ask in the name of another.
            let _ = reply.send(Some(self.refuse("permit", &r.pane, "", "no such pane, or the question does not come from it".into())));
            return;
        };
        let id = p.id;
        let child = p.children.iter().find(|c| c.id == r.name && !r.name.is_empty()).map(|c| (c.id.clone(), c.name.clone()));
        let words = String::from_utf8_lossy(&r.data).into_owned();
        let later = r.kind.starts_with("later") && self.alone(id);
        if let Some((c, _)) = child.as_ref().filter(|_| !later) {
            self.child_asks(id, c, &words);
        }
        // Before a tool runs, Codex and Copilot show no question of their own.
        let menu = !r.kind.ends_with("no-menu") && self.has_menus(id);
        if later && !(menu && self.sees(id)) {
            let word = self.for_later(id, words, r);
            let _ = reply.send(Some(Reply::text(word.into())));
            return;
        }
        if r.text.is_empty() || !self.board_answers() || menu && self.sees(id) || self.permits.asks.len() >= MOST {
            let _ = reply.send(Some(Reply::ok()));
            return;
        }
        let (child, name) = child.unwrap_or_default();
        let text = if name.is_empty() { r.text } else { format!("asked by its subagent: {name}\n{}", r.text) };
        // Claude Code can show a long script only in part, so ph asks again all the same.
        let (p, now) = (&self.panes[&id], clock::epoch());
        let note = p.allowed.as_ref().filter(|a| !a.1.is_empty() && a.1 == p.session() && (0..JUST).contains(&(now - a.0))).map_or(String::new(), |a| {
            // A yes lets all of it run, so only a command that is nothing else is called the release.
            let release = text.lines().find_map(|l| l.strip_prefix("command: ")).is_some_and(|c| c.starts_with("gh release create ") && !c.contains(['&', '|', ';', '$', '`', '\\', '<', '>', '(']));
            let (s, what) = (now - a.0, if release { "for the release alone" } else { "for this whole command" });
            format!("You answered Claude Code's own question in this session at {}, {s} second{} before this one. This is ph's question, {what}.", auto::clock(a.0), if s == 1 { "" } else { "s" })
        });
        let code = self.permits.code(&text);
        // Never the command: log.jsonl has no arguments, which may hold a password. What they allowed stands in the ledger.
        self.log(json!({"pane": r.pane, "permit": code}));
        self.permits.asks.push(Ask { code, pane: id, child, words, says: r.title, text, note, since: clock::epoch(), menu, hook: r.line.first().map_or((0, None), |pid| (*pid, proc::start_time(*pid))), reply: Some(reply), act: String::new(), session: String::new(), lost: None, found: None });
        self.see_to_permits();
    }

    /// A session at which nobody sits asks, and has its answer at once. An act with a name (full.rs) gets a card, and once that has its yes the
    /// same command goes through, once. Anything else is refused, for the reason that the hook gives.
    fn for_later(&mut self, id: PaneId, words: String, r: Req) -> &'static str {
        self.forget_old();
        let (name, session) = (self.name_of(Some(id)), self.panes[&id].session().to_string());
        let refused = |why: &str| format!("{name} was refused what it asked for, without a card, since nobody sits there: {why}");
        if r.about.is_empty() {
            // Never the command here, which can hold a password.
            let _ = self.ledger(&refused(&r.no)).map_err(|e| eprintln!("ph: {e}"));
            return "refused";
        }
        if session.is_empty() || !self.board_answers() {
            return "none";
        }
        if let Some(i) = self.permits.yeses.iter().position(|y| y.pane == id && y.session == session && y.text == r.text) {
            // First the ledger, and without it no yes.
            if self.ledger(&format!("{name} used the yes to this now, once: {}", json!(r.text))).is_err() {
                return "none";
            }
            self.permits.yeses.remove(i);
            self.save();
            return "yes";
        }
        if self.permits.asks.iter().any(|a| a.reply.is_none() && a.pane == id && a.session == session && a.text == r.text) {
            return "card";
        }
        // Of one act there is one card or yes: the newest.
        self.permits.yeses.retain(|y| y.pane != id || y.act != r.about);
        self.permits.asks.retain(|a| a.reply.is_some() || a.pane != id || a.act != r.about);
        let open = self.permits.asks.iter().filter(|a| a.reply.is_none() && a.pane == id).count() + self.permits.yeses.iter().filter(|y| y.pane == id).count();
        if open >= EACH || self.permits.asks.len() >= MOST {
            return "full";
        }
        let code = self.permits.code(&r.text);
        self.log(json!({"pane": name, "permit": code}));
        self.permits.asks.push(Ask { code, pane: id, child: String::new(), words, says: r.title, text: r.text, note: String::new(), since: clock::epoch(), menu: false, hook: (0, None), reply: None, act: r.about, session, lost: None, found: None });
        self.save();
        self.see_to_permits();
        "card"
    }

    /// A yes that is over, and all that belongs to another conversation than the one that is in the pane now.
    fn forget_old(&mut self) {
        let (now, panes, mut over) = (clock::epoch(), &self.panes, Vec::new());
        // ph can miss the agent for a moment, and the session would wait for an answer that never comes, or the host user be asked again for what
        // they said yes to. After a minute nobody is there to hear that it is gone.
        let mut stays = |pane: PaneId, session: &str, lost: &mut Option<Instant>| match panes.get(&pane).map(|p| p.session()) {
            Some(s) if s == session => {
                *lost = None;
                true
            }
            Some("") => lost.get_or_insert_with(Instant::now).elapsed() < LOST,
            Some(_) => {
                if !over.contains(&pane) {
                    over.push(pane);
                }
                false
            }
            None => false,
        };
        self.permits.yeses.retain_mut(|y| y.at.0.elapsed().as_secs() < COUNTS as u64 && (0..COUNTS).contains(&(now - y.at.1)) && stays(y.pane, &y.session, &mut y.lost));
        self.permits.asks.retain_mut(|a| a.reply.is_some() || stays(a.pane, &a.session, &mut a.lost));
        over.into_iter().for_each(|id| self.ph_tells(id, "From ph: another conversation has begun in this pane, so what the one before asked the host user for on a card is gone. If it still matters, run the command again: it gets a new card.".into()));
    }

    /// The questions that ph has for the Floor, for `state`: `A held` for one that Claude Code waits for, `A dialog` for one on its screen,
    /// `A gone` for one that has left it and can still be let through.
    pub(super) fn asks_known(&self) -> Vec<String> {
        let held = self.permits.asks.iter().map(|a| (a.pane, "held"));
        let dialogs = self.permits.dialogs.iter().filter(|d| !d.given).map(|d| (d.pane, if d.gone { "gone" } else { "dialog" }));
        held.chain(dialogs).map(|(id, how)| format!("{} {how}", self.name_of(Some(id)))).collect()
    }

    /// A Floor stands beside the phantom that has said it can answer, and it is still the same program.
    pub(super) fn board_answers(&self) -> bool {
        self.permits.board.is_some_and(|(id, pid)| self.panel() == Some(id) && self.panes.get(&id).is_some_and(|p| p.pid == pid && p.exit.is_empty()))
    }

    /// ph's prefix was pressed, by the host user's own keyboard. A Floor that has the keys and has named letters hears of it, so that its
    /// buttons glow with the tabs.
    pub(super) fn lend(&mut self) {
        let Some(pane) = self.focus().filter(|id| self.hand && self.board_answers() && self.panel() == Some(*id) && !self.permits.letters.is_empty()) else { return };
        self.permits.lent = Some(Lent { pane, from: self.from, at: Instant::now() });
        self.sign(pane, GLOW);
    }

    /// Whether what comes after the prefix is the Floor's: one of its letters. It gets that with a sign on it, and only so does a
    /// letter answer there. For all else its buttons turn dark, and ph does what it always does.
    pub(super) fn floor_takes(&mut self, e: &Ev) -> bool {
        let Some(l) = self.permits.lent.take() else { return false };
        let letter = match e {
            Ev::Key(k) if self.hand && Mods::SHIFT.contains(k.mods) && self.focus() == Some(l.pane) => {
                let c = if k.key == Key::Enter && k.mods.is_empty() { Some('\r') } else { k.text.chars().next().filter(|_| k.text.len() == 1) };
                c.filter(|c| self.permits.letters.contains(*c))
            }
            _ => None,
        };
        self.sign(l.pane, letter.map_or(DARK, |c| SIGN + c as u32));
        if let Some(p) = self.panes.get_mut(&l.pane).filter(|_| letter.is_some()) {
            p.hand = Some(Instant::now());
        }
        letter.is_some()
    }

    /// The prefix that the Floor heard of is over: something else is in front, that window has gone, or nobody pressed a key.
    pub(super) fn see_to_lent(&mut self) {
        let Some(l) = &self.permits.lent else { return };
        let (pane, lit, late) = (l.pane, l.at.elapsed(), l.at.elapsed() >= GLOWS || l.from.is_some_and(|id| self.ui.iter().all(|c| c.sub.id != id)));
        if late || !self.prefix || self.focus() != Some(pane) {
            self.dirty |= late;
            self.prefix &= !late;
            self.permits.lent = None;
            self.log(json!({"op": "dark", "after": lit.as_millis() as u64}));
            self.sign(pane, DARK);
        }
    }

    pub(super) fn lent_due(&self) -> Option<Instant> {
        self.permits.lent.as_ref().map(|l| l.at + GLOWS)
    }

    fn sign(&mut self, pane: PaneId, n: u32) {
        if let Some(p) = self.panes.get_mut(&pane) {
            p.his(format!("\x1b[{n}~").into_bytes());
        }
    }

    /// They look at the pane, where its own dialog is.
    pub(super) fn sees(&self, id: PaneId) -> bool {
        self.visible(id) || self.ui.iter().any(|c| c.pane == Some(id))
    }

    /// It works for another session or for an automation (told.rs).
    fn alone(&self, id: PaneId) -> bool {
        self.panes.get(&id).is_some_and(|p| p.env.contains_key(STARTED_BY) || !p.auto.is_empty())
    }

    /// Whether its Claude Code can show a menu: it was started without the setting that ph gives where nobody sits, as one from before, one
    /// with settings of its own, or one that somebody typed into a shell. Its own command line says so.
    fn has_menus(&self, id: PaneId) -> bool {
        let pid = self.panes.get(&id).and_then(|p| self.fg_info(p).agent).map(|a| a.0);
        // The word behind --settings alone: a prompt can have these letters too.
        let no = |a: &str| a.split_whitespace().collect::<String>().contains(&format!("\"{NO_MENU}\":true"));
        let argv = pid.map_or(Vec::new(), proc::argv);
        !(argv.windows(2).any(|w| w[0] == "--settings" && no(&w[1])) || argv.iter().filter_map(|a| a.strip_prefix("--settings=")).any(no))
    }

    /// Lets go of what cannot wait here any longer: they have come to its pane, the Floor is gone, or the hook or the pane is. Its
    /// own dialog stands there. And writes what is left for the Floor.
    pub(super) fn see_to_permits(&mut self) {
        let answers = self.board_answers();
        self.forget_old();
        for a in std::mem::take(&mut self.permits.asks) {
            let Some(reply) = &a.reply else {
                self.permits.asks.push(a);
                continue;
            };
            let gone = !self.panes.contains_key(&a.pane) || a.hook.1.is_none() || proc::start_time(a.hook.0) != a.hook.1;
            if gone || !answers || a.menu && self.sees(a.pane) {
                let _ = reply.send(Some(Reply::ok()));
                if gone {
                    self.child_heard(a.pane, &a.child, &a.words);
                }
            } else {
                self.permits.asks.push(a);
            }
        }
        self.look_for_dialogs();
        if self.permits.board.is_none() {
            return;
        }
        let of = |a: &Ask| {
            let p = &self.panes[&a.pane];
            json!({"code": a.code, "kind": "permission", "agent": self.fg_info(p).agent.map_or("", |a| a.1), "pane": p.name, "session": p.session(), "name": self.called(a.pane), "about": p.about, "folder": self.fg_info(p).cwd, "asks": a.words, "says": a.says, "text": a.text, "note": a.note, "since": a.since, "options": [], "same": "", "age": "", "size": ""})
        };
        let all = Value::from(self.permits.asks.iter().map(of).chain(self.dialogs_for_floor()).collect::<Vec<_>>()).to_string();
        if let Some(dir) = self.dir().filter(|_| all != self.permits.wrote) {
            // Whole or not at all: the Floor reads it whenever it changes.
            let (file, tmp) = (format!("{dir}/phantom/asks.json"), format!("{dir}/phantom/asks.json.tmp"));
            match std::fs::write(&tmp, &all).and_then(|()| std::fs::rename(&tmp, &file)) {
                Ok(()) => self.permits.wrote = all,
                Err(e) => eprintln!("ph: cannot write {file}: {e}"),
            }
        }
    }

    /// The program of the Phactory Floor, if it is that which asks: its pane and its pid. Not one that it starts, either, since only
    /// its own process has the card and the key.
    pub(super) fn floor_of(&self, r: &Req) -> Result<(PaneId, i32), String> {
        let floor = self.panel().and_then(|id| self.panes.get(&id)).filter(|p| !r.claims && r.from == p.name && r.line.first() == Some(&p.pid));
        floor.map(|p| (p.id, p.pid)).ok_or("only the program of the Phactory Floor itself answers a question; nothing was answered".into())
    }

    /// The same, right after a key or a click of the host user there.
    pub(super) fn by_their_key(&self, r: &Req) -> Result<(), String> {
        let (id, _) = self.floor_of(r)?;
        if !self.panes[&id].just_keyed(5) {
            return Err("ph has seen no key of the host user on the Phactory Floor just now; nothing was answered".into());
        }
        Ok(())
    }

    /// The request `answer`. One with the `id` of an earlier one presses nothing, and says what became of that.
    pub(super) fn answer(&mut self, r: &Req) -> Result<String, String> {
        self.floor_of(r)?;
        let asked = self.permits.asks.iter().find(|a| a.code == r.name).map(|a| a.pane).or(self.permits.dialogs.iter().find(|d| d.code == r.name).map(|d| d.pane));
        let pane = self.answers.pane_of(&r.id).or(asked.map(|id| self.name_of(Some(id))));
        let Some(pane) = pane.filter(|_| !r.id.is_empty()) else { return self.answer_once(r) };
        let words = format!("{} {} {}", r.text, r.name, String::from_utf8_lossy(&r.data));
        if let Some(before) = self.answer_comes(r, &pane, &words).map_err(|e| format!("{e}; nothing was answered"))? {
            return Ok(before);
        }
        let said = self.answer_once(r);
        match &said {
            Err(why) => self.answer_entered(&r.id, Err(why), false),
            // Nothing was to be pressed for it.
            Ok(_) if self.permits.visit.as_ref().is_none_or(|v| v.id != r.id) => self.answer_over(&r.id),
            Ok(_) => {}
        }
        said
    }

    fn answer_once(&mut self, r: &Req) -> Result<String, String> {
        let board = self.floor_of(r)?;
        if r.text == "ready" {
            if self.permits.board.replace(board) != Some(board) {
                self.permits.wrote.clear();
            }
            self.permits.letters = r.data.iter().filter(|b| b.is_ascii_alphanumeric() || **b == b'\r').map(|b| *b as char).collect();
            self.see_to_permits();
            return Ok(self.permits.letters.clone());
        }
        self.by_their_key(r)?;
        let Some(i) = self.permits.asks.iter().position(|a| a.code == r.name) else {
            let said = self.answer_dialog(r);
            self.see_to_permits();
            return said;
        };
        let (a, word) = (&self.permits.asks[i], &r.text);
        if !["yes", "no"].contains(&word.as_str()) || r.data != a.text.as_bytes() {
            return Err("the card does not say letter by letter what is asked; nothing was answered".into());
        }
        // ph tells the session, so it has to be there: a shell in its place would run what is typed.
        if a.reply.is_none() && !self.panes.get(&a.pane).is_some_and(|p| p.session() == a.session && self.fg_info(p).agent.is_some()) {
            return Err("ph does not see its session in that pane now; nothing was answered. Try it again in a moment".into());
        }
        if a.found.is_some() && word == "yes" {
            self.bring_free().map_err(|e| format!("{e}; nothing was answered"))?;
        }
        let name = self.name_of(Some(a.pane));
        let why = if r.title.is_empty() { String::new() } else { format!(" ({})", r.title) };
        // First the ledger, and no more than ph knows: that keys came from a window of a terminal app, and not who pressed them.
        self.ledger(&format!("{name} asked for a permission ({}), {word}{why} on its card of the Phactory Floor, by keys from a terminal window: {}", a.code, json!(a.text)))?;
        let mut a = self.permits.asks.remove(i);
        if let Some(found) = a.found.take_if(|_| word == "yes") {
            self.log(json!({"pane": name, "permit": a.code, "answer": word}));
            self.save();
            self.see_to_permits();
            if let Err(e) = self.bring_take(a.pane, a.session, found, String::new()) {
                self.tell_from_ph(a.pane, format!("From ph: the host user said yes on their card, and nothing was installed: {e}"));
                return Err(e);
            }
            return Ok(format!("{name} has the {word}"));
        }
        let Some(reply) = a.reply else {
            let of = format!("From ph: the host user said {word} on their card to what you asked for: {}\n", a.words);
            let then = if word == "yes" { format!("Run exactly the same command again now, once, within {} minutes. If anything in it or on the other side is different by then, it gets a new card.", COUNTS / 60) } else { format!("{}Do not try it in another way; ask them what they want instead.", if r.title.is_empty() { String::new() } else { format!("Their words: {}\n", r.title) }) };
            if word == "yes" {
                self.permits.yeses.push(Yes { pane: a.pane, act: a.act, session: a.session, text: a.text, at: (Instant::now(), clock::epoch()), lost: None });
            }
            self.log(json!({"pane": name, "permit": a.code, "answer": word}));
            self.save();
            self.see_to_permits();
            self.tell_from_ph(a.pane, of + &then);
            return Ok(format!("{name} has the {word}"));
        };
        self.answer_pressed(&r.id, a.pane, Effect::Taken { hook: a.hook, child: !a.child.is_empty() }, r.text == "no");
        let _ = reply.send(Some(Reply::text(if r.title.is_empty() { word.clone() } else { format!("{word}\n{}", r.title) })));
        self.child_heard(a.pane, &a.child, &a.words);
        self.log(json!({"pane": name, "permit": a.code, "answer": word}));
        self.see_to_permits();
        Ok(format!("{name} has the {word}"))
    }
}
