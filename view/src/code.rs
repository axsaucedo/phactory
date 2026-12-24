// Colours for code, by a few rules that hold for most languages: comments,
// strings, numbers, words that a language keeps for itself. No grammar, so it is
// wrong now and then; a crate that has them (syntect) would
// add 1.4 MB and 50 crates to a program of 0.8 MB and 10. Lines of a diff have the colour of what they do.
use crate::page::Rgb;

const KEYWORDS: &str = " as async await bool break case catch class const continue def defer del do done dyn elif else elseif end enum esac except export extends extern false False fi final finally fn for from func function global go if impl import in interface is lambda let local loop match mod module move mut new nil None not null or package pass private pub public raise range ref return select self Self static struct super switch then this throw trait true True try type typeof undefined unless unsafe until use var void when where while with yield and ";

const STRING: Rgb = (158, 222, 172);
const NUMBER: Rgb = (255, 190, 120);
const COMMENT: Rgb = (128, 122, 150);
const MINUS: Rgb = (255, 122, 140);
const HEAD: Rgb = (110, 190, 255);

pub struct Lines {
    line: &'static str,
    block: bool,
    diff: bool,
    none: bool,
    keyword: Rgb,
    /// Inside `/* */`, which can go over lines.
    inside: bool,
}

impl Lines {
    pub fn new(language: &str, keyword: Rgb) -> Lines {
        let l = language.split([',', ' ', '{']).next().unwrap_or("").to_lowercase();
        let line = match l.as_str() {
            "sh" | "bash" | "zsh" | "shell" | "console" | "python" | "py" | "ruby" | "rb" | "toml" | "yaml" | "yml" | "make" | "makefile" | "perl" | "r" | "conf" | "ini" | "dockerfile" => "#",
            "sql" | "lua" | "haskell" | "hs" => "--",
            _ => "//",
        };
        Lines { line, block: line == "//", diff: matches!(l.as_str(), "diff" | "patch"), none: matches!(l.as_str(), "" | "text" | "txt" | "mermaid" | "output"), keyword, inside: false }
    }

    /// The pieces of the next line, those with no colour of their own with none.
    pub fn next(&mut self, l: &str) -> Vec<(String, Option<Rgb>)> {
        if self.diff {
            let c = match l.as_bytes() {
                [b'+', ..] => Some(STRING),
                [b'-', ..] => Some(MINUS),
                [b'@', b'@', ..] => Some(HEAD),
                _ => None,
            };
            return vec![(l.into(), c)];
        }
        let mut out: Vec<(String, Option<Rgb>)> = Vec::new();
        let mut rest = l;
        let mut before = ' ';
        while let Some(c) = rest.chars().next() {
            let word = |f: &dyn Fn(char) -> bool| rest.find(|c| !f(c)).unwrap_or(rest.len());
            let (n, colour) = if self.none {
                (rest.len(), None)
            } else if self.inside || (self.block && rest.starts_with("/*")) {
                let end = rest.find("*/").map(|i| i + 2);
                self.inside = end.is_none();
                (end.unwrap_or(rest.len()), Some(COMMENT))
            } else if rest.starts_with(self.line) && (self.line != "#" || before.is_whitespace()) {
                (rest.len(), Some(COMMENT))
            } else if matches!(c, '"' | '\'' | '`') {
                let mut escaped = false;
                let end = rest.char_indices().skip(1).find(|(_, x)| {
                    let end = *x == c && !escaped;
                    escaped = *x == '\\' && !escaped;
                    end
                });
                match end {
                    Some((i, _)) => (i + 1, Some(STRING)),
                    None => (1, None), // an apostrophe, or a lifetime
                }
            } else if c.is_ascii_digit() {
                (word(&|c| c.is_ascii_alphanumeric() || c == '.' || c == '_'), Some(NUMBER))
            } else if c.is_alphabetic() || c == '_' {
                let n = word(&|c| c.is_alphanumeric() || c == '_');
                (n, KEYWORDS.contains(&format!(" {} ", &rest[..n])).then_some(self.keyword))
            } else {
                (c.len_utf8(), None)
            };
            match out.last_mut().filter(|o| o.1 == colour) {
                Some(o) => o.0 += &rest[..n],
                None => out.push((rest[..n].into(), colour)),
            }
            before = rest[..n].chars().last().unwrap_or(' ');
            rest = &rest[n..];
        }
        out
    }
}
