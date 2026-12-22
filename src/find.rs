// Finding a session or a project and opening it: `ph find`, `ph show` and
// `ph open`, which agents use too, and the finder, which is fzf over the same
// three. The finder runs in a terminal and knows nothing of where that is: the
// place it opens in (`C-a f`) is the core's business. Not here: what is known
// of the sessions and how (index.rs).
use crate::agents;
use crate::client;
use crate::index::{self, Index, Session};
use crate::look::{self, Look, Rgb};
use crate::proc;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::process::{Command, Stdio};

const FIND: &str = "ph find [words] [--sessions | --projects] [--agent claude|codex] [--project FOLDER] [--live] [--all] [--json]";
const OPEN: &str = "ph open <id> [--tab | --right | --below | --here]";

#[derive(Default)]
struct Query {
    words: Vec<String>,
    sessions: bool,
    projects: bool,
    agent: String,
    project: String,
    live: bool,
    /// Also what agents ran themselves (`claude -p`, `codex exec`, subagents).
    all: bool,
    json: bool,
    /// For the finder: colours of this theme, and the index as it is.
    theme: Option<String>,
}

/// One line of `ph find`.
struct Hit {
    id: String,
    score: f64,
    changed: i64,
    line: String,
    json: Value,
}

fn query(a: &[String]) -> Result<Query, String> {
    let mut q = Query::default();
    let mut it = a.iter();
    while let Some(w) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{w} needs a value"));
        match w.as_str() {
            "--sessions" => q.sessions = true,
            "--projects" => q.projects = true,
            "--live" => q.live = true,
            "--all" => q.all = true,
            "--json" => q.json = true,
            "--agent" => q.agent = value()?,
            "--project" => q.project = project_named(&value()?),
            "--for-finder" => q.theme = Some(value()?),
            "--" => q.words.extend(it.by_ref().cloned()),
            o if o.starts_with("--") => return Err(format!("unknown option {o}\n{FIND}")),
            _ => q.words.push(w.clone()),
        }
    }
    q.words = q.words.iter().flat_map(|w| w.split_whitespace()).map(str::to_lowercase).collect();
    Ok(q)
}

/// The project a folder is in. What is no folder is taken as a project's name.
fn project_named(name: &str) -> String {
    match std::fs::canonicalize(name) {
        Ok(d) => index::project_of(&d.to_string_lossy()),
        Err(_) => name.trim_end_matches('/').to_string(),
    }
}

/// The last part of a folder: what a project is called.
fn base(folder: &str) -> &str {
    folder.rsplit('/').next().unwrap_or(folder)
}

/// Where sessions run now.
struct Live {
    /// By session, the pane it is in, as the daemon says it.
    panes: HashMap<String, Value>,
    /// Sessions of Claude Code in other terminals, and their process.
    elsewhere: HashMap<String, i64>,
    /// The projects of all panes.
    projects: HashSet<String>,
}

