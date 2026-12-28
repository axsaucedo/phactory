// `ph heavy COMMAND`: a build or a test suite that leaves the Mac usable for all the sessions that share it. It waits until the Mac
// has room, takes one of a few places, and then runs the command here, at a low priority. The daemon has no part in it.
//
// Room is both: enough of the processor idle now, and a load that is not too high. The load alone also counts services of macOS that
// wait, and held all back with half of the processor idle. Two idle seconds alone say nothing of what a suite does ten seconds
// later: that has let several suites and builds in within minutes, and the load went far too high.
//
// The places are files in ph's folder that are locked with flock, as lockf(1) does it. So a script that takes them by the same rule
// counts together with ph, if `heavy` there is a link to its folder.
use crate::{client, proc};
use std::fs::{DirEntry, File};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Above this load nothing begins.
const MOST: u64 = 120;
/// How many run at once on the whole Mac below a load; above the last one it is a single one.
const PLACES: [(u64, usize); 2] = [(40, 3), (80, 2)];
/// So much of the processor has to be idle, in percent.
const IDLE: u64 = 40;
/// What macOS calls critical of its memory (kern.memorystatus_vm_pressure_level).
const CRITICAL: u64 = 4;
/// As often as such a script looks: who looks more often would always be first.
const AGAIN: Duration = Duration::from_secs(8);

/// After so long a whole suite queues for the first place and then for the second, or small commands would always be before it.
const PATIENCE: Duration = Duration::from_secs(600);

