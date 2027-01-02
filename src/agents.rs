// Which agent session runs in a pane, and what to type to resume it after a
// restart. Read-only: we read the agents' own files here. Only
// temp.rs moves any, those of a session that is discarded.
use crate::proc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::BufRead;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// An agent session found in a pane, saved with the layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub agent: String,
    pub id: String,
    /// The command typed into the pane's shell on restore.
    pub resume: String,
    /// The agent's own folder; empty while no agent has been seen in the pane.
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

    /// The one of a Copilot, by its name and without a look into the folders beside it.
    pub fn copilot_log(&self) -> String {
        let store = if self.store.is_empty() { folder(0, "copilot") } else { self.store.clone() };
        format!("{store}/session-state/{}/events.jsonl", self.id)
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

    /// Its resume command gets the options of `argv`, with which its pane was started. A ph that did not know the options of an agent
    /// yet noted the command without them. The names of those that cannot be given again.
    pub fn as_started(&mut self, argv: &[String]) -> Vec<String> {
        let (resume, mut left) = with_options(&self.resume, &self.agent, argv);
        self.resume = resume;
        left.retain(|o| Options::of(&self.agent).is_none_or(|k| !k.apart.contains(&o.as_str())));
        // Of whoever started it. No shell gives it again.
        left.extend(argv.iter().filter_map(|a| a.split('=').next()).filter(|a| ["--append-system-prompt", "--append-system-prompt-file"].contains(a)).map(String::from));
        left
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

/// Whether `id` can be the id of a session. It comes from a file or its name, which any
/// program can leave, and is typed into a shell: nothing in it may mean something there.
pub fn is_id(id: &str) -> bool {
    !id.is_empty() && !id.starts_with('-') && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The session of agent process `pid`, which is a `kind` (one of ALL). `last`
/// is the one its pane had when we last looked, `taken` the ids that other panes have,
/// `entered` when Enter was last pressed in its pane.
pub fn find(pid: i32, kind: &str, conf: &str, last: Option<&Session>, taken: &[&str], entered: Option<SystemTime>) -> Option<Session> {
    let store = folder(pid, kind);
    let (id, name) = match kind {
        "claude" => claude_id(pid, taken)?,
        "codex" => codex_id(pid, last, taken, entered).map(|id| (id.clone(), codex_name(&store, &id)))?,
        "copilot" => copilot_id(pid, last).map(|id| (id.clone(), copilot_name(&store, &id)))?,
        _ => return None,
    };
    if !is_id(&id) {
        return None;
    }
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let mut argv = proc::argv(pid);
    let last = last.filter(|s| s.agent == kind && s.id == id);
    // One that he has renamed since comes back with that name, not with the first.
    if !name.is_empty() && argv.iter().any(|a| a == "-n" || a == "--name" || a.starts_with("--name=")) {
        argv.extend(["--name".into(), name.clone()]);
    }
    let resume = match last {
        // It ends just now, so it has no command line to read.
        Some(s) if argv.is_empty() => s.resume.clone(),
        _ => {
            let (resume, left) = resume_command(conf, kind, &id, &argv, &store);
            if last.is_none() && !left.is_empty() {
                eprintln!("ph: {kind} {id} was started with {}: not repeated when it is resumed", left.join(" "));
            }
            resume
        }
    };
    Some(Session { agent: kind.into(), id, resume, store, name })
}

/// Where an agent keeps its files: what its own environment says (a profile
/// may set it in one pane only), else ours, else where it is usually.
fn folder(pid: i32, kind: &str) -> String {
    let var = home_of(kind).0;
    proc::env(pid, var).or_else(|| std::env::var(var).ok().filter(|d| !d.is_empty())).unwrap_or_else(|| usual_store(kind))
}

/// Claude Code writes `<config>/sessions/<pid>.json` for every running
/// session, with the session id in it, and its name and who gave it that.
fn claude_id(pid: i32, taken: &[&str]) -> Option<(String, String)> {
    let dir = folder(pid, "claude");
    let Ok(b) = std::fs::read(format!("{dir}/sessions/{pid}.json")) else { return shown(&dir, pid) };
    let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
    let id = v["sessionId"].as_str().filter(|s| v["pid"].as_i64() == Some(pid as i64) && !s.is_empty())?;
    let name = v["name"].as_str().filter(|_| v["nameSource"] == "user").unwrap_or_default();
    Some((moved(&dir, id, pid, taken).unwrap_or_else(|| id.into()), name.into()))
}

/// One that was resumed while it runs in the background: this process only shows it and has no file. The job is named by the first 8 letters
/// of the id, and knows the id that the talk has now.
fn shown(dir: &str, pid: i32) -> Option<(String, String)> {
    let argv = proc::argv(pid);
    let id = argv.iter().skip_while(|a| *a != "--resume" && *a != "-r").nth(1)?;
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(format!("{dir}/jobs/{}/state.json", id.get(..8)?)).ok()?).ok()?;
    let name = v["name"].as_str().filter(|_| v["nameSource"] == "user").unwrap_or_default();
    Some((v["sessionId"].as_str().filter(|s| !s.is_empty())?.into(), name.into()))
}

/// Claude Code can move a session into the background while it stays on the screen: the left arrow in an empty prompt and `/background` do.
/// It goes on there as a copy with an id of its own, and the process in the pane only shows it and still says the id from before. To resume
/// that one would bring back the talk as it was when it moved. `<config>/jobs/<job>/state.json` has each copy, but not whose it is, so that
/// is told by the last message of the old one, which the copy has too.
/// `pid` is its process, or 0 for a saved one.
fn moved(dir: &str, id: &str, pid: i32, taken: &[&str]) -> Option<String> {
    // By the old id and its process: when its file and the jobs were last written to, and the job that it has become. A pane asks at each
    // output, and a talk can have many megabytes.
    type Seen = (SystemTime, SystemTime, Option<String>);
    static KNOWN: Mutex<BTreeMap<(String, i32), Seen>> = Mutex::new(BTreeMap::new());
    let written = |p: &str| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let jobs = format!("{dir}/jobs");
    let filed = written(&jobs)?;
    let since = if pid == 0 { SystemTime::UNIX_EPOCH } else { proc::began(pid)? };
    if filed < since {
        return None;
    }
    let old = walk(&format!("{dir}/projects"), 1).into_iter().map(|d| format!("{d}/{id}.jsonl")).find(|p| std::path::Path::new(p).exists())?;
    let wrote = written(&old)?;
    // `/clear` there gives it another id, and the job stays. Of 2 panes with the same talk each has its own copy, or none.
    let free = |j: &str| {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(format!("{jobs}/{j}/state.json")).ok()?).ok()?;
        v["sessionId"].as_str().filter(|s| !s.is_empty() && !taken.contains(s)).map(String::from)
    };
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let job = match known.get(&(id.into(), pid)) {
        Some((w, f, job)) if *w == wrote && job.as_ref().map_or(*f == filed, |j| free(j).is_some()) => job.clone(),
        _ => {
            // Nobody has talked in the old one since the copy was made. Its file may be newer, as Claude Code writes there when it ends.
            let (last, said) = last_message(&old)?;
            // The message itself: the quotes are escaped where another talk has read this file.
            let last = format!("\"uuid\":\"{last}\"");
            let files = |d: &str| std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect::<Vec<_>>();
            let made = |j: &str| {
                std::fs::metadata(format!("{jobs}/{j}")).and_then(|m| m.created()).ok().filter(|m| *m >= since)?;
                let v: serde_json::Value = serde_json::from_slice(&std::fs::read(format!("{jobs}/{j}/state.json")).ok()?).ok()?;
                // Not for one that began in the background.
                v["createdAt"].as_str().filter(|at| v["interactiveLineage"] == true && *at >= said.as_str()).map(String::from)
            };
            let mut new: Vec<_> = files(&jobs).into_iter().filter_map(|j| Some((made(&j)?, j))).collect();
            new.sort();
            let folder = old.rsplit_once('/')?.0;
            let talks = if new.is_empty() { Vec::new() } else { files(folder) };
            // Its file has the whole id, which begins with the name of the job.
            let has = |t: &String| std::fs::read(format!("{folder}/{t}")).is_ok_and(|t| String::from_utf8_lossy(&t).contains(&last));
            let job = new.into_iter().rev().map(|n| n.1).find(|j| free(j).is_some() && talks.iter().any(|t| t.starts_with(j.as_str()) && has(t)));
            // The copy may be on its way still, so a no counts only a minute later.
            if job.is_some() || filed.elapsed().is_ok_and(|t| t > Duration::from_secs(60)) {
                known.insert((id.into(), pid), (wrote, filed, job.clone()));
            }
            job
        }
    }?;
    drop(known);
    free(&job)
}

/// A saved session as it goes on now. It may have moved when ph did not look: just before it ended, or while a ph ran that did not know of it.
pub fn goes_on(s: &mut Session, taken: &[&str]) {
    if s.agent != "claude" {
        return;
    }
    let store = if s.store.is_empty() { folder(0, &s.agent) } else { s.store.clone() };
    if let Some(new) = moved(&store, &s.id, 0, taken).filter(|n| is_id(n)) {
        s.resume = s.resume.replace(&s.id, &new);
        s.id = new;
    }
}

/// The last message in a talk of Claude Code: its uuid, and when it was said.
fn last_message(path: &str) -> Option<(String, String)> {
    use std::io::{Read, Seek};
    let mut f = std::fs::File::open(path).ok()?;
    let from = f.metadata().ok()?.len().saturating_sub(4 << 20);
    let mut b = Vec::new();
    f.seek(std::io::SeekFrom::Start(from)).ok()?;
    f.read_to_end(&mut b).ok()?;
    b.rsplit(|c| *c == b'\n').filter_map(|l| serde_json::from_slice::<serde_json::Value>(l).ok()).find_map(|v| {
        let said = matches!(v["type"].as_str(), Some("user" | "assistant")) && v["isSidechain"] != true;
        v["uuid"].as_str().filter(|_| said).map(|u| (u.into(), v["timestamp"].as_str().unwrap_or_default().into()))
    })
}

/// Codex adds a line to one small file whenever a session gets a name.
fn codex_name(store: &str, id: &str) -> String {
    let all = std::fs::read_to_string(format!("{store}/session_index.jsonl")).unwrap_or_default();
    let last = all.lines().rev().filter(|l| l.contains(id)).find_map(|l| serde_json::from_str::<serde_json::Value>(l).ok());
    last.and_then(|v| v["thread_name"].as_str().map(String::from)).unwrap_or_default()
}

/// Copilot has it in the session's folder, with whether he gave it.
fn copilot_name(store: &str, id: &str) -> String {
    let (name, his, _) = copilot_says(&format!("{store}/session-state/{id}"));
    if his { name } else { String::new() }
}

/// What the `workspace.yaml` in the folder of a Copilot session says: its name, whether he gave it, and the folder it works in.
pub fn copilot_says(own: &str) -> (String, bool, String) {
    let all = std::fs::read_to_string(format!("{own}/workspace.yaml")).unwrap_or_default();
    let of = |key: &str| {
        let mut lines = all.lines().skip_while(|l| !l.starts_with(key));
        let v = lines.next().map_or("", |l| l[key.len()..].trim());
        // A name of several lines stands below its key, further in.
        if v.starts_with(['|', '>']) {
            return lines.take_while(|l| l.is_empty() || l.starts_with(' ')).map(str::trim).collect::<Vec<_>>().join(" ").trim().to_string();
        }
        match v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            Some(v) => v.replace("''", "'"),
            None => serde_json::from_str(v).unwrap_or_else(|_| v.trim_matches('"').to_string()),
        }
    };
    (of("name:"), all.lines().any(|l| l.trim_end() == "user_named: true"), of("cwd:"))
}

