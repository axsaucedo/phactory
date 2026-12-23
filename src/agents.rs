// Which agent session runs in a pane, and what to type to resume it after a
// restart. Read-only: we read the agents' own files here. Only
// temp.rs moves any, those of a session that is discarded.
use crate::proc;
use serde::{Deserialize, Serialize};

/// An agent session found in a pane, saved with the layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub agent: String,
    pub id: String,
    /// The command typed into the pane's shell on restore.
    pub resume: String,
    /// The agent's own folder; empty in a layout from before it was saved.
    #[serde(default)]
    pub store: String,
    /// What the owner called it (`/rename`), if he did.
    #[serde(default)]
    pub name: String,
}

/// Where an agent says its own folder is, and that folder under home.
fn home_of(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "codex" => ("CODEX_HOME", ".codex"),
        "copilot" => ("COPILOT_HOME", ".copilot"),
        _ => ("CLAUDE_CONFIG_DIR", ".claude"),
    }
}

impl Session {
    /// The transcripts of the session. None yet if nothing was said in it: the
    /// agents write the first line with the first prompt, and refuse to
    /// resume a session that has no transcript.
    pub fn transcripts(&self) -> Vec<String> {
        let store = if self.store.is_empty() { folder(0, &self.agent) } else { self.store.clone() };
        let (top, depth, end) = match self.agent.as_str() {
            "codex" => ("sessions", 3, format!("-{}.jsonl", self.id)),
            "copilot" => ("session-state", 1, format!("/{}/events.jsonl", self.id)),
            _ => ("projects", 1, format!("/{}.jsonl", self.id)),
        };
        let folders = walk(&format!("{store}/{top}"), depth);
        folders.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten()).map(|e| e.path().to_string_lossy().into_owned()).filter(|p| p.ends_with(&end)).collect()
    }

    /// All that the agent keeps of this one session and of no other, but for
    /// lines in files it shares between sessions.
    pub fn records(&self) -> Vec<String> {
        let mut all = self.transcripts();
        match self.agent.as_str() {
            "claude" => all.extend(all.clone().iter().filter_map(|p| p.strip_suffix(".jsonl")).map(String::from).filter(|d| std::path::Path::new(d).is_dir())),
            "copilot" => all.iter_mut().for_each(|p| p.truncate(p.len() - "/events.jsonl".len())),
            _ => {}
        }
        all
    }

    /// What to type to have it back: resumed, or begun again if there is
    /// nothing to resume, under the same id where the agent takes one, so that
    /// what ph noted of it still holds. Copilot does take one, but was seen to
    /// refuse it for a session that has a folder and nothing in it.
    pub fn back(&self) -> String {
        if !self.transcripts().is_empty() {
            return self.resume.clone();
        }
        let id = &self.id;
        let new = match self.agent.as_str() {
            "codex" | "copilot" => String::new(),
            _ => format!("--session-id {id}"),
        };
        [format!("--resume {id}"), format!("--resume={id}"), format!("-r {id}"), format!("resume {id}")].iter().fold(self.resume.clone(), |c, old| c.replace(old, &new)).trim().into()
    }
}

/// The agents ph knows, by the name of their program.
pub const ALL: [&str; 3] = ["claude", "codex", "copilot"];

/// Which agent a process is, by its name (`claude.exe` in some releases).
pub fn kind(name: &str) -> Option<&'static str> {
    let name = name.strip_suffix(".exe").unwrap_or(name);
    ALL.into_iter().find(|a| *a == name)
}

/// Those that are installed, or all if none is on our PATH: his shell may know
/// better.
pub fn installed() -> Vec<&'static str> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<_> = std::env::split_paths(&path).collect();
    let on: Vec<_> = ALL.into_iter().filter(|a| dirs.iter().any(|d| d.join(a).is_file())).collect();
    if on.is_empty() { ALL.into() } else { on }
}

