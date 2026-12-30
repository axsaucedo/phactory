// What a command of an agent does, read from its words before it runs. Two answers: `read`, whether it does one of the acts that wait
// for the host user, and `parts`, its simple commands if every word of it is sure. It knows as much of the shell as these need: quotes,
// variables that the command itself sets, what stands in $( ) and in a here-document, and what is handed on to another shell. Nothing
// is run and nothing is looked up, and no other file of ph is needed. Rejected: patterns over the whole text, which either miss a
// spelling or stop a command that only speaks of a push.
use std::collections::HashMap;

/// One simple command of a line: its words as the shell gives them on, and the files that it writes into.
#[derive(Debug)]
pub struct Part {
    pub words: Vec<String>,
    #[expect(dead_code, reason = "for the answer that ph gives by itself, fr6 step 2")]
    pub writes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// Who can see a repository.
    Visibility,
    PublicRepo,
    DeleteRepo,
    Release,
    ForcePush,
    DeleteRelease,
    /// With where, if the command says that for sure: then git can tell whether the work is merged.
    DeleteBranch(Option<Gone>),
}

/// The branches that a push deletes, and the folder in which it runs, seen from that of the command.
#[derive(Debug, Clone, PartialEq)]
pub struct Gone {
    pub folder: String,
    pub remote: String,
    pub branches: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reading {
    Act(Act),
    None,
    /// A push, gh or GitHub's interface may be in it, and what that does cannot be read.
    Unsure,
}

/// Which of the acts the command does. Of several the one that weighs most. Should this fail, it is `Unsure`.
pub fn read(command: &str) -> Reading {
    let look = || {
        // Most commands have nothing to do with any of it.
        if !["git", "gh", "hub"].iter().any(|w| bare(command).contains(w)) {
            return Reading::None;
        }
        if command.len() > LONG {
            return Reading::Unsure;
        }
        let mut all = Found::default();
        all.judge(command, &Vars::new(), 0);
        match (all.act, all.unsure, all.gone.len()) {
            (Some(a), ..) => Reading::Act(a),
            (_, true, _) => Reading::Unsure,
            (.., 0) => Reading::None,
            (.., 1) => Reading::Act(Act::DeleteBranch(all.gone.remove(0))),
            _ => Reading::Act(Act::DeleteBranch(None)),
        }
    };
    std::panic::catch_unwind(look).unwrap_or(Reading::Unsure)
}

/// Without the signs that a shell takes out of a word.
fn bare(command: &str) -> String {
    command.replace("\\\n", "").replace(['"', '\'', '\\'], "").to_lowercase()
}

/// All parts of a command, or None if anything in it is not sure: a variable, a pattern for files, a loop, a here-document and the like.
/// Also if a file stands behind <, since no part would name what is read there.
pub fn parts(command: &str) -> Option<Vec<Part>> {
    const SHELL: [&str; 27] = ["if", "then", "elif", "else", "fi", "for", "while", "until", "do", "done", "case", "esac", "select", "function", "repeat", "{", "}", "!", "[[", "eval", "source", ".", "exec", "alias", "trap", "set", "coproc"];
    let l = std::panic::catch_unwind(|| lex(command, &Vars::new(), 0)).ok()?;
    if l.broken || l.nested || !l.inner.is_empty() || command.chars().any(hidden) {
        return None;
    }
    let mut all = Vec::new();
    for s in l.simple {
        let first = s.words.first().map_or("", |w| &w.text);
        if s.input.is_some() || s.reads || s.words.iter().any(|w| !w.sure) || s.writes.iter().any(|w| !w.sure) || SHELL.contains(&first) || assigned(first).is_some() {
            return None;
        }
        if !s.words.is_empty() || !s.writes.is_empty() {
            all.push(Part { words: s.words.into_iter().map(|w| w.text).collect(), writes: s.writes.into_iter().map(|w| w.text).collect() });
        }
    }
    Some(all)
}

/// A sign that does not show, or changes the order of what does.
pub fn hidden(c: char) -> bool {
    c.is_control() && !matches!(c, '\n' | '\t') || matches!(c as u32, 0xad | 0x61c | 0x115f | 0x1160 | 0x180b..=0x180f | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0x3164 | 0xfe00..=0xfe0f | 0xfeff | 0xffa0 | 0xfff9..=0xfffb | 0xe0000..=0xe0fff)
}

// ---- the words of a command ----

/// Stands in a word for what only the shell will know.
const OPEN: char = '\u{0}';
/// The same, but surely one word that does not begin with - + or a colon: the name of a branch, a number.
const MILD: char = '\u{1}';

type Vars = HashMap<String, String>;

#[derive(Debug, Clone, Default)]
struct Word {
    text: String,
    sure: bool,
}

#[derive(Debug, Default)]
struct Simple {
    words: Vec<Word>,
    writes: Vec<Word>,
    /// What a here-document or <<< gives it to read.
    input: Option<String>,
    /// A file stands behind <.
    reads: bool,
    /// It reads what the one before it prints.
    piped: bool,
}

#[derive(Debug, Default)]
struct Lexed {
    simple: Vec<Simple>,
    /// The commands in $( ), ` ` and <( ).
    inner: Vec<String>,
    vars: Vars,
    /// There is a ( ), so a `cd` may hold for a part only.
    nested: bool,
    /// A quote or a bracket has no end.
    broken: bool,
    /// Its commands stand deeper in each other than is read.
    lost: bool,
}

/// NAME and value of `NAME=value`.
fn assigned(w: &str) -> Option<(&str, &str)> {
    let (name, value) = w.split_once('=')?;
    let name = name.strip_suffix('+').unwrap_or(name);
    (!name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some((name, value))
}

fn unknown(s: &str) -> bool {
    s.contains([OPEN, MILD])
}

/// Of a variable that can have either of two values.
fn either(a: &str, b: &str) -> String {
    let mild = |s: &str| !s.is_empty() && !s.starts_with(['-', '+', ':']) && !s.contains(|c: char| c.is_whitespace() || c == OPEN);
    if a == b { a.into() } else { if mild(a) && mild(b) { MILD } else { OPEN }.into() }
}

struct Lexer {
    text: Vec<char>,
    i: usize,
    out: Lexed,
    word: Option<Word>,
    /// Where the next word goes, if it is not one of the command's: `>`, `<`, `<>`, `>&`, `<&`, `<<<`, `<<`, or `<<-`.
    goes: Option<&'static str>,
    /// Here-documents whose text begins at the next line: of which command, their last line, whether tabs are cut, and whether it is as it stands.
    here: Vec<(usize, String, bool, bool)>,
    quoted: bool,
    deep: usize,
    /// How many $( in " " stand in each other where the end of one is looked for.
    within: usize,
}

/// So deep are commands read that stand in others. Nobody writes more, and one made to go on without end would take all the time there is.
const DEEP: usize = 8;
/// So many bytes of a command are read, since the hook has 10 seconds. A search over a thousand files has fewer.
const LONG: usize = 400_000;

/// In a loop or a function a variable can have a value that stands further down, so there it is read twice.
fn lex(text: &str, vars: &Vars, deep: usize) -> Lexed {
    if deep > DEEP {
        return Lexed { simple: vec![Simple::default()], lost: true, ..Lexed::default() };
    }
    let once = |vars: &Vars| {
        let out = Lexed { simple: vec![Simple::default()], vars: vars.clone(), ..Lexed::default() };
        let mut l = Lexer { text: text.chars().collect(), i: 0, out, word: None, goes: None, here: Vec::new(), quoted: false, deep, within: 0 };
        l.run();
        l.out
    };
    let first = once(vars);
    let again = first.nested || first.simple.iter().any(|s| s.words.first().is_some_and(|w| ["while", "until", "for", "function"].contains(&w.text.as_str())));
    if again && first.vars != *vars { once(&first.vars) } else { first }
}

impl Lexer {
    fn at(&self, n: usize) -> char {
        self.text.get(self.i + n).copied().unwrap_or('\0')
    }

    fn more(&self) -> bool {
        self.i < self.text.len()
    }

    fn put(&mut self, c: char) {
        self.word.get_or_insert(Word { sure: true, ..Word::default() }).text.push(c);
    }

    fn unsure(&mut self) {
        self.word.get_or_insert_default().sure = false;
    }

    fn run(&mut self) {
        while self.more() {
            let c = self.at(0);
            self.i += 1;
            match c {
                ' ' | '\t' | '\r' => self.end_word(),
                '\n' => {
                    self.end_simple(false);
                    self.here_documents();
                }
                '#' if self.word.is_none() => {
                    while self.more() && self.at(0) != '\n' {
                        self.i += 1;
                    }
                }
                '&' if self.at(0) == '>' => {
                    self.end_word();
                    self.i += 1 + (self.at(1) == '>') as usize;
                    self.goes = Some(">");
                }
                ';' | '&' | '|' => {
                    let or = c == '|' && self.at(0) == '|';
                    self.i += (or || c == '|' && self.at(0) == '&') as usize;
                    self.end_simple(c == '|' && !or);
                }
                '(' | ')' => {
                    self.out.nested = true;
                    self.end_simple(false);
                }
                '<' | '>' if self.at(0) == '(' => {
                    self.i += 1;
                    let inner = self.until_closed('(', ')');
                    self.out.inner.push(inner);
                    self.unsure();
                    self.put(OPEN);
                }
                '<' | '>' => self.redirect(c),
                '\\' if self.at(0) == '\n' => self.i += 1,
                '\\' => {
                    let c = self.at(0);
                    self.i += 1;
                    self.put(c);
                }
                '\'' => {
                    self.quoted = true;
                    let s = self.until_quote();
                    self.word.get_or_insert(Word { sure: true, ..Word::default() }).text.push_str(&s);
                }
                '"' => self.double(),
                '$' | '`' => self.expand(c, false),
                '{' => {
                    // {a,b} becomes several words.
                    let to = self.text[self.i..].iter().take(1000).position(|c| *c == '}' || c.is_whitespace()).map_or(self.i, |n| self.i + n);
                    let inside: String = self.text[self.i..to].iter().collect();
                    if inside.contains(',') || inside.contains("..") {
                        self.unsure();
                        self.put(OPEN);
                    }
                    self.put(c);
                }
                '*' | '?' | '[' | '~' => {
                    let begins = self.word.is_none();
                    let test = c == '[' && begins;
                    if !test && (c != '~' || begins) {
                        self.unsure();
                    }
                    if c == '*' && begins {
                        self.put(OPEN);
                    }
                    self.put(c);
                }
                c => self.put(c),
            }
        }
        self.end_simple(false);
        self.out.broken |= !self.here.is_empty();
    }

    /// To the end of a ' '.
    fn until_quote(&mut self) -> String {
        let from = self.i;
        while self.more() && self.at(0) != '\'' {
            self.i += 1;
        }
        self.out.broken |= !self.more();
        self.i += 1;
        self.text[from..self.i.min(self.text.len() + 1) - 1].iter().collect()
    }

    /// To the bracket that closes the one before, past quotes and other brackets.
    fn until_closed(&mut self, open: char, close: char) -> String {
        let (from, mut deep, mut quote, mut here) = (self.i, 1, ' ', Vec::new());
        while self.more() {
            let c = self.at(0);
            self.i += 1;
            match c {
                // One in " " has quotes of its own.
                '$' if quote == '"' && self.at(0) == '(' => {
                    self.i += 1;
                    self.within += 1;
                    if self.within > DEEP {
                        self.out.lost = true;
                        self.i = self.text.len();
                    } else {
                        self.until_closed('(', ')');
                    }
                    self.within -= 1;
                }
                '#' if quote == ' ' && open == '(' && self.text[self.i - 2].is_whitespace() => {
                    while self.more() && self.at(0) != '\n' {
                        self.i += 1;
                    }
                }
                // The text of a here-document can have any quote in it.
                '<' if quote == ' ' && open == '(' && self.at(0) == '<' => {
                    let line: String = self.text[self.i + 1..].iter().take(200).take_while(|c| **c != '\n').collect();
                    if line.starts_with('<') {
                        self.i += 2;
                    } else {
                        let end = line.trim_start_matches('-').trim_start().split(|c: char| c.is_whitespace() || ";|&)>".contains(c)).next().unwrap_or("");
                        here.push(end.replace(['"', '\'', '\\'], ""));
                        self.i += 1;
                    }
                }
                '\n' if quote == ' ' => {
                    for end in here.drain(..) {
                        while self.more() {
                            let to = self.text[self.i..].iter().position(|c| *c == '\n').map_or(self.text.len(), |n| self.i + n);
                            let line: String = self.text[self.i..to].iter().collect();
                            self.i = to + 1;
                            if line.trim_start_matches('\t') == end {
                                self.i = to;
                                break;
                            }
                        }
                        self.i = self.i.min(self.text.len());
                    }
                }
                '\\' if quote != '\'' => self.i += 1,
                '\'' | '"' if quote == ' ' => quote = c,
                c if c == quote => quote = ' ',
                // A bracket within " " is one only behind $, and that has its own end within the quotes.
                c if c == open && quote == ' ' => deep += 1,
                c if c == close && quote == ' ' => {
                    deep -= 1;
                    if deep == 0 {
                        return self.text[from..self.i - 1].iter().collect();
                    }
                }
                _ => {}
            }
        }
        self.out.broken = true;
        self.i = self.text.len();
        self.text[from..].iter().collect()
    }

    fn double(&mut self) {
        self.quoted = true;
        self.word.get_or_insert(Word { sure: true, ..Word::default() });
        while self.more() {
            let c = self.at(0);
            self.i += 1;
            match c {
                '"' => return,
                '\\' if self.at(0) == '\n' => self.i += 1,
                '\\' if ['"', '\\', '$', '`'].contains(&self.at(0)) => {
                    let c = self.at(0);
                    self.i += 1;
                    self.put(c);
                }
                '$' | '`' => self.expand(c, true),
                c => self.put(c),
            }
        }
        self.out.broken = true;
    }

    /// The value of what stands behind a $, or between two `.
    fn expand(&mut self, sign: char, quoted: bool) {
        let next = self.at(0);
        let value = if sign == '`' {
            let from = self.i;
            while self.more() && self.at(0) != '`' {
                self.i += 1 + (self.at(0) == '\\') as usize;
            }
            self.out.broken |= !self.more();
            let to = self.i.min(self.text.len());
            let inner = self.text[from..to].iter().collect::<String>().replace("\\`", "`");
            self.i += 1;
            self.output(inner)
        } else {
            match next {
                '(' => {
                    self.i += 1;
                    let inner = self.until_closed('(', ')');
                    self.output(inner)
                }
                '{' => {
                    self.i += 1;
                    let inner = self.until_closed('{', '}');
                    if inner.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        self.value(&inner)
                    } else {
                        // What it does with the value is not read, but a command can stand in it.
                        let l = lex(&format!("\"{}\"", inner.replace('"', "")), &self.out.vars, self.deep + 1);
                        self.out.lost |= l.lost;
                        self.out.inner.extend(l.inner);
                        OPEN.into()
                    }
                }
                '\'' if !quoted => {
                    self.i += 1;
                    let from = self.i;
                    while self.more() && self.at(0) != '\'' {
                        self.i += 1 + (self.at(0) == '\\') as usize;
                    }
                    self.out.broken |= !self.more();
                    let s: String = self.text[from..self.i.min(self.text.len())].iter().collect();
                    self.i += 1;
                    self.word.get_or_insert(Word { sure: true, ..Word::default() });
                    if s.replace("\\n", "").contains('\\') { OPEN.into() } else { s.replace("\\n", "\n") }
                }
                '"' if !quoted => return,
                '#' | '?' | '$' | '!' => {
                    self.i += 1;
                    MILD.into()
                }
                '@' | '*' | '-' => {
                    self.i += 1;
                    OPEN.into()
                }
                c if c.is_ascii_alphanumeric() || c == '_' => {
                    let from = self.i;
                    while self.at(0).is_ascii_alphanumeric() || self.at(0) == '_' {
                        self.i += 1;
                    }
                    let name: String = self.text[from..self.i].iter().collect();
                    self.value(&name)
                }
                _ => return self.put('$'),
            }
        };
        if quoted || !value.contains(char::is_whitespace) {
            if quoted || !value.is_empty() {
                self.unsure();
            }
            value.chars().for_each(|c| self.put(c));
            return;
        }
        // Without quotes it is several words.
        for (n, piece) in value.split(char::is_whitespace).enumerate() {
            if n > 0 {
                self.end_word();
            }
            if !piece.is_empty() {
                self.unsure();
                piece.chars().for_each(|c| self.put(c));
            }
        }
    }

    fn value(&self, name: &str) -> String {
        self.out.vars.get(name).cloned().unwrap_or_else(|| if ["HOME", "PWD", "TMPDIR", "USER"].contains(&name) { MILD } else { OPEN }.into())
    }

    /// What a command in $( ) prints, as far as that is known.
    fn output(&mut self, inner: String) -> String {
        let l = lex(&inner, &self.out.vars, self.deep + 1);
        self.out.lost |= l.lost;
        let words: Vec<&str> = l.simple.first().map_or(Vec::new(), |s| s.words.iter().map(|w| w.text.as_str()).collect());
        let one = l.simple.iter().filter(|s| !s.words.is_empty()).count() == 1;
        let words = match words[..] {
            ["git", "-C", _, ref rest @ ..] => [&["git"], rest].concat(),
            _ => words,
        };
        const NAMES: [&str; 6] = ["--abbrev-ref", "--short", "--show-toplevel", "HEAD", "--verify", "-q"];
        let value = match words[..] {
            ["echo" | "printf", ..] if one => said(&l.simple[0]).swap_remove(0),
            ["cat"] if one => l.simple[0].input.clone().unwrap_or(OPEN.into()),
            ["git", "branch", "--show-current"] | ["pwd"] | ["gh", "auth", "token"] if one => MILD.into(),
            // For a name that is none it prints the name, so that may begin with no sign.
            ["git", "rev-parse" | "symbolic-ref", ref rest @ ..] if one && rest.iter().all(|w| NAMES.contains(w) || w.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '@' || c == MILD)) => MILD.into(),
            _ if inner.starts_with('(') => MILD.into(),
            _ => OPEN.into(),
        };
        self.out.inner.push(inner);
        value
    }