fn live(index: &Index) -> Live {
    let all = client::panes();
    let text = |p: &Value, k: &str| p[k].as_str().unwrap_or("").to_string();
    let panes: HashMap<String, Value> = all.iter().map(|p| (text(p, "session"), p.clone())).filter(|p| !p.0.is_empty()).collect();
    let stores: HashSet<&String> = index.sessions.iter().filter(|s| s.agent == "claude").map(|s| &s.store).collect();
    let mut elsewhere = HashMap::new();
    for e in stores.iter().flat_map(|s| std::fs::read_dir(format!("{s}/sessions"))).flatten().flatten() {
        let v: Value = std::fs::read(e.path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // The file of one that was killed stays, and its number may be another's.
        if let (Some(pid), Some(id)) = (v["pid"].as_i64(), v["sessionId"].as_str())
            && !panes.contains_key(id)
            && agents::kind(&proc::name(pid as i32)).is_some()
        {
            elsewhere.insert(id.to_string(), pid);
        }
    }
    Live { projects: all.iter().map(|p| index::project_of(&text(p, "folder"))).filter(|f| !f.is_empty()).collect(), panes, elsewhere }
}

/// How well a session or a project matches: every word must be somewhere, and
/// counts by the best place it is in. None if one is nowhere.
fn score(words: &[String], places: &[(f64, &str)]) -> Option<f64> {
    let mut sum = 0.0;
    for w in words {
        sum += places.iter().filter(|p| p.1.contains(w.as_str())).map(|p| p.0).fold(None, |a: Option<f64>, b| Some(a.map_or(b, |a| a.max(b))))?;
    }
    Some(sum)
}

/// Being recent counts as much as a word in the title, and half of that a
/// month later.
fn recent(changed: i64) -> f64 {
    8.0 * 0.5f64.powf((index::now() - changed).max(0) as f64 / (30.0 * 86400.0))
}

fn age(t: i64) -> String {
    let s = (index::now() - t).max(0);
    match s {
        0..60 => "now".into(),
        60..3600 => format!("{}m", s / 60),
        3600..86400 => format!("{}h", s / 3600),
        _ => format!("{}d", s / 86400),
    }
}

fn ago(t: i64) -> String {
    let a = age(t);
    if a == "now" { a } else { format!("{a} ago") }
}

/// A title, or how the first prompt began, on one line.
fn title(s: &Session) -> String {
    let t = if s.title.is_empty() { s.prompts.first().map_or("", String::as_str) } else { &s.title };
    one_line(t, 100)
}

fn one_line(s: &str, max: usize) -> String {
    let t: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > max { t.chars().take(max - 1).chain(['…']).collect() } else { t }
}

/// The words around the first place one of `words` is in the prompts.
fn excerpt(s: &Session, words: &[String]) -> String {
    for p in s.prompts.iter() {
        let low = p.to_lowercase();
        // Lower case can have another length; then the place is only near.
        if let Some(at) = words.iter().filter_map(|w| low.find(w.as_str())).min() {
            let mut from = at.saturating_sub(30).min(p.len());
            while !p.is_char_boundary(from) {
                from -= 1;
            }
            return one_line(&p[from..], 80);
        }
    }
    String::new()
}

/// Colours for the finder; nothing at all for everybody else.
struct Paint(Option<[Rgb; 4]>);

impl Paint {
    fn new(theme: Option<&str>) -> Paint {
        Paint(theme.map(|t| {
            let mut l = Look::default();
            let _ = l.change(&format!("theme={t}"));
            l.theme()
        }))
    }
    fn theme(&self, i: usize, s: &str) -> String {
        self.0.map_or(s.into(), |t| format!("\x1b[38;2;{};{};{}m{s}\x1b[0m", t[i].0, t[i].1, t[i].2))
    }
    fn dim(&self, s: &str) -> String {
        if self.0.is_some() && !s.is_empty() { format!("\x1b[2m{s}\x1b[0m") } else { s.into() }
    }
}

fn hits(q: &Query, index: &Index) -> Vec<Hit> {
    let live = live(index);
    let paint = Paint::new(q.theme.as_deref());
    let mut out = Vec::new();
    let in_project = |p: &str| q.project.is_empty() || p == q.project || base(p) == q.project;
    if q.sessions || !q.projects {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for s in index.sessions.iter().filter(|s| (q.agent.is_empty() || s.agent == q.agent) && in_project(&s.project)) {
            let pane = live.panes.get(&s.id);
            // An empty one is nothing to go back to, unless it is there now.
            if pane.is_none() && (q.live || s.prompts.is_empty() || !(q.all || s.held)) {
                continue;
            }
            let mut points = recent(s.changed);
            if !q.words.is_empty() {
                let (t, p) = (s.title.to_lowercase(), s.project.to_lowercase());
                let first = s.prompts.first().map(|p| p.to_lowercase()).unwrap_or_default();
                let rest = s.prompts.iter().skip(1).map(|p| p.to_lowercase()).collect::<Vec<_>>().join("\n");
                let Some(n) = score(&q.words, &[(8.0, &t), (4.0, &p), (3.0, &first), (1.0, &rest), (8.0, &s.id)]) else { continue };
                points += n;
            }
            let shown = pane.map(|p| (p["pane"].as_str().unwrap_or(""), p["state"].as_str().unwrap_or("")));
            let mark = match shown {
                Some((p, state)) => paint.theme(3, &format!("[{p} {state}] ")),
                None if live.elsewhere.contains_key(&s.id) => paint.theme(1, "[open outside ph] "),
                None => String::new(),
            };
            let title = title(s);
            let found = if q.words.iter().all(|w| title.to_lowercase().contains(w.as_str())) { String::new() } else { excerpt(s, &q.words) };
            let line = format!("{} {} {} {mark}{title}{}", paint.dim(&format!("{:>4}", age(s.changed))), paint.dim(&format!("{:<6}", s.agent)), paint.theme(0, &format!("{:<18}", one_line(base(&s.project), 18))), if found.is_empty() { String::new() } else { paint.dim(&format!("  … {found}")) });
            let json = json!({
                "kind": "session", "id": s.id, "agent": s.agent, "project": s.project, "folder": s.folder, "title": title,
                "started": s.started, "changed": s.changed, "turns": s.prompts.len(), "last_prompt": one_line(s.prompts.last().map_or("", String::as_str), 300),
                "match": found, "pane": shown.map(|p| p.0), "state": shown.map(|p| p.1), "open_elsewhere": live.elsewhere.contains_key(&s.id), "by_agent": !s.held,
            });
            let hit = Hit { id: s.id.clone(), score: points, changed: s.changed, line, json };
            // A session can have more than one transcript, left by a move or a
            // copy: the one that went on last is it.
            match seen.get(s.id.as_str()) {
                Some(&i) => {
                    let old: &mut Hit = &mut out[i];
                    if old.changed < hit.changed {
                        *old = hit;
                    }
                }
                None => {
                    seen.insert(&s.id, out.len());
                    out.push(hit);
                }
            }
        }
    }
    if (q.projects || !q.sessions) && q.agent.is_empty() {
        for (p, (changed, count)) in projects(index, &live).into_iter().filter(|p| in_project(&p.0)) {
            let now = live.projects.contains(&p);
            if q.live && !now {
                continue;
            }
            let (name, path) = (base(&p).to_lowercase(), p.to_lowercase());
            let Some(n) = score(&q.words, &[(8.0, &name), (4.0, &path)]) else { continue };
            let sessions = format!("{count} session{}", if count == 1 { "" } else { "s" });
            let mark = if now { paint.theme(3, "[open] ") } else { String::new() };
            let line = format!("{} {} {} {mark}{} {}", paint.dim(&format!("{:>4}", age(changed))), paint.dim("folder"), paint.theme(0, &format!("{:<18}", base(&p))), short(&p), paint.dim(&format!("· {sessions}")));
            let json = json!({"kind": "project", "id": p, "project": p, "folder": p, "title": base(&p), "changed": changed, "sessions": count, "open": now});
            out.push(Hit { id: p, score: n + recent(changed), changed, line, json });
        }
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score).then(b.changed.cmp(&a.changed)));
    out
}

