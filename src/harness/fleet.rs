// The sessions as ph has them, and what is news about them. The lead keeps no list of its
// own: this is asked of the daemon each time.
use crate::client;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::process::Command;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Pane {
    pub name: String,
    pub tab: usize,
    /// What he calls it: its session's name, or its tab's.
    pub title: String,
    pub agent: String,
    pub program: String,
    pub folder: String,
    pub project: String,
    /// As its agent said it, and as it is drawn (a done he has seen is idle).
    pub state: String,
    pub shown: String,
    pub kind: String,
    pub msg: String,
    pub parent: String,
    pub about: String,
    pub age: String,
    /// The subagents: name, state, question.
    pub kids: Vec<[String; 3]>,
}

#[derive(Clone, Default)]
pub struct Fleet {
    /// Every pane but the lead's own.
    pub panes: Vec<Pane>,
    /// The one the owner looks at now, if he looks.
    pub front: String,
}

/// The words for a state on this screen: the same in the count, in the list and in what is said.
pub fn says(state: &str) -> &str {
    match state {
        "blocked" => "waits for you",
        "error" => "failed",
        "done" => "landed",
        s => s,
    }
}

impl Pane {
    pub fn session(&self) -> bool {
        !self.agent.is_empty() || self.state != "none"
    }
    /// Its turn is over, but things it started still run.
    fn behind(&self) -> bool {
        self.msg.ends_with("still running")
    }
    pub fn why(&self) -> String {
        [self.kind.as_str(), &self.msg].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(": ")
    }
}

impl Fleet {
    pub fn get(&self, name: &str) -> Option<&Pane> {
        self.panes.iter().find(|p| p.name == name)
    }
    pub fn sessions(&self) -> impl Iterator<Item = &Pane> {
        self.panes.iter().filter(|p| p.session())
    }
    pub fn count(&self, shown: &str) -> usize {
        self.sessions().filter(|p| p.shown == shown).count()
    }