    fn redirect(&mut self, c: char) {
        // In 2> the number is no word.
        if self.word.as_ref().is_some_and(|w| !w.text.is_empty() && w.text.chars().all(|c| c.is_ascii_digit())) {
            self.word = None;
        }
        self.end_word();
        let rest: String = self.text[self.i..].iter().take(2).collect();
        let (kind, n) = match c {
            '<' if rest == "<<" => ("<<<", 2),
            '<' if rest == "<-" => ("<<-", 2),
            '<' if rest.starts_with('<') => ("<<", 1),
            '<' if rest.starts_with('>') => ("<>", 1),
            '<' if rest.starts_with('&') => ("<&", 1),
            '<' => ("<", 0),
            _ if rest.starts_with('&') => (">&", 1),
            _ if rest.starts_with(['>', '|', '!']) => (">", 1),
            _ => (">", 0),
        };
        self.i += n;
        self.goes = Some(kind);
    }

    fn end_word(&mut self) {
        let quoted = std::mem::take(&mut self.quoted);
        let Some(w) = self.word.take() else { return };
        let n = self.out.simple.len() - 1;
        let s = &mut self.out.simple[n];
        match self.goes.take() {
            None => s.words.push(w),
            Some(">&" | "<&") if w.text == "-" || w.text.chars().all(|c| c.is_ascii_digit()) => {}
            Some("<>") => {
                s.reads = true;
                s.writes.push(w);
            }
            Some(">" | ">&") => s.writes.push(w),
            Some("<<<") => s.input = Some(w.text),
            Some(kind @ ("<<" | "<<-")) => {
                s.input = Some(OPEN.into());
                self.here.push((n, w.text, kind == "<<-", quoted));
            }
            Some(_) => s.reads = true,
        }
    }