/// The home of a Codex that runs its turns in a server which others share: it has no session open itself (see `codex_id`), and one is there.
pub fn codex_shares(pid: i32) -> Option<String> {
    let home = folder(pid, "codex");
    let own = || proc::open_files(pid).iter().any(|p| p.rsplit('/').next().is_some_and(|n| n.starts_with("rollout-")));
    (crate::shared::is_there(&home) && !own()).then_some(home)
}

/// Whether the file by which Copilot says that this process has a session open is its own. That of one that was killed stays, and macOS gives
/// its number to another process later, also to a Copilot: so one from before this process began is not (r60).
fn copilot_holds(lock: &std::path::Path, pid: i32) -> bool {
    // Linux dates a file by the last tick of its clock, so by up to 10 ms too early.
    let tick = Duration::from_millis(if cfg!(target_os = "linux") { 10 } else { 0 });
    let made = std::fs::metadata(lock).and_then(|m| m.modified());
    made.is_ok_and(|m| proc::began(pid).is_some_and(|b| m + tick >= b))
}

/// The process that has the Copilot session in the folder `own` open.
pub fn copilot_has(own: &str) -> Option<i32> {
    let locks = std::fs::read_dir(own).into_iter().flatten().flatten();
    let mut pids = locks.filter_map(|e| e.file_name().to_str()?.strip_prefix("inuse.")?.strip_suffix(".lock")?.parse().ok());
    pids.find(|p| kind(&proc::name(*p)).is_some() && copilot_holds(&std::path::Path::new(own).join(format!("inuse.{p}.lock")), *p))
}

