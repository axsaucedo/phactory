// `ph compact`: types /compact into a session that is at rest, and nothing else, and says how it ended. Only the session's own record
// knows that, since its state in ph is the same after one that was cancelled. A message would cancel it, so none goes in before its end.
use super::Core;
use super::children::NEEDS;
use super::dialog::stands;
use super::requests::one_line;
use super::tell::ENTER;
use crate::client::PHANTOM;
use crate::clock::Instant;
use crate::input;
use crate::layout::PaneId;
use crate::proto::{Reply, Req};
use crate::screen;
use crate::state::State;
use serde_json::{Value, json};
use std::io::{Read, Seek, SeekFrom};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

/// Between the command and its Enter, or an agent could take both for one paste. What they type meanwhile comes after it (`Pane::later`).
const PAUSE: Duration = Duration::from_millis(300);
/// How often the record is looked at.
const LOOK: Duration = Duration::from_secs(1);
/// Then nobody knows how it ended, and no message is held any longer. The slowest one seen took 303 s.
const LIMIT: Duration = Duration::from_secs(6 * 60);
/// So long Copilot has to note that it began. With nothing to compact it notes nothing, and says so only on its screen.
const BEGINS: Duration = Duration::from_secs(15);

pub(super) struct Compact {
    pane: PaneId,
    agent: &'static str,
    /// The record of the session, and how far it was read.
    file: String,
    at: u64,
    entered: bool,
    /// What its record has said of it so far: the id under which Copilot began it, since it also does some by itself, and Codex's sizes.
    so_far: String,
    next: Instant,
    until: Instant,
    reply: SyncSender<Option<Reply>>,
}

// These two are all that belongs to one agent.

/// What starts it, for an agent that ph can compact.
fn command(agent: &str) -> Option<&'static str> {
    match agent {
        "claude" | "codex" | "copilot" => Some("/compact"),
        _ => None,
    }
}

/// How it ended, if this line of the record says so. As Claude Code 2.1.358, Codex 0.180.0 and Copilot 1.0.130 write it.
fn ended(agent: &str, line: &Value, so_far: &mut String) -> Option<Result<String, String>> {
    let size = |n: &Value| n.as_u64().map_or("an unknown number of".into(), thousands);
    let done = |of: &Value, before: &str, after: &str| Some(Ok(format!("compacted, {} to {} tokens", size(&of[before]), size(&of[after]))));
    match agent {
        "claude" if line["subtype"] == "compact_boundary" => done(&line["compactMetadata"], "preTokens", "postTokens"),
        "copilot" => {
            let (data, id) = (&line["data"], line["data"]["compactionAttemptId"].as_str().unwrap_or(""));
            match line["type"].as_str()? {
                "session.compaction_start" if so_far.is_empty() && data["trigger"] == "manual" => *so_far = id.into(),
                "session.compaction_complete" if !id.is_empty() && id == so_far => {
                    return if data["success"] == true { done(data, "preCompactionTokens", "postCompactionTokens") } else { Some(Err(one_line(data["error"].as_str().unwrap_or("it failed")))) };
                }
                _ => {}
            }
            None
        }
        "codex" => {
            let what = &line["payload"];
            match what["type"].as_str().or(line["type"].as_str())? {
                "task_started" => *so_far = "begun".into(),
                // The end of the turn before, noted late.
                _ if so_far.is_empty() => {}
                // What the summary was made of is the talk as it was.
                "compacted" => *so_far = size(&what["latest_token_usage_record"]["usage"]["input_tokens"]),
                "token_count" if so_far != "begun" && !so_far.contains(" to ") => *so_far += &format!(" to {}", size(&what["info"]["last_token_usage"]["total_tokens"])),
                "turn_aborted" => return Some(Err("it was cancelled".into())),
                "task_complete" if so_far == "begun" => return Some(Err(one_line(what["error"]["message"].as_str().unwrap_or("it failed")))),
                "task_complete" => return Some(Ok(format!("compacted, {so_far} tokens"))),
                _ => {}
            }
            None
        }
        "claude" => {
            let said = line["content"].as_str().or(line["message"]["content"].as_str())?;
            let said = said.strip_prefix("<local-command-stdout>").or(said.strip_prefix("<local-command-stderr>"))?;
            let said = said.split("</local-command-").next().unwrap_or("");
            match said.split_once("Error during compaction: ") {
                Some((_, why)) => Some(Err(one_line(why))),
                None => said.contains("Compaction canceled").then(|| Err("it was cancelled".into())),
            }
        }
        _ => None,
    }
}

/// 356000 as 356,000.
fn thousands(n: u64) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", thousands(n / 1000), n % 1000) }
}

impl Core {
    /// Answers once it is over, or at once why nothing was typed.
    pub(super) fn compact(&mut self, r: Req, reply: SyncSender<Option<Reply>>) {
        if r.all {
            let _ = reply.send(Some(self.may(&r, None).map_or_else(Reply::err, |()| Reply::text(json!(self.sessions()).to_string()))));
            return;
        }
        self.log(json!({"op": "compact", "from": r.from, "pane": self.pane_word(&r.pane)}));
        let now = Instant::now();
        match self.begin_compact(&r) {
            Ok((pane, agent, file, at)) => self.compacts.push(Compact { pane, agent, file, at, entered: false, so_far: String::new(), next: now + PAUSE, until: now + LIMIT, reply }),
            Err(why) => _ = reply.send(Some(Reply::err(why))),
        }
    }

    /// For `--all`: every session but the phantom, hidden ones too. Each is then asked for alone.
    fn sessions(&self) -> Vec<&String> {
        self.panes.values().filter(|p| p.name != PHANTOM && self.lead() != Some(p.id) && self.fg_info(p).agent.is_some()).map(|p| &p.name).collect()
    }

