// `ph harness`: the lead, the one session that runs the others for the owner. It is a program in
// a pane of ph. This file is its loop: what he types and what happens to the sessions
// become reasons to think, one wake at a time. The thinking is mind.rs (`claude -p`), what it can do
// and may not is hands.rs, what is news is fleet.rs, what it knows is known.rs, and
// what he sees is screen.rs. While nothing happens no model is called.
mod fleet;
mod hands;
mod known;
mod mind;
mod screen;

use crate::client;
use crate::input::{Decoder, Ev, KeyEv};
use crate::look::Rgb;
use crate::quick::{Box as Field, Did, Raw, out, size};
use crate::vt::{Key, Mods};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// The pane it lives in, by which every other session knows it.
const LEAD: &str = "lead";
const MOUSE: &[u8] = b"\x1b[?1000h\x1b[?1006h\x1b]2;lead\x07";
const NO_MOUSE: &[u8] = b"\x1b[?1006l\x1b[?1000l";
/// How far apart two looks at the sessions are, and two at the login.
const LOOK: Duration = Duration::from_secs(1);
const LOGIN: Duration = Duration::from_secs(300);
const LOST: &str = "ph has lost your login, so no agent can go on for long. Run `ph restart` in a new window of your terminal, or `claude auth login`.";

enum Msg {
    Typed(Vec<u8>),
    Fleet(Result<fleet::Fleet, String>),
    News(Vec<serde_json::Value>),
    Login(bool),
    Say(String),
    Did(String),
    Needs(String),
    Awake(String),
    Failed { why: String, error: String, login: bool },
    End,
}

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    On,
    Working,
    Off,
}

struct Lead {
    me: String,
    model: String,
    tx: Sender<Msg>,
    colours: [Rgb; 3],
    fleet: fleet::Fleet,
    /// What he calls each pane, also once it is closed.
    titles: BTreeMap<String, String>,
    events: Vec<fleet::Event>,
    greeted: bool,
    tasks: String,
    /// Who and what, as in the file of the day.
    said: Vec<(String, String)>,
    /// Why it has to think, once it can.
    pending: Vec<String>,
    thinking: Option<Instant>,
    /// Not before this, after a failure, and how many there were.
    retry: Instant,
    failures: u32,
    login: bool,
    asked_login: Instant,
    /// What it needs him for, until he has written.
    need: Option<String>,
    /// What ph was told last of this pane's state.
    reported: &'static str,
    mode: Mode,
    awake: Option<(Mode, Option<Child>)>,
    declared: Instant,
    load: f64,
    input: Field,
    /// The chosen session, and those whose workers are shown.
    at: Option<String>,
    open: BTreeSet<String>,
    /// How many rows he has scrolled back.
    back: usize,
    /// Row, first column, pane: where a click goes.
    targets: Vec<(usize, usize, String)>,
}

/// `ph harness`: go to the lead, and open it first if there is none. With --session-id, which
/// is how ph starts it again after a restart, this is the lead itself.
pub fn run(a: &[String]) -> Result<String, String> {
    let after = |f: &str| a.iter().position(|x| x == f).and_then(|i| a.get(i + 1)).cloned();
    let model = after("--model").unwrap_or_else(|| "sonnet".into());
    let inside = a.iter().any(|x| x == "--session-id" || x == "--resume");
    let (tx, rx) = channel();
    if !inside {
        let me = client::my_pane();
        // One that was killed leaves its pane behind, with what it said last.
        if ended(&me) {
            client::ask(&me, json!({"op": "kill", "pane": LEAD}))?;
        }
        if client::ask(&me, json!({"op": "focus", "pane": LEAD})).is_err() {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
            known::setup()?;
            client::ask(&me, json!({"op": "newtab", "name": LEAD, "cwd": known::dir(), "argv": [exe.as_str(), "harness", "--session-id", LEAD, "--model", &model]}))?;
            client::ask(&me, json!({"op": "focus", "pane": LEAD}))?;
        }
        return Ok(LEAD.into());
    }
    let me = client::my_pane();
    if me.is_empty() {
        return Err("the lead runs in a pane of ph: ph harness opens it".into());
    }
    known::setup()?;
    // What ph started only starts it again when it is killed or crashes, and so it comes back by itself.
    while a.iter().any(|x| x == "--session-id") {
        let (began, exe) = (Instant::now(), std::env::current_exe().map_err(|e| e.to_string())?);
        let end = Command::new(exe).args(["harness", "--resume", LEAD, "--model", &model]).status().map_err(|e| e.to_string())?;
        if end.success() || began.elapsed() < Duration::from_secs(2) {
            return if end.success() { Ok(String::new()) } else { Err(format!("the lead ended at once: {end}. ph harness starts it again")) };
        }
    }
    let mut l = Lead::new(me, model, tx);
    let tty = Raw::enter();
    out(MOUSE);
    l.live(&rx);
    out(NO_MOUSE);
    drop(tty);
    Ok(String::new())
}