    fn here_documents(&mut self) {
        for (n, end, tabs, plain) in std::mem::take(&mut self.here) {
            let mut body = String::new();
            loop {
                if !self.more() {
                    self.out.broken = true;
                    break;
                }
                let len = self.text[self.i..].iter().position(|c| *c == '\n');
                let line: String = self.text[self.i..len.map_or(self.text.len(), |l| self.i + l)].iter().collect();
                self.i = len.map_or(self.text.len(), |l| self.i + l + 1);
                if (if tabs { line.trim_start_matches('\t') } else { &line }) == end {
                    break;
                }
                body += &(line + "\n");
            }
            if !plain {
                // The shell looks for $ and ` in it, and quotes are only signs there.
                let l = lex(&format!("\"{}\"", body.replace('"', "\\\"")), &self.out.vars, self.deep + 1);
                self.out.lost |= l.lost;
                self.out.inner.extend(l.inner);
                body = l.simple.first().and_then(|s| s.words.first()).map_or(String::new(), |w| w.text.clone());
            }
            self.out.simple[n].input = Some(body);
        }
    }

    fn end_simple(&mut self, piped: bool) {
        self.end_word();
        self.goes = None;
        // What stands behind a | can begin on another row or in brackets.
        if self.out.simple.last().is_some_and(|s| s.piped && s.words.is_empty()) {
            return;
        }
        self.variables();
        self.out.simple.push(Simple { piped, ..Simple::default() });
    }

    /// The variables that the command just read sets for those behind it.
    fn variables(&mut self) {
        let words: Vec<String> = self.out.simple.last().map_or(Vec::new(), |s| s.words.iter().map(|w| w.text.clone()).collect());
        let words = &words[words.iter().take_while(|w| BEFORE.contains(&w.as_str())).count()..];
        // One before a command is for that command alone.
        let words = &words[words.iter().position(|w| assigned(w).is_none()).unwrap_or(0)..];
        let Some(first) = words.first() else { return };
        let mut set = |name: &str, value: &str| {
            let value = self.out.vars.get(name).map_or(value.into(), |old| either(old, value));
            self.out.vars.insert(name.into(), value);
        };
        match first.as_str() {
            "for" | "select" if words.len() > 3 => {
                let all = words[4..].iter().fold(words[3].clone(), |a, b| either(&a, b));
                set(&words[1], &all);
            }
            "for" | "select" | "read" | "mapfile" | "readarray" | "getopts" | "printf" => words[1..].iter().for_each(|w| set(w, &OPEN.to_string())),
            "source" | "." | "eval" => self.out.vars.clear(),
            "export" | "local" | "declare" | "typeset" | "readonly" => words[1..].iter().filter_map(|w| assigned(w)).for_each(|(n, v)| set(n, v)),
            _ if words.iter().all(|w| assigned(w).is_some()) => {
                for w in words {
                    let (name, value) = assigned(w).unwrap_or_default();
                    let more = w[name.len()..].starts_with('+');
                    set(name, if more { "\0" } else { value });
                }
            }
            _ => {}
        }
    }
}

