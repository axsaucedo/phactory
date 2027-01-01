// What `ph heavy` ran: when each run was asked for, began and ended, how, and why it was red. It stands in `runs.jsonl` beside the
// places, and `ph heavy --list` shows a day of it. A run is written when it is asked for and again at each change, and the last line of
// one counts: so one that was cut off, which can write nothing more, is in it too. Nothing here may hold a run up or stop it, so what
// cannot be written is left out without a word.
use crate::{auto, client, clock, proc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::time::Duration;

/// Above so many bytes the file is written anew, with a line for each of the last `KEPT` runs: some weeks of them.
const MOST: u64 = 4_000_000;
const KEPT: usize = 5000;

/// Why a run was red, in one word of its session: what is built is wrong, the test is, the Mac was too busy, the command itself was
/// wrong, or it had to be red, as a new test with the old program.
const WHY: [&str; 5] = ["code", "test", "load", "script", "meant"];

/// The options of make that never have a value.
const ALONE: [&str; 13] = ["-s", "-k", "-B", "-n", "-i", "-q", "-t", "-r", "-R", "-w", "--silent", "--keep-going", "--always-make"];

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Run {
    /// `MILLISECONDS.PID` of when it was asked for and of its `ph heavy`.
    id: String,
    /// The program and its target, and nothing else of the command: a key could stand there.
    what: String,
    folder: String,
    pane: String,
    /// Seconds since 1970, and 0 while it has not come to that.
    asked: i64,
    began: i64,
    ended: i64,
    code: i32,
    /// The load as it began.
    load: f64,
    commit: String,
    why: String,
    /// It was started by another run, and has its place.
    inside: bool,
    /// The piece of work that it is for, if there is one.
    piece: String,
    /// Not a run: from now on so many may run at once, and `what` says why.
    places: usize,
}

impl Run {
    pub fn asked(dir: &str, cmd: &[String], inside: bool) -> Run {
        let folder = std::env::current_dir().map_or(String::new(), |d| d.to_string_lossy().into_owned());
        let run = Run { id: format!("{}.{}", clock::millis(), std::process::id()), what: what(cmd), folder, pane: client::my_pane(), asked: clock::epoch(), inside, ..Run::default() };
        run.write(dir);
        run
    }

    pub fn of(&mut self, piece: &str) {
        self.piece = if piece == "-" { String::new() } else { piece.into() };
    }

    pub fn begins(&mut self, dir: &str) {
        (self.began, self.load, self.commit) = (clock::epoch(), proc::load().unwrap_or(0.0), commit().unwrap_or_default());
        self.write(dir);
    }

    pub fn ends(mut self, dir: &str, code: i32) {
        (self.ended, self.code) = (clock::epoch(), code);
        if self.write(dir) && code != 0 && !self.pane.is_empty() {
            // Not eprintln, which ends ph with a code of its own if nobody reads it any more.
            let _ = writeln!(std::io::stderr(), "ph heavy: it ended with {code}. Once you know why, say it: ph heavy --why {}", WHY.join("|"));
        }
    }

    fn write(&self, dir: &str) -> bool {
        add(dir, self).is_ok()
    }

    /// Whether its `ph heavy` is still there. The id of a process comes again, so it has to be as old as the run.
    fn lives(&self) -> bool {
        let Some((at, pid)) = self.id.split_once('.') else { return false };
        let (Ok(at), Ok(pid)) = (at.parse::<u64>(), pid.parse()) else { return false };
        self.ended == 0 && proc::start_time(pid).is_some_and(|s| s / 1000 <= at)
    }

    fn state(&self) -> &'static str {
        match self {
            r if r.places > 0 => "places",
            r if r.ended > 0 && r.code == 0 => "green",
            r if r.ended > 0 => "red",
            r if !r.lives() => "cut",
            r if r.began > 0 => "runs",
            _ => "waits",
        }
    }

    /// Seconds it waited, and how long it ran. Of one that was cut nobody knows until when.
    fn took(&self) -> (Option<i64>, Option<i64>) {
        let now = if self.lives() { Some(clock::epoch()) } else { None };
        let or_now = |t: i64| if t > 0 { Some(t) } else { now };
        (or_now(self.began).map(|b| b - self.asked), or_now(self.ended).filter(|_| self.began > 0).map(|e| e - self.began))
    }
}

/// How many may run at once has changed, and why by who changed it.
pub fn places(dir: &str, old: usize, new: usize, why: &str) {
    let now = clock::epoch();
    let what = format!("from {old} to {new} at once: {why}");
    Run { id: format!("{}.{}", clock::millis(), std::process::id()), what, asked: now, began: now, ended: now, load: proc::load().unwrap_or(0.0), places: new, ..Run::default() }.write(dir);
}

