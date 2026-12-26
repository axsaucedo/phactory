// When to interrupt the owner, and the log of every decision. The core says
// what each agent does; the rule here says whether that is worth a notification. A
// small app of ours shows it (helper/), because macOS takes notifications only from
// an app. In notify/cli.rs: `ph notify`. Not
// here: the marks on tabs and panes, which show every state all the time.
pub mod cli;

use crate::layout::PaneId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::mpsc::{Sender, channel};
use crate::clock::Instant;
use std::time::Duration;

/// A finished agent often goes on by itself at once: only then is it done.
const SETTLE: Duration = Duration::from_secs(2);
/// Once sent, a notification is left alone for this long, whatever he does: one
/// that is cleared before macOS has shown it is never shown, and macOS took 3.6 s
/// to look at one on his machine (2026-12-23).
const SHOWN: Duration = Duration::from_secs(5);
/// With this many notifications up from the last minute the next ones share one.
const BURST: usize = 3;
const MINUTE: Duration = Duration::from_secs(60);
/// The shared notification's name. A pane's own notification has the pane's.
const SHARED: &str = "+more";
/// Longest text of a notification, in characters: macOS shows about two lines.
const TEXT: usize = 120;
/// The button of a notification, which does what a click does. No "Allow" beside
/// it: a notification shows a part of a question, and answers are typed in the pane.
const GO: &str = "Go to it";
/// How the helper is told what an older one does not know, and leaves out.
const SUBTITLE: &str = "PH_BANNER_SUBTITLE";
const BUTTON: &str = "PH_BANNER_BUTTON";
const QUIET: &str = "PH_BANNER_QUIET";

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
const HOOK: usize = 2;
const WAIT: usize = 3;
pub const SETTINGS: [Setting; 4] = [
    set("mode", "on: send them; log: only write down what would be sent; off: neither", &["log", "on", "off"], "log"),
    set("sound", "which notifications make a sound; blocked: only those of an agent that needs you", &["none", "blocked", "all"], "blocked"),
    set("hook", "what a Claude Code hook of your own announces too: send it as well, or skip it", &["send", "skip"], "send"),
    set("wait", "seconds a blocked agent waits for you before the notification", &[], "6"),
];