/// Codex keeps no file per process. Its sessions are
/// `<home>/sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl`, whose first line
/// names the folder it runs in. One that the process has open is certain. But the
/// real one (0.180.0) leaves them to a server, one for all panes, so mostly none is.
/// Then the one its pane had stays, unless the last Enter in the pane went to a new one
/// (/new). Without any we take the newest one in the agent's folder that was made after
/// the agent process. Never one that another pane has.
fn codex_id(pid: i32, last: Option<&Session>, taken: &[&str], entered: Option<SystemTime>) -> Option<String> {
    let id_of = |path: &str| path.rsplit('/').next()?.strip_prefix("rollout-")?.strip_suffix(".jsonl").and_then(|n| n.get(n.len().saturating_sub(36)..)).map(String::from);
    let at = |path: &str| std::fs::metadata(path).ok();
    // What the first line says, or null for a subagent, which is in the same process and folder.
    let meta = |path: &str| {
        let mut line = String::new();
        let _ = std::fs::File::open(path).and_then(|f| std::io::BufReader::new(f).read_line(&mut line));
        let v: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        v.get("payload").filter(|p| p["parent_thread_id"].is_null()).cloned().unwrap_or_default()
    };
    // After /new the one before may still be open: the one written to last counts.
    let open = proc::open_files(pid).into_iter().filter(|p| id_of(p).is_some() && meta(p).is_object());
    if let Some(p) = open.max_by_key(|p| at(p).and_then(|m| m.modified().ok())) {
        return id_of(&p);
    }
    let home = folder(pid, "codex");
    let started = proc::began(pid);
    // Linux dates a file by the last tick of its clock, so by up to 10 ms too early.
    let tick = Duration::from_millis(if cfg!(target_os = "linux") { 10 } else { 0 });
    // Not even a moment earlier, but for that tick: that one is of a Codex that ended just before.
    let since = |made: SystemTime| started.is_some_and(|s| made + tick >= s);
    let newest = |fits: &dyn Fn(SystemTime) -> bool| {
        let cwd = proc::cwd(pid)?;
        // A temporary folder that was kept has moved, with a link left behind.
        let there = |d: &str| d == cwd || std::fs::canonicalize(d).is_ok_and(|d| d == std::path::Path::new(&cwd));
        let mut best: Option<(SystemTime, String)> = None;
        // Today's and yesterday's folders cover a session started near midnight.
        let mut days: Vec<_> = walk(&format!("{home}/sessions"), 3);
        days.sort();
        for e in days.iter().rev().take(2).flat_map(|day| std::fs::read_dir(day).into_iter().flatten().flatten()) {
            let path = e.path().to_string_lossy().into_owned();
            let Some(id) = id_of(&path).filter(|id| !taken.contains(&id.as_str())) else { continue };
            let Ok(made) = e.metadata().and_then(|m| m.created()) else { continue };
            if since(made) && fits(made) && best.as_ref().is_none_or(|b| b.0 < made) && meta(&path)["cwd"].as_str().is_some_and(there) {
                best = Some((made, id));
            }
        }
        best.map(|b| b.1)
    };
    let file = |id: &str| Session { agent: "codex".into(), id: id.into(), resume: String::new(), store: home.clone(), name: String::new() }.transcripts().into_iter().next();
    let had = last.filter(|s| s.agent == "codex").and_then(|s| Some((s.id.clone(), s.transcripts().into_iter().next()?)));
    // One that was just resumed: `codex ... resume <id>`. The one its pane had counts only if it was begun in this process since.
    let args = proc::args(pid);
    let words: Vec<&str> = args.split_whitespace().collect();
    let resumed = words.iter().position(|w| *w == "resume").and_then(|i| words.get(i + 1)).filter(|w| w.len() == 36).map(|w| w.to_string());
    let (id, path) = match (resumed, had) {
        (Some(id), had) => match had.filter(|h| at(&h.1).and_then(|m| m.created().ok()).is_some_and(since)) {
            Some((id, path)) => (id, Some(path)),
            None => (id.clone(), file(&id)),
        },
        (None, Some((id, path))) => (id, Some(path)),
        (None, None) => return newest(&|_| true),
    };
    // A prompt is written into its session at once. So if nothing was written to this one since the last Enter here, and
    // another was made at that Enter, it went there. Being newer is not enough: another Codex in this folder, in a
    // pane that prints and so is looked at first, or outside of ph, may have made it.
    let near = Duration::from_secs(5);
    let elsewhere = entered.filter(|e| path.and_then(|p| at(&p)?.modified().ok()).is_none_or(|w| w < *e));
    elsewhere.and_then(|e| newest(&|made| made + near >= e && made <= e + near)).or(Some(id))
}

