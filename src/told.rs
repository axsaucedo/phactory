// What ph adds to the system prompt of an agent that it starts: the standing rules (rules.md), who its master is
// and where its brief is. The owner, 26 December 2026, of the rules in his instruction files: "this MUST be on the
// agent md and honestly also in the system prompt append". Not here: the lines that ph setup writes into those files.
use crate::{agents, client};
use std::path::Path;

pub const RULES: &str = include_str!("rules.md");
/// The variable of a pane that says which session opened it, for this and for an agent that takes no such text.
pub const MASTER: &str = "PH_MASTER";

/// The rules and what ph knows of this one session. `var` reads its environment.
fn text(var: &dyn Fn(&str) -> String, brief: Option<&str>) -> String {
    let master = var(MASTER);
    let auto = var("PH_AUTO_NAME");
    let who = if !auto.is_empty() {
        format!("**The owner's automation `{auto}` started this session** at its set time, and nobody watches it. Its prompt says how it wants to be told how it ended.")
    } else if master.is_empty() {
        "**Your master is the owner,** as far as ph knows: no other session started this one.".into()
    } else {
        let name = if master == client::PHANTOM { "the phantom".into() } else { format!("the session in pane `{master}`") };
        format!("**Your master is {name}.** It started this session, waits for it and answers it. When your work is done, your last command MUST be `ph done \"THE PROOF IN ONE LINE\"`: that is how it hears of it. To say or ask it something before that: `ph tell {master} \"TEXT\"`.")
    };
    let brief = brief.map(|b| format!("\n\n**Your brief is `{b}`.** Read all of it before you do anything else.")).unwrap_or_default();
    format!("# You run inside ph\n\n{RULES}\n# This session\n\n{who}{brief}\n")
}

/// Codex takes it as a setting, which would take the place of one of his own: then ph adds nothing.
fn codex_has_his() -> bool {
    let dir = std::env::var("CODEX_HOME").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| format!("{}/.codex", std::env::var("HOME").unwrap_or_default()));
    std::fs::read_to_string(format!("{dir}/config.toml")).is_ok_and(|t| t.lines().any(|l| l.trim_start().starts_with("developer_instructions")))
}

/// A command that ph is about to start, with the text if it is an agent that takes one. Not one of the agent's own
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
    let more = match kind {
        Some("claude") => ["--append-system-prompt".into(), text(&var, brief)],
        Some("codex") if !codex_has_his() => ["-c".into(), setting(&text(&var, brief))],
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
