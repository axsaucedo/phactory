// What the phantom may do with plugins: it asks (`ph plugins add`, `update`), and the daemon brings. The phantom only says which one: a process that
// the daemon starts itself, and knows by its pid, fetches it (added.rs), so no file and no word of a session counts here. An update from the
// main branch of a repository of the host user's own goes in at once, if they said yes to that plugin on a card before and a line of their mandate
// lets the phantom. All else is a card on the Phactory Floor. Not here: what other sessions get, which is no more than a word to the host user.
use super::Core;
use super::permit::Ask;
use crate::layout::PaneId;
use crate::proto::Req;
use crate::{clock, plug, pty};
use serde_json::json;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};

/// What stands in the line of the mandate that lets the phantom.
const LINE: &str = "ph plugins update";

/// The files that a card is about: where they wait, and their checksum.
#[derive(Clone, Default)]
pub(super) struct Found {
    name: String,
    stage: String,
    mark: String,
    /// OWNER/REPO and the folder in it, if that is the host user's own. From their yes on the phantom may update it from there.
    own: Option<(String, String)>,
}

/// The process that brings one, for the phantom in `pane` and its conversation.
pub(super) struct Bring {
    pid: i32,
    pane: PaneId,
    session: String,
    /// It takes the files that had a yes, so it may say that yes (`may_add`).
    takes: bool,
    /// The number of the line of the mandate and its words, for an update without a card.
    line: Option<(String, String)>,
    found: Found,
    /// What the phantom hears once the files are in place, before what the process says.
    then: String,
    /// It has said what came of it.
    said: bool,
}

impl Bring {
    /// This request comes from that process, which has not yet said what came of it.
    fn says(&self, r: &Req, takes: bool) -> bool {
        !r.claims && r.line.first() == Some(&self.pid) && self.takes == takes && !self.said
    }

    pub(super) fn may_take(&self, r: &Req) -> bool {
        self.says(r, true)
    }
}

impl Core {
    /// `asks`: the phantom wants this plugin. An empty answer: there is no Floor that could ask, so it goes the way of every session.
    pub(super) fn bring_asked(&mut self, r: &Req) -> Result<String, String> {
        let pane = self.lead().filter(|id| !r.claims && r.from == self.name_of(Some(*id))).ok_or("only the phantom asks for that")?;
        self.bring_free()?;
        let [verb, name, rest @ ..] = &r.argv[..] else { return Err("which plugin?".into()) };
        // Another plugin can have that name by now. The record only takes away here: any session can write it.
        let here = crate::added::record(&self.dir().unwrap_or_default(), name).unwrap_or_default();
        let own = self.lead.own.get(name).filter(|o| verb == "update" && (format!("https://github.com/{}", o.0), &o.1) == (here.source, &here.folder)).cloned();
        let line = own.as_ref().and_then(|_| self.mandate_with(r, LINE));
        if line.is_none() && !self.board_answers() {
            return Ok(String::new());
        }
        let mut argv: Vec<&str> = vec!["fetch", verb, name];
        match &own {
            Some((repo, folder)) => argv.extend([&**repo, &**folder]),
            None => argv.extend(rest.iter().map(String::as_str)),
        }
        let (pid, session) = (self.bring_by(&argv)?, self.panes[&pane].session().to_string());
        self.bring = Some(Bring { pid, pane, session, takes: false, line, found: Found { name: name.clone(), ..Default::default() }, then: String::new(), said: false });
        self.save(); // after a restart the phantom is told to ask again
        Ok(format!("ph fetches {name} now, and tells you what comes of it. Nothing is changed yet"))
    }

    /// One at a time.
    pub(super) fn bring_free(&self) -> Result<(), String> {
        let busy = self.bring.as_ref().filter(|b| !b.said);
        busy.map_or(Ok(()), |b| Err(format!("ph still brings {}. Try it again in a moment", b.found.name)))
    }