/// Copilot has a folder for each session, `<home>/session-state/<id>/`, with an
/// file in it named after the process that has it open (`copilot_holds`). There can be
/// thousands of folders, some 30 ms to look through, and the daemon does nothing
/// else meanwhile: so first the one we know.
fn copilot_id(pid: i32, last: Option<&Session>) -> Option<String> {
    let all = format!("{}/session-state", folder(pid, "copilot"));
    let open = |id: &String| copilot_holds(&std::path::Path::new(&all).join(id).join(format!("inuse.{pid}.lock")), pid);
    if let Some(s) = last.filter(|s| s.agent == "copilot" && open(&s.id)) {
        return Some(s.id.clone());
    }
    std::fs::read_dir(&all).ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(open)
}

/// A sentence of Copilot's for a row and a notification: 1 line, short, with no address, of a page or of a person, no path and nothing like a key.
pub fn in_a_line(text: &str) -> String {
    const MOST: usize = 120;
    let hides = |w: &str| w.chars().count() > 30 || w.contains("://") || w.contains('@') || w.len() > 1 && w.starts_with('/') || w.trim_start_matches(|c: char| !c.is_alphanumeric()).starts_with("sk-");
    let text = text.split_whitespace().map(|w| if hides(w) { "…" } else { w }).collect::<Vec<_>>().join(" ");
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    if text.chars().count() <= MOST { text } else { text.chars().take(MOST - 1).collect::<String>() + "…" }
}

