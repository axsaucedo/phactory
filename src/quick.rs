// The quick prompt (`C-a Space`): a box in the popup to type a prompt in, and
// where to run it. It draws itself in the pane it is started in and ends when
// it has run or he leaves. Not here: what running it does (temp.rs) and the
// popup (core/popup.rs).
use crate::client;
use crate::find;
use crate::input::{Decoder, Ev, KeyEv};
use crate::look::{Look, Rgb, mix};
use crate::temp;
use crate::vt::{Key, Mods, char_width};
use serde_json::Value;
use std::io::Write;
use std::time::Instant;

const USAGE: &str = "ph quick [--right | --below | --tab] [--codex] [-c DIR] [PROMPT]";
/// Fewer columns than this are too few to read an agent's answer in: Enter
/// then runs it below, and with fewer rows than that too in a tab.
const COLUMNS: i64 = 60;
const ROWS: i64 = 8;

/// `ph quick`: with a prompt it runs at once, without one it is the box.
pub fn quick(a: &[String]) -> Result<String, String> {
    let (mut at, mut place, mut project, mut agent) = (client::my_pane(), "", String::new(), "claude");
    let mut it = a.iter().peekable();
    while let Some(o) = it.next_if(|o| o.starts_with("--") || *o == "-c") {
        let mut value = || it.next().cloned().ok_or(format!("{o} needs a value"));
        match o.as_str() {
            "--right" => place = "--right",
            "--below" => place = "--below",
            "--tab" => place = "--tab",
            "--codex" => agent = "codex",
            "--pane" => at = value()?,
            "-c" => {
                let d = value()?;
                project = std::fs::canonicalize(&d).ok().filter(|d| d.is_dir()).ok_or(format!("no such folder: {d}"))?.to_string_lossy().into_owned();
            }
            "--" => break,
            _ => return Err(format!("unknown option {o}\n{USAGE}")),
        }
    }
    let prompt = it.cloned().collect::<Vec<_>>().join(" ");
    if !prompt.trim().is_empty() {
        // Like ph new: beside its work, and he is not taken there.
        let place = if place.is_empty() { "--tab" } else { place };
        let project = Some(project.as_str()).filter(|p| !p.is_empty());
        return temp::start(&temp::Start { agent, prompt: &prompt, project, place, at: &at, from: &client::my_pane() });
    }
    // SAFETY: isatty on fd 0.
    if unsafe { libc::isatty(0) } == 0 {
        return Err(format!("no prompt\n{USAGE}"));
    }
    let tty = Raw::enter();
    let mut b = Box { at, codex: agent == "codex", project: Some(project).filter(|p| !p.is_empty()), ..Box::default() };
    b.look();
    let done = b.run();
    drop(tty);
    done
}

/// The terminal as the box needs it, until it is dropped.
struct Raw(libc::termios);

/// Keys by name, so that shift-enter is not enter, and pastes in one piece.
const SETUP: &[u8] = b"\x1b[>1u\x1b[?2004h\x1b[2J";
const TEARDOWN: &[u8] = b"\x1b[<u\x1b[?2004l\x1b[0m\x1b[0 q\x1b[?25h\x1b[2J\x1b[H";

fn out(b: &[u8]) {
    let mut o = std::io::stdout();
    let _ = o.write_all(b).and_then(|_| o.flush());
}

impl Raw {
    fn enter() -> Raw {
        // SAFETY: termios is plain data; TCSANOW keeps what he typed already.
        let was = unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            libc::tcgetattr(0, &mut t);
            let was = t;
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(0, libc::TCSANOW, &t);
            was
        };
        out(SETUP);
        Raw(was)
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        out(TEARDOWN);
        // SAFETY: the termios read when it was entered.
        unsafe { libc::tcsetattr(0, libc::TCSANOW, &self.0) };
    }
}

fn size() -> (usize, usize) {
    // SAFETY: winsize is plain data; TIOCGWINSZ fills it.
    let mut ws: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(1, libc::TIOCGWINSZ, &mut ws) };
    (ws.ws_col.max(1) as usize, ws.ws_row.max(1) as usize)
}