/// What echo or printf prints: with blanks between, and each word on a line of its own, since printf can do that.
fn said(s: &Simple) -> Vec<String> {
    let words: Vec<&str> = s.words.iter().skip(1).map(|w| w.text.as_str()).skip_while(|w| ["-n", "-e", "-ne", "-en", "%s", "%s\\n", "--"].contains(w)).collect();
    if words.first().is_some_and(|w| w.contains("%s")) {
        // It begins again until no word is left.
        let form = words[0].replace("\\n", "\n");
        return vec![words[1..].chunks(form.matches("%s").count()).map(|some| some.iter().fold(form.clone(), |all, w| all.replacen("%s", w, 1))).collect::<Vec<_>>().join("\n")];
    }
    vec![words.join(" "), words.join("\n")]
}

// ---- what they do ----

/// Words that may stand before a command and are none.
const BEFORE: [&str; 11] = ["if", "then", "elif", "else", "while", "until", "do", "!", "{", "time", "coproc"];
/// These only show their words or look for them.
const SHOWS: [&str; 15] = ["echo", "printf", "print", "grep", "egrep", "fgrep", "rg", "ag", "which", "whence", "type", "man", "tldr", "touch", "mkdir"];
/// What ph does with words, and does not run.
const PH_SAYS: [&str; 10] = ["tell", "then", "about", "needs", "done", "find", "work", "help", "note", "view"];
/// These start the command that follows, so a name behind them is a command for sure.
const STARTS: [&str; 20] = ["env", "sudo", "doas", "command", "builtin", "exec", "nohup", "nice", "timeout", "gtimeout", "caffeinate", "stdbuf", "xargs", "gxargs", "parallel", "noglob", "nocorrect", "setsid", "arch", "ph"];
/// These give a word with blanks in it to a shell.
const HANDS_ON: [&str; 16] = ["ssh", "watch", "parallel", "su", "tmux", "screen", "ph", "script", "env", "trap", "entr", "hyperfine", "npx", "find", "fswatch", "expect"];
const SHELLS: [&str; 9] = ["sh", "bash", "zsh", "dash", "ksh", "fish", "rbash", "csh", "tcsh"];
const LANGUAGES: [&str; 13] = ["awk", "gawk", "python", "node", "deno", "bun", "ruby", "perl", "php", "osascript", "lua", "tclsh", "ipython"];
/// The commands of git itself and what is often added. Another one can be an alias, also for a push.
const GIT: &str = " stage init-db merge-ours merge-recursive merge-resolve merge-octopus merge-subtree merge-one-file receive-pack upload-archive credential-cache credential-store p4 svn add am annotate apply archive bisect blame branch bugreport bundle cat-file check-attr check-ignore check-mailmap check-ref-format checkout checkout-index cherry cherry-pick citool clean clone column commit commit-graph commit-tree config count-objects credential credential-osxkeychain daemon describe diagnose diff diff-files diff-index diff-tree difftool fast-export fast-import fetch fetch-pack filter-branch filter-repo flow fmt-merge-msg for-each-ref for-each-repo format-patch fsck fsmonitor--daemon gc get-tar-commit-id grep gui hash-object help hook imap-send index-pack init instaweb interpret-trailers lfs log ls-files ls-remote ls-tree mailinfo mailsplit maintenance merge merge-base merge-file merge-index merge-tree mergetool mktag mktree multi-pack-index mv name-rev notes pack-objects pack-refs patch-id prune pull range-diff read-tree rebase reflog refs remote repack replace replay request-pull rerere reset restore rev-list rev-parse revert rm send-email shortlog show show-branch show-index show-ref sparse-checkout stash status stripspace submodule subtree switch symbolic-ref tag unpack-file unpack-objects update-index update-ref update-server-info upload-pack var verify-commit verify-pack verify-tag version whatchanged worktree write-tree absorb delta secrets crypt ";
/// The commands of gh itself. Another one is an alias of theirs or an extension.
const GH: &str = " ext cs at agent agents agent-tasks preview agent-task attestation auth browse cache co codespace completion config copilot extensions gist gpg-key help issue label licenses org project ruleset run search secret skill ssh-key status variable version workflow pr repo release api alias extension ";

/// The program that a word names, also with its folder, in capitals (the disk of a Mac does not mind) or as =git of zsh.
fn base(w: &str) -> String {
    w.trim_start_matches('=').rsplit('/').next().unwrap_or(w).to_lowercase()
}

fn is_language(name: &str) -> bool {
    LANGUAGES.iter().any(|l| name.strip_prefix(l).is_some_and(|v| v.chars().all(|c| c.is_ascii_digit() || c == '.')))
}

/// Whether a text that cannot be read as a command has a push, or gh for an act, or GitHub's interface in it.
pub fn mentions(text: &str) -> bool {
    let text = text.to_lowercase();
    let words: Vec<&str> = text.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let has = |w: &str| words.contains(&w);
    has("git") && has("push") || has("gh") && ["repo", "release", "api", "alias"].iter().any(|w| has(w)) || text.contains("api.github") || text.contains("send-pack")
}

/// The words of a list in code that begins with one of git or gh, as in `["git", "push", name]`, from behind that word. What is no text is open.
fn listed(code: &str) -> Vec<String> {
    let list: String = code.chars().take(1000).take_while(|c| *c != ']').collect();
    let word = |w: &str| {
        let w = w.trim();
        let text = w.strip_prefix(['"', '\'']).and_then(|w| w.strip_suffix(['"', '\'']));
        text.map_or(OPEN.to_string(), String::from)
    };
    list.split(',').skip(1).filter(|w| !w.trim().is_empty()).map(word).collect()
}

/// The options of a command by their short names, and as ' ' what is none. Those in `valued` have a value, and `long` knows long names.
fn options(words: &[String], valued: &str, long: impl Fn(&str) -> Option<char>) -> Vec<(char, String)> {
    let (mut all, mut words) = (Vec::new(), words.iter());
    while let Some(w) = words.next() {
        let mut value = |had: &str| if had.is_empty() { words.next().cloned().unwrap_or_default() } else { had.trim_start_matches('=').to_string() };
        if let Some(w) = w.strip_prefix("--") {
            let name = w.split('=').next().unwrap_or(w);
            let Some(k) = long(name) else { continue };
            all.push((k, if valued.contains(k) { value(&w[name.len()..]) } else { String::new() }));
        } else if let Some(flags) = w.strip_prefix('-').filter(|f| !f.is_empty()) {
            for (n, k) in flags.char_indices() {
                if valued.contains(k) {
                    all.push((k, value(&flags[n + k.len_utf8()..])));
                    break;
                }
                all.push((k, String::new()));
            }
        } else {
            all.push((' ', w.clone()));
        }
    }
    all
}

/// Where a command runs, seen from the folder of the whole: None once that is not sure.
type Folder = Option<String>;