/// So often one looks whether it is its turn, which costs nothing.
const TURN: Duration = Duration::from_secs(2);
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
    let dir = set("HEAVY_DIR").unwrap_or_else(|| format!("{}/heavy", client::dir()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot make {dir}: {e}"))?;
    // A whole suite starts hundreds of programs by itself. Those of ph are known by their name.
    let suite = set("HEAVY_SUITE").is_some() || cmd.iter().any(|w| ["test-all", "battery", "crash"].contains(&w.as_str()));
    let want = if suite { 2 } else { 1 };
    let mut said = false;
    let one = if suite { Some(lock(&dir, "suite.lock", "another whole suite runs or waits", &mut said)?) } else { None };
    // Who came first looks for a place, and the others wait for their turn. Not who waits for more than they do, a suite or one with
    // a limit of its own: all behind it would wait for that too.
    let ticket = if suite || most < MOST || slots < PLACES[0].1 { None } else { Some(Ticket::take(&dir)?) };
    let began = Instant::now();
    let patience = proc::patience().unwrap_or(PATIENCE);
    // Held until the command has ended. The command itself does not get them, or a server
    // that it leaves behind would keep the place.
    let _held = loop {
        if suite && began.elapsed() >= patience {
            break (one, queue(&dir, most)?);
        }
        let load = proc::load().unwrap_or(0.0) as u64;
        let (calm, few) = calm(&dir).unwrap_or((MOST, usize::MAX));
        let places = PLACES.iter().find(|p| load < p.0).map_or(1, |p| p.1).min(slots.max(want)).min(few);
        let turn = ticket.as_ref().is_none_or(Ticket::is_first);
        let why = match if turn { no_room(load, most.min(calm), suite) } else { Some("others came before it".into()) } {
            None => {
                if let Some(held) = free(&dir, places, want)? {
                    break (one, held);
                }
                format!("{} at this load {} taken", if places == 1 { "the one place".into() } else { format!("the {places} places") }, if places == 1 { "is" } else { "are" })
            }
            Some(why) => why,
        };
        if !said {
            eprintln!("ph heavy: waiting, {why}");
            said = true;
        }
        std::thread::sleep(if turn { AGAIN } else { TURN });
    };
    drop(ticket);
    let mut run = Command::new("/usr/bin/nice");
    run.args(["-n", "10", "/usr/sbin/taskpolicy", "-c", "utility"]).args(cmd).env_remove("HEAVY_SUITE").env_remove("HEAVY_LOAD").env_remove("HEAVY_SLOTS");
    for (name, two) in [("CARGO_BUILD_JOBS", "2"), ("MAKEFLAGS", "-j2")] {
        run.env(name, set(name).unwrap_or(two.into()));
    }
    let how = run.status().map_err(|e| format!("cannot run {}: {e}", cmd[0]))?;
    Ok(how.code().unwrap_or(128 + how.signal().unwrap_or(0)))
}

/// While the host user works at the Mac a file `calm` beside the places can hold more back: `50 1` is no start above a load of 50, and
/// one at a time. It is read at each look, so it counts at once, and so does that it is gone.
fn calm(dir: &str) -> Option<(u64, usize)> {
    let text = std::fs::read_to_string(format!("{dir}/calm")).ok()?;
    let mut n = text.split_whitespace();
    Some((n.next()?.parse().ok()?, n.next()?.parse().ok()?))
}

/// Why nothing may begin now, if so. A Mac that cannot tell holds nothing back.
fn no_room(load: u64, most: u64, suite: bool) -> Option<String> {
    let below = PLACES[1].0;
    if load > most {
        return Some(format!("the load is {load}, above {most}"));
    }
    if suite && load >= below {
        return Some(format!("the load is {load}, and a whole suite begins below {below}"));
    }
    // This one takes two seconds, so it comes after what is known at once.
    let idle = proc::idle().unwrap_or(100);
    if idle < IDLE {
        return Some(format!("{idle}% of the processor is idle, and it takes {IDLE}%"));
    }
    proc::pressure().filter(|p| *p >= CRITICAL).map(|_| "macOS calls its memory critical".into())
}

fn open(path: &str) -> Result<File, String> {
    File::options().create(true).append(true).open(path).map_err(|e| format!("cannot open {path}: {e}"))
}

/// A place in the queue: a file `next/SECONDS.PID` beside the places, touched at each look. The first by name has the turn. One that was
/// not touched for `STALE` is of somebody who is dead, and counts no more. Not a lock: macOS wakes those who wait at one in any order.
struct Ticket(PathBuf);

impl Ticket {
    fn take(dir: &str) -> Result<Ticket, String> {
        let next = format!("{dir}/next");
        std::fs::create_dir_all(&next).map_err(|e| format!("cannot make {next}: {e}"))?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        Ok(Ticket(format!("{next}/{now}.{}", std::process::id()).into()))
    }

    /// Whether nobody came before it who still waits. A folder that cannot be read holds nobody back.
    fn is_first(&self) -> bool {
        let _ = std::fs::write(&self.0, "");
        let Some(all) = self.0.parent().and_then(|d| std::fs::read_dir(d).ok()) else { return true };
        let age = |e: &DirEntry| e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).unwrap_or_default();
        let all: Vec<DirEntry> = all.flatten().collect();
        all.iter().filter(|e| age(e) > OLD).for_each(|e| _ = std::fs::remove_file(e.path()));
        !all.iter().any(|e| e.path() < self.0 && age(e) < STALE)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A lock that one has at a time, however long it takes to get it.
fn lock(dir: &str, name: &str, why: &str, said: &mut bool) -> Result<File, String> {
    let path = format!("{dir}/{name}");
    let f = open(&path)?;
    if f.try_lock().is_err() {
        eprintln!("ph heavy: waiting, {why}");
        *said = true;
        f.lock().map_err(|e| format!("cannot lock {path}: {e}"))?;
    }
    Ok(f)
}

/// So many of the places that nobody has, now ours, or none.
fn free(dir: &str, places: usize, want: usize) -> Result<Option<Vec<File>>, String> {
    let mut held = Vec::new();
    for n in 1..=places {
        let f = open(&format!("{dir}/slot.{n}"))?;
        if f.try_lock().is_ok() {
            held.push(f);
        }
        if held.len() == want {
            return Ok(Some(held));
        }
    }
    Ok(None)
}

/// The first two places, however long it takes to get them, and then a load at which a whole suite may begin: it falls while they are
/// held and nobody else begins. In this order, as the script takes them, or two could each wait for what the other has.
fn queue(dir: &str, most: u64) -> Result<Vec<File>, String> {
    let mut held = Vec::new();
    for n in 1..=2 {
        let path = format!("{dir}/slot.{n}");
        let f = open(&path)?;
        f.lock().map_err(|e| format!("cannot lock {path}: {e}"))?;
        held.push(f);
    }
    while proc::load().is_some_and(|l| l as u64 >= PLACES[1].0 || l as u64 > most) {
        std::thread::sleep(AGAIN);
    }
    Ok(held)
}