/// Why Copilot's turn failed, from the end of its own record: the kind of the error, its number and its first sentence, as
/// `authentication 403: ...`, and the code at the end of a failed try, as `[ETIMEDOUT]`. Empty if the record names none since the last
/// prompt. An error can quote what was sent, so its text ends where a quote, a bracket or "Last error" begins (at48).
pub fn why_failed(s: &Session) -> String {
    use std::io::{Read, Seek, SeekFrom};
    const END: u64 = 64 << 10;
    if s.agent != "copilot" {
        return String::new();
    }
    let mut end = Vec::new();
    let _ = std::fs::File::open(s.copilot_log()).and_then(|mut f| {
        let from = f.metadata()?.len().saturating_sub(END);
        f.seek(SeekFrom::Start(from))?;
        f.take(END).read_to_end(&mut end)
    });
    for l in String::from_utf8_lossy(&end).lines().rev() {
        let Ok(l) = serde_json::from_str::<serde_json::Value>(l) else { continue };
        // Of a subagent, which can go on beside it: neither why the session failed nor a new turn of its own.
        if l["agentId"].as_str().is_some_and(|a| !a.is_empty()) {
            continue;
        }
        match l["type"].as_str().unwrap_or("") {
            "session.error" => {
                let d = &l["data"];
                let kind = d["errorType"].as_str().filter(|k| is_id(k)).unwrap_or("error");
                let kind = d["statusCode"].as_u64().map_or(kind.into(), |n| format!("{kind} {n}"));
                let text = d["message"].as_str().unwrap_or("");
                let is_code = |c: &&str| c.starts_with('E') && (4..=20).contains(&c.len()) && c.chars().all(|c| c.is_ascii_uppercase() || c == '_');
                let code = text.split('[').skip(1).filter_map(|t| Some(t.split_once(']')?.0)).find(is_code);
                let text = text.strip_prefix("Execution failed: ").unwrap_or(text);
                let ends = ["\"", "`", "“", " '", "{", "[", "<", "(", "\n", ". ", "Last error"];
                let text = &text[..ends.iter().filter_map(|e| text.find(e)).min().unwrap_or(text.len())];
                let text = in_a_line(text.trim_end_matches([':', ';', '.', ' ']));
                let says = [text.as_str(), code.unwrap_or("")].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", ");
                return if says.is_empty() { kind } else { format!("{kind}: {says}") };
            }
            "user.message" | "assistant.turn_start" | "assistant.message" => break,
            _ => {}
        }
    }
    String::new()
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
/// else the default. A line is `<agent> <match> <command with {id}>`. With the
/// options it was started with, and the names of those that are left out.
fn resume_command(conf: &str, kind: &str, id: &str, argv: &[String], store: &str) -> (String, Vec<String>) {
    let cmdline = argv.join(" ");
    let rule = rules(conf, kind).into_iter().find(|(m, _)| m == "*" || cmdline.contains(m.as_str()));
    // A folder that it was given on the line it was typed with is not in the shell that comes back.
    let own = if store == folder(0, kind) { default(kind) } else { in_store(kind, store) };
    with_options(&rule.map_or(own, |r| r.1).replace("{id}", id), kind, argv)
}

/// The options of an agent that are given again when it is resumed. Without them it takes the defaults, and one that was
/// started with tight permissions would come back with loose ones. They are in a list, and not all but a
/// few, so that an option we have never heard of cannot do its work twice. From `claude --help` (2.1.358),
/// `codex resume --help` and `copilot --help` (1.0.130-6).
struct Options {
    /// Those that take no value.
    flags: &'static [&'static str],
    /// One value, and of two the last counts.
    one: &'static [&'static str],
    /// One value, and each time it is given adds to the others.
    each: &'static [&'static str],
    /// All words up to the next option.
    many: &'static [&'static str],
    /// Left out and not worth a line in the log, with their value if they have one: which conversation, a single
    /// answer, and the text at the end of the system prompt, which told.rs gives anew.
    quiet: &'static [&'static str],
    /// Left out with a line in the log, and no limit: the agent comes back without them.
    apart: &'static [&'static str],
    short: &'static [(&'static str, &'static str)],
}