/// The runs in that state, `runs` or `waits`. One inside another run is a part of that one.
pub fn open_runs(dir: &str, state: &str) -> Vec<serde_json::Value> {
    let all = read(dir);
    all.iter().filter(|r| r.state() == state && !r.inside).map(|r| json!({"what": r.what, "piece": r.piece, "pane": r.pane, "folder": r.folder, "asked": r.asked, "began": r.began})).collect()
}

/// The commit of this folder, from the files of git. Asking git itself would be a second process below `ph heavy`, which the log of ph could take
/// for the command.
fn commit() -> Option<String> {
    let text = |p: PathBuf| std::fs::read_to_string(p).ok();
    let mut git = std::env::current_dir().ok()?.ancestors().map(|d| d.join(".git")).find(|g| g.exists())?;
    // In a worktree it is a file that says where the folder is.
    if let Some(to) = text(git.clone()) {
        git = git.parent()?.join(to.strip_prefix("gitdir:")?.trim());
    }
    let head = text(git.join("HEAD"))?;
    let full = match head.trim().strip_prefix("ref: ") {
        None => head,
        Some(name) => {
            let all = text(git.join("commondir")).map_or(git.clone(), |c| git.join(c.trim()));
            let packed = || text(all.join("packed-refs"))?.lines().find_map(|l| Some(l.split_once(' ')?).filter(|l| l.1 == name).map(|l| l.0.to_string()));
            text(all.join(name)).or_else(packed)?
        }
    };
    Some(full.trim().get(..9)?.to_string())
}

/// The program, and what it is to do if that is a name by itself: the targets of make, the first word for cargo, the file of a script.
fn what(cmd: &[String]) -> String {
    // A whole command or an address in one pair of quotes is no name, and its end could be a key.
    let base = |w: &str| if w.contains(|c: char| c.is_whitespace() || ":=?@&".contains(c)) { String::new() } else { w.rsplit('/').next().unwrap_or("").to_string() };
    let plain = |w: &String| !w.is_empty() && w.len() <= 40 && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c));
    let name = cmd.first().map(|w| base(w)).filter(plain).unwrap_or("a program".into());
    let rest = &cmd[cmd.len().min(1)..];
    let more: Vec<String> = match name.as_str() {
        // The word after an option can be its value, so it counts only after one that has none. A target that is missed is no harm.
        "make" => {
            let jobs = |w: &str| w.strip_prefix("-j").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            let alone = |w: &str| !w.starts_with('-') || w.contains('=') || jobs(w) || ALONE.contains(&w);
            let value = |i: usize| i > 0 && !alone(&rest[i - 1]);
            rest.iter().enumerate().filter(|(i, w)| !w.starts_with('-') && !value(*i)).map(|(_, w)| w.clone()).filter(plain).collect()
        }
        "cargo" => rest.first().filter(|w| !w.starts_with('-')).cloned().filter(plain).into_iter().collect(),
        // Only as its first word: behind an option it could be the text of -c.
        "sh" | "bash" | "zsh" | "python3" | "python" => rest.first().filter(|w| !w.starts_with('-')).map(|w| base(w)).filter(plain).into_iter().collect(),
        _ => Vec::new(),
    };
    [vec![name], more].concat().join(" ")
}

fn path(dir: &str) -> String {
    format!("{dir}/runs.jsonl")
}

fn open(path: &str) -> std::io::Result<File> {
    OpenOptions::new().create(true).append(true).mode(0o600).open(path)
}

fn add(dir: &str, run: &Run) -> std::io::Result<()> {
    // Who writes the file anew has the lock, or a line that comes meanwhile would be lost. After half a second it is written without.
    let lock = open(&format!("{dir}/runs.lock"))?;
    let ours = (0..10).any(|n| lock.try_lock().is_ok() || (n < 9 && { std::thread::sleep(Duration::from_millis(50)); false }));
    let path = path(dir);
    if ours && std::fs::metadata(&path).is_ok_and(|m| m.len() > MOST) {
        let all = read(dir);
        let text: String = all[all.len().saturating_sub(KEPT)..].iter().map(line).collect();
        let new = format!("{path}.new");
        let _ = std::fs::remove_file(&new);
        open(&new)?.write_all(text.as_bytes())?;
        std::fs::rename(&new, &path)?;
    }
    open(&path)?.write_all(line(run).as_bytes())
}

/// It begins with a newline, or a line that was cut short would take this one with it.
fn line(run: &Run) -> String {
    format!("\n{}", serde_json::to_string(run).unwrap_or_default())
}

