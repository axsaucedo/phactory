// What the phantom saw and did, a line of JSON for each, in log.jsonl of its folder: for an agent that has to find out
// what went wrong, and for the second brain. It is made from the record that Claude Code writes of the talk, at the start
// and the end of each turn, from where it was read last: so a kill loses nothing, and what was refused is in it too.
// Not here: his words in log.md, which the phantom reads itself (lead.rs).
use super::wait::WOKE;
use super::{FIRST, dir, file, woken};
use crate::{client, notify, temp};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};

/// Who speaks in a prompt: he, another session (`ph tell`), ph with what has happened, or a program.
pub fn who(prompt: &str) -> &'static str {
    let first = prompt.trim_start().lines().next().unwrap_or("");
    match first {
        FIRST => "started",
        f if f.starts_with("<task-notification>") => "woke",
        f if f.starts_with("From ") && f.contains("not typed by the owner:") => "message",
        f if f.is_empty() || f.starts_with('<') => "",
        _ => "he",
    }
}

/// Adds what is new in the talk. The place is kept as `path bytes`.
pub fn gather() -> std::io::Result<()> {
    let (path, mark) = (file(".transcript").trim().to_string(), format!("{}/.logged", dir()));
    if path.is_empty() {
        return Ok(());
    }
    let mut log = fs::OpenOptions::new().create(true).append(true).open(format!("{}/log.jsonl", dir()))?;
    log.lock()?; // a hook and `ph phantom log` may both be at it
    let was = file(".logged");
    let from = was.trim().rsplit_once(' ').filter(|w| w.0 == path).and_then(|w| w.1.parse::<u64>().ok()).unwrap_or(0);
    let mut talk = fs::File::open(&path)?;
    talk.seek(SeekFrom::Start(from))?;
    let mut new = Vec::new();
    talk.read_to_end(&mut new)?;
    let whole = new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
    let lines: String = String::from_utf8_lossy(&new[..whole]).lines().filter_map(|l| serde_json::from_str(l).ok()).flat_map(|v: Value| of(&v)).map(|v| format!("{v}\n")).collect();
    log.write_all(lines.as_bytes())?;
    fs::write(mark, format!("{path} {}", from + whole as u64))
}

/// A line of the other form, which has no talk that could be read: what was said, or happened to it.
pub fn say(kind: &str, text: &str) {
    say_of(kind, text, json!({}));
}

fn say_of(kind: &str, text: &str, mut line: Value) {
    (line["t"], line["kind"], line["talk"]) = (json!(now()), json!(kind), json!("wrapper"));
    line["text"] = json!(text.trim().chars().take(4000).collect::<String>());
    write(&[line]);
}

/// What it did, from the records that `claude -p` prints of a thought: the same as those of a talk, but without a time.
/// Its words are in its answer, and that is a tool of its own.
pub fn did(record: &Value) {
    let mut v = record.clone();
    (v["timestamp"], v["sessionId"]) = (json!(now()), json!("wrapper"));
    let all: Vec<Value> = of(&v).into_iter().filter(|l| !["said", "he", ""].contains(&l["kind"].as_str().unwrap_or("")) && !l["text"].as_str().is_some_and(|t| t.starts_with("StructuredOutput"))).collect();
    write(&all);
}

