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
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// Above so many bytes the file is written anew, with a line for each of the last `KEPT` runs: some weeks of them.
const MOST: u64 = 4_000_000;
const KEPT: usize = 5000;

/// Why a run was red, in one word of its session: what is built is wrong, the test is, the Mac was too busy, the command itself was
/// wrong, or it had to be red, as a new test with the old program.
const WHY: [&str; 5] = ["code", "test", "load", "script", "meant"];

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
}

impl Run {
    pub fn asked(dir: &str, cmd: &[String]) -> Run {
        let folder = std::env::current_dir().map_or(String::new(), |d| d.to_string_lossy().into_owned());
        let run = Run { id: format!("{}.{}", clock::millis(), std::process::id()), what: what(cmd), folder, pane: client::my_pane(), asked: clock::epoch(), ..Run::default() };
        run.write(dir);
        run
    }

    /// It begins now. What comes back gives the commit it runs at, which git tells meanwhile.
    pub fn begins(&mut self, dir: &str) -> Receiver<String> {
        (self.began, self.load) = (clock::epoch(), proc::load().unwrap_or(0.0));
        self.write(dir);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let o = Command::new("git").args(["rev-parse", "--short", "HEAD"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
            let _ = tx.send(o.ok().filter(|o| o.status.success()).map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).trim().into()));
        });
        rx
    }

    pub fn ends(mut self, dir: &str, code: i32, commit: &Receiver<String>) {
        // A git that hangs holds nobody up.
        self.commit = commit.recv_timeout(Duration::from_secs(1)).unwrap_or_default();
        (self.ended, self.code) = (clock::epoch(), code);
        self.write(dir);
        if code != 0 && !self.pane.is_empty() {
            eprintln!("ph heavy: it ended with {code}. Once you know why, say it: ph heavy --why {}", WHY.join("|"));
        }
    }

    fn write(&self, dir: &str) {
        let _ = add(dir, self);
    }

    /// Whether its `ph heavy` is still there. The id of a process comes again, so it has to be as old as the run.
    fn lives(&self) -> bool {
        let Some((at, pid)) = self.id.split_once('.') else { return false };
        let (Ok(at), Ok(pid)) = (at.parse::<u64>(), pid.parse()) else { return false };
        self.ended == 0 && proc::start_time(pid).is_some_and(|s| s / 1000 <= at)
    }

    fn state(&self) -> &'static str {
        match self {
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

/// The program, and what it is to do if that is a name by itself: the targets of make, the first word for cargo, the file of a script.
fn what(cmd: &[String]) -> String {
    let base = |w: &str| w.rsplit('/').next().unwrap_or("").to_string();
    let plain = |w: &String| !w.is_empty() && w.len() <= 40 && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c));
    let name = cmd.first().map(|w| base(w)).filter(plain).unwrap_or("a program".into());
    let rest = &cmd[cmd.len().min(1)..];
    let more: Vec<String> = match name.as_str() {
        // The word after one of these is a folder, a file or a number. -j and the like have theirs in the same word.
        "make" => {
            let value = |i: usize| i > 0 && ["-C", "-f", "-I", "-o", "-W"].contains(&rest[i - 1].as_str());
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

/// `ph heavy --why WORD`: of the last run of this pane that was red.
pub fn why(dir: &str, word: &str) -> Result<String, String> {
    if !WHY.contains(&word) {
        return Err(format!("why is one of {}", WHY.join(", ")));
    }
    let me = client::my_pane();
    let mut run = read(dir).into_iter().rfind(|r| r.pane == me && r.state() == "red").ok_or("no run of this pane was red")?;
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
    let runs: Vec<Run> = read(dir).into_iter().filter(|r| date(r.asked) == day).collect();
    if as_json {
        let all: Vec<_> = runs.iter().map(|r| {
            let (waited, ran) = r.took();
            json!({"what": r.what, "folder": r.folder, "commit": r.commit, "pane": r.pane, "state": r.state(), "why": r.why, "code": (r.ended > 0).then_some(r.code), "asked": r.asked, "began": r.began, "ended": r.ended, "waited": waited, "ran": ran, "load": r.load})
        });
        return Ok(json!(all.collect::<Vec<_>>()).to_string());
    }
    let count = |s: &str| runs.iter().filter(|r| r.state() == s).count();
    let words: Vec<String> = WHY.iter().chain([&""]).filter_map(|w| match runs.iter().filter(|r| r.state() == "red" && r.why == *w).count() {
        0 => None,
        n => Some(format!("{} {n}", if w.is_empty() { "no word" } else { w })),
    }).collect();
    let red = if words.is_empty() { String::new() } else { format!(" ({})", words.join(", ")) };
    let (waited, ran) = runs.iter().map(Run::took).fold((0, 0), |s, t| (s.0 + t.0.unwrap_or(0), s.1 + t.1.unwrap_or(0)));
    let mut out = vec![format!("{day}: {} runs, {} green, {} red{red}, {} cut, {} run now, {} wait. Waited {} in all, ran {}", runs.len(), count("green"), count("red"), count("cut"), count("runs"), count("waits"), long(waited), long(ran))];
    let home = std::env::var("HOME").unwrap_or_default();
    for r in &runs {
        let (waited, ran) = r.took();
        let how = if r.state() == "red" { format!("red {} {}", r.code, r.why) } else { r.state().into() };
        let folder = r.folder.strip_prefix(&home).filter(|_| !home.is_empty()).map_or(r.folder.clone(), |f| format!("~{f}"));
        let span = |t: Option<i64>| t.map_or("-".into(), long);
        let load = if r.began > 0 { format!("{:.0}", r.load) } else { "-".into() };
        out.push(format!("{}  waited {:>5}  ran {:>5}  {:<14}  load {load:>3}  {}  {} {folder} {}", auto::clock(r.asked), span(waited), span(ran), how.trim_end(), r.what, r.pane, r.commit).trim_end().to_string());
    }
    Ok(out.join("\n"))
}

/// `45s`, `4m`, `2h05`.
fn long(secs: i64) -> String {
    match secs {
        ..60 => format!("{}s", secs.max(0)),
        60..3600 => format!("{}m", secs / 60),
        _ => format!("{}h{:02}", secs / 3600, secs / 60 % 60),
    }
}