    /// For the model: a line for each pane.
    pub fn table(&self, me: &str, login: bool) -> String {
        let line = |p: &Pane| {
            let state = if !login && p.shown == "working" { "cannot work, no login" } else { &p.shown };
            let kids: Vec<String> = p.kids.iter().map(|k| k.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ")).collect();
            let more = [("says", p.why()), ("about", p.about.clone()), ("workers", kids.join("; ")), ("opened by", if p.parent == me { "you".into() } else { p.parent.clone() })];
            let more: String = more.iter().filter(|m| !m.1.is_empty()).map(|(k, v)| format!(" | {k}: {v}")).collect();
            format!("{} | tab {} {} | {} | {state} {} | {}{more}\n", p.name, p.tab, p.title, if p.agent.is_empty() { &p.program } else { &p.agent }, p.age, p.folder)
        };
        self.panes.iter().map(line).collect()
    }

    /// The first words of the lead, with no model: who waits, who works, what landed.
    pub fn greeting(&self, next: usize) -> String {
        let of = |s: &str, why: bool| self.sessions().filter(|p| p.shown == s).map(|p| if why && !p.why().is_empty() { format!("{} ({})", p.title, p.why()) } else { p.title.clone() }).collect::<Vec<_>>();
        let mut out = Vec::new();
        for (state, one, many, why) in [("blocked", "waits for you", "wait for you", true), ("error", "failed", "failed", true), ("done", "landed", "landed", false), ("working", "is working", "are working", false), ("unknown", "has not said how it is", "have not said how they are", false)] {
            let names = of(state, why);
            if !names.is_empty() {
                out.push(format!("{} {}: {}.", names.len(), if names.len() == 1 { one } else { many }, names.join(", ")));
            }
        }
        if out.is_empty() {
            out.push("Nothing is running, and nothing waits for you.".into());
        }
        if next > 0 {
            out.push(format!("{next} on the list."));
        }
        out.join("\n")
    }
}

pub fn now(me: &str) -> Result<Fleet, String> {
    let s: Value = serde_json::from_str(&client::ask(me, json!({"op": "state"}))?).map_err(|e| e.to_string())?;
    let rows: BTreeMap<String, Value> = client::panes().into_iter().map(|p| (p["pane"].as_str().unwrap_or("").into(), p)).collect();
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let last = |p: &str| p.rsplit('/').next().unwrap_or("").to_string();
    let mut f = Fleet { front: if s["looking"] == true { text(&s["focus"]) } else { String::new() }, ..Default::default() };
    for (i, t) in s["tabs"].as_array().into_iter().flatten().enumerate() {
        for p in t["panes"].as_array().into_iter().flatten().filter(|p| p["name"] != me) {
            let row = &rows.get(p["name"].as_str().unwrap_or("")).unwrap_or(&Value::Null)["row"];
            let project = Some(text(&p["project"])).filter(|p| !p.is_empty()).unwrap_or_else(|| text(&p["cwd"]));
            let kids = p["children"].as_array().into_iter().flatten().map(|c| [text(&c["name"]), text(&c["state"]), text(&c["question"])]).collect();
            let agent = text(&row["agent"]);
            let title = if agent.is_empty() { text(&t["name"]) } else { text(&row["name"]) };
            // A tab without a name of its own is called as its folder, and two may be in one. A name that was given to the pane says more.
            let given = !p["name"].as_str().unwrap_or("").trim_start_matches('p').chars().all(|c| c.is_ascii_digit());
            let title = if given && title == last(&text(&p["cwd"])) { text(&p["name"]) } else { title };
            f.panes.push(Pane { name: text(&p["name"]), tab: i + 1, title, agent, program: text(&p["prog"]), folder: text(&p["cwd"]), project: last(&project), state: text(&p["state"]), shown: text(&p["shown"]), kind: text(&p["kind"]), msg: text(&p["msg"]), parent: text(&p["parent"]), about: text(&p["about"]), age: text(&row["age"]), kids });
        }
    }
    Ok(f)
}

/// A state counts once it has lasted this long: an agent often goes on by itself.
const SETTLE: Duration = Duration::from_secs(3);

struct Seen {
    pane: Pane,
    /// When it last got anywhere: a turn, a worker or a commit.
    moved: Instant,
    since: Instant,
    news: Option<Instant>,
    stalled: bool,
}

/// What has changed from one look to the next.
#[derive(Default)]
pub struct Watch {
    seen: Option<BTreeMap<String, Seen>>,
}

impl Watch {
    /// The news, a line each. None at the first look: the greeting has said it.
    pub fn look(&mut self, f: &Fleet, me: &str) -> Vec<String> {
        let first = self.seen.is_none();
        let seen = self.seen.get_or_insert_default();
        let (now, mut out) = (Instant::now(), Vec::new());
        let named = |p: &Pane| match (p.title == p.name, p.parent == me) {
            (true, false) => p.title.clone(),
            (true, true) => format!("{} (which you started)", p.title),
            (false, own) => format!("{} ({}{})", p.title, p.name, if own { ", which you started" } else { "" }),
        };
        seen.retain(|name, s| {
            let there = f.get(name).is_some_and(|p| p.session());
            if !there && s.pane.session() {
                out.push(format!("{} is gone: its {}", named(&s.pane), if f.get(name).is_some() { "agent has quit" } else { "pane was closed" }));
            }
            there
        });
        for p in f.sessions() {
            let s = seen.entry(p.name.clone()).or_insert_with(|| Seen { pane: p.clone(), moved: now, since: now, news: None, stalled: false });
            if s.pane.state != p.state || (p.state == "blocked" && s.pane.msg != p.msg) || s.pane.behind() != p.behind() {
                // An agent that has only come up is idle too, and has finished nothing.
                let over = matches!(p.state.as_str(), "done" | "idle") && !p.behind() && (matches!(s.pane.state.as_str(), "working" | "blocked") || s.pane.behind());
                s.news = (!first && (over || matches!(p.state.as_str(), "blocked" | "error"))).then_some(now);
                if p.state == "working" {
                    s.since = now;
                }
                (s.moved, s.stalled) = (now, false);
            }
            if s.pane.kids.iter().map(|k| &k[0]).ne(p.kids.iter().map(|k| &k[0])) {
                (s.moved, s.stalled) = (now, false);
            }
            s.pane = p.clone();
            if s.news.is_some_and(|t| now - t >= SETTLE) {
                s.news = None;
                // He sees that one himself.
                if f.front != p.name {
                    out.push(match p.state.as_str() {
                        "blocked" => format!("{} asks the owner: {}", named(p), p.why()),
                        "error" => format!("{} failed. {}", named(p), p.msg),
                        _ => format!("{} finished after {}", named(p), ago(now - s.since)),
                    });
                }
            }
            if p.state == "working" && !s.stalled && now - s.moved >= stall() {
                match committed(&p.folder).filter(|t| *t < stall()) {
                    Some(t) => s.moved = now - t,
                    None => {
                        s.stalled = true;
                        out.push(format!("{} stalls: it has worked for {} with no commit, no turn ended and no worker that came or went", named(p), ago(now - s.moved)));
                    }
                }
            }
        }
        out
    }
}

/// How long a session may work without getting anywhere. PH_LEAD_STALL is for the tests, in seconds.
fn stall() -> Duration {
    Duration::from_secs(std::env::var("PH_LEAD_STALL").ok().and_then(|s| s.parse().ok()).unwrap_or(30 * 60))
}

/// How long ago the last commit was in the repository of a folder.
fn committed(folder: &str) -> Option<Duration> {
    let o = Command::new("git").args(["-C", folder, "log", "-1", "--format=%ct"]).output().ok()?;
    let at = Duration::from_secs(String::from_utf8_lossy(&o.stdout).trim().parse().ok()?);
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.checked_sub(at)
}

pub fn ago(d: Duration) -> String {
    match d.as_secs() {
        s @ 0..60 => format!("{s} s"),
        s @ 60..5400 => format!("{} min", s / 60),
        s => format!("{} h {} min", s / 3600, s % 3600 / 60),
    }
}
