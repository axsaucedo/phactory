// What ph adds to the system prompt of an agent that it starts: the text of its level (levels/), who its master is and
// where its brief is. The owner, 26 December 2026: "this MUST be on the agent md and honestly also in the system prompt
// append", and of one text for all: "each of these should be diff levels". Not here: writing the standing rules, which
// hold on every level, into his instruction files (setup.rs).
use crate::{agents, client};
use std::path::Path;

pub const RULES: &str = include_str!("rules.md");
/// The variable of a pane that says which session opened it, also for an agent that takes no such text.
pub const MASTER: &str = "PH_MASTER";

/// The level of a session below the Phantom, `master` (it leads a project) or `slave`.
pub const LEVEL: &str = "PH_LEVEL";
/// The phantom's own, which lead.rs and the wrapper give it.
pub const PHANTOM: &str = include_str!("levels/phantom.md");
const LEADS: &str = include_str!("levels/master.md");
const SLAVE: &str = include_str!("levels/slave.md");

/// What the pane of a new session says of its place: none for one that he starts himself, which has only the rules in
/// his own file. What the phantom starts with a name leads a project, unless it says otherwise; a quick prompt has none
/// and is one piece of work. Not a line in the brief: ph would have to understand it, and the text comes before it.
pub fn place(master: Option<String>, name: &str, level: &str) -> Vec<(&'static str, String)> {
    let level = match (level, &master) {
        ("", None) => return Vec::new(),
        ("", Some(m)) if m == client::PHANTOM && !name.is_empty() => "master",
        ("", Some(_)) => "slave",
        (l, _) => l,
    };
    [(LEVEL, level.into())].into_iter().chain(master.map(|m| (MASTER, m))).collect()
}

/// The text of its level and what ph knows of this one session, or nothing without a level. `var` reads its environment.
fn text(var: &dyn Fn(&str) -> String, brief: Option<&str>) -> String {
    let (auto, master) = (var("PH_AUTO_NAME"), var(MASTER));
    let level = match var(LEVEL).as_str() {
        "master" => LEADS,
        "" if auto.is_empty() => return String::new(),
        _ => SLAVE,
    };
    let who = if !auto.is_empty() {
        format!("The user's automation `{auto}` started this session at its set time, and nobody watches it. Its prompt says how it wants to be told how it ended: do that in place of `ph done` and `ph needs`.")
    } else if master.is_empty() {
        "The user started this session himself.".into()
    } else {
        let name = if master == client::PHANTOM { "the Phantom".into() } else { format!("the session in pane `{master}`") };
        format!("Your master is {name}. To tell or ask it something while you work: `ph tell {master} \"TEXT\"`.")
    };
    let brief = brief.map(|b| format!(" Your brief is `{b}`: read all of it before you do anything else.")).unwrap_or_default();
    format!("{level}\n**This session:** {who}{brief}\n")
}

/// Codex takes it as a setting, which would take the place of one of his own: then ph adds nothing.
fn codex_has_his() -> bool {
    let dir = std::env::var("CODEX_HOME").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| format!("{}/.codex", std::env::var("HOME").unwrap_or_default()));
    std::fs::read_to_string(format!("{dir}/config.toml")).is_ok_and(|t| t.lines().any(|l| l.trim_start().starts_with("developer_instructions")))
}

/// A command that ph is about to start, with the text if it is an agent that takes one and has a level. Not one of the agent's own
/// commands (`claude update`), nor a call that brings a text of its own.
pub fn with(mut run: Vec<String>, env: &[(&str, String)]) -> Vec<String> {
    let kind = run.first().and_then(|p| agents::kind(p.rsplit('/').next().unwrap_or(p)));
    if run.get(1).is_some_and(|a| !a.starts_with('-') && !a.contains(char::is_whitespace)) || run.iter().any(|a| a == "--append-system-prompt" || a.starts_with("--append-system-prompt=") || a.contains("developer_instructions")) {
        return run;
    }
    let var = |k: &str| env.iter().rev().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let brief = run.iter().skip(1).flat_map(|a| a.split_whitespace()).map(|w| w.trim_matches(|c: char| "\"'`(),;:.".contains(c))).find(|w| {
        w.ends_with(".md") && w.contains('/') && Path::new(&w.replacen('~', &std::env::var("HOME").unwrap_or_default(), 1)).is_file()
    });
    let text = text(&var, brief);
    let more = match kind {
        _ if text.is_empty() => return run,
        Some("claude") => ["--append-system-prompt".into(), text],
        Some("codex") if !codex_has_his() => ["-c".into(), setting(&text)],
        _ => return run,
    };
    run.splice(1..1, more);
    run
}

/// JSON's way to write a text is TOML's too.
fn setting(text: &str) -> String {
    format!("developer_instructions={}", serde_json::json!(text))
}

/// The same for a line that is typed into a shell, where his own functions add to it: the shell asks ph for the text
/// (`ph told`), so it is not on the screen. Claude Code takes it beside a text from a file, and of two of a kind the last.
pub fn typed(agent: &str) -> String {
    let me = agents::quoted(&std::env::current_exe().map_or("ph".into(), |p| p.to_string_lossy().into_owned()));
    match agent {
        "claude" => format!(" --append-system-prompt \"$({me} told)\""),
        "codex" if !codex_has_his() => format!(" -c \"$({me} told codex)\""),
        _ => String::new(),
    }
}

/// `ph told [codex]`, for such a line.
pub fn print(agent: &str) {
    let t = text(&|k| std::env::var(k).unwrap_or_default(), None);
    println!("{}", if agent == "codex" { setting(&t) } else { t });
}
