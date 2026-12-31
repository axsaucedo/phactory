//! The commands of a shell that marks them (OSC 133): when one ran, how it ended and which part of the terminal is its output.

use crate::clock::Instant;
use crate::vt::Tracked;
use std::collections::VecDeque;
use std::time::Duration;

/// How many commands of a pane are kept: the library follows 3 places for each.
const KEPT: usize = 100;
/// How much of the output so far is kept: the longest beginning, and an end with its code.
const TAIL: usize = 24;

pub(super) struct Command {
    began: Instant,
    /// Where it was typed, if the shell says it.
    typed: Option<Tracked>,
    /// Where its output begins, and where it ended. None: the library could not follow it.
    pub(super) from: Option<Tracked>,
    pub(super) end: Option<End>,
    /// Somebody's Enter had begun nothing until then.
    due: bool,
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
    /// The prompt came back after an Enter that began no command: nothing was on the line, or what the shell can't read. The code that it
    /// says then can be that of the command before.
    pub(super) nothing: bool,
    /// The end of the output so far, to see what stands before a mark that comes next.
    tail: Vec<u8>,
    /// For each end in the output that is being read: its beginning stands right before it.
    pairs: VecDeque<bool>,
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

    /// Output of a zsh is about to be read. powerlevel10k sends a beginning and an end at once when its prompt comes back and nothing ran, as
    /// after an Enter on an empty line. After a command zsh itself writes the end of its line in between, also if the command wrote nothing.
    /// Other shells don't, so there each pair is a command.
    pub(super) fn reads(&mut self, b: &[u8]) {
        const END: &[u8] = b"\x1b]133;D";
        const STARTS: [&[u8]; 4] = [b"\x1b]133;C;\x07", b"\x1b]133;C\x07", b"\x1b]133;C;\x1b\\", b"\x1b]133;C\x1b\\"];
        const LONGEST: usize = 10;
        // One that has begun and has no last byte yet is still to come.
        let open = self.tail.windows(END.len()).rposition(|w| w == END).is_some_and(|i| !self.tail[i..].contains(&7) && !self.tail[i..].contains(&b'\\'));
        if !open {
            self.pairs.clear();
        }
        let ends = |all: &[u8], from: usize, to: usize| -> Vec<bool> {
            let marks = (from..to.min(all.len())).filter(|i| all[*i] == 0x1b && all[*i..].starts_with(END));
            marks.map(|i| STARTS.iter().any(|s| all[..i].ends_with(s))).collect()
        };
        // Those that are cut, or whose beginning can be, are looked for where the 2 pieces meet, and the others in this one.
        let had = self.tail.len();
        let mut meet = std::mem::take(&mut self.tail);
        meet.extend_from_slice(&b[..b.len().min(TAIL)]);
        self.pairs.extend(ends(&meet, (had + 1).saturating_sub(END.len()), had + LONGEST));
        self.pairs.extend(ends(b, LONGEST, b.len()));
        self.tail = if b.len() >= TAIL { b[b.len() - TAIL..].to_vec() } else { meet };
        self.tail.drain(..self.tail.len().saturating_sub(TAIL));
    }

    /// Enter goes to a program that runs, or else begins a command.
    pub(super) fn entered(&mut self) {
        self.nothing = false;
        self.due = self.last().is_none_or(|c| c.end.is_some());
    }

    pub(super) fn began(&mut self, from: Option<Tracked>) {
        self.came = true;
        let due = std::mem::take(&mut self.due) | std::mem::take(&mut self.nothing);
        if self.all.len() == KEPT {
            self.all.remove(0);
        }
        self.all.push(Command { began: Instant::now(), typed: self.typed.take(), from, end: None, due });
    }

    /// A shell can say the end again at its next prompt, or before its first command.
    pub(super) fn ended(&mut self, code: Option<i32>, at: Option<Tracked>) {
        // The first prompt of a new shell says it too, before it has read what was typed.
        let first = !std::mem::replace(&mut self.came, true);
        let pair = self.pairs.pop_front().unwrap_or(false);
        self.nothing |= match self.all.last_mut().filter(|c| c.end.is_none()) {
            Some(_) if pair => self.all.pop().is_some_and(|c| c.due),
            Some(c) => {
                c.end = Some(End { code, took: c.began.elapsed(), at });
                false
            }
            None => !first && std::mem::take(&mut self.due),
        };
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
