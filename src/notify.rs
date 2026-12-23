// When to interrupt the owner, and the log of every decision. The core says
// what each agent does and where he is looking; the rule here says whether
// that is worth a banner. A small app of ours shows it (helper/), because
// macOS takes banners only from an app. In notify/cli.rs: `ph notify`. Not
// here: the marks on tabs and panes, which show every state all the time.
pub mod cli;

use crate::layout::PaneId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

/// A finished agent often goes on by itself at once: only then is it done.
const SETTLE: Duration = Duration::from_secs(2);
/// With this many banners up from the last minute the next ones share one.
const BURST: usize = 3;
const MINUTE: Duration = Duration::from_secs(60);
/// The shared banner's name. A pane's own banner has the pane's.
const SHARED: &str = "+more";
/// Longest text of a banner, in characters: macOS shows about two lines.
const TEXT: usize = 120;
/// The button of a banner, which does what a click does. No "Allow" beside
/// it: a banner shows a part of a question, and answers are typed in the pane.
const GO: &str = "Go to it";
/// How the helper is told what an older one does not know, and leaves out.
const SUBTITLE: &str = "PH_BANNER_SUBTITLE";
const BUTTON: &str = "PH_BANNER_BUTTON";

pub struct Setting {
    pub name: &'static str,
    pub what: &'static str,
    /// None for a number.
    pub choices: &'static [&'static str],
    default: &'static str,
}

const fn set(name: &'static str, what: &'static str, choices: &'static [&'static str], default: &'static str) -> Setting {
    Setting { name, what, choices, default }
}

const MODE: usize = 0;
const SOUND: usize = 1;
const INSIDE: usize = 2;
const HOOK: usize = 3;
const WORK: usize = 4;
const WAIT: usize = 5;
const CAP: usize = 6;
pub const SETTINGS: [Setting; 7] = [
    set("mode", "log: only write down what it would send; on: send it; off: neither", &["log", "on", "off"], "log"),
    set("sound", "which banners make a sound", &["none", "blocked", "all"], "none"),
    set("inside", "a banner also while you are in ph, on another tab or pane", &["off", "on"], "off"),
    set("hook", "what a Claude Code hook of your own announces too (Claude waits or has finished): send it as well, or skip it", &["send", "skip"], "send"),
    set("work", "seconds an agent must have worked for its end to be news", &[], "120"),
    set("wait", "seconds a blocked agent waits for you before the banner", &[], "6"),
    set("cap", "banners a day, at most", &[], "25"),
];

/// The settings, each as the word he would type.
#[derive(Clone, PartialEq)]
pub struct Settings([String; SETTINGS.len()]);

impl Default for Settings {
    fn default() -> Self {
        Settings(std::array::from_fn(|i| SETTINGS[i].default.into()))
    }
}

impl Settings {
    fn is(&self, i: usize, v: &str) -> bool {
        self.0[i] == v
    }

    fn num(&self, i: usize) -> u64 {
        self.0[i].parse().unwrap_or(0)
    }

    /// `mode=on work=60`: all of it, or nothing and what is wrong.
    fn change(&mut self, words: &str) -> Result<(), String> {
        let mut new = self.clone();
        for w in words.split_whitespace() {
            let (k, v) = w.split_once('=').ok_or_else(|| format!("{w:?} is not a setting; say for example mode=on"))?;
            let i = SETTINGS.iter().position(|s| s.name == k).ok_or_else(|| format!("no setting {k:?}; there are {}", SETTINGS.map(|s| s.name).join(", ")))?;
            let c = SETTINGS[i].choices;
            if c.is_empty() && v.parse::<u32>().is_err() {
                return Err(format!("{k} is a number"));
            }
            if !c.is_empty() && !c.contains(&v) {
                return Err(format!("{k} is one of {}", c.join(", ")));
            }
            new.0[i] = v.into();
        }
        *self = new;
        Ok(())
    }

    fn saved(&self) -> BTreeMap<String, String> {
        SETTINGS.iter().zip(&self.0).map(|(s, v)| (s.name.into(), v.clone())).collect()
    }
}