/// The folders he works in, when last, and how many sessions he had there: the
/// repositories that sessions and panes were in, and other folders where he
/// talked to an agent himself. Folders that are gone and what was thrown away
/// in the system's temporary folder are not on the list.
fn projects(index: &Index, live: &Live) -> BTreeMap<String, (i64, usize)> {
    let mut all: BTreeMap<String, (i64, usize)> = BTreeMap::new();
    for s in &index.sessions {
        let p = all.entry(s.project.clone()).or_default();
        // What agents ran by themselves does not make a project recent.
        *p = (p.0.max(if s.held { s.changed } else { 1 }), p.1 + s.held as usize);
    }
    for (f, t) in &index.folders {
        let p = all.entry(f.clone()).or_default();
        p.0 = p.0.max(*t);
    }
    for f in &live.projects {
        all.entry(f.clone()).or_default().0 = index::now();
    }
    let home = std::env::var("HOME").unwrap_or_default();
    all.retain(|p, (_, held)| p.len() > 1 && *p != home && !p.starts_with("/private/") && !p.starts_with("/tmp/") && (Path::new(p).join(".git").exists() || (*held > 0 && Path::new(p).is_dir())));
    all
}

/// A path as he would write it, with `~` for his home folder.
fn short(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    path.strip_prefix(&home).filter(|r| !home.is_empty() && r.starts_with('/')).map_or(path.into(), |r| format!("~{r}"))
}