/// The session of agent process `pid`, which is a `kind` (one of ALL). `last`
/// is the one its pane had when we last looked.
pub fn find(pid: i32, kind: &str, conf: &str, last: Option<&Session>) -> Option<Session> {
    let store = folder(pid, kind);
    let (id, name) = match kind {
        "claude" => claude_id(pid)?,
        "codex" => codex_id(pid).map(|id| (id.clone(), codex_name(&store, &id)))?,
        "copilot" => copilot_id(pid, last).map(|id| (id.clone(), copilot_name(&store, &id)))?,
        _ => return None,
    };
    let resume = resume_command(conf, kind, &id, &proc::args(pid));
    Some(Session { agent: kind.into(), id, resume, store, name: name.chars().filter(|c| !c.is_control()).collect() })
}

/// Where an agent keeps its files: what its own environment says (a profile
/// may set it in one pane only), else ours, else where it is usually.
fn folder(pid: i32, kind: &str) -> String {
    let var = home_of(kind).0;
    proc::env(pid, var).or_else(|| std::env::var(var).ok().filter(|d| !d.is_empty())).unwrap_or_else(|| usual_store(kind))
}

/// Claude Code writes `<config>/sessions/<pid>.json` for every running
/// session, with the session id in it, and its name and who gave it that.
fn claude_id(pid: i32) -> Option<(String, String)> {
    let dir = folder(pid, "claude");
    let b = std::fs::read(format!("{dir}/sessions/{pid}.json")).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
    let id = v["sessionId"].as_str().filter(|s| v["pid"].as_i64() == Some(pid as i64) && !s.is_empty())?;
    let name = v["name"].as_str().filter(|_| v["nameSource"] == "user").unwrap_or_default();
    Some((id.into(), name.into()))
}

/// Codex adds a line to one small file whenever a session gets a name.
fn codex_name(store: &str, id: &str) -> String {
    let all = std::fs::read_to_string(format!("{store}/session_index.jsonl")).unwrap_or_default();
    let last = all.lines().rev().filter(|l| l.contains(id)).find_map(|l| serde_json::from_str::<serde_json::Value>(l).ok());
    last.and_then(|v| v["thread_name"].as_str().map(String::from)).unwrap_or_default()
}

/// Copilot has it in the session's folder, with whether he gave it.
fn copilot_name(store: &str, id: &str) -> String {
    let all = std::fs::read_to_string(format!("{store}/session-state/{id}/workspace.yaml")).unwrap_or_default();
    let of = |k: &str| all.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").trim().trim_matches(['"', '\'']);
    if of("user_named:") == "true" { of("name:").into() } else { String::new() }
}

/// Codex keeps no file per process. Its sessions are
/// `<home>/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl`, whose first line
/// names the folder it runs in. We take the newest one in the agent's
/// folder that was started after the agent process: right unless two Codex
/// sessions start in one folder at the same moment.
fn codex_id(pid: i32) -> Option<String> {
    // A resumed Codex appends to its old rollout, made before it started,
    // so its id comes from its own command line: `codex ... resume <id>`.
    let args = proc::args(pid);
    let words: Vec<&str> = args.split_whitespace().collect();
    if let Some(i) = words.iter().position(|w| *w == "resume")
        && let Some(id) = words.get(i + 1).filter(|w| w.len() == 36)
    {
        return Some(id.to_string());
    }
    let home = folder(pid, "codex");
    let cwd = proc::cwd(pid)?;
    let started = std::time::UNIX_EPOCH + std::time::Duration::from_micros(proc::start_time(pid)?);
    let mut best: Option<(std::time::SystemTime, String)> = None;
    // Today's and yesterday's folders cover a session started near midnight.
    let mut days: Vec<_> = walk(&format!("{home}/sessions"), 3);
    days.sort();
    for day in days.iter().rev().take(2) {
        for e in std::fs::read_dir(day).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(id) = name.strip_prefix("rollout-").and_then(|n| n.strip_suffix(".jsonl")).and_then(|n| n.get(n.len().saturating_sub(36)..)) else { continue };
            let Ok(made) = e.metadata().and_then(|m| m.created()) else { continue };
            if made + std::time::Duration::from_secs(2) < started || best.as_ref().is_some_and(|b| b.0 >= made) {
                continue;
            }
            let first = std::fs::read(e.path()).ok().and_then(|b| b.split(|c| *c == b'\n').next().map(|l| l.to_vec())).unwrap_or_default();
            let meta: serde_json::Value = serde_json::from_slice(&first).unwrap_or_default();
            // A temporary folder that was kept has moved, with a link left behind.
            let there = |d: &str| d == cwd || std::fs::canonicalize(d).is_ok_and(|d| d == std::path::Path::new(&cwd));
            if meta["payload"]["cwd"].as_str().is_some_and(there) {
                best = Some((made, id.to_string()));
            }
        }
    }
    best.map(|b| b.1)
}

