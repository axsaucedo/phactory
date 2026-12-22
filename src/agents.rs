// Which agent session runs in a pane, and what to type to resume it after a
// restart. Read-only: we read the agents' own files, never write them.
use crate::proc;
use serde::{Deserialize, Serialize};

/// An agent session found in a pane, saved with the layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub agent: String,
    pub id: String,
    /// The command typed into the pane's shell on restore.
    pub resume: String,
}

/// The session of agent process `pid` (`kind` is "claude" or "codex").
pub fn find(pid: i32, kind: &str, conf: &str) -> Option<Session> {
    let id = match kind {
        "claude" => claude_id(pid)?,
        "codex" => codex_id(pid)?,
        _ => return None,
    };
    let resume = resume_command(conf, kind, &id, &proc::args(pid));
    Some(Session { agent: kind.into(), id, resume })
}

/// Where an agent keeps its files: what `var` says in its own environment (a
/// profile may set it in one pane only), else in ours, else under home.
fn folder(pid: i32, var: &str, default: &str) -> String {
    proc::env(pid, var)
        .or_else(|| std::env::var(var).ok().filter(|d| !d.is_empty()))
        .unwrap_or_else(|| format!("{}/{default}", std::env::var("HOME").unwrap_or_default()))
}

/// Claude Code writes `<config>/sessions/<pid>.json` for every running
/// session, with the session id in it.
fn claude_id(pid: i32) -> Option<String> {
    let dir = folder(pid, "CLAUDE_CONFIG_DIR", ".claude");
    let b = std::fs::read(format!("{dir}/sessions/{pid}.json")).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
    (v["pid"].as_i64() == Some(pid as i64)).then(|| v["sessionId"].as_str().map(String::from)).flatten().filter(|s| !s.is_empty())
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
    let home = folder(pid, "CODEX_HOME", ".codex");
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
            if meta["payload"]["cwd"].as_str() == Some(cwd.as_str()) {
                best = Some((made, id.to_string()));
            }
        }
    }
    best.map(|b| b.1)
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
    let text = std::fs::read_to_string(conf).unwrap_or_default();
    let default = format!("{kind} * {}", if kind == "codex" { "codex resume {id}" } else { "claude --resume {id}" });
    for line in text.lines().chain(std::iter::once(default.as_str())) {
        let line = line.trim();
        let mut it = line.splitn(2, char::is_whitespace);
        let (Some(a), Some(rest)) = (it.next(), it.next()) else { continue };
        let mut it = rest.trim_start().splitn(2, char::is_whitespace);
        let (Some(m), Some(cmd)) = (it.next(), it.next()) else { continue };
        if a == kind && !line.starts_with('#') && (m == "*" || cmdline.contains(m)) {
            return cmd.trim().replace("{id}", id);
        }
    }
    String::new()
}
