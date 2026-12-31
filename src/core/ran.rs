//! The commands of a shell that marks them (OSC 133): when one ran, how it ended and which part of the terminal is its output.

use crate::clock::Instant;
use crate::vt::Tracked;
use std::time::Duration;

/// How many commands of a pane are kept: the library follows 3 places for each.
const KEPT: usize = 100;

pub(super) struct Command {
    began: Instant,
    /// Where it was typed, if the shell says it.
    typed: Option<Tracked>,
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
    /// Where the prompt that stands now ends.
    typed: Option<Tracked>,
    /// The last ones, the newest at the end.
    pub(super) all: Vec<Command>,
}

impl Command {
    /// The row it was typed in: the prompt's, or that above its output.
    pub(super) fn row(&self) -> Option<u32> {
        let from = self.from.as_ref()?.at()?.y;
        Some(self.typed.as_ref().and_then(Tracked::at).map(|c| c.y).filter(|y| *y < from).unwrap_or(from.saturating_sub(1)))
    }

    /// Its exit code, if it failed.
    pub(super) fn failed(&self) -> Option<i32> {
        self.end.as_ref()?.code.filter(|c| *c != 0)
    }

    /// `✗ 2 · 3m 12s`, or only the time if it went well, and nothing while it runs.
    pub(super) fn says(&self, ascii: bool) -> String {
        let Some(e) = &self.end else { return String::new() };
        let code = self.failed().map_or(String::new(), |c| format!("{} {c} · ", if ascii { "x" } else { "✗" }));
        code + &crate::clock::took(e.took.as_secs())
    }
}

impl Marks {
    pub(super) fn last(&self) -> Option<&Command> {
        self.all.last()
    }

    pub(super) fn prompt(&mut self, typed: Option<Tracked>) {
        self.came = true;
        self.typed = typed;
    }

    /// Enter goes to a program that runs, or else begins a command.
    pub(super) fn entered(&mut self) {
        self.due = self.last().is_none_or(|c| c.end.is_some());
    }

    pub(super) fn began(&mut self, from: Option<Tracked>) {
        (self.came, self.due) = (true, false);
        if self.all.len() == KEPT {
            self.all.remove(0);
        }
        self.all.push(Command { began: Instant::now(), typed: self.typed.take(), from, end: None });
    }

    /// A shell can say the end again at its next prompt, or before its first command.
    pub(super) fn ended(&mut self, code: Option<i32>, at: Option<Tracked>) {
        self.came = true;
        if let Some(c) = self.all.last_mut().filter(|c| c.end.is_none()) {
            c.end = Some(End { code, took: c.began.elapsed(), at });
        }
    }

    /// How the last one failed, until the next begins.
    pub(super) fn bad(&self, ascii: bool) -> Option<String> {
        self.last().filter(|c| c.failed().is_some()).map(|c| c.says(ascii))
    }

    /// How the last command ended, if none runs or is about to.
    pub(super) fn over(&self) -> Option<&End> {
        self.last().filter(|_| !self.due)?.end.as_ref()
    }
}