    fn bring_by(&self, argv: &[&str]) -> Result<i32, String> {
        let failed = |e: std::io::Error| format!("cannot start ph plugins: {e}");
        let mut cmd = Command::new(std::env::current_exe().map_err(failed)?);
        cmd.arg("plugins").args(argv).env("PH_DIR", self.dir().ok_or("ph has no folder")?).env("PH_SOCK", &self.cfg.sock_path).env_remove("PH_PANE");
        pty::take_signals(&mut cmd);
        // Its end is told to the core like that of any program (`brought`).
        cmd.process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|c| c.id() as i32).map_err(failed)
    }

    /// `fetched`, by that process: the files wait in a folder of their own. `argv` has that folder, their checksum, OWNER/REPO and the folder in it if it
    /// is the host user's own, the two commits, and the text for a card. With no folder the text is why there is nothing to do.
    pub(super) fn bring_fetched(&mut self, r: &Req) -> Result<String, String> {
        let b = self.bring.as_mut().filter(|b| b.says(r, false)).ok_or("nobody asked you for a plugin")?;
        b.said = true;
        let (pane, session, line) = (b.pane, b.session.clone(), b.line.clone());
        let arg = |i: usize| r.argv.get(i).cloned().unwrap_or_default();
        let done = if arg(0).is_empty() { Err(arg(6)) } else { self.bring_on(r, pane, &session, line).map_err(|e| format!("{} was fetched and not installed: {e}", r.name)) };
        if let Err(why) = &done {
            self.tell_from_ph(pane, format!("From ph: {why}"));
        }
        done
    }

    fn bring_on(&mut self, r: &Req, pane: PaneId, session: &str, line: Option<(String, String)>) -> Result<String, String> {
        let arg = |i: usize| r.argv.get(i).cloned().unwrap_or_default();
        let (name, repo, from, to, text) = (&r.name, arg(2), arg(4), arg(5), arg(6));
        let found = Found { name: name.clone(), stage: arg(0), mark: arg(1), own: Some((repo.clone(), arg(3))).filter(|o| !o.0.is_empty()) };
        let new = plug::read(&found.stage, name)?;
        // The pane that it would stand in gets the keys that answer a permission, so that is the host user's to say each time.
        let old = plug::read(&self.dir().unwrap_or_default(), name).ok();
        let beside = [Some(&new), old.as_ref()].into_iter().flatten().any(|p| plug::SETS.iter().any(|k| !p.get(k).is_empty())) || self.lead.by.values().any(|by| by.0 == *name) || [&self.lead.panel, &self.lead.map].iter().any(|l| l.split(|c: char| !c.is_ascii_alphanumeric() && !"-_".contains(c)).any(|w| w == name));
        if let Some((n, words)) = line.filter(|_| !beside) {
            self.ledger(&format!("the phantom updated the plugin {name} from {from} to {to}, from main of github.com/{repo} (line {n}: {words})"))?;
            let then = format!("{name} is updated from {from} to {to}, the newest commit on GitHub's main. Line {n} of the mandate allows it, and the ledger has it.");
            return self.bring_take(pane, session.into(), found, then);
        }
        if self.panes.get(&pane).is_none_or(|p| p.session() != session) {
            return Err("another conversation has begun in this pane".into());
        }
        if !self.board_answers() {
            return Err("the Phactory Floor is not open, so there is no card for it".into());
        }
        let words = format!("{} the plugin {name}", if from.is_empty() { "Add" } else { "Update" });
        let act = format!("plugin {name}");
        self.permits.asks.retain(|a| a.found.is_none() || a.act != act);
        let code = self.permits.code(&text);
        self.log(json!({"pane": self.name_of(Some(pane)), "permit": code}));
        self.permits.asks.push(Ask { code, pane, child: String::new(), says: words.clone(), words, text, note: String::new(), since: clock::epoch(), menu: false, hook: (0, None), reply: None, act, session: session.into(), lost: None, found: Some(found) });
        self.save();
        self.see_to_permits();
        self.tell_from_ph(pane, "From ph: The host user has a card for it on the Floor. ph tells you what they say; don't ask again before.".into());
        Ok(String::new())
    }

    /// The yes is there, so these files and no others go in.
    pub(super) fn bring_take(&mut self, pane: PaneId, session: String, found: Found, then: String) -> Result<String, String> {
        let pid = self.bring_by(&["take", &found.stage, &found.name, &found.mark])?;
        self.bring = Some(Bring { pid, pane, session, takes: true, line: None, found, then, said: false });
        self.save();
        Ok(String::new())
    }

    /// `taken`, by that process: the files are in place, or `argv` says why not.
    pub(super) fn bring_taken(&mut self, r: &Req) -> Result<String, String> {
        let b = self.bring.as_mut().filter(|b| b.says(r, true)).ok_or("nobody asked you for a plugin")?;
        let [ok, said] = &r.argv[..] else { return Err("what came of it?".into()) };
        b.said = true;
        let (pane, found, then, ok) = (b.pane, b.found.clone(), b.then.clone(), ok == "ok");
        if ok {
            match found.own {
                Some(own) => self.lead.own.insert(found.name, own),
                None => self.lead.own.remove(&found.name),
            };
            self.save_settings();
        }
        self.tell_from_ph(pane, format!("From ph: {}", if ok { format!("{then} {said}") } else { said.clone() }.trim_start()));
        Ok(String::new())
    }

    /// It waits for one, for `owes` in the layout.
    pub(super) fn brings(&self, id: PaneId) -> bool {
        self.bring.as_ref().is_some_and(|b| b.pane == id && !b.said)
    }

    /// A program ended: was it that one? One that said nothing has failed.
    pub(super) fn brought(&mut self, pid: i32, status: &str) -> bool {
        let Some(b) = self.bring.take_if(|b| b.pid == pid) else { return false };
        if !b.said {
            self.tell_from_ph(b.pane, format!("From ph: the plugin {} was not brought: its process ended with {status}. One that takes longer than {} minutes is ended", b.found.name, crate::added::LONG.as_secs() / 60));
        }
        true
    }
}
