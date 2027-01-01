// Whether a Copilot runs with the account that the host user means (`ph set copilot-account=`): Copilot has no option for it, but shows it
// at its foot. Not here, nor anywhere in ph: a login or a token.
// At its start it asks GitHub whose login it has. Where that fails it takes the account of `gh`, which can be one that may not use Copilot:
// so it was with 4 of 10 after a restart on 1 January 2027. So one that ph brought back with another account is started anew, once, and if
// that does not help the phantom hears it.
use super::pane::{Anew, Pane};
use super::{Core, PaneId};
use crate::screen::screen_text;
use crate::state::State;
use crate::waiting::{Item, READ};
use crate::pty;
use std::os::fd::AsRawFd;

/// Without a name: the row is kept in a file, and sessions can read it. Both names are on the host user's own screen.
const OTHER: &str = "it runs with another account than the one you set for Copilot: /user switch in it changes that";

/// So often it looks at a foot that it cannot read, once a second at most: the name can come a moment after the line to type in.
const LOOKS: u8 = 10;

/// The row right above the box that a Copilot is typed into.
fn foot(screen: &str) -> Option<&str> {
    let rows: Vec<&str> = screen.trim_end().lines().collect();
    let top = (1..rows.len()).rev().take(10).find(|i| rows[*i].starts_with('╻'))?;
    Some(rows[top - 1])
}

/// The account in that row, `NAME:FOLDER` and more, as 1.0.130-18 draws it. None if it is not just so, as in a narrow window, in another
/// version, or with the name or the folder switched off, where an address can stand in its place: a guess could be a false alarm.
fn account(foot: &str) -> Option<&str> {
    let (name, folder) = foot.trim_start().split_once(':')?;
    let login = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
    (login && folder.starts_with(['~', '/']) && !folder.starts_with("//")).then_some(name)
}

impl Core {
    /// Looks at the foot of a Copilot, whose process is `pid`, until it has read the account there once.
    pub(super) fn look_at_account(&mut self, id: PaneId, pid: i32) {
        let looks = |p: &&Pane| !self.account.is_empty() && p.foot != (pid, LOOKS) && p.own.0 != State::None;
        let Some(p) = self.panes.get(&id).filter(looks) else { return };
        let screen = screen_text(&p.term);
        let Some(foot) = foot(&screen) else { return };
        let other = account(foot).map(|name| !name.eq_ignore_ascii_case(&self.account));
        // Of no pane, or the end of its turn would take the place of these words. Its session leads there.
        let row = (other == Some(true)).then(|| Item { pane: String::new(), ..self.item(p, READ, "", OTHER.into()) });
        let looked = if other.is_some() { LOOKS } else if p.foot.0 == pid { p.foot.1 + 1 } else { 1 };
        let Some(p) = self.panes.get_mut(&id) else { return };
        p.foot = (pid, looked);
        if looked < LOOKS {
            return;
        }
        let again = std::mem::take(&mut p.again);
        let Some(row) = row else { return };
        // Not one that the host user has typed in since.
        if !again.is_empty() && p.anew == Anew::No && p.typed.is_none() {
            let front = pty::foreground(p.master.as_raw_fd()).filter(|group| *group != p.pid);
            (p.again, p.anew) = (again, Anew::Ends);
            return pty::kill_group(front.unwrap_or(0), libc::SIGTERM);
        }
        let (was, name) = (p.anew == Anew::Was, p.name.clone());
        self.comes(row);
        if let Some(lead) = self.lead().filter(|lead| was && *lead != id) {
            self.tell_from_ph(lead, format!("From ph: the Copilot in pane {name} came back from the restart with another account than the one that is set, twice, so it may not be able to work. /user switch in it changes that."));
        }
    }

    /// The one that was to end has ended, so its shell gets the command that brings it back once more.
    pub(super) fn back_anew(&mut self, id: PaneId) {
        let Some(p) = self.panes.get_mut(&id).filter(|p| p.anew == Anew::Ends && p.exit.is_empty()) else { return };
        if pty::foreground(p.master.as_raw_fd()) != Some(p.pid) {
            return;
        }
        (p.anew, p.resuming) = (Anew::Was, true);
        p.input.send(format!("{}\r", std::mem::take(&mut p.again)).into_bytes());
    }

    /// Whether its account may still have it start anew. Not for ever: a foot that ph cannot read says nothing.
    pub(super) fn account_open(&self, id: PaneId, early: bool) -> bool {
        self.panes.get(&id).is_some_and(|p| !self.account.is_empty() && (p.anew == Anew::Ends || early && !p.again.is_empty()))
    }
}