/// Every run as its last line has it, in the order in which they were asked for.
fn read(dir: &str) -> Vec<Run> {
    let text = std::fs::read(path(dir)).unwrap_or_default();
    let all: BTreeMap<String, Run> = text.split(|c| *c == b'\n').filter_map(|l| serde_json::from_slice::<Run>(l).ok()).map(|r| (r.id.clone(), r)).collect();
    all.into_values().collect()
}

/// `ph heavy --why WORD`: of the run of this pane that was the last to end red.
pub fn why(dir: &str, word: &str) -> Result<String, String> {
    if !WHY.contains(&word) {
        return Err(format!("why is one of {}", WHY.join(", ")));
    }
    let me = client::my_pane();
    let mut run = read(dir).into_iter().filter(|r| r.pane == me && r.state() == "red").max_by_key(|r| r.ended).ok_or("no run of this pane was red")?;
    run.why = word.into();
    add(dir, &run).map_err(|e| format!("cannot write {}: {e}", path(dir)))?;
    Ok(format!("{} of {}: red, {word}", run.what, auto::clock(run.ended)))
}

/// `ph heavy --list [DAY]`: how the day went in one line, and then its runs.
pub fn list(dir: &str, day: &str, as_json: bool) -> Result<String, String> {
    let date = |t: i64| auto::stamp(t, c"%Y-%m-%d");
    let day = if day.is_empty() { date(auto::now()) } else { day.to_string() };
    if day.len() != 10 || !day.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() }) {
        return Err(format!("{day:?} is no day; say it as 2026-12-31"));
    }
    // One that ended after the file was read and before its process was looked for would be shown as cut, so then it is read once more.
    let mut all = read(dir);
    if all.iter().any(|r| r.state() == "cut") {
        all = read(dir);
    }
    // Today has also what began before midnight and is not over.
    let now = |s: &str| day == date(auto::now()) && ["runs", "waits"].contains(&s);
    let runs: Vec<_> = all.iter().map(|r| (r, r.state(), r.took())).filter(|(r, s, _)| date(r.asked) == day || now(s)).collect();
    if as_json {
        let all = runs.iter().map(|(r, state, (waited, ran))| {
            json!({"what": r.what, "piece": r.piece, "folder": r.folder, "commit": r.commit, "pane": r.pane, "state": state, "why": r.why, "code": (r.ended > 0).then_some(r.code), "asked": r.asked, "began": r.began, "ended": r.ended, "waited": waited, "ran": ran, "load": r.load})
        });
        return Ok(json!(all.collect::<Vec<_>>()).to_string());
    }
    let count = |s: &str| runs.iter().filter(|r| r.1 == s).count();
    let words: Vec<String> = WHY.iter().chain([&""]).filter_map(|w| match runs.iter().filter(|r| r.1 == "red" && r.0.why == *w).count() {
        0 => None,
        n => Some(format!("{} {n}", if w.is_empty() { "no word" } else { w })),
    }).collect();
    let red = if words.is_empty() { String::new() } else { format!(" ({})", words.join(", ")) };
    let (waited, ran) = runs.iter().fold((0, 0), |s, r| (s.0 + r.2.0.unwrap_or(0), s.1 + r.2.1.unwrap_or(0)));
    let mut out = vec![format!("{day}: {} runs, {} green, {} red{red}, {} cut, {} run now, {} wait. Waited {} in all, ran {}", runs.len() - count("places"), count("green"), count("red"), count("cut"), count("runs"), count("waits"), long(waited), long(ran))];
    let home = std::env::var("HOME").unwrap_or_default();
    for (r, state, (waited, ran)) in &runs {
        if r.places > 0 {
            out.push(format!("{}  {}", auto::clock(r.asked), r.what));
            continue;
        }
        let how = if *state == "red" { format!("red {} {}", r.code, r.why) } else { state.to_string() };
        let folder = r.folder.strip_prefix(&home).filter(|_| !home.is_empty()).map_or(r.folder.clone(), |f| format!("~{f}"));
        let span = |t: &Option<i64>| t.map_or("-".into(), long);
        let load = if r.began > 0 { format!("{:.0}", r.load) } else { "-".into() };
        out.push(format!("{}  waited {:>5}  ran {:>5}  {:<14}  load {load:>3}  {}  {} {folder} {}", auto::clock(r.asked), span(waited), span(ran), how.trim_end(), r.what, r.pane, r.commit).trim_end().to_string());
    }
    Ok(out.join("\n"))
}

/// `45s`, `4m`, `2h05`.
pub fn long(secs: i64) -> String {
    match secs {
        ..60 => format!("{}s", secs.max(0)),
        60..3600 => format!("{}m", secs / 60),
        _ => format!("{}h{:02}", secs / 3600, secs / 60 % 60),
    }
}
