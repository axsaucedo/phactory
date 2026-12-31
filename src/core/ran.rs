//! The commands of a shell that marks them (OSC 133): when one ran, how it ended and which part of the terminal is its output.

use crate::clock::Instant;
use crate::vt::Tracked;
use std::time::Duration;

/// The last command that began.
pub(super) struct Command {
    began: Instant,
    /// Where its output begins, and where it ended. None: the library could not follow it.
    pub(super) from: Option<Tracked>,
    pub(super) end: Option<End>,
}

pub(super) struct End {
    /// Not every shell says it.
    pub(super) code: Option<i32>,
    pub(super) took: Duration,
    pub(super) at: Option<Tracked>,
}

#[derive(Default)]
pub(super) struct Marks {
    /// The shell has sent one, so it says when a command is over.
    pub(super) came: bool,
    /// Enter was pressed at its prompt, and the command has not begun: the end of the one before is not what is waited for.
    due: bool,
    pub(super) last: Option<Command>,
}

impl Marks {
    /// Enter goes to a program that runs, or else begins a command.
    pub(super) fn entered(&mut self) {
        self.due = self.last.as_ref().is_none_or(|c| c.end.is_some());
    }

    pub(super) fn began(&mut self, from: Option<Tracked>) {
        (self.came, self.due) = (true, false);
        self.last = Some(Command { began: Instant::now(), from, end: None });
    }

    /// A shell can say the end again at its next prompt, or before its first command.
    pub(super) fn ended(&mut self, code: Option<i32>, at: Option<Tracked>) {
        self.came = true;
        if let Some(c) = self.last.as_mut().filter(|c| c.end.is_none()) {
            c.end = Some(End { code, took: c.began.elapsed(), at });
        }
    }

    /// How the last command ended, if none runs or is about to.
    pub(super) fn over(&self) -> Option<&End> {
        self.last.as_ref().filter(|_| !self.due)?.end.as_ref()
    }
}