/// An action of its answer, and what came of it.
pub fn acted(a: &Value, came: &Result<String, String>) {
    let of = |k: &str| a[k].as_str().unwrap_or("");
    let (kind, text, more) = match of("do") {
        "tell" | "yes" => {
            let line = if of("do") == "yes" { format!("--yes {} ", of("line")) } else { String::new() };
            let command = format!("ph tell {} {line}\"{}\"", of("pane"), of("text"));
            let (kind, more) = told(&command);
            (kind, command, more)
        }
        "look" => ("ran", format!("ph read {}", of("pane")), json!({})),
        "read" => ("read", of("path").into(), json!({})),
        "write" => ("wrote", format!("{}: {}", of("path"), of("text")), json!({})),
        other => ("ran", [other, of("name"), of("pane"), of("path"), of("line"), of("text")].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "), json!({})),
    };
    say_of(kind, &text, more);
    if let Err(why) = came {
        say(if why.starts_with("refused") { "refused" } else { "failed" }, why);
    }
}

fn now() -> String {
    temp::clock(c"%Y-%m-%dT%H:%M:%S.000Z", true)
}

fn write(lines: &[Value]) {
    let text: String = lines.iter().map(|v| format!("{v}\n")).collect();
    let _ = fs::OpenOptions::new().create(true).append(true).open(format!("{}/log.jsonl", dir())).and_then(|mut f| f.write_all(text.as_bytes()));
}

/// A prompt: who speaks, and what was said. Of a wait that has ended, what it told.
fn asked(text: &str) -> (&'static str, String) {
    let said = || text.split_once("<summary>").and_then(|t| t.1.split_once("</summary>")).map(|t| t.0.to_string());
    match who(text) {
        // By ph (wait.rs), whose words are the news and then what to do.
        "woke" if text.contains(WOKE) => ("woke", text.split_once(WOKE).map_or("", |t| t.1).split("\n\nSee to").next().unwrap_or("").trim().into()),
        "woke" => ("woke", woken(text).map(|w| w.0).or_else(said).unwrap_or_default()),
        kind => (kind, text.into()),
    }
}

/// The lines for one record of the talk.
fn of(v: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let mut add = |kind: &str, text: &str, more: Value| {
        if kind.is_empty() {
            return;
        }
        let mut line = json!({"t": v["timestamp"], "kind": kind, "text": text.trim().chars().take(4000).collect::<String>(), "talk": v["sessionId"]});
        more.as_object().into_iter().flatten().for_each(|(k, x)| line[k] = x.clone());
        out.push(line);
    };
    // Its record also has every request in full, with all that it was told: only what was said and done is taken.
    if !["user", "assistant", "attachment"].contains(&v["type"].as_str().unwrap_or("")) || v["isMeta"] == true || v["isSidechain"] == true || v["isCompactSummary"] == true {
        return out;
    }
    // Typed while it worked.
    if v["attachment"]["type"] == "queued_command" {
        let (kind, text) = asked(v["attachment"]["prompt"].as_str().unwrap_or(""));
        add(kind, &text, json!({}));
    }
    let content = &v["message"]["content"];
    if v["type"] == "user" && let Some(text) = content.as_str() {
        let (kind, text) = asked(text);
        add(kind, &text, json!({}));
    }
    for b in content.as_array().into_iter().flatten() {
        let text = b["text"].as_str().unwrap_or("");
        match b["type"].as_str().unwrap_or("") {
            "text" if v["type"] == "user" => {
                let (kind, text) = asked(text);
                add(kind, &text, json!({}));
            }
            "text" => add("said", text, json!({})),
            "tool_result" if b["is_error"] == true => {
                let why = b["content"].as_str().map_or_else(|| b["content"].to_string(), String::from);
                add(if why.contains("denied") { "refused" } else { "failed" }, &why.chars().take(300).collect::<String>(), json!({}));
            }
            "tool_use" => {
                let (name, i) = (b["name"].as_str().unwrap_or(""), &b["input"]);
                match (name, i["command"].as_str(), i["file_path"].as_str()) {
                    (_, Some(command), _) => {
                        let (kind, more) = told(command);
                        add(kind, command, more);
                    }
                    (_, _, Some(path)) => add(if name == "Read" { "read" } else { "wrote" }, path, json!({})),
                    _ => add("ran", &format!("{name} {i}"), json!({})),
                }
            }
            _ => {}
        }
    }
    out
}

/// `ph tell` in a command: to whom, and for a yes the line of the mandate that it stands on, as that says it now.
fn told(command: &str) -> (&'static str, Value) {
    let Some((_, rest)) = command.split_once("ph tell ") else { return ("ran", json!({})) };
    let words: Vec<&str> = rest.split_whitespace().collect();
    let to = words.iter().take_while(|w| !w.starts_with(['"', '\'', '-'])).copied().collect::<Vec<_>>().join(" ");
    match words.iter().position(|w| *w == "--yes").and_then(|i| words.get(i + 1)) {
        Some(n) => {
            let all = fs::read_to_string(client::mandate()).unwrap_or_default();
            let line = all.lines().map(str::trim).find(|l| l.starts_with(&format!("{n}. "))).unwrap_or("");
            ("yes", json!({"pane": to, "mandate": line}))
        }
        None => ("told", json!({"pane": to})),
    }
}

/// `ph phantom log [WORD...] [--since 7d] [--json]`.
pub fn print(a: &[String]) -> Result<String, String> {
    if let Err(e) = gather().map_err(|e| e.to_string()) {
        eprintln!("ph: the talk of the phantom cannot be read, so what is new may be missing: {e}");
    }
    let (mut words, mut since, mut as_json) = (Vec::new(), String::new(), false);
    let mut it = a.iter();
    while let Some(w) = it.next() {
        match w.as_str() {
            "--json" => as_json = true,
            "--since" => {
                let back = notify::cli::span(it.next().ok_or("--since needs a value")?)? / 1000;
                since = temp::clock_at(crate::auto::now() - back as i64, c"%Y-%m-%dT%H:%M:%S", true);
            }
            w => words.push(w.to_lowercase()),
        }
    }
    let mut out = String::new();
    for l in file("log.jsonl").lines() {
        let v: Value = serde_json::from_str(l).unwrap_or_default();
        let [t, kind, pane, text] = ["t", "kind", "pane", "text"].map(|k| v[k].as_str().unwrap_or(""));
        let low = l.to_lowercase();
        if t < since.as_str() || !words.iter().all(|w| if KINDS.contains(&w.as_str()) { w == kind } else { low.contains(w) }) {
            continue;
        }
        let time = t.get(..19).unwrap_or(t).replace('T', " ");
        out += &if as_json { format!("{l}\n") } else { format!("{time} {kind:<8} {}{}\n", if pane.is_empty() { String::new() } else { format!("{pane}: ") }, text.replace('\n', "\n    ")) };
    }
    Ok(if out.is_empty() { "nothing of that is in the log".into() } else { out.trim_end().into() })
}

const KINDS: [&str; 12] = ["started", "he", "woke", "message", "ran", "read", "wrote", "told", "yes", "refused", "failed", "said"];