const CLAUDE: Options = Options {
    flags: &[
        // What it may do. A bypass is here because he asked for it: it comes only from the command line of that session.
        "--dangerously-skip-permissions", "--allow-dangerously-skip-permissions", "--restricted",
        // What it reads and has at hand.
        "--bare", "--safe-mode", "--strict-mcp-config", "--disable-slash-commands", "--chrome", "--no-chrome", "--ide", "--brief",
        "--exclude-dynamic-system-prompt-sections",
        // What he sees of it.
        "--verbose", "--ax-screen-reader",
    ],
    one: &[
        "--permission-mode", "--settings", "--setting-sources", "--model", "--fallback-model", "--effort", "--agent", "--agents",
        "--autocompact", "--system-prompt", "--system-prompt-file", "--system-prompt-snapshot", "--name",
    ],
    each: &["--plugin-dir", "--plugin-url"],
    many: &["--allowedTools", "--disallowedTools", "--tools", "--add-dir", "--mcp-config", "--betas"],
    quiet: &["--session-id", "--resume", "--continue", "--fork-session", "--from-pr", "--print", "--append-system-prompt", "--append-system-prompt-file"],
    // What makes something new each time, opens a way in from outside, or is for looking for faults.
    apart: &["--worktree", "-w", "--tmux", "--bg", "--cloud", "--file", "--remote-control", "--debug", "-d", "--debug-file"],
    short: &[("-n", "--name"), ("-r", "--resume"), ("-c", "--continue"), ("-p", "--print"), ("--allowed-tools", "--allowedTools"), ("--disallowed-tools", "--disallowedTools")],
};

const CODEX: Options = Options {
    flags: &["--dangerously-bypass-approvals-and-sandbox", "--approve-for-me", "--search", "--oss", "--strict-config", "--no-alt-screen"],
    one: &["--sandbox", "--ask-for-approval", "--model", "--profile", "--local-provider"],
    each: &["--config", "--enable", "--disable", "--add-dir"],
    many: &[],
    // The folder is the pane's, and the pictures were for the first prompt.
    quiet: &["--last", "--all", "--cd", "--image"],
    apart: &[],
    short: &[("-s", "--sandbox"), ("-a", "--ask-for-approval"), ("-m", "--model"), ("-p", "--profile"), ("-c", "--config"), ("-C", "--cd"), ("-i", "--image")],
};

/// What it must not do counts most: when it is resumed it keeps by itself that all is allowed, and forgets its `--deny-tool`.
const COPILOT: Options = Options {
    flags: &[
        // What it may do, and whether it asks. All is allowed only where the command line of that session says so.
        "--allow-all", "--yolo", "--allow-all-tools", "--allow-all-paths", "--allow-all-urls", "--no-ask-user", "--disallow-temp-dir", "--sandbox",
        "--autopilot", "--plan",
        // What it reads and has at hand.
        "--disable-builtin-mcps", "--enable-all-github-mcp-tools", "--allow-all-mcp-server-instructions", "--no-custom-instructions",
        "--no-auto-update", "--disable-client-telemetry",
        // What he sees of it.
        "--no-color", "--screen-reader",
    ],
    one: &[
        "--mode", "--model", "--agent", "--context", "--reasoning-effort", "--auto-tier", "--max-ai-credits", "--max-autopilot-continues",
        "--stream", "--log-dir", "--log-level", "--extension-sdk-path",
    ],
    each: &[
        "--add-dir", "--plugin-dir", "--additional-mcp-config", "--mcp-github-auth", "--add-github-mcp-tool", "--add-github-mcp-toolset",
        "--disable-mcp-server", "--enable-mcp-server", "--extension-preload",
    ],
    many: &["--allow-tool", "--deny-tool", "--allow-url", "--deny-url", "--available-tools", "--excluded-tools", "--secret-env-vars"],
    // The name is in the session, and the folder is the pane's.
    quiet: &["--session-id", "--resume", "--continue", "--connect", "--resume-all", "--interactive", "--prompt", "--name", "-C"],
    // What Copilot keeps in its settings, and what is for one answer only.
    apart: &["--experimental", "--no-experimental", "--mouse", "--no-mouse", "--bash-env", "--no-bash-env", "--silent", "-s", "--output-format", "--share", "--share-gist"],
    short: &[("-r", "--resume"), ("-i", "--interactive"), ("-p", "--prompt"), ("-n", "--name")],
};

/// The longest value that is typed. Longer ones come from a function of his shell, as a whole settings file in JSON, and
/// it gives them again, since the command is typed into that shell.
const TYPED: usize = 500;

