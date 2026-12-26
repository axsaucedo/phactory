// What the lead knows: plain Markdown in ~/.ph/lead, which the owner reads and edits as any
// other file. It is the lead's only memory: every wake begins from these files and from
// ph, so nothing is lost with a restart. The state of a session is never written here,
// since ph has it.
use crate::{auto, client};
pub use crate::lead::{dir, file as read};
use crate::temp::clock;
use std::fs;
use std::io::Write;

/// How the lead works. Built in, and not CLAUDE.md in the folder: that one is for Claude Code
/// itself as the lead, which has the same folder and other hands.
pub const LEAD: &str = include_str!("lead.md");
/// What the lead may write. Nothing else on the disk.
const OWN: [&str; 3] = ["rules.md", "tasks.md", "learned.md"];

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
    put(file, &(lines.join("\n") + "\n"))?;
    Ok(format!("{file} is changed"))
}

fn put(file: &str, text: &str) -> Result<(), String> {
    let path = format!("{}/{file}", dir());
    fs::write(format!("{path}.tmp"), text).and_then(|_| fs::rename(format!("{path}.tmp"), &path)).map_err(|e| format!("cannot write {path}: {e}"))
}

/// Under this in tasks.md stands when the lead wakes itself, his local time, and what for:
/// `- 2026-12-27 07:30 the plan limit ends`. The file is the alarm, so it outlives a restart.
const WAKE: &str = "\n## Wake\n";
const AT: &std::ffi::CStr = c"%Y-%m-%d %H:%M";

/// The next of them, and its line.
fn wake() -> Option<(i64, String)> {
    let all = format!("\n{}\n", read("tasks.md"));
    let of = |l: &str| Some((auto::until(l.strip_prefix("- ")?.get(..16)?).ok()?, l.to_string()));
    all.split_once(WAKE)?.1.lines().take_while(|l| !l.starts_with("## ")).filter_map(of).min()
}

/// Add one, and nothing else in his file changes.
pub fn wake_at(t: i64, why: &str) -> Result<(), String> {
    let mut all = format!("\n{}", read("tasks.md"));
    all += if all.ends_with('\n') { "" } else { "\n" };
    if !all.contains(WAKE) {
        all += WAKE;
    }
    put("tasks.md", &all.replacen(WAKE, &format!("{WAKE}- {} {why}\n", auto::stamp(t, AT)), 1)[1..])
}

/// The one whose time has come, also while it did not run: its line goes, and only then it rings.
pub fn rings() -> Option<String> {
    let (t, line) = wake().filter(|w| w.0 <= auto::now())?;
    let all = format!("\n{}", read("tasks.md"));
    let from = all.find(WAKE)?;
    let at = from + all[from..].find(&format!("\n{line}"))?;
    put("tasks.md", &format!("{}{}", &all[..at], &all[at + 1 + line.len()..])[1..]).ok()?;
    let late = auto::now() - t > 120;
    Some(format!("{}: {}", if late { format!("it was to wake at {}", auto::stamp(t, AT)) } else { format!("it is {}", auto::clock(t)) }, line[18..].trim()))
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