/// Settings there were: one that was saved is ignored, one that is typed says this.
const GONE: [(&str, &str); 3] = [
    ("inside", "ph sends a notification wherever you are, but not of the tab in front of you"),
    ("work", "ph tells you of every agent that finishes, however short it worked"),
    ("cap", "there is no limit to the notifications of a day"),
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

    /// `mode=on wait=10`: all of it, or nothing and what is wrong.
    fn change(&mut self, words: &str) -> Result<(), String> {
        let mut new = self.clone();
        for w in words.split_whitespace() {
            let (k, v) = w.split_once('=').ok_or_else(|| format!("{w:?} is not a setting; say for example mode=on"))?;
            if let Some((_, why)) = GONE.iter().find(|g| g.0 == k) {
                return Err(format!("the setting {k} is gone: {why}"));
            }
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

/// What an agent wants, and whose it is.
#[derive(Clone, Default)]
pub struct Event {
    pub pane: String,
    pub tab: String,
    pub agent: String,
    /// Its folder, if the tab has another pane with the same agent.
    pub folder: String,
    pub state: String,
    pub kind: String,
    pub msg: String,
    /// Its state as the title of its pane shows it: `(°□°) ▲ blocked`.
    pub face: String,
    /// It has ended its turn and this many things still run behind it.
    pub behind: usize,
    /// It is a program that failed and never was an agent.
    pub stranger: bool,
}

/// The rule: a reason to send a notification, or (Err) a reason not to. `front`: the
/// pane is in the tab in front of a window that has the focus, so he sees it there (his
/// decision of 2026-12-25). Where else he is, in ph or not, is no part of it, nor how long the agent
/// worked, nor how many there were today (his decisions too). The reasons
/// are fixed texts, so the log can count them. What only time can tell, a
/// blocked agent answered within the wait, has been settled before this.
fn decide(s: &Settings, e: &Event, resumed: bool, front: bool, hidden: bool) -> Result<&'static str, &'static str> {
    if e.stranger {
        return Err("not an agent");
    }
    if resumed {
        return Err("has not worked since ph was restarted");
    }
    // His hook hears Claude Code's permission_prompt, which comes for a
    // question too, and idle_prompt, which comes a minute after the end.
    if s.is(HOOK, "skip") && e.agent == "claude" && (e.state == "done" || (e.state == "blocked" && !matches!(e.kind.as_str(), "auth" | "needs"))) {
        return Err("your own hook announces it");
    }
    if front {
        return Err("it is in the tab in front of you");
    }
    // The end of the work is the news, not a first reply in the middle of it.
    if e.state == "done" && e.behind > 0 {
        return Err("replied, and work goes on behind it");
    }
    // He put it out of the way: what it needs calls him there, and what is only to read stands in the sidebar.
    if e.state == "done" && hidden {
        return Err("it is hidden and only finished: the sidebar has it, to read");
    }
    Ok(match e.state.as_str() {
        "blocked" => "waits for you",
        "error" => "failed",
        _ => "finished",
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
    /// Its notification is up (or would be), and whether that is the shared one.
    up: Option<bool>,
    /// When it was sent, and when it is to go, once something has said so.
    sent: Option<Instant>,
    goes: Option<Instant>,
    /// It came back with a restart of the daemon and has not worked since:
    /// what it says now is old news.
    resumed: bool,
    /// He was told of the end of its work, and has asked nothing since. An agent that
    /// wakes itself up ends a turn each time, and those are no news of their own.
    told: bool,
    /// He has been at the pane since he was told.
    came: bool,
    /// The ends of turns since the one he was told of.
    more: usize,
}

impl Watch {
    fn new() -> Self {
        Watch { event: Event::default(), since: Instant::now(), worked: Duration::ZERO, due: None, up: None, sent: None, goes: None, resumed: false, told: false, came: false, more: 0 }
    }
}

/// What the layout file keeps.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Saved {
    settings: BTreeMap<String, String>,
    day: String,
    sent: u64,
    /// The panes whose notifications are up, and which share one.
    up: Vec<(PaneId, bool)>,
    click: String,
}

/// What the helper is to do: its arguments, and what else it is told, by name.
type Job = (Vec<String>, Vec<(&'static str, String)>);

pub struct Notify {
    settings: Settings,
    panes: BTreeMap<PaneId, Watch>,
    /// How many notifications today, and which day that is.
    day: String,
    sent: u64,
    /// The notifications of the last minute that are still up, for BURST.
    recent: Vec<(PaneId, Instant)>,
    /// What kept the last click from raising ph's window; empty if nothing did.
    click: String,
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
        Notify { settings: Settings::default(), panes: BTreeMap::new(), day: String::new(), sent: 0, recent: Vec::new(), click: String::new(), log, helper, sock, to_helper: None, helping: None }
    }

    // ---- what the core tells ----

    /// A pane has a new state, or a blocked one asks something else.
    pub fn changed(&mut self, id: PaneId, e: Event) {
        let now = Instant::now();
        let w = self.panes.entry(id).or_insert_with(Watch::new);
        let was = std::mem::replace(&mut w.event, e);
        let state = w.event.state.as_str();
        // What runs behind it after a reply is its work too, and the next turn goes on with it.
        if was.state == "working" || was.behind > 0 {
            w.worked += now - w.since;
        }
        if state == "working" {
            w.resumed = false;
            if was.state != "blocked" && was.behind == 0 {
                w.worked = Duration::ZERO;
            }
        }
        w.more += (state == "done" && was.state == "working") as usize;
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
        // Only new work makes old news of it: an agent that goes from done to idle
        // has not been looked at yet. After a restart the one that asked is gone.
        // Work it began by itself after a reply leaves that reply unread.
        let w = &self.panes[&id];
        let by_itself = w.told && matches!(was.state.as_str(), "done" | "idle");
        let answered = was.state == "blocked" && w.event.state != "blocked";
        if answered || (w.event.state == "working" && !by_itself) || w.resumed {
            self.fade(id);
        }
    }

    /// Something was entered in this pane: the next end of a turn answers it.
    pub fn asked(&mut self, id: PaneId) {
        if let Some(w) = self.panes.get_mut(&id) {
            w.told = false;
            if w.event.state == "done" {
                (w.event.behind, w.more) = (0, 0); // what it does now is for this
            }
        }
    }

    /// The owner came to this pane from elsewhere, or typed in it: what is up has
    /// done its work.
    pub fn seen(&mut self, id: PaneId) {
        if let Some(w) = self.panes.get_mut(&id) {
            w.came = true;
        }
        self.fade(id);
    }

    /// What is up for this pane goes, but not before it was shown.
    fn fade(&mut self, id: PaneId) {
        let Some(w) = self.panes.get_mut(&id).filter(|w| w.up.is_some() && w.goes.is_none()) else { return };
        w.goes = Some(w.sent.map_or_else(Instant::now, |t| t + SHOWN));
    }

    pub fn closed(&mut self, id: PaneId) {
        if let Some(w) = self.panes.get(&id).filter(|w| w.due.is_some()) {
            self.write(&w.event, "nothing", "the pane closed", None, id);
        }
        self.take_down(id);
        self.panes.remove(&id);
    }

    /// When something is to be decided next.
    pub fn due(&self) -> Option<Instant> {
        self.panes.values().flat_map(|w| [w.due, w.goes]).flatten().min()
    }

    /// The panes to decide about now.
    pub fn ripe(&self) -> Vec<PaneId> {
        let now = Instant::now();
        self.panes.iter().filter(|(_, w)| w.due.is_some_and(|t| now >= t)).map(|(id, _)| *id).collect()
    }

    /// Take down what is to go now. Whether anything was.
    pub fn tidy(&mut self) -> bool {
        let now = Instant::now();
        let go: Vec<PaneId> = self.panes.iter().filter(|(_, w)| w.goes.is_some_and(|t| now >= t)).map(|(id, _)| *id).collect();
        go.iter().for_each(|id| self.take_down(*id));
        !go.is_empty()
    }

    pub fn judge(&mut self, id: PaneId, front: bool, hidden: bool) {
        let today = local("%Y-%m-%d");
        if today != self.day {
            (self.day, self.sent) = (today, 0);
        }
        let Some(w) = self.panes.get_mut(&id) else { return };
        w.due = None;
        let e = w.event.clone();
        match decide(&self.settings, &e, w.resumed, front, hidden) {
            Err(why) => self.write(&e, "nothing", why, None, id),
            // At most one that alerts until he asks again or comes to the pane.
            Ok(_) if e.state == "done" && w.told && !w.came => self.add(id, &e),
            Ok(why) => self.send(id, &e, why),
        }
    }

    /// Another end of a turn that he did not ask for: the notification that is
    /// up says so, without alerting him again.
    fn add(&mut self, id: PaneId, e: &Event) {
        let on = self.settings.is(MODE, "on");
        let Some(w) = self.panes.get_mut(&id) else { return };
        let up = w.up == Some(false) && w.goes.is_none();
        // In place of one that macOS has not shown yet, he would see neither.
        if let Some(t) = w.sent.map(|t| t + SHOWN).filter(|t| up && Instant::now() < *t) {
            w.due = Some(t);
            return;
        }
        let (title, body) = words(e, w.worked, w.more);
        self.write(e, "nothing", "you were told, and have not asked again", None, id);
        if up && on {
            self.run(&["post", &e.pane, &e.pane, &self.sock.clone(), "none", &title, &body], vec![(SUBTITLE, e.face.clone()), (QUIET, "quiet".into())]);
        }
    }

    // ---- notifications ----

    fn send(&mut self, id: PaneId, e: &Event, why: &str) {
        let now = Instant::now();
        self.recent.retain(|(p, t)| *p != id && now - *t < MINUTE && self.panes.get(p).is_some_and(|w| w.up == Some(false)));
        // A pane that has a notification of its own gets the next in its place.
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
        (w.up, w.sent, w.goes) = (Some(shared), Some(now), None);
        if e.state == "done" {
            (w.told, w.came, w.more) = (true, false, 0);
        }
        let (mut title, mut body) = words(e, w.worked, 0);
        let mut first = e.pane.clone();
        let mut sharing: Vec<&Watch> = self.panes.values().filter(|w| w.up == Some(true)).collect();
        if shared && sharing.len() > 1 {
            sharing.sort_by_key(|w| w.since);
            first = sharing[0].event.pane.clone(); // a click goes to the one that has waited longest
            title = format!("{} more agents want you", sharing.len());
            body = one_line(&sharing.iter().map(|w| name(&w.event)).collect::<Vec<_>>().join(", "));
        }
        let sharing = sharing.len();
        let on = self.settings.is(MODE, "on");
        self.write(e, if on { "sent" } else { "log" }, why, Some((&title, &body)), id);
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

    /// One about a run of an automation that is no state of an agent: it was missed,
    /// or its command ended. It stays until the next of that automation: `pane`,
    /// where a click leads, may not be there any more.
    pub fn tell(&mut self, e: &Event) {
        let title = one_line(&format!("{} · {}", e.tab, e.agent));
        let body = one_line(&e.msg);
        let on = self.settings.is(MODE, "on");
        self.sent += 1;
        self.write(e, if on { "sent" } else { "log" }, "a run", Some((&title, &body)), 0);
        if on {
            let sound = if self.settings.is(SOUND, "all") { "sound" } else { "none" };
            self.run(&["post", &format!("+{}", e.tab), &e.pane, &self.sock.clone(), sound, &title, &body], vec![(SUBTITLE, e.face.clone())]);
        }
    }

    /// Take a pane's notification away. The shared one goes with the last pane in it.
    fn take_down(&mut self, id: PaneId) {
        let Some(w) = self.panes.get_mut(&id) else { return };
        w.goes = None;
        let Some(shared) = w.up.take() else { return };
        let banner = if shared { SHARED.into() } else { w.event.pane.clone() };
        if self.settings.is(MODE, "on") && !(shared && self.panes.values().any(|w| w.up == Some(true))) {
            self.run(&["clear", &banner], vec![]);
        }
    }

    /// Take every notification away.
    fn clear(&mut self) {
        let any = self.panes.values_mut().filter_map(|w| w.up.take()).count() > 0;
        if any && self.settings.is(MODE, "on") {
            self.run(&["clear", "all"], vec![]);
        }
    }

    /// The layout is about to be forgotten, and the next panes get the same
    /// names: a notification left behind would lead to a wrong one.
    pub fn forget(&mut self) {
        self.clear();
        self.to_helper = None;
        if let Some(t) = self.helping.take() {
            let _ = t.join(); // the daemon ends next: only here it waits, under a second
        }
    }

    /// Have the helper do something. A thread of its own runs one after the
    /// other, so that a notification and its taking away stay in order and nothing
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

    /// One line for each decision, with the notification's words only if there is
    /// (or would be) a notification.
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
            return Err("the app that shows notifications is not installed; run ph setup --notify (ph notify install is the same)".into());
        }
        if new.0[MODE] != self.settings.0[MODE] {
            self.clear(); // with the old mode: only then are there any
            self.sent = 0; // what log only counted was never sent
        }
        self.settings = new;
        let sent = if self.day == local("%Y-%m-%d") { self.sent } else { 0 };
        Ok(serde_json::json!({"settings": self.settings.saved(), "sent": sent, "log": self.log, "click": self.click}))
    }

    /// The app says how a click went, for `ph notify`: `refused` when macOS does
    /// not let it control Ghostty, else what Ghostty said.
    pub fn clicked(&mut self, why: &str) {
        self.click = one_line(why);
    }

    /// Notifications are on and nothing can show them.
    pub fn no_app(&self) -> bool {
        self.settings.is(MODE, "on") && !std::path::Path::new(&self.helper).exists()
    }

    /// What he has set, for the settings file.
    pub fn settings(&self) -> BTreeMap<String, String> {
        self.settings.saved()
    }

    /// From the settings file. One that is gone has its default.
    pub fn set(&mut self, s: &BTreeMap<String, String>) {
        for (k, v) in s {
            let _ = self.settings.change(&format!("{k}={v}"));
        }
    }

    pub fn saved(&self) -> Saved {
        let on = self.settings.is(MODE, "on");
        let up = self.panes.iter().filter(|_| on).filter_map(|(id, w)| Some((*id, w.up?))).collect();
        Saved { settings: self.settings.saved(), day: self.day.clone(), sent: self.sent, up, click: self.click.clone() }
    }

    /// After a restart: the notifications that were up are still there, and every
    /// pane's agent is only resumed. `panes` are the ids and names.
    pub fn restore(&mut self, s: Saved, panes: impl Iterator<Item = (PaneId, String)>) {
        for (k, v) in &s.settings {
            let _ = self.settings.change(&format!("{k}={v}")); // one that is gone has its default
        }
        (self.day, self.sent, self.click) = (s.day, s.sent, s.click);
        let up: BTreeMap<PaneId, bool> = s.up.into_iter().collect();
        for (id, pane) in panes {
            self.panes.insert(id, Watch { event: Event { pane, ..Default::default() }, up: up.get(&id).copied(), resumed: true, ..Watch::new() });
        }
    }
}

/// Whose notification it is: the tab, the agent in it, and its folder where
/// that alone would name two panes.
fn name(e: &Event) -> String {
    let folder = if e.folder.is_empty() { String::new() } else { format!(" · {}", e.folder) };
    one_line(&format!("{} · {}{folder}", e.tab, e.agent))
}

/// A notification's title and text. The text says all there is: hardly anyone
/// clicks a notification.
fn words(e: &Event, worked: Duration, more: usize) -> (String, String) {
    let worked = match worked.as_secs() {
        s @ 0..60 => format!("{} s", s.max(1)),
        s => format!("{} min", (s + 30) / 60),
    };
    let what = match (e.state.as_str(), e.kind.as_str()) {
        ("blocked", "permission") => "asks for permission".into(),
        ("blocked", "question") => "has a question".into(),
        ("blocked", "auth") => "needs a login".into(),
        ("blocked", _) => "waits for you".into(),
        ("error", _) => "failed".into(),
        _ => format!("finished after {worked}"),
    };
    let msg = if e.kind == "needs" { e.msg.clone() } else if e.msg.trim().is_empty() { what } else { format!("{what}: {}", e.msg) };
    let msg = match more {
        0 => msg,
        1 => format!("{msg}, 1 more reply since"),
        n => format!("{msg}, {n} more replies since"),
    };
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

    /// Settings, agent, state, kind, and the answer.
    type Case = (&'static str, &'static str, &'static str, &'static str, Result<&'static str, &'static str>);

    /// A unit test on purpose, where this project has workflows: the rule is a
    /// decision of the owner's, and this table is that decision, every case
    /// and its answer side by side, which 20 workflows would only hide. The
    /// workflows a01 to a06 test the paths around it. Change a line here only
    /// when he has changed his mind.
    #[test]
    fn the_rule() {
        let usual = "";
        let table: &[Case] = &[
            // settings     agent     state      kind
            (usual,         "claude", "blocked", "permission", Ok("waits for you")),
            (usual,         "claude", "blocked", "question",   Ok("waits for you")),
            (usual,         "codex",  "error",   "",           Ok("failed")),
            (usual,         "claude", "done",    "",           Ok("finished")),
            // His own hook, if he leaves Claude's prompts and ends to it.
            ("hook=skip",   "claude", "blocked", "permission", Err("your own hook announces it")),
            ("hook=skip",   "claude", "blocked", "question",   Err("your own hook announces it")),
            ("hook=skip",   "claude", "done",    "",           Err("your own hook announces it")),
            ("hook=skip",   "claude", "blocked", "auth",       Ok("waits for you")),
            ("hook=skip",   "claude", "blocked", "needs",      Ok("waits for you")),
            ("hook=skip",   "claude", "error",   "",           Ok("failed")),
            ("hook=skip",   "codex",  "blocked", "permission", Ok("waits for you")),
        ];
        for (set, agent, state, kind, want) in table {
            let mut s = Settings::default();
            s.change(set).unwrap();
            let e = Event { agent: agent.to_string(), state: state.to_string(), kind: kind.to_string(), ..Default::default() };
            assert_eq!(decide(&s, &e, false, false, false), *want, "{set} {agent} {state} {kind}");
            // His word of 26 December 2026, of hidden sessions: "maybe some are just informational. but let's keep aware of too much noise."
            assert_eq!(decide(&s, &e, false, false, true).is_ok(), want.is_ok() && *state != "done", "hidden: {set} {agent} {state} {kind}");
            assert!(decide(&s, &e, false, true, false).is_err(), "he looks at it: {agent} {state}");
            assert!(decide(&s, &e, true, false, false).is_err(), "old news after a restart: {agent} {state}");
            assert!(decide(&s, &Event { stranger: true, ..e }, false, false, false).is_err(), "not an agent: {state}");
        }
    }
}
