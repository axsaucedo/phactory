// `ph heavy COMMAND`: a build or a test suite that leaves the Mac usable for all the sessions that share it. It waits until the Mac
// has room, takes one of a few places, and then runs the command here, at a low priority. The daemon has no part in it.
//
// How many run at once is one number, which the phantom or the host user sets by what `ph heavy --now` shows. Nothing here goes by the load or the
// idle processor: what runs has a low priority and gives way to all else, and fixed steps of both had runs wait while the Mac had room.
// Only critical memory holds all back, and the file `calm`.
//
// The places are files in ph's folder that are locked with flock, as lockf(1) does it. So a script that takes them by the same rule
// counts together with ph, if `heavy` there is a link to its folder.
use crate::{client, clock, proc, ran};
use serde_json::{Value, json};
use std::fs::{DirEntry, File};
use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// So many run at once until somebody says another number.
const FIRST: usize = 6;
/// The files that are looked through for places, and the highest number. Who judges time takes them all, so nothing is on beside it.
const ALL: usize = 32;
/// What macOS calls critical of its memory (kern.memorystatus_vm_pressure_level).
const CRITICAL: u64 = 4;
/// As often as such a script looks: who looks more often would always be first.
const AGAIN: u64 = 8000;

/// So often one looks whether it is its turn, which costs nothing.
const TURN: u64 = 2000;
/// Three times as long as it takes between two looks, on a busy Mac too.
const STALE: Duration = Duration::from_secs(30);
/// The ticket of somebody who is dead is taken away then.
const OLD: Duration = Duration::from_secs(3600);

/// Runs it and gives back how it ended, a signal as a shell says it.
pub fn heavy(cmd: &[String]) -> Result<i32, String> {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let dir = dir();
    std::fs::create_dir_all(format!("{dir}/next")).map_err(|e| format!("cannot make {dir}/next: {e}"))?;
    // One that a heavy command starts would wait for the places of its own parent.
    let inside = set("HEAVY_HELD").is_some_and(|d| d == dir);
    let ticket = Ticket::new(&dir);
    let mut line = ran::Run::asked(&dir, cmd, inside, &ticket.1);
    // It judges time, so nothing else may run beside it.
    let suite = set("HEAVY_SUITE").is_some();
    let want = if suite { ALL } else { 1 };
    // What was said of the file `calm`, if anything was said at all: once more when that changes.
    let mut said = None;
    let _alone = if inside && suite { Some(alone(&dir, &set("HEAVY_PLACE").unwrap_or_default())?) } else { None };
    // Held until the command has ended. The command itself does not get them, or a server
    // that it leaves behind would keep the place.
    let held = loop {
        if inside {
            break Vec::new();
        }
        let load = proc::load().unwrap_or(0.0) as u64;
        let (calm, few, idle, with, held) = calm(&dir).unwrap_or((u64::MAX, usize::MAX, 0, false, String::new()));
        // A calm of one at a time keeps a whole suite out, if it does not say otherwise, and one of none keeps all out.
        let barred = suite && (few == 0 || few == 1 && !with);
        // Everybody waits for those who came before. But who waits for more than those behind it would, a suite that calm keeps out, does
        // not hold them up meanwhile.
        let turn = ticket.is_first(!barred);
        let why = if turn { no_room(load, calm, idle) } else { Some("others came before it".into()) };
        let places = places(&dir).min(few);
        let timed = || taken(&format!("{dir}/alone"));
        let why = match why {
            None if timed()? => "a part that judges time has the Mac for itself".into(),
            None => match if barred { None } else { free(&dir, if suite { ALL } else { places }, want)? } {
                // Once more with the place in hand, since it takes its lock first and then looks at the places.
                Some(_) if timed()? => "a part that judges time has the Mac for itself".into(),
                Some(held) => break held,
                None if suite && !barred => "a whole suite begins once nothing else runs".into(),
                None if places == 1 => "the one place is taken".into(),
                None => format!("the {places} places are taken"),
            },
            Some(why) => why,
        };
        if said.as_ref() != Some(&held) {
            eprintln!("ph heavy: waiting, {why}{held}");
            said = Some(held);
        }
        std::thread::sleep(clock::paced(if turn { AGAIN } else { TURN }));
    };
    drop(ticket);
    let mut run = Command::new("/usr/bin/nice");
    // Inside another one it has the low priority already.
    if inside {
        run.args(["-n", "0"]);
        if suite {
            run.env("HEAVY_PLACE", list(1..=ALL));
        }
    } else {
        run.args(["-n", "10"]);
        #[cfg(target_os = "macos")]
        run.args(["/usr/sbin/taskpolicy", "-c", "utility"]);
        run.env("HEAVY_PLACE", list(held.iter().map(|p| p.0)));
    }
    run.args(cmd).env_remove("HEAVY_SUITE").env("HEAVY_HELD", &dir);
    for (name, two) in [("CARGO_BUILD_JOBS", "2"), ("MAKEFLAGS", "-j2")] {
        run.env(name, set(name).unwrap_or(two.into()));
    }
    line.begins(&dir);
    let how = run.status().map_err(|e| format!("cannot run {}: {e}", cmd[0]))?;
    let code = how.code().unwrap_or(128 + how.signal().unwrap_or(0));
    line.ends(&dir, code);
    Ok(code)
}