/// Where the owner is, as far as focus events tell.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Eyes {
    /// On this pane.
    Pane,
    /// In ph's window, on another tab or pane.
    Inside,
    /// In another window or app.
    Away,
    /// No window of ph is open.
    Detached,
}

/// What an agent wants, and whose it is.
#[derive(Clone, Default)]
pub struct Event {
    pub pane: String,
    pub tab: String,
    pub agent: String,
    pub state: String,
    pub kind: String,
    pub msg: String,
    /// Its state as the title of its pane shows it: `(°□°) ▲ blocked`.
    pub face: String,
    /// It is a program that failed and never was an agent.
    pub stranger: bool,
}

/// The rule: a reason to send a banner, or (Err) a reason not to. The reasons
/// are fixed texts, so the log can count them. What only time can tell, a
/// blocked agent answered within the wait, has been settled before this.
fn decide(s: &Settings, e: &Event, worked: u64, resumed: bool, eyes: Eyes, sent: u64) -> Result<&'static str, &'static str> {
    if e.stranger {
        return Err("not an agent");
    }
    if resumed {
        return Err("has not worked since ph was restarted");
    }
    match eyes {
        Eyes::Pane => return Err("you are looking at it"),
        Eyes::Inside if s.is(INSIDE, "off") => return Err("you are in ph, which shows it"),
        _ => {}
    }
    // His hook hears Claude Code's permission_prompt, which comes for a
    // question too, and idle_prompt, which comes a minute after the end.
    if s.is(HOOK, "skip") && e.agent == "claude" && (e.state == "done" || (e.state == "blocked" && e.kind != "auth")) {
        return Err("your own hook announces it");
    }
    if e.state == "done" && worked < s.num(WORK) {
        return Err("worked too short");
    }
    if sent >= s.num(CAP) {
        return Err("enough banners today");
    }
    Ok(match e.state.as_str() {
        "blocked" => "waits for you",
        "error" => "failed",
        _ => "finished after long work",
    })
}

/// What we know of one pane.
struct Watch {
    event: Event,
    /// Since when it is in this state.
    since: Instant,
    /// Working time of this run. A question in the middle is part of the run,
    /// but not of the time.
    worked: Duration,
    /// When to decide, while it is not settled.
    due: Option<Instant>,
    /// Its banner is up (or would be), and whether that is the shared one.
    up: Option<bool>,
    /// It came back with a restart of the daemon and has not worked since:
    /// what it says now is old news.
    resumed: bool,
}

impl Watch {
    fn new() -> Self {
        Watch { event: Event::default(), since: Instant::now(), worked: Duration::ZERO, due: None, up: None, resumed: false }
    }
}

/// What the layout file keeps.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Saved {
    settings: BTreeMap<String, String>,
    day: String,
    sent: u64,
    /// The panes whose banners are up, and which share one.
    up: Vec<(PaneId, bool)>,
}

