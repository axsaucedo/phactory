// `ph heavy COMMAND`: a build or a test suite that leaves the Mac usable for all the sessions that share it. It waits until the Mac
// has room, takes one of a few places, and then runs the command here, at a low priority. The daemon has no part in it.
//
// Room is both: enough of the processor idle now, and a load that is not too high. The load alone also counts services of macOS that
// wait, and held all back with half of the processor idle. Two idle seconds alone say nothing of what a suite does ten seconds
// later: that has let several suites and builds in within minutes, and the load went far too high.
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

/// Above this load nothing begins.
const MOST: u64 = 120;
/// How many run at once on the whole Mac below a load; above the last one it is a single one.
const PLACES: [(u64, usize); 2] = [(40, 6), (80, 3)];
/// So much of the processor has to be idle, in percent. What runs here at a low priority counts as busy, though it gives way to all else.
const IDLE: u64 = 20;
/// Both after `ph set heavy=3`, for a Mac that feels slow with six.
const FEWER: [(u64, usize); 2] = [(40, 3), (80, 2)];
const FEWER_IDLE: u64 = 40;
/// All the places there are. Who judges time takes them all, so nothing is on beside it.
const ALL: usize = PLACES[0].1;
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
    // From outside the rule can only be made stricter: many calls carry a number of before.
    let number = |name: &str, usual: u64| set(name).map_or(Ok(usual), |v| v.parse().map(|n: u64| n.min(usual)).map_err(|_| format!("{name} is {v:?} and not a number")));
    let (most, slots) = (number("HEAVY_LOAD", MOST)?, number("HEAVY_SLOTS", u64::MAX)? as usize);
    let dir = dir();
    std::fs::create_dir_all(format!("{dir}/next")).map_err(|e| format!("cannot make {dir}/next: {e}"))?;
    let mut line = ran::Run::asked(&dir, cmd);
    // It judges time, so nothing else may run beside it.
    let suite = set("HEAVY_SUITE").is_some();
    // It begins below a load at which there are two places, and then takes all.
    let (least, want) = if suite { (2, ALL) } else { (1, 1) };
    // What was said of the file `calm`, if anything was said at all: once more when that changes.
    let mut said = None;
    let ticket = Ticket::new(&dir);
    // One that a heavy command starts would wait for the places of its own parent.
    let inside = set("HEAVY_HELD").is_some_and(|d| d == dir);
    let _alone = if inside && suite { Some(alone(&dir, &set("HEAVY_PLACE").unwrap_or_default())?) } else { None };
    // Held until the command has ended. The command itself does not get them, or a server
    // that it leaves behind would keep the place.
    let held = loop {
        if inside {
            break Vec::new();
        }
        let load = proc::load().unwrap_or(0.0) as u64;
        let (table, idle) = if fewer(&dir) { (FEWER, FEWER_IDLE) } else { (PLACES, IDLE) };
        let (calm, few, idle, with, held) = calm(&dir, idle).unwrap_or((MOST, usize::MAX, idle, false, String::new()));
        // The one that may go can be a whole suite, if calm says so. It takes all the places all the same, so it goes alone.
        let few = if with && few == 1 { least } else { few };
        let places = table.iter().find(|p| load < p.0).map_or(1, |p| p.1).min(slots.max(least)).min(few);
        // Everybody waits for those who came before. But who waits for more than those behind it would, a suite for a lower load or for
        // two places where there is one, and one with a limit of its own, does not hold them up meanwhile.
        let turn = ticket.is_first(places >= least && most == MOST && slots >= ALL);
        let why = if turn { no_room(load, most.min(calm), idle, suite) } else { Some("others came before it".into()) };
        let why = match why {
            None => match free(&dir, if suite && places >= least { ALL } else { places }, want)? {
                // Looked at with the place in hand, since it takes its lock first and then looks at the places.
                Some(_) if taken(&format!("{dir}/alone"))? => "a part that judges time has the Mac for itself".into(),
                Some(held) => break held,
                None => format!("{} at this load {} taken", if places == 1 { "the one place".into() } else { format!("the {places} places") }, if places == 1 { "is" } else { "are" }),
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
    } else {
        run.args(["-n", "10"]);
        #[cfg(target_os = "macos")]
        run.args(["/usr/sbin/taskpolicy", "-c", "utility"]);
        run.env("HEAVY_PLACE", held.iter().map(|p| p.0.to_string()).collect::<Vec<_>>().join(","));
    }
    run.args(cmd).env_remove("HEAVY_SUITE").env_remove("HEAVY_LOAD").env_remove("HEAVY_SLOTS").env("HEAVY_HELD", &dir);
    for (name, two) in [("CARGO_BUILD_JOBS", "2"), ("MAKEFLAGS", "-j2")] {
        run.env(name, set(name).unwrap_or(two.into()));
    }
    line.begins(&dir);
    let how = run.status().map_err(|e| format!("cannot run {}: {e}", cmd[0]))?;
    let code = how.code().unwrap_or(128 + how.signal().unwrap_or(0));
    line.ends(&dir, code);
    Ok(code)
}

/// Where the places are, and what was run. A test has its own.
pub fn dir() -> String {
    std::env::var("HEAVY_DIR").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| format!("{}/heavy", client::dir()))
}