/// The places of a run, as what it starts is told them.
fn list(places: impl Iterator<Item = usize>) -> String {
    places.map(|n| n.to_string()).collect::<Vec<_>>().join(",")
}

/// Where the places are, and what was run. A test has its own.
pub fn dir() -> String {
    std::env::var("HEAVY_DIR").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| format!("{}/heavy", client::dir()))
}

/// While the host user works at the Mac, or somebody measures, a file `calm` beside the places can hold more back: `50 1` is no start above a
/// load of 50, and one at a time, but no whole suite. What may follow: first a number, how much of the processor has to be idle; then
/// `22:47Z`, when that is over, in UTC, and for whom it is. It is read at each look, so it counts at once, and so does that it is gone. The
/// last is what those who wait are told. With the word `+suite`, which the guard of the Mac writes, the one may also be a whole suite.
fn calm(dir: &str) -> Option<(u64, usize, u64, bool, String)> {
    let path = format!("{dir}/calm");
    let text = std::fs::read_to_string(&path).ok()?;
    let mut words = text.split_whitespace();
    let (most, few) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    let (mut idle, mut until, mut with, mut whom) = (0, String::new(), false, Vec::new());
    for (i, w) in words.enumerate() {
        if let Some(end) = clock(w) {
            let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let wrote = std::fs::metadata(&path).ok()?.modified().map_or(0, secs);
            // The next such time after it was written. One that is over 20 hours ahead was past already, and holds nobody for a day.
            let left = (end + 86400 - wrote % 86400) % 86400;
            if left > 72000 || secs(SystemTime::now()) >= wrote + left {
                return None;
            }
            until = format!(" until {w}");
        } else if w.contains(':') {
            // It holds on, as one without an end, and says so.
            until = format!(" with no end that can be read, {w},");
        } else if i == 0 && let Ok(n) = w.parse() {
            idle = n;
        } else if w == "+suite" {
            with = true;
        } else {
            whom.push(w);
        }
    }
    let whom = if whom.is_empty() { String::new() } else { format!(", for {}", whom.join(" ")) };
    Some((most, few, idle, with, format!(", held back{until} by the file calm{whom}")))
}

/// `22:47Z` as the second of its day.
fn clock(w: &str) -> Option<u64> {
    let (h, m) = w.strip_suffix('Z')?.split_once(':')?;
    let two = |n: &str, most: u64| n.parse::<u64>().ok().filter(|v| n.len() == 2 && *v < most);
    Some(two(h, 24)? * 3600 + two(m, 60)? * 60)
}

/// Why nothing may begin now, if so. A Mac that cannot tell holds nothing back.
fn no_room(load: u64, most: u64, least: u64) -> Option<String> {
    if load > most {
        return Some(format!("the load is {load}, above {most}"));
    }
    // This one takes two seconds, so it is asked only where it counts.
    if least > 0 && let Some(idle) = proc::idle().filter(|i| *i < least) {
        return Some(format!("{idle}% of the processor is idle, and it takes {least}%"));
    }
    proc::pressure().filter(|p| *p >= CRITICAL).map(|_| "macOS calls its memory critical".into())
}

/// How many may run at once. Read at each look, so a new number counts at once.
fn places(dir: &str) -> usize {
    std::fs::read_to_string(format!("{dir}/places")).ok().and_then(|n| n.trim().parse().ok()).map_or(FIRST, |n: usize| n.clamp(1, ALL))
}

/// `ph heavy --places N WHY`, in the daemon, which knows who asks. What runs goes on: with a lower number the next waits until enough have ended.
pub fn set_places(new: &str, why: &str) -> Result<String, String> {
    let (dir, old) = (dir(), places(&dir()));
    let new = new.parse().ok().filter(|n| (1..=ALL).contains(n)).ok_or_else(|| format!("how many run at once is a number from 1 to {ALL}, and not {new:?}"))?;
    if why.trim().is_empty() {
        return Err("say why: ph heavy --places N \"WHY\"".into());
    }
    let path = format!("{dir}/places");
    // Moved into place: who reads it while it is empty would take the first number.
    let whole = format!("{path}.new");
    std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&whole, new.to_string())).and_then(|_| std::fs::rename(&whole, &path)).map_err(|e| format!("cannot write {path}: {e}"))?;
    ran::places(&dir, old, new, &client::flat(why));
    Ok(format!("from {old} to {new} at once"))
}

