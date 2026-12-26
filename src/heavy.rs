// `ph heavy COMMAND`: a build, a test suite or a bench that leaves the Mac usable for all
// the sessions that share it. It waits for a load that is not too high and for one of a few
// slots, and then runs the command here, at a low priority. The daemon has no part in it.
//
// The slots are files that are locked, the same ones and in the same way (flock) as those
// of the script `heavy` that came before, so that both count together.
use crate::proc;
use std::fs::File;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;
use std::time::Duration;

const SLOTS: u64 = 6;
const LOAD: u64 = 40;
/// As often as the script looks: who looks more often would always be first.
const AGAIN: Duration = Duration::from_secs(10);
/// Where the script has its slots, in his home.
const SCRIPT: &str = "Programming/agentic/research-wiki/tmp/heavy-locks";

/// Runs it and gives back how it ended, a signal as a shell says it.
pub fn heavy(cmd: &[String]) -> Result<i32, String> {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let number = |name: &str, usual: u64| set(name).map_or(Ok(usual), |v| v.parse().map_err(|_| format!("{name} is {v:?} and not a number")));
    let (slots, limit) = (number("HEAVY_SLOTS", SLOTS)?.max(1), number("HEAVY_LOAD", LOAD)?);
    let home = std::env::var("HOME").unwrap_or_default();
    let script = Some(format!("{home}/{SCRIPT}")).filter(|d| std::path::Path::new(d).is_dir());
    let dir = set("HEAVY_DIR").or(script).unwrap_or_else(|| format!("{home}/.ph/heavy"));
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot make {dir}: {e}"))?;
    let mut said = false;
    // Held until the command has ended. The command itself does not get it, or a server
    // that it leaves behind would keep the slot.
    let _slot = loop {
        let load = proc::load().unwrap_or(0.0) as u64;
        let slot = if load <= limit { free(&dir, slots)? } else { None };
        if let Some(slot) = slot {
            break slot;
        }
        if !said {
            let why = if load > limit { format!("the load is {load}, above {limit}") } else { format!("all {slots} slots are taken") };
            eprintln!("ph heavy: waiting, {why}");
            said = true;
        }
        std::thread::sleep(AGAIN);
    };
    let mut run = Command::new("/usr/bin/nice");
    run.args(["-n", "10", "/usr/sbin/taskpolicy", "-c", "utility"]).args(cmd);
    for (name, two) in [("CARGO_BUILD_JOBS", "2"), ("MAKEFLAGS", "-j2")] {
        run.env(name, set(name).unwrap_or(two.into()));
    }
    let how = run.status().map_err(|e| format!("cannot run {}: {e}", cmd[0]))?;
    Ok(how.code().unwrap_or(128 + how.signal().unwrap_or(0)))
}

/// The first slot that nobody has, now ours.
fn free(dir: &str, slots: u64) -> Result<Option<File>, String> {
    for n in 1..=slots {
        let path = format!("{dir}/slot.{n}");
        let f = File::options().create(true).append(true).open(&path).map_err(|e| format!("cannot open {path}: {e}"))?;
        if f.try_lock().is_ok() {
            return Ok(Some(f));
        }
    }
    Ok(None)
}