/// While the host user works at the Mac, or somebody measures, a file `calm` beside the places can hold more back: `50 1` is no start above a
/// load of 50, and one at a time, but no whole suite. What may follow: first a number, how much of the processor has to be idle; then
/// `22:47Z`, when that is over, in UTC, and for whom it is. It is read at each look, so it counts at once, and so does that it is gone. The
/// last is what those who wait are told. With the word `+suite`, which the guard of the Mac writes, the one may also be a whole suite.
fn calm(dir: &str, usual: u64) -> Option<(u64, usize, u64, bool, String)> {
    let path = format!("{dir}/calm");
    let text = std::fs::read_to_string(&path).ok()?;
    let mut words = text.split_whitespace();
    let (most, few) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    let (mut idle, mut until, mut with, mut whom) = (usual, String::new(), false, Vec::new());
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
fn no_room(load: u64, most: u64, least: u64, suite: bool) -> Option<String> {
    let below = PLACES[1].0;
    if load > most {
        return Some(format!("the load is {load}, above {most}"));
    }
    if suite && load >= below {
        return Some(format!("the load is {load}, and a whole suite begins below {below}"));
    }
    // This one takes two seconds, so it comes after what is known at once.
    let idle = proc::idle().unwrap_or(100);
    if idle < least {
        return Some(format!("{idle}% of the processor is idle, and it takes {least}%"));
    }
    proc::pressure().filter(|p| *p >= CRITICAL).map(|_| "macOS calls its memory critical".into())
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

/// So many of the places that nobody has, now ours, or none. Each is taken of all there are, since the load may have let more begin before.
fn free(dir: &str, places: usize, want: usize) -> Result<Option<Vec<(usize, File)>>, String> {
    let (mut held, mut others) = (Vec::new(), 0);
    for n in 1..=ALL {
        match lock(&format!("{dir}/slot.{n}"))? {
            Some(f) if held.len() < want => held.push((n, f)),
            Some(_) => {}
            None => others += 1,
        }
    }
    Ok((held.len() == want && others + want <= places).then_some(held))
}

/// This file, locked by us, if nobody has it.
fn lock(path: &str) -> Result<Option<File>, String> {
    let f = open(path)?;
    Ok(f.try_lock().is_ok().then_some(f))
}

fn taken(path: &str) -> Result<bool, String> {
    Ok(lock(path)?.is_none())
}

/// A part of a run that judges time: until the locks that it gives back are let go, nothing else runs. The run keeps its own places meanwhile,
/// `ours`. Two such runs would wait for each other's for ever, so one that waits here says so of its places with `waits.N`, and then does nothing.
fn alone(dir: &str, ours: &str) -> Result<Vec<File>, String> {
    let ours: Vec<usize> = ours.split(',').filter_map(|n| n.parse().ok()).collect();
    let mut waits = Vec::new();
    for n in &ours {
        waits.extend(lock(&format!("{dir}/waits.{n}"))?);
    }
    let (mut all, mut first, mut said) = (Vec::new(), None, false);
    let mut left: Vec<usize> = (1..=ALL).filter(|n| !ours.contains(n)).collect();
    loop {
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

/// Whether `ph set heavy=3` holds. It is a file, since `ph heavy` runs without the daemon, and whoever waits sees it at the next look.
fn fewer(dir: &str) -> bool {
    std::path::Path::new(&format!("{dir}/fewer")).exists()
}

/// The choices of `ph set heavy`, and which one holds.
pub const CHOICES: [&str; 2] = ["6", "3"];
pub fn now() -> &'static str {
    CHOICES[fewer(&dir()) as usize]
}

pub fn change(value: &str) -> Result<(), String> {
    let (dir, path) = (dir(), format!("{}/fewer", dir()));
    let done = match value {
        "3" => std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&path, "")),
        "6" => std::fs::remove_file(&path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
        _ => return Err(format!("heavy is one of {}", CHOICES.join(", "))),
    };
    done.map_err(|e| format!("cannot change {path}: {e}"))
}