/// `ph index`: only bring the index up to date, out of the way of everything
/// else. The daemon runs this when it starts and when it sees a new session.
pub fn index() -> Result<String, String> {
    // SAFETY: setpriority on this process.
    unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
    index::update(true).map(|i| format!("{} sessions", i.sessions.len()))
}

pub fn find(a: &[String]) -> i32 {
    let got = query(a).and_then(|q| {
        let index = if q.theme.is_some() { index::load() } else { index::update(false)? };
        Ok((hits(&q, &index), q))
    });
    let (hits, q) = match got {
        Ok(h) => h,
        Err(e) => {
            eprintln!("ph: {e}");
            return 2;
        }
    };
    let text = if q.json {
        Value::Array(hits.into_iter().map(|h| h.json).collect()).to_string()
    } else {
        hits.iter().map(|h| format!("{}\t{}", h.id, h.line)).collect::<Vec<_>>().join("\n")
    };
    if !text.is_empty() {
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "{text}"); // fzf stops reading when he types on
    }
    0
}

// ---- what is behind a line ----

fn session<'a>(index: &'a Index, id: &str) -> Result<&'a Session, String> {
    index.sessions.iter().filter(|s| s.id == id).max_by_key(|s| s.changed).ok_or(format!("no session or project {id:?}; ph find lists them"))
}

/// `ph show <id>`: what a session or project is, to read. For the finder, with
/// its colours, and first the prompts that have the words he looks for.
pub fn show(a: &[String]) -> Result<String, String> {
    let mut q = query(&a[1..])?;
    let id = &a[0];
    let paint = Paint::new(q.theme.as_deref());
    let index = if q.theme.is_some() { index::load() } else { index::update(false)? };
    if id.starts_with('/') {
        q = Query { sessions: true, project: id.clone(), theme: q.theme, ..Default::default() };
        let hits = hits(&q, &index);
        let list: String = hits.iter().take(30).map(|h| format!("{}\n", h.line)).collect();
        return Ok(format!("{}\n{}\n\n{list}", paint.theme(0, base(id)), short(id)));
    }
    let s = session(&index, id)?;
    let live = live(&index);
    let mut out = format!("{}\n", paint.theme(0, &title(s)));
    let mut row = |k: &str, v: String| out += &format!("{} {v}\n", paint.dim(&format!("{k:<8}")));
    row("project", short(&s.project));
    if s.folder != s.project {
        let gone = if Path::new(&s.folder).is_dir() { "" } else { " (gone)" };
        row("folder", format!("{}{gone}", short(&s.folder)));
    }
    row("agent", format!("{}{}", s.agent, if s.held { "" } else { ", run by an agent or a script" }));
    row("when", format!("last {}, started {}, {} prompt{}", ago(s.changed), ago(s.started), s.prompts.len(), if s.prompts.len() == 1 { "" } else { "s" }));
    if let Some(p) = live.panes.get(id) {
        row("open", format!("in pane {}, {}", p["pane"].as_str().unwrap_or(""), p["state"].as_str().unwrap_or("")));
    } else if live.elsewhere.contains_key(id) {
        row("open", "in a terminal outside ph".into());
    }
    row("resume", resume(s));
    // The first, the last three, and the first five that have the words.
    let n = s.prompts.len();
    let found: Vec<usize> = (0..n).filter(|i| !q.words.is_empty() && q.words.iter().any(|w| s.prompts[*i].to_lowercase().contains(w.as_str()))).take(5).collect();
    let mut last = None;
    for i in (0..n).filter(|i| *i == 0 || i + 3 >= n || found.contains(i)) {
        if last.is_some_and(|l| l + 1 < i) {
            out += &paint.dim(&format!("\n  … {} more\n", i - last.unwrap_or(0) - 1));
        }
        last = Some(i);
        let lines: Vec<&str> = s.prompts[i].lines().filter(|l| !l.trim().is_empty()).collect();
        let more = if lines.len() > 8 { "\n  …" } else { "" };
        let mark = paint.theme(if found.contains(&i) { 1 } else { 0 }, "›");
        out += &format!("\n{mark} {}{more}\n", lines[..lines.len().min(8)].join("\n  "));
    }
    if !s.reply.is_empty() {
        out += &format!("\n{}\n", paint.dim(&format!("the last answer began:\n{}", s.reply)));
    }
    Ok(out)
}

