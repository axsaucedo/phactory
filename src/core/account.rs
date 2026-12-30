// Whether a Copilot runs with the account that the host user means (`ph set copilot-account=`): Copilot has no option for it, but shows it
// at its foot. Not here, nor anywhere in ph: a login or a token.
use super::pane::Pane;
use super::{Core, PaneId};
use crate::screen::screen_text;
use crate::state::State;
use crate::waiting::{Item, READ};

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
        self.panes.entry(id).and_modify(|p| p.foot = (pid, looked));
        if let Some(row) = row {
            self.comes(row);
        }
    }
}
