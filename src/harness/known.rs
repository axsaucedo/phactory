// What the lead knows: plain Markdown in ~/.ph/lead, which the owner reads and edits as any
// other file. It is the lead's only memory: every wake begins from these files and from
// ph, so nothing is lost with a restart. The state of a session is never written here,
// since ph has it.
use crate::client;
use crate::temp::local;
use std::fs;
use std::io::Write;

/// How the lead works. Built in, and not CLAUDE.md in the folder: that one is for Claude Code
/// itself as the lead, which has the same folder and other hands.
pub const LEAD: &str = include_str!("lead.md");
const TASKS: &str = "# Tasks\n\n## Now\n\n## Next\n\n## Waits for you\n\n## Done\n";
/// What the lead may write. Nothing else on the disk.
const OWN: [&str; 3] = ["rules.md", "tasks.md", "learned.md"];

pub fn dir() -> String {
    format!("{}/lead", client::dir())
}

pub fn setup() -> Result<(), String> {
    let d = dir();
    fs::create_dir_all(format!("{d}/days")).map_err(|e| format!("cannot make {d}: {e}"))?;
    for (name, text) in [("rules.md", "# Rules\n"), ("tasks.md", TASKS), ("learned.md", "# Learned\n")] {
        let path = format!("{d}/{name}");
        if !std::path::Path::new(&path).exists() {
            fs::write(&path, text).map_err(|e| format!("cannot write {path}: {e}"))?;
        }
    }
    Ok(())
}

pub fn read(name: &str) -> String {
    fs::read_to_string(format!("{}/{name}", dir())).unwrap_or_default()
}

/// The lines under a heading of tasks.md, without their dash.
pub fn tasks(tasks: &str, under: &str) -> Vec<String> {
    let after = tasks.lines().skip_while(|l| l.strip_prefix("## ") != Some(under)).skip(1);
    after.take_while(|l| !l.starts_with("## ")).filter_map(|l| l.strip_prefix("- ")).map(String::from).collect()
}

/// Add a line, or put it in the place of the one that has `old` in it; an empty text only
/// takes that one out. In tasks.md it goes under the heading `under`.
pub fn change(file: &str, under: &str, old: &str, text: &str) -> Result<String, String> {
    if !OWN.contains(&file) {
        return Err(format!("the lead writes only {}", OWN.join(", ")));
    }
    let all = read(file);
    let mut lines: Vec<String> = all.lines().map(String::from).collect();
    let mut at = lines.len();
    if !old.is_empty() {
        at = lines.iter().position(|l| l.starts_with("- ") && l.contains(old)).ok_or_else(|| format!("no line in {file} has {old:?}"))?;
        lines.remove(at);
    }
    if file == "tasks.md" && (old.is_empty() || !under.is_empty()) {
        let head = format!("## {}", if under.is_empty() { "Next" } else { under });
        let i = lines.iter().position(|l| *l == head).ok_or_else(|| format!("tasks.md has no heading {head:?}"))?;
        at = lines[i + 1..].iter().position(|l| l.starts_with("## ")).map_or(lines.len(), |n| i + 1 + n);
        let from = i + 1 + lines.get(i + 1).is_some_and(|l| l.is_empty()) as usize;
        while at > from && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
    }
    // One line, whatever the model wrote.
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = text.trim_start_matches("- ");
    if !text.is_empty() {
        lines.insert(at, format!("- {text}"));
        if lines.get(at + 1).is_some_and(|l| l.starts_with('#')) {
            lines.insert(at + 1, String::new());
        }
    }
    let path = format!("{}/{file}", dir());
    fs::write(format!("{path}.tmp"), lines.join("\n") + "\n").and_then(|_| fs::rename(format!("{path}.tmp"), &path)).map_err(|e| format!("cannot write {path}: {e}"))?;
    Ok(format!("{file} is changed"))
}

fn append(path: &str, line: &str) -> Result<(), String> {
    let f = fs::OpenOptions::new().create(true).append(true).open(path);
    f.and_then(|mut f| writeln!(f, "{line}")).map_err(|e| format!("cannot write {path}: {e}"))
}

/// A line in the file of the day: who (you, lead or ph) said or did what.
pub fn day(who: &str, text: &str) {
    let path = format!("{}/days/{}.md", dir(), local(c"%Y-%m-%d"));
    let _ = append(&path, &format!("- {} {who}: {}", local(c"%H:%M"), text.trim().replace('\n', "\n  ")));
}

/// The last lines of the days, the latest last: the conversation, also after a restart.
pub fn said(most: usize) -> Vec<(String, String)> {
    let mut days: Vec<_> = fs::read_dir(format!("{}/days", dir())).into_iter().flatten().flatten().map(|e| e.path()).collect();
    days.sort();
    let mut out: Vec<(String, String)> = Vec::new();
    for l in days.iter().rev().take(2).rev().flat_map(|p| fs::read_to_string(p).unwrap_or_default().lines().map(String::from).collect::<Vec<_>>()) {
        let who = l.strip_prefix("- ").and_then(|l| l.get(6..)).and_then(|l| l.split_once(": ")).filter(|(w, _)| ["you", "lead", "ph"].contains(w));
        match (who, out.last_mut()) {
            (Some((w, t)), _) => out.push((w.into(), t.into())),
            (None, Some(last)) => last.1 += &format!("\n{}", l.trim_start()),
            _ => {}
        }
    }
    out.split_off(out.len().saturating_sub(most))
}

pub fn mandate() -> String {
    fs::read_to_string(format!("{}/mandate.md", client::dir())).unwrap_or_default()
}

/// Line N of the owner's mandate, if he names the lead as one who may use it.
pub fn mandate_line(n: &str) -> Result<String, String> {
    let all = mandate();
    let who = all.lines().find(|l| l.trim_start_matches('*').starts_with("Who:")).unwrap_or_default().to_lowercase();
    if !who.contains("the lead") {
        return Err("refused: the Who line of ~/.ph/mandate.md does not name the lead, so it may say yes to nothing. Only the owner answers".into());
    }
    let n = n.trim();
    all.lines().find_map(|l| l.strip_prefix(n)?.strip_prefix(". ")).filter(|_| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map(String::from).ok_or_else(|| format!("refused: the mandate has no line {n:?}"))
}

pub fn ledger_end() -> String {
    let all = fs::read_to_string(format!("{}/mandate-ledger.md", client::dir())).unwrap_or_default();
    let lines: Vec<&str> = all.lines().collect();
    if lines.is_empty() { "None.\n".into() } else { lines[lines.len().saturating_sub(10)..].join("\n") + "\n" }
}

pub fn ledger(line: &str) -> Result<(), String> {
    append(&format!("{}/mandate-ledger.md", client::dir()), &format!("- {} {line}", local(c"%Y-%m-%d %H:%M")))
}