/// What to type to resume it.
fn resume(s: &Session) -> String {
    if s.resume.is_empty() { agents::resume_unseen(&client::resume_conf(), &s.agent, &s.id, &s.store) } else { s.resume.clone() }
}

// ---- opening ----

/// `ph open <id>`: next to, or in, the pane it is typed in.
pub fn open(a: &[String]) -> Result<String, String> {
    let mut place = "--tab";
    for w in &a[1..] {
        place = match w.as_str() {
            p @ ("--tab" | "--right" | "--below" | "--here") => p,
            o => return Err(format!("unknown option {o}\n{OPEN}")),
        };
    }
    let id = std::fs::canonicalize(&a[0]).ok().filter(|p| p.is_dir()).map_or(a[0].clone(), |p| p.to_string_lossy().into_owned());
    let me = client::my_pane();
    open_at(&index::update(false)?, &id, place, &me, &me)
}

/// Open it in `place` as seen from pane `at` (empty: the one in front). `from`
/// is the pane that asks, or empty for the owner, who is taken there. Returns
/// the name of the pane it is in.
fn open_at(index: &Index, id: &str, place: &str, at: &str, from: &str) -> Result<String, String> {
    let ask = |req: Value| match client::call_from(from, req) {
        Ok(v) if v["ok"] == true => Ok(v["text"].as_str().unwrap_or("").to_string()),
        Ok(v) => Err(v["err"].as_str().unwrap_or("failed").to_string()),
        Err(e) => Err(e),
    };
    let (folder, command) = if id.starts_with('/') {
        if !Path::new(id).is_dir() {
            return Err(format!("the folder is gone: {id}"));
        }
        (id.to_string(), String::new())
    } else {
        let s = session(index, id)?;
        // It is typed into a shell, and comes from the name of a file.
        if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Err(format!("not the id of a session: {id:?}"));
        }
        let live = live(index);
        if let Some(p) = live.panes.get(id).and_then(|p| p["pane"].as_str()) {
            // An agent that asks learns where it is; only he is taken there.
            if from.is_empty() {
                ask(json!({"op": "focus", "pane": p}))?;
            }
            return Ok(p.into());
        }
        // Two agents that write one transcript lose what the other wrote.
        if let Some(pid) = live.elsewhere.get(id) {
            return Err(format!("this session is open in a terminal outside ph (process {pid}); end it there first"));
        }
        let home = std::env::var("HOME").unwrap_or_default();
        let folder = [&s.folder, &s.project, &home].into_iter().find(|d| Path::new(d).is_dir()).cloned().unwrap_or_default();
        (folder, resume(s))
    };
    let (pane, typed) = if place == "--here" {
        let panes = client::panes();
        let p = panes.iter().find(|p| if at.is_empty() { p["focused"] == true } else { p["pane"] == at }).ok_or("no pane to open it in")?;
        // In front is either the shell or, typed there, this very command.
        if p["shell"] != true && !(p["program"] == "ph" && at == from) {
            return Err(format!("{} runs {}, not a shell; open it somewhere else", p["pane"].as_str().unwrap_or(""), p["program"].as_str().unwrap_or("a program")));
        }
        let cd = format!("cd {}", agents::quoted(&folder));
        (p["pane"].as_str().unwrap_or("").to_string(), if command.is_empty() { cd } else { format!("{cd} && {command}") })
    } else {
        let split = if place == "--below" { "v" } else { "h" };
        let data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, split);
        let op = if place == "--tab" { "newtab" } else { "split" };
        (ask(json!({"op": op, "pane": if op == "split" { at } else { "" }, "data": data, "cwd": folder}))?, command)
    };
    // Typed into his own shell, as after a restart, so his functions and
    // profiles are there.
    if !typed.is_empty() {
        let data = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, format!("{typed}\r"));
        ask(json!({"op": "send", "pane": pane, "data": data}))?;
    }
    Ok(pane)
}

