// The Mac under all the panes: keeping it awake (`ph awake`). Not here: what powers it
// (render.rs).
use super::Core;
use super::pane::Pane;
use crate::clock::Instant;
use crate::{proc, pty};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

/// How often macOS is told that somebody is there. Without that the screen saver comes and
/// locks the screen, whatever else is held; its shortest wait is a minute.
const THERE: Duration = Duration::from_secs(60);

/// A process of ours, by its pid and start time.
pub(super) type Held = (i32, u64);

#[derive(Default)]
pub(super) struct Awake {
    /// `on`, `working` (only while an agent works), or empty for off.
    pub(super) mode: String,
    held: Option<Held>,
    /// When to say again that somebody is there.
    due: Option<Instant>,
}

impl Core {
    pub(super) fn awake_due(&self) -> Option<Instant> {
        self.awake.due
    }

    pub(super) fn is_awake(&self) -> bool {
        self.awake.held.is_some()
    }

    /// Hold the Mac awake or let it go, as he has set it.
    pub(super) fn keep_awake(&mut self) {
        // What an agent has left running is its work too, and would not wake a Mac that sleeps.
        let works = |p: &Pane| p.state == "working" || p.behind > 0;
        let want = self.shutting.is_none() && (self.awake.mode == "on" || self.awake.mode == "working" && self.panes.values().any(works));
        let was = self.is_awake();
        if !want {
            self.awake.due = None;
            self.awake.held.take().into_iter().for_each(let_go);
        } else if self.awake.due.is_none_or(|t| Instant::now() >= t) {
            // Somebody may have ended it.
            if self.awake.held.is_none_or(|(pid, start)| proc::start_time(pid) != Some(start)) {
                self.awake.held = caffeinate(&["-dimsu", "-w", &std::process::id().to_string()]);
            }
            caffeinate(&["-u", "-t", "10"]);
            self.awake.due = Some(Instant::now() + THERE);
        }
        self.dirty |= was != self.is_awake();
    }

    /// `ph awake`: with a word it is set, and kept with the other settings.
    pub(super) fn change_awake(&mut self, word: &str) -> Result<&'static str, String> {
        match word {
            "" => {}
            "off" => self.awake.mode.clear(),
            "on" | "working" => self.awake.mode = word.into(),
            _ => return Err(format!("{word:?} is not on, off or working")),
        }
        self.keep_awake();
        Ok(match (self.awake.mode.as_str(), self.is_awake()) {
            ("", _) => "off",
            (_, false) if self.awake.due.is_some() => "caffeinate does not start, so the Mac may sleep: see daemon.log in ph's folder",
            ("on", _) => "on",
            (_, true) => "working: an agent works, so the Mac stays awake",
            _ => "working: no agent works, so the Mac may sleep",
        })
    }
}

/// Start `caffeinate`, or for the tests the program that PH_CAFFEINATE names. With `-w PID`
/// it ends with that process, also when ph dies.
pub(super) fn caffeinate(args: &[&str]) -> Option<Held> {
    let none = Stdio::null;
    let program = std::env::var_os("PH_CAFFEINATE").unwrap_or("/usr/bin/caffeinate".into());
    let c = Command::new(program).args(args).process_group(0).stdin(none()).stdout(none()).stderr(none()).spawn();
    let pid = c.inspect_err(|e| eprintln!("ph: cannot keep the Mac awake: {e}")).ok()?.id() as i32;
    Some((pid, proc::start_time(pid)?))
}

/// With SIGKILL: it has inherited the daemon's mask, in which SIGTERM is blocked. macOS
/// forgets what a process held once that is gone.
pub(super) fn let_go((pid, start): Held) {
    if proc::start_time(pid) == Some(start) {
        pty::kill_group(pid, libc::SIGKILL);
    }
}