fn ended(me: &str) -> bool {
    let s: serde_json::Value = client::ask(me, json!({"op": "state"})).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut panes = s["tabs"].as_array().into_iter().flatten().flat_map(|t| t["panes"].as_array().into_iter().flatten());
    panes.any(|p| p["name"] == LEAD && p["exit"].as_str().is_some_and(|e| !e.is_empty()))
}

impl Lead {
    fn new(me: String, model: String, tx: Sender<Msg>) -> Lead {
        let now = Instant::now();
        Lead { me, model, tx, colours: Lead::theme(), fleet: Default::default(), titles: BTreeMap::new(), events: Vec::new(), greeted: false, tasks: known::read("tasks.md"), said: known::said(200), pending: Vec::new(), thinking: None, retry: now, failures: 0, login: true, asked_login: now, need: None, reported: "", mode: Mode::Working, awake: None, declared: now, load: 0.0, input: Field::default(), at: None, open: BTreeSet::new(), back: 0, targets: Vec::new() }
    }

    /// Until its terminal goes away. Reading keys, asking ph and thinking each have a thread of
    /// their own, so that none of them holds up the others or the screen.
    fn live(&mut self, rx: &Receiver<Msg>) {
        let (tx, me) = (self.tx.clone(), self.me.clone());
        std::thread::spawn(move || while tx.send(Msg::Fleet(fleet::now(&me))).is_ok() { std::thread::sleep(LOOK) });
        let (tx, me) = (self.tx.clone(), self.me.clone());
        std::thread::spawn(move || fleet::follow(&me, &|e| tx.send(Msg::News(e)).is_ok()));
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let mut b = [0u8; 4096];
            loop {
                let n = std::io::stdin().read(&mut b).unwrap_or(0);
                if tx.send(Msg::Typed(b[..n].to_vec())).is_err() || n == 0 {
                    return;
                }
            }
        });
        let mut keys = Decoder::new(false);
        let (mut had, mut shown) = (size(), String::new());
        loop {
            let mut evs = keys.flush_stale(crate::clock::Instant::now());
            let mut msg = rx.recv_timeout(Duration::from_millis(250)).ok();
            while let Some(m) = msg {
                match m {
                    Msg::Typed(b) if b.is_empty() => return mind::stop(),
                    Msg::Typed(b) => evs.extend(keys.feed(&b)),
                    m => self.heard(m),
                }
                msg = rx.try_recv().ok();
            }
            for e in evs {
                self.event(e, had.0);
            }
            self.think();
            self.keep_awake();
            self.report();
            had = size();
            let picture = self.draw(had);
            if picture != shown {
                out(picture.as_bytes());
                shown = picture;
            }
        }
    }

    fn say(&mut self, who: &str, text: &str) {
        known::day(who, text);
        self.said.push((who.into(), text.into()));
        self.back = 0;
    }

    fn heard(&mut self, m: Msg) {
        match m {
            Msg::Fleet(Ok(f)) => {
                self.titles.extend(f.panes.iter().map(|p| (p.name.clone(), p.title.clone())));
                let news = fleet::news(&mut self.events, &f);
                self.fleet = f;
                self.tasks = known::read("tasks.md");
                if !self.greeted {
                    self.greeted = true;
                    // Not in the file of the day: it is only how things stood.
                    self.said.push(("lead".into(), self.fleet.greeting(known::tasks(&self.tasks, "Next").len())));
                }
                for n in news {
                    self.say("ph", &n);
                    self.pending.push(n);
                }
                self.load = load();
                // Without it a session says "working" and gets nowhere.
                let every = if self.login { LOGIN } else { LOGIN / 10 };
                if self.asked_login.elapsed() > every && (!self.login || self.fleet.at_work() > 0) {
                    self.ask_login();
                }
            }
            Msg::News(all) => {
                let title = |p: &str| self.titles.get(p).cloned().unwrap_or_else(|| p.into());
                self.events.extend(all.iter().map(|v| fleet::Event::of(v, &title)));
            }
            Msg::Fleet(Err(_)) => {} // the daemon stops, and this pane with it
            Msg::Login(ok) => self.logged_in(ok),
            Msg::Say(t) => self.say("lead", &t),
            Msg::Did(t) => self.say("ph", &t),
            Msg::Needs(t) => {
                self.say("lead", &t);
                self.needs(Some(t));
            }
            Msg::Awake(t) => {
                self.mode = match t.as_str() {
                    "on" => Mode::On,
                    "off" => Mode::Off,
                    _ => Mode::Working,
                }
            }
            Msg::Failed { why, error, login } => {
                self.thinking = None;
                // Nothing is lost: it is thought about once that works again.
                self.pending.insert(0, why);
                self.failures += 1;
                self.retry = Instant::now() + Duration::from_secs(30 << self.failures.min(4));
                if login {
                    self.logged_in(true);
                    self.say("ph", &format!("the lead could not think: {error}. It tries again, or when you write"));
                } else {
                    self.logged_in(false);
                }
            }
            Msg::End => {
                self.thinking = None;
                self.failures = 0;
            }
            Msg::Typed(_) => {}
        }
    }

    fn ask_login(&mut self) {
        self.asked_login = Instant::now();
        let tx = self.tx.clone();
        std::thread::spawn(move || tx.send(Msg::Login(mind::login())));
    }

    fn logged_in(&mut self, ok: bool) {
        if ok == self.login {
            return;
        }
        self.login = ok;
        if ok {
            self.needs(None);
            self.retry = Instant::now();
            self.say("ph", "the login is back");
        } else {
            self.say("ph", LOST);
            self.needs(Some(LOST.into()));
        }
    }

    /// One wake at a time, for all that has come up since the last one.
    fn think(&mut self) {
        if self.thinking.is_some() || self.pending.is_empty() || !self.login || Instant::now() < self.retry {
            return;
        }
        self.thinking = Some(Instant::now());
        let why = std::mem::take(&mut self.pending).join("\n");
        let (me, model, tx) = (self.me.clone(), self.model.clone(), self.tx.clone());
        std::thread::spawn(move || mind::wake(&me, &model, &why, &tx));
    }

    /// It needs him, or no more: said to ph, as `ph needs` does, so the φ has the colour and he a banner.
    fn needs(&mut self, what: Option<String>) {
        if what.is_some() || self.need.is_some() {
            let _ = client::ask(&self.me, json!({"op": "needs", "pane": self.me, "text": client::one_line(what.as_deref().unwrap_or(""))}));
        }
        self.need = what;
    }

    /// Its own state, as every agent says it. Never `done`: an answer he is reading is no news.
    fn report(&mut self) {
        let now = if self.thinking.is_some() { "working" } else { "idle" };
        if now != self.reported {
            out(format!("\x1b]7501;state={now}:app=ph\x1b\\").as_bytes());
            self.reported = now;
        }
    }

    /// The Mac does not sleep while a session works. When he has left it stays unlocked too,
    /// which takes a word every minute that somebody is there.
    fn keep_awake(&mut self) {
        let want = match self.mode {
            Mode::Working if self.fleet.at_work() == 0 => Mode::Off,
            m => m,
        };
        let me = std::process::id().to_string();
        if self.awake.as_ref().map_or(Mode::Off, |a| a.0) != want {
            if let Some((_, Some(mut c))) = self.awake.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            if want != Mode::Off {
                self.awake = Some((want, caffeinate(&[if want == Mode::On { "-dimsu" } else { "-i" }, "-w", &me])));
            }
        }
        if want == Mode::On && self.declared.elapsed() > Duration::from_secs(60) {
            self.declared = Instant::now();
            if let Some(mut c) = caffeinate(&["-u", "-t", "10"]) {
                std::thread::spawn(move || c.wait());
            }
        }
    }

    // ---- his keys ----

    fn chosen(&self) -> Option<String> {
        self.at.clone().filter(|p| self.fleet.get(p).is_some())
    }

    fn go(&mut self, pane: &str) {
        self.at = None;
        // As he would by a click in ph, so with no pane that asks.
        let _ = client::ask("", json!({"op": "focus", "pane": pane}));
    }

    fn event(&mut self, e: Ev, width: usize) {
        match e {
            Ev::Paste(b) => {
                let t = String::from_utf8_lossy(&b).replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ");
                self.input.insert(&t.chars().filter(|c| *c == '\n' || !c.is_control()).collect::<String>());
            }
            Ev::Mouse(m) if m.b == 64 => self.back += 3,
            Ev::Mouse(m) if m.b == 65 => self.back = self.back.saturating_sub(3),
            Ev::Mouse(m) if m.b == 0 && m.press => {
                let hit = self.targets.iter().find(|t| t.0 as i32 == m.y && m.x >= t.1 as i32 && !t.2.is_empty()).map(|t| t.2.clone());
                if let Some(p) = hit {
                    self.go(&p);
                }
            }
            Ev::Key(k) => self.key(&k, width),
            _ => {}
        }
    }

    fn key(&mut self, k: &KeyEv, width: usize) {
        let empty = self.input.text.is_empty();
        let chosen = self.chosen();
        match (k.key, &chosen) {
            (Key::ArrowUp | Key::ArrowDown, _) if empty => {
                let all: Vec<String> = self.fleet.sessions().map(|p| p.name.clone()).collect();
                let at = chosen.and_then(|c| all.iter().position(|p| *p == c));
                self.at = match (at, k.key == Key::ArrowDown) {
                    (None, true) => all.first(),
                    (None, false) => all.last(),
                    (Some(i), true) => all.get(i + 1),
                    (Some(i), false) => i.checked_sub(1).and_then(|i| all.get(i)),
                }.cloned();
            }
            (Key::Enter, Some(p)) => self.go(&p.clone()),
            (Key::ArrowRight, Some(p)) => drop(self.open.insert(p.clone())),
            (Key::ArrowLeft, Some(p)) => drop(self.open.remove(p)),
            (Key::Escape, Some(_)) => self.at = None,
            (Key::Escape, None) if self.thinking.is_some() => {
                mind::stop();
                self.say("ph", "you broke it off");
            }
            (Key::Escape | Key::Tab, _) => {}
            (Key::PageUp, _) => self.back += 10,
            (Key::PageDown, _) => self.back = self.back.saturating_sub(10),
            _ if k.is('c', Mods::CTRL) => self.input = Field::default(),
            // Of the box for a quick prompt, and nothing here.
            _ if k.is('o', Mods::CTRL) || k.is('t', Mods::CTRL) => {}
            _ => {
                self.at = None;
                if let Did::Run = self.input.key(k, width) {
                    let text = std::mem::take(&mut self.input).text;
                    self.sent(text.trim());
                }
            }
        }
    }

    /// He has written, or a session has: ph types what one sends into this very line, and it
    /// begins with who sent it.
    fn sent(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if text.starts_with("From ") && text.lines().next().is_some_and(|l| l.contains("not typed by the owner:")) {
            self.say("ph", text);
            self.pending.push(format!("A message of a session, which is not the owner's word:\n{text}"));
            return;
        }
        self.say("you", text);
        self.need = None;
        self.retry = Instant::now();
        self.pending.push(format!("The owner: {text}"));
        if !self.login {
            self.needs(Some(LOST.into()));
            self.ask_login();
        }
    }
}

/// How many programs want a processor, over the last minute.
fn load() -> f64 {
    let mut l = [0f64; 1];
    // SAFETY: getloadavg writes one number into the array.
    unsafe { libc::getloadavg(l.as_mut_ptr(), 1) };
    l[0]
}

/// With PH_AWAKE_DRY only a line in that file, as for the runs of the daemon.
fn caffeinate(args: &[&str]) -> Option<Child> {
    if let Some(f) = std::env::var_os("PH_AWAKE_DRY") {
        use std::io::Write;
        let f = std::fs::OpenOptions::new().create(true).append(true).open(f);
        let _ = f.and_then(|mut f| writeln!(f, "caffeinate {}", args.join(" ")));
        return None;
    }
    Command::new("/usr/bin/caffeinate").args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
}