    fn begin_compact(&mut self, r: &Req) -> Result<(PaneId, &'static str, String, u64), String> {
        let id = self.pane_by_name(&r.pane).filter(|_| !r.pane.is_empty()).ok_or(format!("no such pane {}", r.pane))?;
        self.may(r, Some(id))?;
        if !r.text.is_empty() || !r.data.is_empty() || !r.argv.is_empty() {
            return Err("compact takes no text; nothing was typed".into());
        }
        self.learn(id); // another conversation can be there since
        let not = |why: &str| Err(format!("not: {why}"));
        let p = &self.panes[&id];
        if p.name == PHANTOM || self.lead() == Some(id) {
            return not("it is the phantom");
        }
        let agent = self.fg_info(p).agent.map_or("", |a| a.1);
        let Some(typed) = command(agent) else { return not("no agent runs there that ph can compact") };
        if p.kind == NEEDS {
            return not("it waits for an answer");
        }
        if self.asks_on_screen(id) {
            return not("it asks something on its screen");
        }
        if let Some(why) = self.keeps_out(p, false) {
            return not(&why);
        }
        if p.state == State::Working {
            return not("it is at work");
        }
        if self.is_telling(id) {
            return not("a message is on its way");
        }
        let when = |f: &String| std::fs::metadata(f).and_then(|m| m.modified()).ok();
        let Some(file) = p.agent.as_ref().and_then(|a| if agent == "copilot" { Some(a.copilot_log()).filter(|f| when(f).is_some()) } else { a.transcripts().into_iter().max_by_key(when) }) else { return not("nothing was said in it yet") };
        let at = std::fs::metadata(&file).map_or(0, |m| m.len());
        let sent = self.type_into(id, false, false, |_| typed.into());
        if !sent.ok {
            return not(&sent.err);
        }
        self.panes.entry(id).and_modify(|p| (p.telling, p.line) = (Some(Instant::now() + 2 * PAUSE), Some(String::new())));
        Ok((id, agent, file, at))
    }

    pub(super) fn is_compacting(&self, id: PaneId) -> bool {
        self.compacts.iter().any(|c| c.pane == id)
    }

    pub(super) fn compact_due(&self) -> Option<Instant> {
        self.compacts.iter().map(|c| c.next).min()
    }

    pub(super) fn go_on_compacting(&mut self) {
        for mut c in std::mem::take(&mut self.compacts) {
            let came = if Instant::now() < c.next { None } else { self.compact_step(&mut c) };
            let Some(came) = came else {
                self.compacts.push(c);
                continue;
            };
            self.log(json!({"pane": self.name_of(Some(c.pane)), "compacted": came.is_ok()}));
            let _ = c.reply.send(Some(came.map_or_else(Reply::err, Reply::text)));
        }
    }

    fn compact_step(&mut self, c: &mut Compact) -> Option<Result<String, String>> {
        let not = |why: &str| Some(Err(format!("not: {why}")));
        let Some(p) = self.panes.get_mut(&c.pane) else { return not("it was closed") };
        if !p.exit.is_empty() || p.own.0 == State::None {
            return not("its agent has ended");
        }
        if !c.entered {
            if p.at_prompt() {
                p.line = None; // the next message would be joined to it
                return not("it asked something just now; the command was typed, but not submitted");
            }
            let enter = input::named_key("Enter")?;
            let sent = self.type_into(c.pane, false, false, |p| input::encode_for(&p.term, &enter));
            self.panes.entry(c.pane).and_modify(|p| p.telling = Some(Instant::now() + PAUSE));
            if !sent.ok {
                self.panes.entry(c.pane).and_modify(|p| p.line = None);
                return not(&sent.err);
            }
            (c.entered, c.next) = (true, Instant::now() + LOOK);
            return None;
        }
        let now = Instant::now();
        c.next = now + LOOK;
        let mut new = Vec::new();
        let _ = std::fs::File::open(&c.file).and_then(|mut f| f.seek(SeekFrom::Start(c.at)).and_then(|_| f.read_to_end(&mut new)));
        // A line that is still being written is read the next time.
        new.truncate(new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1));
        c.at += new.len() as u64;
        let came = new.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice(l).ok()).find_map(|v| ended(c.agent, &v, &mut c.so_far));
        let p = &self.panes[&c.pane];
        // Nothing came of its Enter: an agent can refuse it and keep the command in its line (tell.rs).
        let left = c.so_far.is_empty() && p.state != State::Working && p.has_in_line(command(c.agent)?);
        let after = |d: Duration| c.until - now <= LIMIT - d;
        match came {
            Some(came) => Some(came.map_err(|why| format!("not: {why}"))),
            None if !left && c.agent == "copilot" && c.so_far.is_empty() && after(BEGINS) && screen::screen_text(&p.term).contains("Nothing to compact") => not("it has nothing to compact"),
            None if left && now >= c.until => {
                self.panes.entry(c.pane).and_modify(|p| p.line = None); // what is held would be joined to it
                not("the command was typed, but its agent did not take the Enter")
            }
            // Never at a question, nor with what the host user has typed there since.
            None if left && after(ENTER) && self.keeps_out(p, false).is_none() && !stands(&p.term) => {
                c.next = now + ENTER;
                let enter = input::named_key("Enter")?;
                let sent = self.type_into(c.pane, false, false, |p| input::encode_for(&p.term, &enter));
                if sent.ok { None } else { not(&sent.err) }
            }
            None if now >= c.until => Some(Err("not known; ph read shows what is there".into())),
            None => None,
        }
    }
}
