// The line he types a note or a search into: the keys that edit it, and its rows on the
// screen. A copy of the rules of the box for a quick prompt in ph (src/quick.rs), key for
// key, and not of its code, which this crate must not know.
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub enum Did {
    /// Its text or its cursor changed.
    Edited,
    Enter,
    Leave,
}

#[derive(Default)]
pub struct Field {
    pub text: String,
    /// The byte the cursor is before.
    cur: usize,
    /// It can have more than one line.
    many: bool,
    /// The first row in view, if there is no room for all.
    top: usize,
}

/// Cut to so many columns.
pub fn fit(s: &str, cols: usize) -> String {
    let mut w = 0;
    s.graphemes(true).take_while(|c| {
        w += c.width();
        w <= cols
    }).collect()
}

impl Field {
    pub fn new(text: String, many: bool) -> Field {
        Field { cur: text.len(), text, many, top: 0 }
    }

    /// What is typed or pasted. Nothing in it is a key.
    pub fn insert(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ");
        let s: String = s.chars().map(|c| if c == '\n' && !self.many { ' ' } else { c }).filter(|c| *c == '\n' || !c.is_control()).collect();
        self.text.insert_str(self.cur, &s);
        self.cur += s.len();
    }

    fn before(&self) -> usize {
        self.cur - self.text[..self.cur].graphemes(true).next_back().map_or(0, str::len)
    }

    fn after(&self) -> usize {
        self.cur + self.text[self.cur..].graphemes(true).next().map_or(0, str::len)
    }

    /// Where the word before the cursor starts, or the one after it ends.
    fn word(&self, back: bool) -> usize {
        let space = |c: char| !c.is_alphanumeric();
        if back {
            let t = self.text[..self.cur].trim_end_matches(space);
            t.rfind(space).map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8))
        } else {
            let t = &self.text[self.cur..];
            let from = t.len() - t.trim_start_matches(space).len();
            self.cur + from + t[from..].find(space).unwrap_or(t.len() - from)
        }
    }

    fn cut(&mut self, to: usize) {
        let (a, b) = (to.min(self.cur), to.max(self.cur));
        self.text.replace_range(a..b, "");
        self.cur = a;
    }

    /// A key, as `term::Tty::events` names them, in a field this many columns wide.
    pub fn key(&mut self, k: &str, cols: usize) -> Did {
        let line = self.text[..self.cur].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[self.cur..].find('\n').map_or(self.text.len(), |i| self.cur + i);
        match k {
            "\r" => return Did::Enter,
            "\x1b" | "\x03" => return Did::Leave,
            "\x1b\r" | "\n" if self.many => self.insert("\n"),
            "\x7f" | "\x08" => self.cut(self.before()),
            "\x1b\x7f" | "\x1b\x08" | "\x17" => self.cut(self.word(true)),
            "\x1b[3~" | "\x04" => self.cut(self.after()),
            "\x1bd" => self.cut(self.word(false)),
            "\x15" => self.cut(line),
            "\x0b" => self.cut(end),
            "\x01" | "\x1b[H" => self.cur = line,
            "\x05" | "\x1b[F" => self.cur = end,
            "\x1b[D" | "\x02" => self.cur = self.before(),
            "\x1b[C" | "\x06" => self.cur = self.after(),
            "\x1bb" => self.cur = self.word(true),
            "\x1bf" => self.cur = self.word(false),
            "\x1b[A" => self.up_down(cols, -1),
            "\x1b[B" => self.up_down(cols, 1),
            k if !k.starts_with(char::is_control) => self.insert(k),
            _ => {}
        }
        Did::Edited
    }

    fn up_down(&mut self, cols: usize, by: isize) {
        let rows = self.rows(cols);
        let (y, x) = self.place(&rows);
        let Some(&(from, to)) = y.checked_add_signed(by).and_then(|y| rows.get(y)) else {
            self.cur = if by < 0 { 0 } else { self.text.len() };
            return;
        };
        self.cur = from + fit(&self.text[from..to], x).len();
    }

    /// The text in rows, each from and to a byte: broken at blanks, and inside a word
    /// only if it is longer than a row.
    fn rows(&self, cols: usize) -> Vec<(usize, usize)> {
        let (mut rows, mut from, mut blank, mut w) = (Vec::new(), 0, None, 0);
        for (i, c) in self.text.grapheme_indices(true) {
            if c == "\n" {
                rows.push((from, i));
                (from, blank, w) = (i + 1, None, 0);
                continue;
            }
            if w + c.width() > cols.max(2) {
                let to = blank.unwrap_or(i);
                rows.push((from, to));
                (from, blank) = (to, None);
                w = self.text[from..i].width();
            }
            w += c.width();
            if c == " " {
                blank = Some(i + 1);
            }
        }
        rows.push((from, self.text.len()));
        rows
    }

    /// The row and column of the cursor. At a break it is on the later row.
    fn place(&self, rows: &[(usize, usize)]) -> (usize, usize) {
        let y = rows.iter().rposition(|r| r.0 <= self.cur).unwrap_or(0);
        (y, self.text[rows[y].0..self.cur].width())
    }

    /// At most `high` rows of it, those with the cursor, and where that is in them.
    pub fn show(&mut self, cols: usize, high: usize) -> (Vec<String>, (usize, usize)) {
        let rows = self.rows(cols);
        let (y, x) = self.place(&rows);
        self.top = self.top.min(y).max((y + 1).saturating_sub(high)).min(rows.len().saturating_sub(high));
        let seen = rows.iter().skip(self.top).take(high).map(|r| self.text[r.0..r.1].to_string()).collect();
        (seen, (y - self.top, x))
    }
}