#[derive(Default)]
struct Found {
    act: Option<Act>,
    gone: Vec<Option<Gone>>,
    unsure: bool,
    /// The word stands somewhere in the command.
    pushes: bool,
    /// A text for GraphQL can change something: the word stands in the command, or the text comes out of a file.
    mutates: bool,
}

impl Found {
    fn does(&mut self, act: Act) {
        self.act.get_or_insert(act);
    }

    fn any(&self) -> bool {
        self.unsure || self.act.is_some() || !self.gone.is_empty()
    }

    fn judge(&mut self, text: &str, vars: &Vars, deep: usize) {
        // A text of ours in a text of theirs, or one within another without end.
        if deep > DEEP || deep == 0 && unknown(text) {
            self.unsure = true;
            return;
        }
        self.pushes |= text.contains("push");
        self.mutates |= ["mutation", "$(cat ", "$(<"].iter().any(|w| text.contains(w));
        let l = lex(text, vars, deep);
        if l.lost || l.broken && mentions(text) {
            self.unsure = true;
        }
        for i in &l.inner {
            self.judge(i, &l.vars, deep + 1);
        }
        // Only a `cd` before all else surely holds for what follows.
        let sets = |names: &[&str]| l.simple.iter().flat_map(|s| s.words.iter()).any(|w| names.iter().any(|v| w.text.starts_with(v)));
        // By the first git takes settings from the variables, and by the others another repository.
        let set = sets(&["GIT_CONFIG_COUNT=", "GIT_CONFIG_KEY", "GIT_CONFIG_PARAMETERS="]);
        let moved = sets(&["GIT_DIR=", "GIT_WORK_TREE=", "GIT_NAMESPACE=", "CDPATH=", "set-url"]);
        let (mut folder, mut leads) = (if l.nested || moved || deep > 0 { None } else { Some(String::new()) }, true);
        for k in 0..l.simple.len() {
            let words = &l.simple[k].words;
            if words.is_empty() {
                continue;
            }
            if ["cd", "pushd", "popd"].contains(&words[0].text.as_str()) {
                let to = words.get(1).filter(|w| words.len() == 2 && leads && !unknown(&w.text) && !w.text.starts_with(['-', '~']));
                folder = folder.zip(to).map(|(f, t)| join(&f, &t.text));
                continue;
            }
            leads = false;
            self.simple(&l, k, text, folder.clone(), set, deep);
        }
        // What stands in a script is known if this very command writes it and then runs it. A few are looked at, or a long command takes too long.
        let starts = |w: &str| assigned(w).is_some() || w.starts_with(|c: char| c == '-' || c.is_ascii_digit()) || ["source", ".", "heavy"].contains(&w) || [&SHELLS[..], &STARTS, &BEFORE].iter().any(|all| all.contains(&base(w).as_str()));
        for k in (0..l.simple.len()).filter(|k| !l.simple[*k].writes.is_empty()).take(50) {
            let (s, file) = (&l.simple[k], base(&l.simple[k].writes[0].text));
            if !unknown(&file) && l.simple[k + 1..].iter().any(|s| s.words.iter().find(|w| !starts(&w.text)).is_some_and(|w| base(&w.text) == file)) {
                let text = if s.words.first().is_some_and(|w| ["echo", "printf"].contains(&w.text.as_str())) { said(s) } else { Self::input(&l, k) };
                // One for another language is no text for a shell.
                text.iter().filter(|t| !t.starts_with(OPEN) && (!t.starts_with("#!") || t.lines().next().is_some_and(|l| l.contains("sh")))).for_each(|t| self.judge(t, &l.vars, deep + 1));
            }
        }
    }

    /// What the command before gives this one to read, in each way that it can be meant. OPEN if nobody knows.
    fn input(l: &Lexed, k: usize) -> Vec<String> {
        let s = &l.simple[k];
        if let Some(i) = &s.input {
            return vec![i.clone()];
        }
        if !s.piped || k == 0 {
            return vec![OPEN.into()];
        }
        let before = &l.simple[k - 1];
        match before.words.first().map(|w| w.text.as_str()) {
            Some("echo" | "printf") => said(before),
            Some("cat" | "tee") => Self::input(l, k - 1),
            _ => vec![OPEN.into()],
        }
    }

    fn simple(&mut self, l: &Lexed, k: usize, whole: &str, folder: Folder, set: bool, deep: usize) {
        let s = &l.simple[k];
        let first = s.words.iter().take_while(|w| BEFORE.contains(&w.text.as_str()) || assigned(&w.text).is_some()).count();
        let mut words: Vec<String> = s.words[first..].iter().map(|w| w.text.clone()).collect();
        let Some(name) = words.first().map(|w| base(w)) else { return };
        if SHOWS.contains(&name.as_str()) || name == "command" && words.get(1).is_some_and(|w| w == "-v" || w == "-V") || name == "ph" && words.get(1).is_some_and(|w| PH_SAYS.contains(&w.as_str())) {
            return;
        }
        if name.ends_with("xargs") || name == "parallel" || name == "find" {
            // What it reads comes in the place of a sign, or behind the last word.
            let sign = words.iter().enumerate().find_map(|(n, w)| match w.as_str() {
                "-I" | "-J" => words.get(n + 1).cloned(),
                w => w.strip_prefix("-I").map(String::from),
            });
            let sign = sign.unwrap_or("{}".into());
            let had = words.contains(&sign);
            words.iter_mut().for_each(|w| *w = w.replace(&sign, "\0"));
            if !had && name != "find" {
                words.push(OPEN.into());
            }
        }
        if name == "alias" {
            words[1..].iter().filter_map(|w| w.split_once('=')).for_each(|(_, v)| self.judge(v, &l.vars, deep + 1));
            return;
        }
        // For an agent the words of ph are a task, and not a command.
        let of = |n: usize, names: &[&str]| names.contains(&base(&words[n]).as_str());
        let agent = (1..words.len()).find(|n| of(*n, &["claude", "codex", "copilot"]) && !["-n", "-c", "-C", "--pane", "--right", "--below"].contains(&words[n - 1].as_str()));
        let first = agent.is_some_and(|a| !(1..a).any(|n| of(n, &["git", "gh", "hub", "curl"]) || of(n, &SHELLS)));
        let task = name == "ph" && !words.iter().any(|w| w == "--shell") && words.get(1).is_some_and(|w| w == "quick" || w != "heavy" && first);
        if task {
            return;
        }
        if HANDS_ON.contains(&name.as_str()) {
            for w in words[1..].iter().filter(|w| w.contains(char::is_whitespace)) {
                self.judge(["-S", "-c", "--command="].iter().find_map(|o| w.strip_prefix(o)).unwrap_or(w), &l.vars, deep + 1);
            }
        }
        // Behind sudo, xargs and the like the first word that is no option, no number and no NAME=value is the program.
        let value = |n: usize| ["-u", "-g", "-I", "-J", "-s", "-k"].contains(&words[n - 1].as_str());
        let begins = |n: usize| !words[n].starts_with(|c: char| c == '-' || c.is_ascii_digit()) && assigned(&words[n]).is_none() && !value(n) && words[n] != "heavy" && !STARTS.contains(&base(&words[n]).as_str());
        let program = if STARTS.contains(&name.as_str()) { (1..words.len()).find(|n| begins(*n)).unwrap_or(0) } else { 0 };
        if SHOWS.contains(&base(&words[program]).as_str()) {
            return;
        }
        // The program itself is not known, but what stands behind it is.
        if base(&words[program]).starts_with([OPEN, MILD]) {
            let rest = &words[program + 1..];
            let mut as_if = Found { mutates: self.mutates, ..Found::default() };
            as_if.git(rest, None, set, false, l, deep);
            as_if.gh(rest, &Self::input(l, k), false);
            rest.windows(2).filter(|w| w[0].starts_with('-') && w[0].ends_with('c')).for_each(|w| as_if.judge(&w[1], &l.vars, deep + 1));
            self.unsure |= as_if.any() || words.len() == 1 && mentions(whole);
        }
        if name == "ssh" && !words.iter().any(|w| w.contains(char::is_whitespace)) {
            Self::input(l, k).iter().filter(|t| !t.starts_with(OPEN)).for_each(|t| self.judge(t, &l.vars, deep + 1));
        }
        for i in 0..words.len() {
            let (name, rest) = (base(&words[i]), &words[i + 1..]);
            let sure = i == 0 || i == program;
            match name.as_str() {
                "git" | "hub" => return self.git(rest, if i == 0 { folder } else { None }, set, sure, l, deep),
                "gh" => return self.gh(rest, &Self::input(l, k), sure),
                "curl" | "curlie" => return self.curl(rest, &Self::input(l, k), whole),
                "wget" | "http" | "https" | "xh" | "xhs" if sure => {
                    let writes = |w: &String| ["--method", "--post", "--body"].iter().any(|o| w.starts_with(o)) || name != "wget" && (["POST", "PUT", "PATCH", "DELETE"].contains(&w.to_uppercase().as_str()) || w.contains('=') && !w.contains("==") && !w.starts_with(['-', 'h']));
                    self.unsure |= rest.iter().any(|w| api_path(w).is_some()) && rest.iter().any(writes);
                    return;
                }
                "eval" => return self.judge(&rest.join(" "), &l.vars, deep + 1),
                n if n.starts_with("git-") && n.len() > 4 && sure => {
                    let as_git: Vec<String> = [n[4..].to_string()].into_iter().chain(rest.iter().cloned()).collect();
                    return self.git(&as_git, folder, set, false, l, deep);
                }
                n if SHELLS.contains(&n) && (sure || s.input.is_some() || rest.iter().any(|w| w.starts_with('-') && w.ends_with(['c', 's']))) => return self.shell(rest, l, k, whole, deep),
                "source" | "." if i == 0 => return self.printed(l, deep),
                n if is_language(n) && (sure || s.input.is_some() || rest.iter().any(|w| ["-c", "-e", "-"].contains(&w.as_str()))) => {
                    let code = rest.iter().filter(|w| w.contains(|c: char| c.is_whitespace() || c == '(' || c == '`')).chain(s.input.iter());
                    return self.code(&code.cloned().collect::<Vec<_>>().join("\n"), n, l, deep);
                }
                _ => {}
            }
        }
    }