/// Copilot has a folder for each session, `<home>/session-state/<id>/`, with an
/// empty file in it named after the process that has it open. There can be
/// thousands of folders, some 30 ms to look through, and the daemon does nothing
/// else meanwhile: so first the one we know.
fn copilot_id(pid: i32, last: Option<&Session>) -> Option<String> {
    let all = format!("{}/session-state", folder(pid, "copilot"));
    let open = |id: &String| std::path::Path::new(&all).join(id).join(format!("inuse.{pid}.lock")).exists();
    if let Some(s) = last.filter(|s| s.agent == "copilot" && open(&s.id)) {
        return Some(s.id.clone());
    }
    std::fs::read_dir(&all).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(open)
}

/// Folders `depth` levels below `root`.
fn walk(root: &str, depth: usize) -> Vec<String> {
    let mut out = vec![root.to_string()];
    for _ in 0..depth {
        out = out.iter().flat_map(|d| std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.path().to_string_lossy().into_owned())).collect();
    }
    out
}

/// What to type to resume a session: the first line of `resume.conf` for
/// this agent whose match is `*` or appears in the agent's command line,
/// else the default. A line is `<agent> <match> <command with {id}>`.
pub fn resume_command(conf: &str, kind: &str, id: &str, cmdline: &str) -> String {
    let rule = rules(conf, kind).into_iter().find(|(m, _)| m == "*" || cmdline.contains(m.as_str()));
    rule.map_or(default(kind), |r| r.1).replace("{id}", id)
}

/// The same for a session that ph never saw running, so without a command line
/// to match: the first `*` line, among those that use the agent's folder the
/// session is in. A line that names that folder needs no other match.
pub fn resume_unseen(conf: &str, kind: &str, id: &str, store: &str) -> String {
    let usual = usual_store(kind);
    let rule = rules(conf, kind).into_iter().find(|(m, cmd)| match store_in(cmd) {
        Some(d) => d == store,
        None => m == "*" && store == usual,
    });
    let own = if store == usual { default(kind) } else { format!("{}={} {}", home_of(kind).0, quoted(store), default(kind)) };
    rule.map_or(own, |r| r.1).replace("{id}", id)
}

fn default(kind: &str) -> String {
    match kind {
        "codex" => "codex resume {id}",
        "copilot" => "copilot --resume={id}",
        _ => "claude --resume {id}",
    }
    .into()
}

/// The lines of `resume.conf` for this agent: match and command.
pub fn rules(conf: &str, kind: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(conf).unwrap_or_default();
    let rule = |line: &str| {
        let (a, rest) = line.trim().split_once(char::is_whitespace)?;
        let (m, cmd) = rest.trim_start().split_once(char::is_whitespace)?;
        (a == kind).then(|| (m.to_string(), cmd.trim().to_string()))
    };
    text.lines().filter_map(rule).collect()
}

/// Where an agent keeps its files unless told otherwise. PH_STORES stands in
/// for the home folder in tests, which must never read the owner's sessions.
pub fn usual_store(kind: &str) -> String {
    match std::env::var("PH_STORES") {
        Ok(d) => format!("{d}/{kind}"),
        Err(_) => format!("{}/.{kind}", std::env::var("HOME").unwrap_or_default()),
    }
}

/// The agent's folder that a resume command sets, if it sets one.
pub fn store_in(command: &str) -> Option<String> {
    let v = command.split_whitespace().find_map(|w| w.strip_prefix("CLAUDE_CONFIG_DIR=").or(w.strip_prefix("CODEX_HOME=")))?;
    let v = v.trim_matches(['"', '\'']);
    let rest = v.strip_prefix("~/").or(v.strip_prefix("$HOME/"));
    Some(rest.map_or(v.to_string(), |r| format!("{}/{r}", std::env::var("HOME").unwrap_or_default())).trim_end_matches('/').to_string())
}

/// For a shell to read as one word.
pub fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
