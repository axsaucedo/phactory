// The sessions as ph has them, and which of the things that happen to them are worth a
// thought. The lead keeps no list of its own: this is asked of the daemon each time.
use crate::client;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Pane {
    pub name: String,
    pub tab: usize,
    /// What he calls it: its session's name, or its tab's.
    pub title: String,
    pub agent: String,
    pub project: String,
    /// As its agent said it, and as it is drawn: a done he has seen is idle, and one that needs him waits, though it may work on.
    pub state: String,
    pub shown: String,
    pub kind: String,
    pub msg: String,
    pub parent: String,
    /// What it needs the owner for (`ph needs`), also while it works.
    pub needs: String,
    pub about: String,
    pub age: String,
    /// The second it began to wait for him.
    pub since: i64,
    /// The subagents: name, state, question.
    pub kids: Vec<[String; 3]>,
}

#[derive(Clone, Default)]
pub struct Fleet {
    /// Every pane but the lead's own.
    pub panes: Vec<Pane>,
    /// What is wrong with the Mac under them all, if something is.
    pub mac: String,
    /// ph keeps the Mac awake now.
    pub awake: bool,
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
        if !self.needs.is_empty() {
            return self.needs.clone();
        }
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

    /// Those that wait for him, the longest wait first.
    pub fn waiting(&self) -> Vec<&Pane> {
        let mut all: Vec<&Pane> = self.sessions().filter(|p| matches!(p.shown.as_str(), "blocked" | "error")).collect();
        all.sort_by_key(|p| p.since);
        all
    }

    /// How many work, also of those that need him meanwhile.
    pub fn at_work(&self) -> usize {
        self.panes.iter().filter(|p| p.state == "working").count()
    }

    /// The first words of the lead, with no model: who waits, who works, what landed.
    pub fn greeting(&self, next: usize) -> String {
        let all = [self.waiting(), self.sessions().filter(|p| !matches!(p.shown.as_str(), "blocked" | "error")).collect()].concat();
        let of = |s: &str, why: bool| all.iter().filter(|p| p.shown == s).map(|p| if why && !p.why().is_empty() { format!("{} ({})", p.title, p.why()) } else { p.title.clone() }).collect::<Vec<_>>();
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
    let mut f = Fleet { mac: text(&s["mac"]["needs"]), awake: s["awake"] == true, front: if s["looking"] == true { text(&s["focus"]) } else { String::new() }, ..Default::default() };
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
            f.panes.push(Pane { name: text(&p["name"]), tab: i + 1, title, agent, project: last(&project), state: text(&p["state"]), shown: if p["needs"].as_str().is_none_or(|n| n.is_empty()) { text(&p["shown"]) } else { "blocked".into() }, kind: text(&p["kind"]), msg: text(&p["msg"]), parent: text(&p["parent"]), needs: text(&p["needs"]), about: text(&p["about"]), age: Some(text(&row["age"])).filter(|a| !a.is_empty() || p["state"] != "working").unwrap_or("now".into()), since: p["waiting_since"].as_i64().unwrap_or(i64::MAX), kids });
        }
    }
    Ok(f)
}

/// A state counts once it has lasted this long: an agent often goes on by itself.
const SETTLE: Duration = Duration::from_secs(3);

/// Something that ph says has happened to a session (`ph wait --any`), until it is known whether it is worth a thought.
pub struct Event {
    pub pane: String,
    /// What he calls it. It may be closed by now.
    pub title: String,
    pub why: String,
    pub message: String,
    /// When to look at it.
    pub at: Instant,
}

impl Event {
    pub fn of(v: &Value, title: &dyn Fn(&str) -> String) -> Event {
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let message = [text("kind"), text("message")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(": ");
        Event { title: title(&text("pane")), pane: text("pane"), why: text("why"), message, at: Instant::now() + SETTLE }
    }
}

/// The events that have settled and still hold, a line each. The others wait, or are of no use any more.
pub fn news(events: &mut Vec<Event>, f: &Fleet) -> Vec<String> {
    let (now, mut out) = (Instant::now(), Vec::new());
    events.retain_mut(|e| {
        if now < e.at {
            return true;
        }
        let p = f.get(&e.pane);
        let is = |state: &str| p.is_some_and(|p| p.state == state);
        let line = match e.why.as_str() {
            "done" if p.is_some_and(|p| p.behind()) => return true,
            "done" if is("done") || is("idle") => "finished".to_string(),
            "blocked" if is("blocked") && p.is_some_and(|p| p.needs.is_empty()) => format!("asks the owner: {}", e.message),
            "needs" if e.pane.is_empty() && !f.mac.is_empty() => format!("the Mac needs the owner: {}", f.mac),
            "needs" if p.is_some_and(|p| !p.needs.is_empty()) => format!("needs the owner: {}", e.message),
            "failed" if is("error") => format!("failed. {}", e.message),
            "quit" => "has quit its agent".into(),
            "closed" => "was closed".into(),
            "stalled" if is("working") => format!("stalls: it {}", e.message),
            _ => return false,
        };
        // The one in front of him he sees himself.
        if f.front != e.pane || e.pane.is_empty() {
            let id = if e.title == e.pane { String::new() } else { format!(" ({})", e.pane) };
            out.push(format!("{}{id} {line}", e.title).trim_start().to_string());
        }
        false
    });
    out
}

/// All that happens from now on, a wait at a time: nothing is lost between two. What stood before
/// is in the lead's first words, which cost no thought (h10), so it is no reason for one here.
pub fn follow(me: &str, heard: &dyn Fn(Vec<Value>) -> bool) {
    let mut since = json!(0);
    loop {
        let ask = json!({"op": "wait", "any": true, "since": since, "stall_ms": stall().as_millis() as u64});
        let v: Value = client::ask(me, ask).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        match v["events"].as_array() {
            Some(e) if !heard(e.iter().filter(|e| e["standing"] != true).cloned().collect()) => return,
            Some(_) => since = v["since"].clone(),
            None => std::thread::sleep(Duration::from_secs(1)),
        }
    }
}

/// How long a session may work without getting anywhere. PH_LEAD_STALL is for the tests, in seconds.
fn stall() -> Duration {
    Duration::from_secs(std::env::var("PH_LEAD_STALL").ok().and_then(|s| s.parse().ok()).unwrap_or(30 * 60))
}