/// `ph heavy --now`: what it takes to judge that number.
pub fn now(as_json: bool) -> String {
    let dir = dir();
    let (mut on, mut wait) = (ran::open_runs(&dir, "runs"), ran::open_runs(&dir, "waits"));
    on.sort_by_key(|r| r["began"].as_i64());
    wait.sort_by_key(|r| r["asked"].as_i64());
    let (n, load, idle, free) = (places(&dir), proc::load(), proc::idle(), proc::free());
    let level = proc::pressure().map(|p| match p {
        CRITICAL.. => "critical",
        2.. => "warns",
        _ => "well",
    });
    let timed = taken(&format!("{dir}/alone")).unwrap_or(false);
    if as_json {
        return json!({"places": n, "timed": timed, "load": load, "idle": idle, "free": free, "memory": level, "runs": on, "waits": wait}).to_string();
    }
    let says = |v: Option<u64>| v.map_or("?".into(), |v| format!("{v}%"));
    let mut out = vec![format!("{} run, {} wait, at most {n} at once. Load {}, {} of the processor idle, {} of the memory available{}", on.len(), wait.len(), load.map_or("?".into(), |l| format!("{l:.0}")), says(idle), says(free), level.filter(|l| *l != "well").map_or(String::new(), |l| if l == "critical" { ", macOS calls it critical".into() } else { ", macOS warns of it".into() }))];
    if timed {
        out.push("A part that judges time has the Mac for itself or waits for that, so nothing else begins".into());
    }
    for (word, since, all) in [("runs", "began", &on), ("waits", "asked", &wait)] {
        out.extend(all.iter().map(|r| format!("{word:<5} {:>5}  {}  {} {} {}", ran::long(clock::epoch() - r[since].as_i64().unwrap_or(0)), r["what"].as_str().unwrap_or(""), r["piece"].as_str().unwrap_or(""), r["pane"].as_str().unwrap_or(""), r["folder"].as_str().unwrap_or("")).trim_end().to_string()));
    }
    out.join("\n")
}

fn open(path: &str) -> Result<File, String> {
    File::options().create(true).append(true).open(path).map_err(|e| format!("cannot open {path}: {e}"))
}

/// A place in the queue: a file `next/SECONDS.PID` beside the places with the piece of work that it is for, written at each look. They go in the
/// order of `ph work`, and those of one piece by name, which is by time. One that was not written for `STALE` is of somebody who is dead, and
/// counts no more. Not a lock: macOS wakes those who wait at one in any order.
struct Ticket(PathBuf, String);

impl Ticket {
    fn new(dir: &str) -> Ticket {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Ticket(format!("{dir}/next/{now}.{}", std::process::id()).into(), piece().unwrap_or("-".into()))
    }