impl Options {
    fn of(kind: &str) -> Option<&'static Options> {
        match kind {
            "claude" => Some(&CLAUDE),
            "codex" => Some(&CODEX),
            "copilot" => Some(&COPILOT),
            _ => None,
        }
    }

    /// The long name of an option, also of one written as `--name=value`.
    fn long<'a>(&self, word: &'a str) -> &'a str {
        let name = if word.starts_with("--") { word.split('=').next().unwrap_or(word) } else { word };
        self.short.iter().find(|s| s.0 == name).map_or(name, |s| s.1)
    }

    /// Those of a command line that are given again, each with its values, and the names of the unknown ones. Words
    /// that belong to no option are the first prompt.
    fn again(&self, argv: &[String]) -> (Vec<Vec<String>>, Vec<String>) {
        let (mut out, mut left): (Vec<Vec<String>>, Vec<String>) = Default::default();
        let is_option = |a: &String| a.len() > 1 && a.starts_with('-');
        let mut words = argv.iter().skip(1).take_while(|a| *a != "--").peekable();
        while let Some(w) = words.next() {
            if !is_option(w) {
                continue;
            }
            let name = self.long(w);
            let has = |list: &[&str]| list.contains(&name);
            let mut option = vec![name.to_string()];
            if let Some((_, v)) = w.split_once('=').filter(|_| w.starts_with("--")) {
                option.push(v.into());
            } else if has(self.many) {
                option.extend(std::iter::from_fn(|| words.next_if(|a| !is_option(a))).cloned());
            } else if has(self.one) || has(self.each) || name.starts_with("--append-system-prompt") || ["--interactive", "--prompt"].contains(&name) {
                // Also a first prompt that begins with a dash is no option.
                option.extend(words.next().cloned());
            }
            if has(self.flags) || has(self.one) {
                out.retain(|o| o[0] != name);
            } else if has(self.quiet) {
                continue;
            } else if !has(self.each) && !has(self.many) {
                left.push(name.into());
                continue;
            }
            // What told.rs gives anew.
            if !out.contains(&option) && !option.iter().any(|v| crate::told::ours(v)) {
                out.push(option);
            }
        }
        (out, left)
    }
}

/// `line`, which resumes an agent, with the options of the command line it was started with, and the names of those that
/// are left out. One that the line has already, as in a rule of his, stays as it is there.
fn with_options(line: &str, kind: &str, argv: &[String]) -> (String, Vec<String>) {
    let Some(known) = Options::of(kind).filter(|_| !line.is_empty()) else { return (line.into(), Vec::new()) };
    let (options, mut left) = known.again(argv);
    let mut more = String::new();
    for o in options {
        if line.split_whitespace().any(|w| known.long(w) == o[0]) {
            continue;
        }
        // It is typed: a tab or a new line in it would be a key.
        if o.iter().any(|v| v.len() > TYPED || v.contains(char::is_control)) {
            left.push(format!("a long {}", o[0]));
            continue;
        }
        o.iter().for_each(|v| more += &format!(" {}", word(v)));
    }
    (put(line, &more), left)
}

/// `line` with `more`, before the session, or an option that takes all words up to the next one would take a prompt behind it too.
fn put(line: &str, more: &str) -> String {
    let at = line.find(" --resume").or(line.find(" -r ")).unwrap_or(line.len());
    format!("{}{more}{}", &line[..at], &line[at..])
}

/// The words of a line as a shell reads them, with its quotes. None if a quote has no end. Nothing else means something here: no variable
/// and no pattern.
fn shell_words(line: &str) -> Option<Vec<String>> {
    let (mut all, mut word, mut quote) = (Vec::new(), None::<String>, None);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if quote.is_none() && c.is_whitespace() {
            all.extend(word.take());
            continue;
        }
        let w = word.get_or_insert_with(String::new);
        match c {
            _ if quote == Some(c) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(c),
            '\\' if quote != Some('\'') => {
                let next = chars.next()?;
                if quote.is_some() && !"\"\\$`".contains(next) {
                    w.push(c);
                }
                w.push(next);
            }
            _ => w.push(c),
        }
    }
    all.extend(word);
    quote.is_none().then_some(all)
}

/// Whether a shell would put something else in the place of a part of this line: a `$` or a backtick that is not in single quotes and has no
/// backslash before it.
fn has_variable(line: &str) -> bool {
    let (mut quote, mut chars) = (None, line.chars());
    while let Some(c) = chars.next() {
        match c {
            _ if quote == Some(c) => quote = None,
            '\\' if quote != Some('\'') => _ = chars.next(),
            '\'' | '"' if quote.is_none() => quote = Some(c),
            '$' | '`' if quote != Some('\'') => return true,
            _ => {}
        }
    }
    false
}