    /// Code for another language, which can start git or gh, or write to GitHub's interface. Its texts are read, and not what it does with them.
    fn code(&mut self, code: &str, language: &str, l: &Lexed, deep: usize) {
        if !mentions(code) {
            return;
        }
        let low = code.to_lowercase();
        let has = |all: &[&str]| all.iter().any(|w| low.contains(w));
        let calls = has(&["requests.", "urlopen", "request(", "fetch(", "http.client", "net::http", "axios", "httpx"]);
        self.unsure |= low.contains("api.github") && calls && has(&["post", "\"put", "'put", "patch", "delete", "data="]);
        if !has(&["subprocess", "system", "popen", "exec", "spawn", "shell script", "`", "%x", "qx", "sh(", "run("]) {
            return;
        }
        // A text of several rows is one for a shell only where the code starts one.
        let rows = has(&["shell=true", "system(", "execsync"]);
        let mut of = Found::default();
        // In Python a ` is only a sign in a text.
        for (at, _) in code.match_indices(['"', '\'', '`']).filter(|q| q.1 != "`" || !language.contains("python")) {
            let sign = &code[at..at + 1];
            let whole = code[at + 1..].split(sign).next().unwrap_or("");
            let text = whole.replace(['{', '%'], "\0");
            if whole.contains('\n') {
                if rows && mentions(whole) {
                    of.judge(&text, &l.vars, deep + 1);
                }
                continue;
            }
            match base(whole.split_whitespace().next().unwrap_or("")).as_str() {
                "git" if !whole.contains(' ') => of.git(&listed(&code[at..]), None, false, false, l, deep),
                "gh" if !whole.contains(' ') => of.gh(&listed(&code[at..]), &[], false),
                "git" | "gh" | "cd" | "sh" | "bash" | "zsh" | "env" | "sudo" => of.judge(&text, &l.vars, deep + 1),
                _ => {}
            }
        }
        self.unsure |= of.any();
    }

    /// A shell that runs what a <( ) prints.
    fn printed(&mut self, l: &Lexed, deep: usize) {
        for i in &l.inner {
            for s in lex(i, &l.vars, deep + 1).simple.iter().filter(|s| s.words.first().is_some_and(|w| ["echo", "printf"].contains(&w.text.as_str()))) {
                said(s).iter().for_each(|t| self.judge(t, &l.vars, deep + 1));
            }
        }
    }

    fn shell(&mut self, words: &[String], l: &Lexed, k: usize, whole: &str, deep: usize) {
        let (mut i, mut command, mut reads) = (0, false, false);
        while let Some(w) = words.get(i).filter(|w| w.starts_with(['-', '+']) && w.len() > 1) {
            i += 1;
            if !w.starts_with("--") {
                command |= w.contains('c');
                reads |= w.contains('s');
                i += w.ends_with(['o', 'O']) as usize;
            } else if ["--rcfile", "--init-file"].contains(&w.as_str()) {
                i += 1;
            }
        }
        match words.get(i) {
            Some(w) if command => {
                self.unsure |= w.starts_with(OPEN) && mentions(whole);
                self.judge(w, &l.vars, deep + 1);
            }
            Some(w) if *w == OPEN.to_string() => self.printed(l, deep),
            // What stands in a script is not known here (judge).
            Some(w) if !reads && w != "-" && w != "/dev/stdin" => {}
            _ => Self::input(l, k).iter().filter(|t| !t.starts_with(OPEN)).for_each(|t| self.judge(t, &l.vars, deep + 1)),
        }
    }

    // ---- git ----

    /// A setting that makes a push of any plain one: whether it forces. An alias is read as the command that it stands for.
    fn setting(&mut self, key: &str, value: &str, l: &Lexed, deep: usize) -> bool {
        let key = key.to_lowercase();
        if key.starts_with("alias.") {
            let mut of = Found::default();
            of.judge(&value.strip_prefix('!').map_or(format!("git {value}"), String::from), &l.vars, deep + 1);
            self.unsure |= of.any();
        }
        key.starts_with(OPEN) || key.starts_with("remote.") && (key.ends_with(".mirror") && value != "false" || key.ends_with(".push") && value.starts_with(['+', ':', OPEN]))
    }