    /// Whether nobody came before it who still waits. The others see it if it is `shown`, and by its name since when it waits. A
    /// folder that cannot be read holds nobody back.
    fn is_first(&self, shown: bool) -> bool {
        // Over what is there and never emptied first: who looks right then would see no piece, and go past it.
        let write = || File::options().create(true).write(true).truncate(false).open(&self.0)?.write_all(self.1.as_bytes());
        let _ = if shown { write() } else { std::fs::remove_file(&self.0) };
        let Some(all) = self.0.parent().and_then(|d| std::fs::read_dir(d).ok()) else { return true };
        let age = |e: DirEntry| Some((e.path(), e.metadata().ok()?.modified().ok()?.elapsed().unwrap_or_default()));
        let all: Vec<(PathBuf, Duration)> = all.flatten().filter_map(age).collect();
        all.iter().filter(|t| t.1 > OLD).for_each(|t| _ = std::fs::remove_file(&t.0));
        // Read at each look, so a piece that is moved counts at once. Without a piece it comes after those that have one.
        let order = order();
        let rank = |piece: &str| order.iter().position(|id| id == piece).unwrap_or(usize::MAX);
        let ours = (rank(&self.1), &self.0);
        !all.iter().any(|t| t.1 < STALE && (rank(&std::fs::read_to_string(&t.0).unwrap_or_default()), &t.0) < ours)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn work() -> String {
    format!("{}/phantom/work", client::dir())
}

/// The pieces of work in their order. A line of the list is `12. a2b its title`, and for the number there may be a dash or nothing. Without
/// the list all go by time.
fn order() -> Vec<String> {
    let text = std::fs::read_to_string(format!("{}/priority.md", work())).unwrap_or_default();
    let id = |l: &str| l.split_whitespace().take(2).find(|w| w.len() == 3 && !w.ends_with('.') && w.chars().any(|c| c.is_ascii_digit())).map(String::from);
    text.lines().filter_map(id).collect()
}

/// The piece that this session is at, by the rule of `ph work runs`: the one that its `ph about` names, else the one that has it as its session, else
/// that of the session that started it. Of several the lowest counts, so that nobody gets ahead by not saying which.
fn piece() -> Option<String> {
    let (order, mut who) = (order(), client::my_pane());
    if order.is_empty() || who.is_empty() {
        return None;
    }
    let state: Value = client::ask(json!({"op": "state"})).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let panes = crate::panes(&state);
    // A piece is a file in the folder of its workstream.
    let folders: Vec<PathBuf> = std::fs::read_dir(work()).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    let session = |id: &String| {
        let text = folders.iter().find_map(|d| std::fs::read_to_string(d.join(format!("{id}.md"))).ok())?;
        text.lines().take_while(|l| !l.is_empty()).find_map(|l| Some(l.strip_prefix("session:")?.trim().to_string()))
    };
    let of: Vec<Option<String>> = order.iter().map(session).collect();
    // From one session to the one that started it, and no further than so many.
    for _ in 0..10 {
        let pane = panes.iter().find(|p| p["pane"] == who.as_str());
        let about = pane.and_then(|p| p["about"].as_str()).unwrap_or("");
        let named = order.iter().rposition(|id| about.split(|c: char| !c.is_alphanumeric()).any(|w| w == id));
        if let Some(n) = named.or_else(|| of.iter().rposition(|s| s.as_ref() == Some(&who))) {
            return Some(order[n].clone());
        }
        who = pane?["parent"].as_str().filter(|p| !p.is_empty())?.to_string();
    }
    None
}

/// So many of the places that nobody has, now ours, or none. What runs counts in all there are, since the number may have been higher.
fn free(dir: &str, places: usize, want: usize) -> Result<Option<Vec<(usize, File)>>, String> {
    let (mut held, mut others) = (Vec::new(), 0);
    for n in 1..=ALL {
        let path = format!("{dir}/slot.{n}");
        if held.len() == want {
            others += taken(&path)? as usize;
        } else if let Some(f) = lock(&path)? {
            held.push((n, f));
        } else {
            others += 1;
        }
    }
    Ok((held.len() == want && others + want <= places).then_some(held))
}

/// This file, locked by us, if nobody has it.
fn lock(path: &str) -> Result<Option<File>, String> {
    let f = open(path)?;
    Ok(f.try_lock().is_ok().then_some(f))
}

/// One that is not there yet stays so.
fn taken(path: &str) -> Result<bool, String> {
    Ok(std::path::Path::new(path).exists() && lock(path)?.is_none())
}

/// A part of a run that judges time: until the locks that it gives back are let go, nothing else begins. The run keeps its own places meanwhile,
/// `ours`. Two such runs would wait for each other's for ever, so one that waits here says so of its places with `waits.N`, and the other goes
/// past them. Critical memory and `calm` do not hold it, since its run is on already.
fn alone(dir: &str, ours: &str) -> Result<Vec<File>, String> {
    let ours: Vec<usize> = ours.split(',').filter_map(|n| n.parse().ok()).collect();
    // All are its own inside another such part, and inside a whole suite. A ph from before names none, and then nobody can say which to leave out.
    if ours.is_empty() || ours.len() == ALL {
        return Ok(Vec::new());
    }
    let (mut waits, mut missing) = (Vec::new(), ours.clone());
    let (mut all, mut first, mut said) = (Vec::new(), None, false);
    let mut left: Vec<usize> = (1..=ALL).filter(|n| !ours.contains(n)).collect();
    loop {
        // At each look: somebody may just have looked at it, or another part of this run has it.
        let mut still = Vec::new();
        for n in missing {
            match lock(&format!("{dir}/waits.{n}"))? {
                Some(f) => waits.push(f),
                None => still.push(n),
            }
        }
        missing = still;
        if first.is_none() {
            first = lock(&format!("{dir}/alone"))?;
        }
        if first.is_some() {
            let mut still = Vec::new();
            for n in left {
                match lock(&format!("{dir}/slot.{n}"))? {
                    Some(f) => all.push(f),
                    None => still.push(n),
                }
            }
            left = still;
            let mut on = 0;
            for n in &left {
                on += !taken(&format!("{dir}/waits.{n}"))? as usize;
            }
            if on == 0 {
                break;
            }
            if !said {
                eprintln!("ph heavy: waiting, this part judges time and {on} {} still run{}", if on == 1 { "other" } else { "others" }, if on == 1 { "s" } else { "" });
            }
        } else if !said {
            eprintln!("ph heavy: waiting, another part that judges time has the Mac for itself");
        }
        said = true;
        std::thread::sleep(clock::paced(TURN));
    }
    all.extend(first);
    Ok(all)
}