/// What the helper is to do: its arguments, and what else it is told, by name.
type Job = (Vec<String>, Vec<(&'static str, String)>);

pub struct Notify {
    settings: Settings,
    panes: BTreeMap<PaneId, Watch>,
    /// How many banners today, and which day that is.
    day: String,
    sent: u64,
    /// The banners of the last minute that are still up, for BURST.
    recent: Vec<(PaneId, Instant)>,
    log: String,
    helper: String,
    sock: String,
    /// To the thread that runs the helper, once there is one.
    to_helper: Option<Sender<Job>>,
    helping: Option<std::thread::JoinHandle<()>>,
}

impl Notify {
    /// `dir`: the folder ph keeps everything in.
    pub fn new(dir: Option<String>, sock: &str) -> Self {
        let sock = std::path::absolute(sock).map_or(sock.into(), |p| p.to_string_lossy().into_owned());
        let log = dir.as_ref().map(|d| format!("{d}/notify.jsonl")).unwrap_or_default();
        let helper = cli::helper(&dir.unwrap_or_default());
        Notify { settings: Settings::default(), panes: BTreeMap::new(), day: String::new(), sent: 0, recent: Vec::new(), log, helper, sock, to_helper: None, helping: None }
    }

    // ---- what the core tells ----

    /// A pane has a new state, or a blocked one asks something else.
    pub fn changed(&mut self, id: PaneId, e: Event) {
        let now = Instant::now();
        let w = self.panes.entry(id).or_insert_with(Watch::new);
        let was = std::mem::replace(&mut w.event, e);
        let state = w.event.state.as_str();
        if was.state == "working" {
            w.worked += now - w.since;
        }
        if state == "working" {
            w.resumed = false;
            if was.state != "blocked" {
                w.worked = Duration::ZERO;
            }
        }
        w.since = now;
        let due = w.due.take();
        let same = was.state == state;
        w.due = match state {
            "blocked" => Some(now + Duration::from_secs(self.settings.num(WAIT))),
            "done" => Some(now + SETTLE),
            "error" => Some(now),
            _ => None,
        };
        if same && due.is_some() {
            w.due = due; // it keeps its turn, or one that asks all the time never gets it
        } else if due.is_some() {
            self.write(&was, "nothing", if was.state == "blocked" { "answered in time" } else { "went on by itself" }, None, id);
        }
        if self.panes[&id].due.is_none() {
            self.take_down(id);
        }
    }

    /// The owner looks at this pane.
    pub fn seen(&mut self, id: PaneId) {
        self.settle(id, "you looked at it");
    }

    pub fn closed(&mut self, id: PaneId) {
        self.settle(id, "the pane closed");
        self.panes.remove(&id);
    }

    fn settle(&mut self, id: PaneId, why: &str) {
        let Some(w) = self.panes.get_mut(&id) else { return };
        if w.due.take().is_some() {
            let e = w.event.clone();
            self.write(&e, "nothing", why, None, id);
        }
        self.take_down(id);
    }

    /// When something is to be decided next.
    pub fn due(&self) -> Option<Instant> {
        self.panes.values().filter_map(|w| w.due).min()
    }

    /// The panes to decide about now.
    pub fn ripe(&self) -> Vec<PaneId> {
        let now = Instant::now();
        self.panes.iter().filter(|(_, w)| w.due.is_some_and(|t| now >= t)).map(|(id, _)| *id).collect()
    }

    pub fn judge(&mut self, id: PaneId, eyes: Eyes) {
        let today = local("%Y-%m-%d");
        if today != self.day {
            (self.day, self.sent) = (today, 0);
        }
        let Some(w) = self.panes.get_mut(&id) else { return };
        w.due = None;
        let e = w.event.clone();
        match decide(&self.settings, &e, w.worked.as_secs(), w.resumed, eyes, self.sent) {
            Err(why) => {
                self.write(&e, "nothing", why, None, id);
                self.take_down(id); // what it showed is no longer so
            }
            Ok(why) => self.send(id, &e, why),
        }
    }

    // ---- banners ----

    fn send(&mut self, id: PaneId, e: &Event, why: &str) {
        let now = Instant::now();
        self.recent.retain(|(p, t)| *p != id && now - *t < MINUTE && self.panes.get(p).is_some_and(|w| w.up == Some(false)));
        // A pane that has a banner of its own gets the next in its place.
        let shared = self.recent.len() >= BURST && self.panes[&id].up != Some(false);
        let another = shared && self.panes.values().any(|w| w.up == Some(true));
        if !shared {
            self.recent.push((id, now));
        }
        self.sent += !another as u64;
        if self.panes[&id].up == Some(!shared) {
            self.take_down(id);
        }
        let Some(w) = self.panes.get_mut(&id) else { return };
        w.up = Some(shared);
        let (mut title, mut body) = words(e, w.worked);
        let mut first = e.pane.clone();
        let mut sharing: Vec<&Watch> = self.panes.values().filter(|w| w.up == Some(true)).collect();
        if shared && sharing.len() > 1 {
            sharing.sort_by_key(|w| w.since);
            first = sharing[0].event.pane.clone(); // a click goes to the one that has waited longest
            title = format!("{} more agents want you", sharing.len());
            body = one_line(&sharing.iter().map(|w| name(&w.event)).collect::<Vec<_>>().join(", "));
        }
        let sharing = sharing.len();
        if self.sent >= self.settings.num(CAP) {
            body.push_str(" (the last banner today)");
        }
        let on = self.settings.is(MODE, "on");
        self.write(e, if on { "banner" } else { "log" }, why, Some((&title, &body)), id);
        if on {
            let sound = self.settings.is(SOUND, "all") || (self.settings.is(SOUND, "blocked") && e.state == "blocked");
            let banner = if shared { SHARED } else { &e.pane };
            // This is the place for another way to reach him, his phone for
            // example: the same words, handed to another program.
            // One that stands for many has no face; only a question needs him now.
            let subtitle = if sharing > 1 { String::new() } else { e.face.clone() };
            let button = if e.state == "blocked" { GO } else { "" };
            self.run(&["post", banner, &first, &self.sock.clone(), if sound { "sound" } else { "none" }, &title, &body], vec![(SUBTITLE, subtitle), (BUTTON, button.into())]);
        }
    }

    /// Take a pane's banner away. The shared one goes with the last pane in it.
    fn take_down(&mut self, id: PaneId) {
        let Some(w) = self.panes.get_mut(&id) else { return };
        let Some(shared) = w.up.take() else { return };
        let banner = if shared { SHARED.into() } else { w.event.pane.clone() };
        if self.settings.is(MODE, "on") && !(shared && self.panes.values().any(|w| w.up == Some(true))) {
            self.run(&["clear", &banner], vec![]);
        }
    }

    /// Take every banner away.
    fn clear(&mut self) {
        let any = self.panes.values_mut().filter_map(|w| w.up.take()).count() > 0;
        if any && self.settings.is(MODE, "on") {
            self.run(&["clear", "all"], vec![]);
        }
    }

    /// The layout is about to be forgotten, and the next panes get the same
    /// names: a banner left behind would lead to a wrong one.
    pub fn forget(&mut self) {
        self.clear();
        self.to_helper = None;
        if let Some(t) = self.helping.take() {
            let _ = t.join(); // the daemon ends next: only here it waits, under a second
        }
    }

    /// Have the helper do something. A thread of its own runs one after the
    /// other, so that a banner and its taking away stay in order and nothing
    /// here waits. What the helper complains about ends up in daemon.log.
    fn run(&mut self, args: &[&str], more: Vec<(&'static str, String)>) {
        let helper = self.helper.clone();
        let to = self.to_helper.get_or_insert_with(|| {
            let (tx, rx) = channel::<Job>();
            self.helping = Some(std::thread::spawn(move || {
                for (args, more) in rx {
                    let mut cmd = std::process::Command::new(&helper);
                    match cmd.args(args).envs(more).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).spawn() {
                        // The core may reap it first; then this only says that it is gone.
                        Ok(mut child) => drop(child.wait()),
                        Err(e) => eprintln!("ph: cannot run {helper}: {e}"),
                    }
                }
            }));
            tx
        });
        let _ = to.send((args.iter().map(|a| a.to_string()).collect(), more));
    }

    // ---- the log ----

    /// One line for each decision, with the banner's words only if there is
    /// (or would be) a banner.
    fn write(&self, e: &Event, decision: &str, why: &str, banner: Option<(&str, &str)>, id: PaneId) {
        if self.settings.is(MODE, "off") || self.log.is_empty() {
            return;
        }
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let worked = self.panes.get(&id).map_or(0, |w| w.worked.as_secs());
        let mut v = serde_json::json!({
            "t": ms, "time": local("%Y-%m-%d %H:%M:%S"), "pane": e.pane, "tab": e.tab, "agent": e.agent,
            "state": e.state, "kind": e.kind, "worked": worked, "decision": decision, "why": why,
        });
        if let Some((title, body)) = banner {
            (v["title"], v["body"]) = (title.into(), body.into());
        }
        use std::os::unix::fs::OpenOptionsExt;
        let f = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&self.log);
        if let Err(err) = f.and_then(|mut f| writeln!(f, "{v}")) {
            eprintln!("ph: cannot write {}: {err}", self.log);
        }
    }

    // ---- settings and restart ----

    /// The `notify` request: change some settings, or with none only say what
    /// they are and where everything is.
    pub fn request(&mut self, words: &str) -> Result<serde_json::Value, String> {
        let mut new = self.settings.clone();
        new.change(words)?;
        if new.is(MODE, "on") && !std::path::Path::new(&self.helper).exists() {
            return Err("the app that shows banners is not installed; run ph setup --notify (ph notify install is the same)".into());
        }
        if new.0[MODE] != self.settings.0[MODE] {
            self.clear(); // with the old mode: only then are there any
            self.sent = 0; // what log only counted must not use up the first day
        }
        self.settings = new;
        let sent = if self.day == local("%Y-%m-%d") { self.sent } else { 0 };
        Ok(serde_json::json!({"settings": self.settings.saved(), "sent": sent, "log": self.log}))
    }

    /// Banners are on and nothing can show them.
    pub fn no_app(&self) -> bool {
        self.settings.is(MODE, "on") && !std::path::Path::new(&self.helper).exists()
    }

    pub fn saved(&self) -> Saved {
        let on = self.settings.is(MODE, "on");
        let up = self.panes.iter().filter(|_| on).filter_map(|(id, w)| Some((*id, w.up?))).collect();
        Saved { settings: self.settings.saved(), day: self.day.clone(), sent: self.sent, up }
    }

    /// After a restart: the banners that were up are still there, and every
    /// pane's agent is only resumed. `panes` are the ids and names.
    pub fn restore(&mut self, s: Saved, panes: impl Iterator<Item = (PaneId, String)>) {
        for (k, v) in &s.settings {
            let _ = self.settings.change(&format!("{k}={v}")); // one that is gone has its default
        }
        (self.day, self.sent) = (s.day, s.sent);
        let up: BTreeMap<PaneId, bool> = s.up.into_iter().collect();
        for (id, pane) in panes {
            self.panes.insert(id, Watch { event: Event { pane, ..Default::default() }, up: up.get(&id).copied(), resumed: true, ..Watch::new() });
        }
    }
}

/// Whose banner it is: the tab, and the agent in it.
fn name(e: &Event) -> String {
    one_line(&format!("{} · {}", e.tab, e.agent))
}

/// A banner's title and text. The text says all there is: hardly anyone
/// clicks a banner.
fn words(e: &Event, worked: Duration) -> (String, String) {
    let mins = worked.as_secs().div_ceil(60);
    let what = match (e.state.as_str(), e.kind.as_str()) {
        ("blocked", "permission") => "asks for permission".into(),
        ("blocked", "question") => "has a question".into(),
        ("blocked", "auth") => "needs a login".into(),
        ("blocked", _) => "waits for you".into(),
        ("error", _) => "failed".into(),
        _ => format!("finished after {mins} min"),
    };
    let msg = if e.msg.trim().is_empty() { what } else { format!("{what}: {}", e.msg) };
    (name(e), one_line(&msg))
}

/// Text from an agent, fit to show: one line, short, without control
/// characters or the ones that turn the direction of what follows.
fn one_line(s: &str) -> String {
    let s: String = s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= TEXT { s } else { s.chars().take(TEXT - 1).collect::<String>() + "…" }
}

/// The time here, in strftime's format.
fn local(format: &str) -> String {
    let format = std::ffi::CString::new(format).unwrap_or_default();
    let mut buf = [0u8; 64];
    // SAFETY: tm is plain data that localtime_r fills, and strftime writes at
    // most the size it is given.
    let n = unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        libc::strftime(buf.as_mut_ptr().cast(), buf.len(), format.as_ptr(), &tm)
    };
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings, agent, state, kind, seconds worked, where he looks, banners
    /// today, and the answer.
    type Case = (&'static str, &'static str, &'static str, &'static str, u64, Eyes, u64, Result<&'static str, &'static str>);

    /// A unit test on purpose, where this project has workflows: the rule is a
    /// decision of the owner's, and this table is that decision, every case
    /// and its answer side by side, which 20 workflows would only hide. The
    /// workflows a01 to a06 test the paths around it. Change a line here only
    /// when he has changed his mind.
    #[test]
    fn the_rule() {
        use Eyes::*;
        let day = "";
        let table: &[Case] = &[
            // settings     agent     state      kind          worked eyes sent
            (day,           "claude", "blocked", "permission", 5,   Away,     0,  Ok("waits for you")),
            (day,           "claude", "blocked", "question",   5,   Detached, 0,  Ok("waits for you")),
            (day,           "codex",  "error",   "",           5,   Away,     0,  Ok("failed")),
            (day,           "claude", "done",    "",           30,  Away,     0,  Err("worked too short")),
            (day,           "claude", "done",    "",           119, Away,     0,  Err("worked too short")),
            (day,           "claude", "done",    "",           120, Away,     0,  Ok("finished after long work")),
            (day,           "claude", "done",    "",           180, Detached, 0,  Ok("finished after long work")),
            // The pane in front: never, whatever it is and whatever is set.
            (day,           "claude", "blocked", "permission", 5,   Pane,     0,  Err("you are looking at it")),
            (day,           "claude", "error",   "",           5,   Pane,     0,  Err("you are looking at it")),
            ("inside=on",   "claude", "done",    "",           180, Pane,     0,  Err("you are looking at it")),
            // Another tab or pane while he is in ph: the tab and the count show it.
            (day,           "claude", "blocked", "permission", 5,   Inside,   0,  Err("you are in ph, which shows it")),
            ("inside=on",   "claude", "blocked", "permission", 5,   Inside,   0,  Ok("waits for you")),
            ("inside=on",   "claude", "done",    "",           30,  Inside,   0,  Err("worked too short")),
            // His own hook, if he leaves Claude's prompts and ends to it.
            ("hook=skip",   "claude", "blocked", "permission", 5,   Away,     0,  Err("your own hook announces it")),
            ("hook=skip",   "claude", "blocked", "question",   5,   Away,     0,  Err("your own hook announces it")),
            ("hook=skip",   "claude", "done",    "",           180, Away,     0,  Err("your own hook announces it")),
            ("hook=skip",   "claude", "blocked", "auth",       5,   Away,     0,  Ok("waits for you")),
            ("hook=skip",   "claude", "error",   "",           5,   Away,     0,  Ok("failed")),
            ("hook=skip",   "codex",  "blocked", "permission", 5,   Away,     0,  Ok("waits for you")),
            // The cap of the day holds for all of them.
            (day,           "claude", "blocked", "permission", 5,   Away,     24, Ok("waits for you")),
            (day,           "claude", "blocked", "permission", 5,   Away,     25, Err("enough banners today")),
            ("cap=0",       "codex",  "error",   "",           5,   Away,     0,  Err("enough banners today")),
            ("work=20",     "claude", "done",    "",           30,  Away,     0,  Ok("finished after long work")),
        ];
        for (set, agent, state, kind, worked, eyes, sent, want) in table {
            let mut s = Settings::default();
            s.change(set).unwrap();
            let e = Event { agent: agent.to_string(), state: state.to_string(), kind: kind.to_string(), ..Default::default() };
            assert_eq!(decide(&s, &e, *worked, false, *eyes, *sent), *want, "{set} {agent} {state} {kind} {worked} s {eyes:?} {sent} sent");
            assert!(decide(&s, &e, *worked, true, *eyes, *sent).is_err(), "old news after a restart: {agent} {state}");
            assert!(decide(&s, &Event { stranger: true, ..e }, *worked, false, *eyes, *sent).is_err(), "not an agent: {state}");
        }
    }
}