// ---- the finder ----

/// The theme that is set now, or the default one if no daemon says.
fn theme() -> String {
    let v = client::call_from("", json!({"op": "look"})).unwrap_or_default();
    let set = v["text"].as_str().unwrap_or("").lines().find_map(|l| l.strip_prefix("theme ")).and_then(|l| l.split_whitespace().next().map(String::from));
    set.unwrap_or_else(|| Look::default().choice(look::THEME).into())
}

/// fzf, in the colours of the theme. The owner's own fzf options are for his
/// other lists and could change what comes back.
fn fzf(theme: &str, args: &[&str]) -> Result<Command, String> {
    let c = Paint::new(Some(theme)).0.unwrap_or_default();
    let hex = |c: Rgb| format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
    let dark = |c: Rgb| hex(look::mix((16, 14, 24), c, 0.22));
    let colours = format!(
        "bg:-1,fg:-1,gutter:-1,bg+:{},fg+:#ffffff,hl:{},hl+:{},prompt:{},pointer:{},query:-1,info:{},spinner:{},header:#8a86a0,border:{},scrollbar:{}",
        dark(c[0]), hex(c[1]), hex(c[1]), hex(c[0]), hex(c[1]), hex(c[2]), hex(c[3]), hex(look::mix((40, 36, 60), c[0], 0.4)), hex(c[0])
    );
    let mut cmd = Command::new("fzf");
    cmd.env("FZF_DEFAULT_OPTS", "").env_remove("FZF_DEFAULT_OPTS_FILE");
    cmd.args(["--ansi", "--layout=reverse", "--info=inline-right", "--pointer=▌", "--delimiter=\t", "--with-nth=2..", "--with-shell=/bin/sh -c", "--color", &colours]);
    cmd.args(["--preview-window=right,50%,border-left,wrap,<100(down,50%,border-top,wrap)"]).args(args);
    Ok(cmd)
}

/// Run fzf: the key that ended it ("" for Enter) and the id of the line, or
/// None if he left without one.
fn pick(mut cmd: Command, input: &str) -> Result<Option<(String, String)>, String> {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "the finder needs fzf: brew install fzf".to_string(),
        _ => format!("cannot run fzf: {e}"),
    })?;
    if let Some(mut i) = child.stdin.take() {
        use std::io::Write;
        let _ = i.write_all(input.as_bytes());
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    // 1 is nothing found, 130 is Escape.
    match out.status.code() {
        Some(0) => Ok(text.split_once('\n').map(|(key, line)| (key.to_string(), line.split('\t').next().unwrap_or("").trim().to_string())).filter(|p| !p.1.is_empty())),
        Some(1 | 130) => Ok(None),
        _ => Err("fzf failed".into()),
    }
}

/// Where a key opens what is picked: the letters of `C-a s` and `C-a i`
/// (which a terminal sends as Tab).
fn place(key: &str) -> &'static str {
    match key {
        "ctrl-s" => "--right",
        "tab" => "--below",
        "ctrl-o" => "--here",
        _ => "--tab",
    }
}

fn exe() -> String {
    agents::quoted(&std::env::current_exe().map_or("ph".into(), |p| p.to_string_lossy().into_owned()))
}

