// Which account a Copilot runs with. It has no option for it, but shows it at its foot. Not here, nor anywhere in ph: a login or a token.
// 1. The host user can say which one it has to be (`ph set copilot-account=`), and another one is a row.
// 2. At its start Copilot asks GitHub whose login it has. Where that fails it takes the account of `gh`, which can be one that may not use
// Copilot: so it was with 4 of 10 after a restart on 1 January 2027. So ph keeps the name that stood at the foot before, in the file of the
// panes, and starts one that it brought back with another one anew, once. If that does not help the phantom hears it.
use super::pane::{Anew, Pane};
use super::{Core, PaneId};
use crate::clock::Instant;
use crate::pty;
use crate::screen::screen_text;
use crate::state::State;
use crate::waiting::{Item, READ};
use std::os::fd::AsRawFd;
use std::time::Duration;

/// Without a name: the row is kept in a file, and sessions can read it. Both names are on the host user's own screen.
const OTHER: &str = "it runs with another account than the one you set for Copilot: /user switch in it changes that";

const CHANGED: &str = "it came back with another account than before: /user switch in it changes that";

/// So long after its start one can be started anew. Until then it gets no word to go on, and the word comes before it counts as one that asks
/// something (BACK in cut.rs).
const OPEN: Duration = Duration::from_secs(25);

/// So long it has to end: 1 second on a Mac at rest. A word to go on waits for it.
const LEAVES: Duration = Duration::from_secs(20);

/// So often it looks whether it has ended.
const LOOK: Duration = Duration::from_millis(500);

/// So long after the signal its end is still taken for an answer to it, and not for the wish of whoever closed it.
const STILL: Duration = Duration::from_secs(120);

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
    /// Looks at the foot of a Copilot, whose process is `pid`: whether its account is the one from before a restart, and, until it has been read
    /// there once, whether it is the one that the host user has set.
    pub(super) fn look_at_account(&mut self, id: PaneId, pid: i32) {
        let Some(p) = self.panes.get(&id).filter(|p| p.own.0 != State::None) else { return };
        let screen = screen_text(&p.term);
        let Some(foot) = foot(&screen) else { return };
        if let Some(name) = account(foot) {
            self.same_account(id, pid, name);
        }
        let Some(p) = self.panes.get(&id).filter(|p| !self.account.is_empty() && p.foot != (pid, LOOKS)) else { return };
        let other = account(foot).map(|name| !name.eq_ignore_ascii_case(&self.account));
        // Of no pane, or the end of its turn would take the place of these words. Its session leads there.
        let row = (other == Some(true)).then(|| Item { pane: String::new(), ..self.item(p, READ, "", OTHER.into()) });
        let looked = if other.is_some() { LOOKS } else if p.foot.0 == pid { p.foot.1 + 1 } else { 1 };
        let Some(p) = self.panes.get_mut(&id) else { return };
        p.foot = (pid, looked);
        if let Some(row) = row {
            self.comes(row);
        }
    }

    /// Of a Copilot that came back: whether it shows the account that it had before. `name` is the one it shows now, and is kept for the next
    /// restart, unless it came by itself.
    fn same_account(&mut self, id: PaneId, pid: i32, name: &str) {
        let Some(p) = self.panes.get_mut(&id) else { return };
        let same = p.login.eq_ignore_ascii_case(name);
        let how = match std::mem::replace(&mut p.anew, Anew::No) {
            ends @ (Anew::Ends(..) | Anew::Stays(..)) => return p.anew = ends,
            _ if same => return p.wrong.clear(),
            Anew::No if p.wrong == name => return,
            // One that the host user has typed in since can be another one by their own wish.
            Anew::No => return p.login = name.into(),
            _ if p.typed.is_some() => return p.login = name.into(),
            Anew::May(again, since) if since.elapsed() < OPEN && matches!(p.own.0, State::Idle | State::Done) => {
                // The group of the one whose foot this is, and never the shell.
                // SAFETY: getpgid only asks, and says -1 of a process that is gone.
                let group = unsafe { libc::getpgid(pid) };
                if group != p.pid && pty::foreground(p.master.as_raw_fd()) == Some(group) {
                    p.wrong = name.into(); // or it would be the one from before, if this one stays
                    (p.anew, p.learn_due) = (Anew::Ends(again, Instant::now()), Some(Instant::now() + LOOK));
                    return pty::kill_group(group, libc::SIGTERM);
                }
                "ph could not start it anew"
            }
            Anew::May(..) => "ph saw it too late to start it anew",
            Anew::Was => "starting it anew did not help",
        };
        p.wrong = name.into();
        self.another_account(id, how);
    }

    /// A row, and a line for the phantom. Without the names.
    fn another_account(&mut self, id: PaneId, how: &str) {
        let Some(p) = self.panes.get(&id) else { return };
        let (name, row) = (p.name.clone(), Item { pane: String::new(), ..self.item(p, READ, "", CHANGED.into()) });
        self.comes(row);
        if let Some(lead) = self.lead().filter(|lead| *lead != id) {
            self.tell_from_ph(lead, format!("From ph: the Copilot in pane {name} came back from the restart with another account than before, and {how}, so it may not be able to work. /user switch in it changes that."));
        }
    }

    /// The one that was to end has ended, so its shell gets the command that brings it back once more. One that stays is left as it is.
    pub(super) fn back_anew(&mut self, id: PaneId) {
        let Some(p) = self.panes.get_mut(&id).filter(|p| p.exit.is_empty()) else { return };
        let (Anew::Ends(again, since) | Anew::Stays(again, since)) = &p.anew else { return };
        let (since, stays) = (*since, matches!(p.anew, Anew::Stays(..)));
        if stays && (since.elapsed() >= STILL || p.typed.is_some()) {
            return p.anew = Anew::No;
        }
        if pty::foreground(p.master.as_raw_fd()) == Some(p.pid) {
            p.input.send(format!("{again}\r").into_bytes());
            (p.anew, p.resuming) = (Anew::Was, true);
        } else if !stays && since.elapsed() >= LEAVES {
            (p.anew, p.learn_due) = (Anew::Stays(again.clone(), since), Some(Instant::now() + LOOK));
            self.another_account(id, "it did not end when ph wanted to start it anew");
        } else {
            p.learn_due = Some(Instant::now() + LOOK);
        }
    }

    /// Whether it may still be started anew for its account. Not for ever: a foot that ph cannot read says nothing.
    pub(super) fn account_open(&self, id: PaneId) -> bool {
        self.panes.get(&id).is_some_and(|p| match &p.anew {
            Anew::May(_, since) => since.elapsed() < OPEN,
            anew => matches!(anew, Anew::Ends(..)),
        })
    }
}