    fn git(&mut self, words: &[String], mut folder: Folder, set: bool, sure: bool, l: &Lexed, deep: usize) {
        let (mut i, mut forced) = (0, false);
        while let Some(w) = words.get(i).filter(|w| w.starts_with('-')) {
            let value = words.get(i + 1).cloned().unwrap_or_default();
            i += 1;
            match w.as_str() {
                "-C" => folder = folder.filter(|_| !unknown(&value) && !value.starts_with('~')).map(|f| join(&f, &value)),
                "-c" | "--config-env" => {
                    let (key, v) = value.split_once('=').unwrap_or((&value, "true"));
                    forced |= self.setting(key, v, l, deep) || w != "-c" && key.starts_with("remote.");
                }
                "--git-dir" | "--work-tree" | "--namespace" | "--super-prefix" | "--attr-source" => folder = None,
                w => {
                    self.unsure |= w.starts_with("--config-env=");
                    if w.starts_with("--git-dir") || w.starts_with("--namespace") {
                        folder = None;
                    }
                    continue;
                }
            }
            i += 1;
        }
        let Some(sub) = words.get(i) else { return };
        let rest = &words[i + 1..];
        match sub.as_str() {
            "push" | "send-pack" | "http-push" => {
                self.unsure |= set;
                self.push(rest, folder, forced);
            }
            "config" => {
                let plain: Vec<&String> = rest.iter().filter(|w| !w.starts_with('-') && !["set", "add"].contains(&w.as_str())).collect();
                if let [key, value, ..] = plain[..] {
                    self.unsure |= self.setting(key, value, l, deep);
                }
            }
            "remote" => self.unsure |= rest.iter().any(|w| w.starts_with("--mirror") && w != "--mirror=fetch"),
            // These run a command for each of something.
            "submodule" | "rebase" | "bisect" | "filter-branch" | "for-each-repo" => {
                for w in rest.iter().filter(|w| w.contains(char::is_whitespace)) {
                    self.judge(w.strip_prefix("--exec=").or(w.strip_prefix("-x")).unwrap_or(w), &l.vars, deep + 1);
                }
                if let Some(n) = rest.iter().position(|w| ["git", "gh"].contains(&base(w).as_str())) {
                    if base(&rest[n]) == "git" { self.git(&rest[n + 1..], None, set, sure, l, deep) } else { self.gh(&rest[n + 1..], &[], sure) }
                }
            }
            s if GIT.contains(&format!(" {s} ")) => {}
            // As in a function that hands its words to git: what those are stands elsewhere in the command.
            s if s.starts_with(OPEN) => self.unsure |= sure && self.pushes,
            s => self.unsure |= sure && (s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == MILD)),
        }
    }

    fn push(&mut self, words: &[String], folder: Folder, mut force: bool) {
        // git takes the beginning of a long option for the whole.
        let short_for = |w: &str, whole: &str, least: usize| w.len() >= least && whole.starts_with(w);
        let (mut i, mut delete, mut prune, mut plain) = (0, false, false, Vec::new());
        while let Some(w) = words.get(i) {
            i += 1;
            if let Some(long) = w.strip_prefix("--") {
                let name = long.split('=').next().unwrap_or(long);
                force |= name.starts_with("force") || short_for(name, "force", 1) || short_for(name, "mirror", 1);
                delete |= short_for(name, "delete", 2);
                prune |= short_for(name, "prune", 2);
                self.unsure |= unknown(name);
                i += ["repo", "receive-pack", "exec", "push-option", "recurse-submodules"].contains(&long) as usize;
            } else if let Some(short) = w.strip_prefix('-') {
                let (flags, value) = short.split_once('o').map_or((short, None), |(f, v)| (f, Some(v)));
                force |= flags.contains('f');
                delete |= flags.contains('d');
                self.unsure |= unknown(flags);
                i += (value == Some("")) as usize;
            } else {
                plain.push(w.as_str());
            }
        }
        force |= plain.iter().any(|w| w.starts_with('+'));
        if force {
            return self.does(Act::ForcePush);
        }
        if prune {
            self.gone.push(None);
        }
        let refs = plain.get(1..).unwrap_or_default();
        self.unsure |= plain.iter().enumerate().any(|(n, w)| w.starts_with(OPEN) && !(delete && n > 0));
        let gone: Vec<&str> = refs.iter().filter_map(|r| if delete { Some(*r) } else { r.strip_prefix(':').filter(|r| !r.is_empty()) }).collect();
        // A tag is no branch.
        let gone: Vec<&str> = gone.iter().map(|r| r.strip_prefix("refs/heads/").or(r.strip_prefix("heads/")).unwrap_or(r)).filter(|r| !r.starts_with("refs/")).collect();
        if gone.is_empty() {
            return;
        }
        let known = !unknown(&plain.concat()) && gone.iter().all(|r| !r.contains([':', '*', '?', '[']));
        self.gone.push(folder.filter(|_| known).map(|folder| Gone { folder, remote: plain[0].into(), branches: gone.iter().map(|r| r.to_string()).collect() }));
    }

    // ---- gh and GitHub's interface ----

    fn gh(&mut self, words: &[String], input: &[String], sure: bool) {
        let mut all = Vec::new();
        let mut i = 0;
        while let Some(w) = words.get(i) {
            i += 1;
            if ["-R", "--repo", "--hostname"].contains(&w.as_str()) { i += 1 } else { all.push(w.as_str()) }
        }
        let mut plain = all.iter().filter(|w| !w.starts_with('-'));
        let (group, what) = (plain.next().copied().unwrap_or(""), plain.next().copied().unwrap_or(""));
        let has = |o: &str| all.iter().any(|w| w.split('=').next() == Some(o) && !w.ends_with("=false"));
        let short = |c: char| all.iter().any(|w| w.starts_with('-') && !w.starts_with("--") && w[1..].chars().take_while(|x| x.is_ascii_alphabetic() && *x != 'c' && *x != 't').any(|x| x == c));
        // Behind an option it could be the value of that.
        if all.last().is_some_and(|w| *w == "--help" || *w == "-h") && all.iter().rev().nth(1).is_none_or(|w| !w.starts_with('-')) {
            return;
        }
        match (group, what) {
            ("api", _) => self.gh_api(words, input),
            ("repo", "edit") if all.iter().any(|w| w.starts_with("--visibility")) => self.does(Act::Visibility),
            ("repo", "create" | "new") if has("--public") => self.does(Act::PublicRepo),
            ("repo", "create" | "new") if has("--private") || has("--internal") => {}
            // A copy of a public one is public too.
            ("repo", "create" | "new" | "fork") => self.unsure = true,
            ("repo", "delete") => self.does(Act::DeleteRepo),
            ("repo", "sync") if has("--force") => self.does(Act::ForcePush),
            ("release", "create" | "new") => self.does(Act::Release),
            ("release", "edit") if all.iter().any(|w| w.starts_with("--draft=") && *w != "--draft=true") => self.does(Act::Release),
            ("release", "delete") => self.does(Act::DeleteRelease),
            ("pr", "close") if has("--delete-branch") || short('d') => self.gone.push(None),
            ("alias", "set" | "import") => self.unsure = true,
            ("repo" | "release", w) if w.starts_with(OPEN) => self.unsure = true,
            ("extension" | "extensions" | "ext", "exec") => self.unsure |= sure,
            // An extension for pull requests that stand on each other: these only look or move here.
            ("stack", "view" | "up" | "down" | "top" | "bottom" | "checkout") => {}
            // It pushes a branch that is given by its name, and only registers a pull request that is there.
            ("stack", "link") if all[2..].iter().all(|w| w.parse::<u32>().is_ok() || w.starts_with("https://") && w.contains("/pull/")) => {}
            (g, "list" | "view" | "status" | "diff" | "checks") if unknown(g) => {}
            (g, _) => self.unsure |= sure && !g.is_empty() && !GH.contains(&format!(" {g} ")),
        }
    }

    fn gh_api(&mut self, words: &[String], input: &[String]) {
        let long = |w: &str| match w {
            "method" => Some('X'),
            "raw-field" => Some('f'),
            "field" => Some('F'),
            "input" => Some('<'),
            "header" => Some('H'),
            "jq" | "template" | "preview" | "cache" | "hostname" => Some('q'),
            _ => None,
        };
        let (mut method, mut path, mut body) = (None, None, Vec::new());
        // The first word is `api` itself.
        for (key, value) in options(words, "XfFHqtp<", long).into_iter().skip_while(|o| o.1 == "api") {
            match key {
                'X' => method = Some(value.to_uppercase()),
                'F' if value.split_once('=').is_some_and(|(k, v)| v.starts_with('@') && k == "query") => body.push(OPEN.to_string()),
                'F' | 'f' => body.push(value),
                '<' if value == "-" => body.extend(input.iter().cloned()),
                '<' => body.push(OPEN.into()),
                'H' => self.unsure |= value.to_lowercase().contains("method-override"),
                ' ' => drop(path.get_or_insert(value)),
                _ => {}
            }
        }
        let method = method.unwrap_or(if body.is_empty() { "GET" } else { "POST" }.into());
        let path = path.unwrap_or_default();
        self.call(&method, api_path(&path).as_deref().unwrap_or(&path), &body);
    }

    fn curl(&mut self, words: &[String], input: &[String], whole: &str) {
        let long = |w: &str| match w {
            "get" => Some('G'),
            "head" => Some('I'),
            "config" => Some('K'),
            "url" => Some(' '),
            "header" => Some('H'),
            "upload-file" => Some('T'),
            w if w.starts_with("data") || w.starts_with("form") || w == "json" => Some('d'),
            // curl takes the beginning of a long option for the whole.
            w if w.len() > 3 && "request".starts_with(w) => Some('X'),
            _ => None,
        };
        let (mut method, mut body, mut urls, mut get, mut file) = (None, Vec::new(), Vec::new(), false, false);
        for (key, value) in options(words, " AbcCdDeEFhHKmoPQrtTuUwxXyYz", long) {
            match key {
                'X' => method = Some(value.to_uppercase()),
                'd' | 'F' if value == "@-" => body.extend(input.iter().cloned()),
                'd' | 'F' if value.starts_with('@') => body.push(OPEN.into()),
                'd' | 'F' => body.push(value),
                'T' => {
                    method.get_or_insert("PUT".into());
                    body.push(OPEN.into());
                }
                'G' | 'I' => get = true,
                'K' => file = true,
                'H' => self.unsure |= value.to_lowercase().contains("method-override"),
                ' ' => urls.push(value),
                _ => {}
            }
        }
        let github = whole.to_lowercase().contains("github");
        self.unsure |= file && github;
        let method = method.unwrap_or(if get || body.is_empty() { "GET" } else { "POST" }.into());
        let known: Vec<String> = urls.iter().filter_map(|u| api_path(u)).collect();
        for u in &known {
            self.call(&method, u, &body);
        }
        if known.is_empty() && github {
            urls.iter().filter(|u| u.starts_with(OPEN)).for_each(|u| self.call(&method, u, &body));
        }
    }

    /// One request to GitHub's interface.
    fn call(&mut self, method: &str, path: &str, body: &[String]) {
        if ["GET", "HEAD", "OPTIONS"].contains(&method) {
            return;
        }
        let path = path.split(['?', '#']).next().unwrap_or("").to_lowercase().replace("{owner}", "owner").replace("{repo}", "repo").replace("{branch}", "branch");
        if path.contains(['%', '{', '[']) || path.contains("/.") {
            self.unsure = true;
            return;
        }
        // As key:value, whether they came as fields or as JSON.
        let body: String = body.iter().map(|b| if b.trim_start().starts_with(['{', '[']) { b.clone() } else { b.replacen('=', ":", 1).replace('&', ",") }).collect::<Vec<_>>().join(",");
        let secret = body.contains("\\u");
        let body: String = body.to_lowercase().chars().filter(|c| !c.is_whitespace() && !['"', '\'', '\\'].contains(c)).collect();
        let secret = secret || body.starts_with(OPEN) || body.contains(",\0") || body.contains("{\0");
        let says = |w: &str| body.contains(w);
        let mut at: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        const TOP: [&str; 5] = ["repos", "repositories", "user", "orgs", "graphql"];
        if at.len() > 1 && at[0].starts_with(OPEN) && TOP.contains(&at[1]) {
            at.remove(0);
        }
        if at.first() == Some(&"repositories") {
            // By its number: that is owner and name in one.
            at.splice(..1, ["repos", "by-number"]);
        } else if at.first() == Some(&"repos") && at.get(1).is_some_and(|r| unknown(r)) && at.get(2).is_none_or(|w| ["releases", "git", "generate", "forks", "issues", "pulls", "actions", "contents", "branches"].contains(w)) {
            // One variable for owner and name.
            at.insert(1, "owner");
        }
        let any = unknown(method);
        let is = |m: &str| any || method == m;
        match at[..] {
            ["graphql"] => {
                let acts = ["updateref", "deleteref", "createrepository", "clonetemplaterepository", "updaterepository", "deleterepository"].iter().any(|w| says(w));
                self.unsure |= secret || says("mutation") && acts || self.mutates && (says("query:\0") || says("query:\u{1}"));
            }
            ["repos", _, _] if method == "DELETE" => self.does(Act::DeleteRepo),
            ["repos", _, _] => match says("visibility:") || says("private:") {
                true => self.does(Act::Visibility),
                false => self.unsure |= secret || any,
            },
            ["repos", _, _, "releases"] if is("POST") => self.does(Act::Release),
            ["repos", _, _, "releases", id] if is("DELETE") && id != "assets" => self.does(Act::DeleteRelease),
            ["repos", _, _, "releases", _] if is("PATCH") => match says("draft:") && !says("draft:true") {
                true => self.does(Act::Release),
                false => self.unsure |= secret,
            },
            ["repos", _, _, "git", "refs", "tags", ..] if is("DELETE") => {}
            ["repos", _, _, "git", "refs", ..] if is("DELETE") => self.gone.push(None),
            ["repos", _, _, "git", "refs", ..] if is("PATCH") => match says("force:") && !says("force:false") {
                true => self.does(Act::ForcePush),
                false => self.unsure |= secret,
            },
            ["user", "repos"] | ["orgs", _, "repos"] | ["repos", _, _, "generate"] if is("POST") => {
                if says("private:false") || says("visibility:public") || !secret && !says("private:") && !says("visibility:") {
                    self.does(Act::PublicRepo);
                } else if !["private:true", "private:1", "visibility:private", "visibility:internal"].iter().any(|w| says(w)) {
                    self.unsure = true;
                }
            }
            ["repos", _, _, "forks"] if is("POST") => self.unsure = true,
            ["repos", _, _, what, ..] => self.unsure |= what.starts_with(OPEN),
            ["repos", ..] => self.unsure = true,
            [first, ..] => self.unsure |= first.starts_with(OPEN),
            [] => {}
        }
    }
}

fn join(folder: &str, to: &str) -> String {
    std::path::Path::new(folder).join(to).to_string_lossy().into_owned()
}

/// The path of an address of GitHub's interface, also of one that a company runs itself.
fn api_path(url: &str) -> Option<String> {
    let low = url.to_lowercase();
    let rest = low.split_once("://").map_or(low.as_str(), |r| r.1);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.rsplit('@').next().unwrap_or(host);
    if !host.contains("github") {
        return None;
    }
    let own = path.strip_prefix("api/v3/").or(path.strip_prefix("api/").filter(|p| p.starts_with("graphql")));
    own.or(Some(path).filter(|_| host.starts_with("api.") || host.starts_with("uploads."))).map(String::from)
}