/// `ph finder [--pane P]`: fzf over `ph find`. P is the pane that results open
/// next to, when the finder has a place of its own.
pub fn finder(a: &[String]) -> i32 {
    let run = || -> Result<(), String> {
        let at = if a.first().is_some_and(|w| w == "--pane") { a.get(1).cloned().unwrap_or_default() } else { client::my_pane() };
        let folder = client::panes().iter().find(|p| p["pane"] == at.as_str()).and_then(|p| p["folder"].as_str().map(String::from));
        let here = index::project_of(&folder.or(std::env::current_dir().ok().map(|d| d.to_string_lossy().into_owned())).unwrap_or_default());
        let (ph, theme) = (exe(), theme());
        // fzf says no more than its prompt about where he is, so the prompt is
        // the state: what is listed, and whether only of this project.
        let list = format!(
            "case $FZF_PROMPT in *projects*) set -- --projects;; *) set -- --sessions;; esac; case $FZF_PROMPT in *here*) set -- \"$@\" --project {};; esac; case $FZF_PROMPT in *all*) set -- \"$@\" --all;; esac; {ph} find --for-finder {theme} \"$@\" -- {{q}}",
            agents::quoted(&here)
        );
        // Sessions are searched by us, in everything he typed in them; the few
        // projects by fzf, which forgives a letter left out.
        let go = |to: &str| format!("change-prompt({to}> )+{}+reload:{list}", if to.starts_with("projects") { "enable-search+unbind(change)" } else { "disable-search+rebind(change)" });
        let switch = |key: &str, cases: &[(&str, &str)]| {
            let arms: String = cases.iter().map(|(from, to)| format!("'{from}> ') cat <<'PH'\n{}\nPH\n;; ", go(to))).collect();
            format!("{key}:transform:case $FZF_PROMPT in {arms}esac")
        };
        let kinds = switch("ctrl-t", &[("sessions", "projects"), ("sessions here", "projects"), ("all sessions", "projects"), ("all sessions here", "projects"), ("projects", "sessions")]);
        let only = switch("ctrl-r", &[("sessions", "sessions here"), ("sessions here", "sessions"), ("all sessions", "all sessions here"), ("all sessions here", "all sessions")]);
        let all = switch("ctrl-e", &[("sessions", "all sessions"), ("sessions here", "all sessions here"), ("all sessions", "sessions"), ("all sessions here", "sessions here")]);
        let cmd = fzf(&theme, &[
            "--disabled",
            "--prompt=sessions> ",
            "--header=enter tab · ^s right · ^i below · ^o here\n^t projects · ^r this project · ^e agents' own too",
            "--expect=ctrl-s,tab,ctrl-o",
            &format!("--preview={ph} show {{1}} --for-finder {theme} -- {{q}}"),
            "--bind", &format!("start:reload:{ph} index > /dev/null; {list}"),
            "--bind", &format!("change:reload:{list}"),
            "--bind", &kinds,
            "--bind", &only,
            "--bind", &all,
        ])?;
        let Some((key, id)) = pick(cmd, "")? else { return Ok(()) };
        open_at(&index::load(), &id, place(&key), &at, "").map(|_| ())
    };
    match run() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("ph: {e}");
            1
        }
    }
}

/// `ph project`: pick a project. Enter prints its folder, for a shell function
/// to go there; the finder's other keys open it, and ctrl-t in a new tab.
pub fn project() -> i32 {
    let run = || -> Result<Option<String>, String> {
        let index = index::update(false)?;
        let theme = theme();
        let q = Query { projects: true, theme: Some(theme.clone()), ..Default::default() };
        let list: String = hits(&q, &index).iter().map(|h| format!("{}\t{}\n", h.id, h.line)).collect();
        let cmd = fzf(&theme, &[
            "--prompt=projects> ",
            "--height=60%",
            "--header=enter go there · ^t tab · ^s right · ^i below",
            "--expect=ctrl-t,ctrl-s,tab",
            &format!("--preview={} show {{1}} --for-finder {theme}", exe()),
        ])?;
        let Some((key, id)) = pick(cmd, &list)? else { return Ok(None) };
        if key.is_empty() {
            return Ok(Some(id));
        }
        open_at(&index, &id, place(&key), &client::my_pane(), "").map(|_| None)
    };
    match run() {
        Ok(Some(folder)) => {
            println!("{folder}");
            0
        }
        Ok(None) => 1, // so that `cd "$(ph project)"` after && does nothing
        Err(e) => {
            eprintln!("ph: {e}");
            1
        }
    }
}