/// What the host user gives each Copilot (`ph set copilot=`), option by option, each with its values, or why that cannot be. No value of
/// one is in what it says.
pub fn copilot_options(line: &str) -> Result<Vec<Vec<String>>, String> {
    if line.len() > TYPED || line.contains(char::is_control) {
        return Err(format!("copilot= takes one line of at most {TYPED} characters"));
    }
    if has_variable(line) {
        return Err("copilot= takes no variable and no command of the shell: write what it stands for, or single quotes around a $ that is meant as it is".into());
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let words = shell_words(line).ok_or("a quote in copilot= has no end")?;
    let words: Vec<String> = std::iter::once("copilot".into()).chain(words.into_iter().map(|w| w.strip_prefix("~/").map_or(w.clone(), |r| format!("{home}/{r}")))).collect();
    let mut rest = words.iter().skip(1).peekable();
    while let Some(w) = rest.next() {
        if !w.starts_with('-') {
            return Err("copilot= takes options only, and one word in it belongs to none: a prompt and a command cannot stand there".into());
        }
        let name = COPILOT.long(w);
        let (flag, many) = (COPILOT.flags.contains(&name), COPILOT.many.contains(&name));
        if COPILOT.quiet.contains(&name) {
            return Err(format!("{name} cannot stand in copilot=: it is for one session and not for each"));
        }
        if !flag && !many && !COPILOT.one.contains(&name) && !COPILOT.each.contains(&name) {
            return Err(format!("{name} is no option of Copilot that ph can give to each one"));
        }
        let value = w.split_once('=').map(|v| v.1);
        if flag && value.is_some() {
            return Err(format!("{name} takes no value"));
        }
        let mut next = || rest.next_if(|v| !v.starts_with('-')).map(String::as_str);
        if !flag && value.or_else(&mut next).is_none_or(str::is_empty) {
            return Err(format!("{name} needs a value"));
        }
        while many && value.is_none() && next().is_some() {}
    }
    Ok(COPILOT.again(&words).0)
}

/// Those of them, `set`, that this command line of a Copilot does not have. Of two that say the same the line's counts, also `--plan` for a
/// `--mode`. What adds up is added, or a line with a `--deny-tool` of its own would lose the host user's; but not to the list of
/// all tools that there are. None for a command of Copilot's own, as `copilot login`.
pub fn copilot_more(set: &str, argv: &[String]) -> Vec<String> {
    if set.is_empty() || argv.get(1).is_some_and(|a| !a.starts_with('-')) {
        return Vec::new();
    }
    let has = COPILOT.again(argv).0;
    let adds = |name: &str| name != "--available-tools" && (COPILOT.each.contains(&name) || COPILOT.many.contains(&name));
    let same = |o: &[String]| match o[0].as_str() {
        "--yolo" => "--allow-all".to_string(),
        "--autopilot" | "--plan" => "--mode".to_string(),
        name => name.to_string(),
    };
    let mut more = copilot_options(set).unwrap_or_default();
    more.retain(|o| !has.iter().any(|h| if adds(&o[0]) { h == o } else { same(h) == same(o) }));
    more.concat()
}

/// The same for a line that is typed into a shell to start an `agent`: the line with them.
pub fn copilot_typed(set: &str, agent: &str, line: String) -> String {
    if agent != "copilot" || line.is_empty() {
        return line;
    }
    let words = shell_words(&line).unwrap_or_default();
    // A variable before it can end in that name too.
    let at = words.iter().position(|w| !w.contains('=') && w.rsplit('/').next().and_then(kind) == Some("copilot")).unwrap_or(0);
    put(&line, &copilot_more(set, &words[at..]).iter().map(|w| format!(" {}", word(w))).collect::<String>())
}

/// The command line of an agent that ph starts itself, which has `--session-id ID`, to resume that session.
pub fn resume_argv(kind: &str, argv: &[String], id: &str) -> Option<Vec<String>> {
    let known = Options::of(kind)?;
    let mut out = vec![argv[0].clone()];
    out.extend(known.again(argv).0.concat());
    // Here a text for the system prompt is of who started it, not of ph, whose own is not in a pane's argv.
    for w in argv.windows(2).filter(|w| w[0].starts_with("--append-system-prompt")) {
        out.extend_from_slice(if w[0].contains('=') { &w[..1] } else { w });
    }
    out.extend(["--resume".into(), id.into()]);
    Some(out)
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
    let own = if store == usual { default(kind) } else { in_store(kind, store) };
    rule.map_or(own, |r| r.1).replace("{id}", id)
}

fn in_store(kind: &str, store: &str) -> String {
    format!("{}={} {}", home_of(kind).0, quoted(store), default(kind))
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
    let v = command.split_whitespace().find_map(|w| ["CLAUDE_CONFIG_DIR=", "CODEX_HOME=", "COPILOT_HOME="].iter().find_map(|v| w.strip_prefix(v)))?;
    let v = v.trim_matches(['"', '\'']);
    let rest = v.strip_prefix("~/").or(v.strip_prefix("$HOME/"));
    Some(rest.map_or(v.to_string(), |r| format!("{}/{r}", std::env::var("HOME").unwrap_or_default())).trim_end_matches('/').to_string())
}

/// The same, but as it is if no shell would read it in another way.
pub fn word(s: &str) -> String {
    let plain = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:,@".contains(c));
    if plain { s.into() } else { quoted(s) }
}

/// For a shell to read as one word.
pub fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