#[derive(Default)]
struct Box {
    /// The pane he came from, its folder, and what a split of it would get.
    at: String,
    here: String,
    room: (i64, i64),
    colours: [Rgb; 4],
    text: String,
    /// Where the cursor is in the text, in bytes.
    cur: usize,
    /// The first row of the text shown.
    top: usize,
    codex: bool,
    /// The project it runs in, or none for a new folder.
    project: Option<String>,
    error: String,
}

impl Box {
    /// What the daemon knows: the colours that are set, and the room.
    fn look(&mut self) {
        let mut l = Look::default();
        let _ = l.change(&format!("theme={}", find::theme()));
        self.colours = l.theme();
        self.measure();
    }

    fn measure(&mut self) {
        if let Some(p) = client::panes().iter().find(|p| p["pane"] == self.at.as_str()) {
            let n = |v: &Value| v.as_i64().unwrap_or(0);
            self.room = (n(&p["room"][0]), n(&p["room"][1]));
            self.here = p["folder"].as_str().unwrap_or("").into();
        }
    }

    /// Where Enter runs it.
    fn best(&self) -> &'static str {
        match self.room {
            (w, _) if w >= COLUMNS => "--right",
            (_, h) if h >= ROWS => "--below",
            _ => "--tab",
        }
    }

    fn run(&mut self) -> Result<String, String> {
        let mut keys = Decoder::new(true);
        let mut had = size();
        self.draw(had);
        loop {
            let mut p = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
            // SAFETY: one valid pollfd. It wakes up now and then to see
            // whether the popup has another size.
            let n = unsafe { libc::poll(&mut p, 1, 200) };
            let mut evs = keys.flush_stale(Instant::now());
            if n > 0 {
                let mut b = [0u8; 4096];
                // SAFETY: read into a local buffer.
                let n = unsafe { libc::read(0, b.as_mut_ptr().cast(), b.len()) };
                if n <= 0 {
                    return Ok(String::new()); // the popup was closed
                }
                evs.extend(keys.feed(&b[..n as usize]));
            }
            let now = size();
            if now != had {
                had = now;
                self.measure();
            } else if evs.is_empty() {
                continue;
            }
            for e in evs {
                self.error.clear();
                let place = match e {
                    Ev::Paste(b) => {
                        let t = String::from_utf8_lossy(&b).replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ");
                        self.insert(&t.chars().filter(|c| *c == '\n' || !c.is_control()).collect::<String>());
                        continue;
                    }
                    Ev::Key(k) => match self.key(&k, had.0) {
                        Did::Nothing | Did::Edited => continue,
                        Did::Leave => return Ok(String::new()),
                        Did::Pick => {
                            out(TEARDOWN);
                            match find::pick_project("enter run the prompt there") {
                                Ok(Some(p)) => self.project = Some(p),
                                Ok(None) => {}
                                Err(e) => self.error = e,
                            }
                            // fzf leaves the terminal as it found it: raw.
                            out(SETUP);
                            continue;
                        }
                        Did::Run(place) => place,
                    },
                    _ => continue,
                };
                if self.text.trim().is_empty() {
                    self.error = "write a prompt first".into();
                    continue;
                }
                let agent = if self.codex { "codex" } else { "claude" };
                match temp::start(&temp::Start { agent, prompt: &self.text, project: self.project.as_deref(), place, at: &self.at, from: "" }) {
                    Ok(_) => return Ok(String::new()),
                    Err(e) => self.error = e,
                }
            }
            self.draw(had);
        }
    }

    // ---- editing ----

    fn insert(&mut self, s: &str) {
        self.text.insert_str(self.cur, s);
        self.cur += s.len();
    }

    /// The place `n` characters before or after the cursor.
    fn by(&self, n: isize) -> usize {
        let before = &self.text[..self.cur];
        match n {
            ..0 => before.char_indices().rev().nth(n.unsigned_abs() - 1).map_or(0, |c| c.0),
            _ => self.text[self.cur..].char_indices().nth(n as usize).map_or(self.text.len(), |c| self.cur + c.0),
        }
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

    fn key(&mut self, k: &KeyEv, cols: usize) -> Did {
        let line = self.text[..self.cur].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[self.cur..].find('\n').map_or(self.text.len(), |i| self.cur + i);
        let (ctrl, alt) = (k.mods == Mods::CTRL, k.mods == Mods::ALT);
        match k.key {
            Key::Escape => return Did::Leave,
            Key::Enter if k.mods.is_empty() => return Did::Run(self.best()),
            Key::Enter => self.insert("\n"),
            Key::Tab => self.project = if self.project.is_some() { None } else { Some(self.here.clone()).filter(|h| !h.is_empty()) },
            Key::Backspace => self.cut(if alt || ctrl { self.word(true) } else { self.by(-1) }),
            Key::Delete => self.cut(self.by(1)),
            Key::ArrowLeft => self.cur = if alt || ctrl { self.word(true) } else { self.by(-1) },
            Key::ArrowRight => self.cur = if alt || ctrl { self.word(false) } else { self.by(1) },
            Key::ArrowUp => self.up_down(cols, -1),
            Key::ArrowDown => self.up_down(cols, 1),
            Key::Home => self.cur = line,
            Key::End => self.cur = end,
            _ if ctrl => match k.cp {
                'x' => return Did::Run("--below"),
                't' => return Did::Run("--tab"),
                'p' => return Did::Pick,
                'o' => self.codex = !self.codex,
                'c' => return Did::Leave,
                'j' => self.insert("\n"),
                'a' => self.cur = line,
                'e' => self.cur = end,
                'u' => self.cut(line),
                'k' => self.cut(end),
                'w' => self.cut(self.word(true)),
                _ => return Did::Nothing,
            },
            _ if alt => match k.cp {
                'b' => self.cur = self.word(true),
                'f' => self.cur = self.word(false),
                _ => return Did::Nothing,
            },
            _ => self.insert(&k.text),
        }
        // Drawn again, and nothing else.
        Did::Edited
    }

    fn up_down(&mut self, cols: usize, by: isize) {
        let rows = self.rows(cols);
        let (y, x) = self.place(&rows);
        let Some(&(from, to)) = y.checked_add_signed(by).and_then(|y| rows.get(y)) else {
            self.cur = if by < 0 { 0 } else { self.text.len() };
            return;
        };
        let mut w = 0;
        self.cur = from + self.text[from..to].char_indices().find(|(_, c)| {
            w += char_width(*c);
            w > x
        }).map_or(to - from, |c| c.0);
    }

    // ---- drawing ----

    /// The text in rows of the box, each from and to a byte: broken at blanks,
    /// and inside a word only if it is longer than a row.
    fn rows(&self, cols: usize) -> Vec<(usize, usize)> {
        let room = cols.saturating_sub(8).max(1) as i32;
        let (mut rows, mut from, mut blank, mut w) = (Vec::new(), 0, None, 0);
        for (i, c) in self.text.char_indices() {
            if c == '\n' {
                rows.push((from, i));
                (from, blank, w) = (i + 1, None, 0);
                continue;
            }
            if w + char_width(c) > room {
                let to = blank.unwrap_or(i);
                rows.push((from, to));
                (from, blank) = (to, None);
                w = self.text[from..i].chars().map(char_width).sum();
            }
            w += char_width(c);
            if c == ' ' {
                blank = Some(i + 1);
            }
        }
        rows.push((from, self.text.len()));
        rows
    }

    /// The row and column of the cursor. At a break it is on the later row.
    fn place(&self, rows: &[(usize, usize)]) -> (usize, i32) {
        let y = rows.iter().rposition(|r| r.0 <= self.cur).unwrap_or(0);
        (y, self.text[rows[y].0..self.cur].chars().map(char_width).sum())
    }

    fn draw(&mut self, (cols, height): (usize, usize)) {
        let [lead, blue, pink, _] = self.colours;
        let (bright, plain, faint) = ((236, 234, 244), (168, 164, 184), (112, 108, 130));
        // Pieces of one row in their colours, cut at the edge.
        let row = |y: usize, x: usize, parts: &[(Rgb, bool, &str)]| {
            let mut s = format!("\x1b[{};1H\x1b[0m\x1b[K\x1b[{};{}H", y + 1, y + 1, x + 1);
            let mut room = cols.saturating_sub(x) as i32;
            for (c, bold, t) in parts {
                s += &format!("\x1b[0;{}38;2;{};{};{}m", if *bold { "1;" } else { "" }, c.0, c.1, c.2);
                s.extend(t.chars().take_while(|c| {
                    room -= char_width(*c);
                    room >= 0
                }));
            }
            s
        };
        let mut o = String::from("\x1b[?2026h\x1b[?25l");
        // At the bottom a line, where it goes, and the keys in two rows.
        let room = height.saturating_sub(6).max(1);
        let rows = self.rows(cols);
        let (y, x) = self.place(&rows);
        self.top = self.top.min(y).max((y + 1).saturating_sub(room)).min(rows.len().saturating_sub(room));
        o += &row(0, 0, &[]);
        for i in 0..room {
            let text = rows.get(self.top + i).map_or("", |r| self.text[r.0..r.1].trim_end_matches('\n'));
            let mark = if self.top + i == 0 { "› " } else { "  " };
            let more = if i == 0 && self.top > 0 || i + 1 == room && self.top + room < rows.len() { "⋮ " } else { mark };
            let (c, t) = if self.text.is_empty() && i == 0 { (faint, "ask something, or say what to do") } else { (bright, text) };
            o += &row(1 + i, 3, &[(lead, true, more), (c, false, t)]);
        }
        let (w, h) = self.room;
        // Of a long path the end says more.
        let folder = self.project.as_deref().map(find::short).map(|f| match f.chars().count() {
            n if n > 34 => format!("…{}", f.chars().skip(n - 33).collect::<String>()),
            _ => f,
        });
        let line: String = "─".repeat(cols.saturating_sub(6));
        o += &row(room + 1, 3, &[(mix((30, 28, 40), lead, 0.35), false, &line)]);
        let mut says = vec![(blue, true, if self.codex { "codex" } else { "claude" }), (plain, false, "  in ")];
        match &folder {
            Some(f) => says.extend([(bright, false, f.as_str()), (faint, false, "  temporary: its files stay")]),
            None => says.extend([(bright, false, "a new folder"), (faint, false, "  temporary: wiped on closing, unless you keep it")]),
        }
        if !self.error.is_empty() {
            says = vec![((255, 107, 107), true, "! "), (bright, false, &self.error)];
        }
        o += &row(room + 2, 3, &says);
        let (right, below) = (format!("{w} columns"), format!("{h} rows"));
        let thin = format!("right has only {w} columns  ");
        o += &row(room + 3, 3, &match self.best() {
            "--right" => vec![(pink, true, "enter"), (bright, false, " right "), (faint, false, &right), (pink, true, "   ^x"), (bright, false, " below "), (faint, false, &below), (pink, true, "   ^t"), (bright, false, " new tab")],
            "--below" => vec![(pink, true, "enter"), (bright, false, " below "), (faint, false, &below), (pink, true, "   ^t"), (bright, false, " new tab   "), (faint, false, &thin)],
            _ => vec![(pink, true, "enter"), (bright, false, " new tab   "), (faint, false, "no room beside or below  "), (pink, true, " ^x"), (bright, false, " below "), (faint, false, &below)],
        });
        let other = if self.codex { " claude" } else { " codex" };
        let tab = if self.project.is_some() { " new folder" } else { " this folder" };
        o += &row(room + 4, 3, &[(pink, true, "tab"), (plain, false, tab), (pink, true, "   ^p"), (plain, false, " project"), (pink, true, "   ^o"), (plain, false, other), (pink, true, "   shift-enter"), (plain, false, " new line"), (pink, true, "   esc"), (plain, false, " leave")]);
        o += "\x1b[0m\x1b[J";
        o += &format!("\x1b[{};{}H\x1b[6 q\x1b[?25h\x1b[?2026l", 2 + y - self.top, 6 + x);
        out(o.as_bytes());
    }
}

/// What a key came to.
enum Did {
    Nothing,
    Edited,
    Leave,
    Pick,
    Run(&'static str),
}
