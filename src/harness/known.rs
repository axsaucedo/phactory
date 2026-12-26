// What the lead knows: plain Markdown in ~/.ph/lead, which the owner reads and edits as any
// other file. It is the lead's only memory: every wake begins from these files and from
// ph, so nothing is lost with a restart. The state of a session is never written here,
// since ph has it.
use crate::client;
use crate::lead::alarm::put;
pub use crate::lead::alarm::{rings, wake_at};
pub use crate::lead::{dir, file as read};
use crate::temp::clock;
use std::fs;
use std::io::Write;

/// What the lead may write. Nothing else on the disk.
const OWN: [&str; 5] = ["rules.md", "tasks.md", "learned.md", "backlog.md", "log.md"];

/// The lines under a heading of tasks.md, without their dash.
pub fn tasks(tasks: &str, under: &str) -> Vec<String> {
    let after = tasks.lines().skip_while(|l| l.strip_prefix("## ") != Some(under)).skip(1);
    after.take_while(|l| !l.starts_with("## ")).filter_map(|l| l.strip_prefix("- ")).map(String::from).collect()
}

/// Add a line, or put it in the place of the one that has `old` in it; an empty text only
/// takes that one out. In tasks.md it goes under the heading `under`.
pub fn change(file: &str, under: &str, old: &str, text: &str) -> Result<String, String> {
    if !OWN.contains(&file) {
        return Err(format!("the phantom writes only {}", OWN.join(", ")));
    }
    let all = read(file);
    let mut lines: Vec<String> = all.lines().map(String::from).collect();
    let mut at = lines.len();
    if !old.is_empty() {
        at = lines.iter().position(|l| l.starts_with("- ") && l.contains(old)).ok_or_else(|| format!("no line in {file} has {old:?}"))?;
        lines.remove(at);
    }
    // A project that has no work in the backlog yet has no heading there.
    if file == "backlog.md" && !under.is_empty() && !lines.contains(&format!("## {under}")) {
        lines.extend([String::new(), format!("## {under}"), String::new()]);
    }
    if (file == "tasks.md" && (old.is_empty() || !under.is_empty())) || (file == "backlog.md" && !under.is_empty()) {
        let head = format!("## {}", if under.is_empty() { "Next" } else { under });
        let i = lines.iter().position(|l| *l == head).ok_or_else(|| format!("{file} has no heading {head:?}"))?;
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
    put(file, &(lines.join("\n") + "\n"))?;
    Ok(format!("{file} is changed"))
}

fn append(path: &str, line: &str) -> Result<(), String> {
    let f = fs::OpenOptions::new().create(true).append(true).open(path);
    f.and_then(|mut f| writeln!(f, "{line}")).map_err(|e| format!("cannot write {path}: {e}"))
}

/// A line in the file of the day, by the clock of `date -u` as the other lead does it: who (you, lead or ph) said or did what.
pub fn day(who: &str, text: &str) {
    let _ = fs::create_dir_all(format!("{}/days", dir()));
    let path = format!("{}/days/{}.md", dir(), clock(c"%Y-%m-%d", true));
    let _ = append(&path, &format!("- {} {who}: {}", clock(c"%H:%M", true), text.trim().replace('\n', "\n  ")));
}

/// The last lines of the days, the latest last: the conversation, also after a restart. The other lead writes there
/// too, and he may, each in a form of their own: such a line is a note, and none is left out.
pub fn said(most: usize) -> Vec<(String, String)> {
    let mut days: Vec<_> = fs::read_dir(format!("{}/days", dir())).into_iter().flatten().flatten().map(|e| e.path()).collect();
    days.sort();
    let mut out: Vec<(String, String)> = Vec::new();
    for l in days.iter().rev().take(2).rev().flat_map(|p| fs::read_to_string(p).unwrap_or_default().lines().map(String::from).collect::<Vec<_>>()) {
        let who = l.strip_prefix("- ").and_then(|l| l.get(6..)).and_then(|l| l.split_once(": ")).filter(|(w, _)| ["you", client::PHANTOM, "lead", "ph"].contains(w)).map(|(w, t)| (if w == "lead" { client::PHANTOM } else { w }, t)); // lead: before it had its name
        match (who, out.last_mut()) {
            (Some((w, t)), _) => out.push((w.into(), t.into())),
            (None, Some(last)) if l.starts_with("  ") => last.1 += &format!("\n{}", l.trim_start()),
            _ if l.trim().is_empty() => {}
            _ => out.push(("note".into(), l.trim().trim_start_matches("- ").into())),
        }
    }
    out.split_off(out.len().saturating_sub(most))
}

pub fn mandate() -> String {
    fs::read_to_string(client::mandate()).unwrap_or_default()
}

pub fn ledger_end() -> String {
    let all = fs::read_to_string(client::ledger()).unwrap_or_default();
    let lines: Vec<&str> = all.lines().collect();
    if lines.is_empty() { "None.\n".into() } else { lines[lines.len().saturating_sub(10)..].join("\n") + "\n" }
}
