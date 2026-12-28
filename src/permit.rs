// A permission question of Claude Code's that ph holds until the host user has answered it on the board. Claude Code runs
// `ph hook --hold` when it is about to ask, and waits for it: the daemon keeps the question, the board shows it, and the hook
// returns their yes or no for this one call. If there is none, for whatever reason, it returns nothing, and Claude Code asks in
// its own pane as ever. Not here: what is held and whose answer counts (core/permit.rs).
use crate::client;
use serde_json::{Value, json};
use std::time::Duration;

/// So many seconds the hook may wait, by its entry in Claude Code's settings (setup/agents.rs). Then the question goes to its own pane.
pub const HOLD: i64 = 86400;
/// A longer one is answered in its pane only: nobody reads all of it on a card.
const MOST: usize = 6000;
/// These ask something, and a yes is no answer to it.
const TALK: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

/// The question in the words of the agent's own record, by which the two are known to be one.
pub fn words(e: &Value) -> String {
    let what = ["command", "file_path"].iter().find_map(|k| e["tool_input"][k].as_str()).map_or(String::new(), |w| format!(": {w}"));
    client::one_line(&format!("approve {}{what}", e["tool_name"].as_str().unwrap_or("a tool")))
}

/// What does not show, or changes the order of what does, written out: they must see all that they say yes to.
fn plain(s: &str) -> String {
    let hidden = |c: char| c.is_control() && !matches!(c, '\n' | '\t') || matches!(c as u32, 0xad | 0x61c | 0x115f | 0x1160 | 0x180b..=0x180f | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0x3164 | 0xfe00..=0xfe0f | 0xfeff | 0xffa0 | 0xfff9..=0xfffb | 0xe0000..=0xe0fff);
    s.chars().map(|c| if hidden(c) { c.escape_unicode().to_string() } else { c.into() }).collect()
}

/// All of what is asked: the tool, the folder and each field of its input.
fn whole(e: &Value) -> String {
    let mut t = format!("tool: {}\nfolder: {}", e["tool_name"].as_str().unwrap_or("?"), e["cwd"].as_str().unwrap_or("?"));
    for (k, v) in e["tool_input"].as_object().into_iter().flatten() {
        let v = v.as_str().map_or_else(|| v.to_string(), String::from);
        t += &if v.contains('\n') { format!("\n{k}:\n    {}", v.replace('\n', "\n    ")) } else { format!("\n{k}: {v}") };
    }
    plain(&t)
}

/// `ph hook --hold`, with the event `PermissionRequest`. Says the decision to Claude Code, or nothing.
pub fn hold(e: &Value) {
    // Claude Code may end the shell that runs this and not this. Then nobody would hear the answer.
    std::thread::spawn(|| {
        // SAFETY: getppid only answers.
        let by = unsafe { libc::getppid() };
        while by != 1 && unsafe { libc::getppid() } == by {
            std::thread::sleep(Duration::from_millis(500));
        }
        std::process::exit(0);
    });
    let (me, text) = (client::my_pane(), whole(e));
    // Without the text the daemon hears of the question, for a subagent's row, and does not hold it.
    let text = if text.len() > MOST || e["tool_name"].as_str().is_none_or(|t| TALK.contains(&t)) { String::new() } else { text };
    let ask = json!({"op": "permit", "pane": me, "name": e["agent_id"].as_str().unwrap_or(""), "data": client::b64(&words(e)), "text": text});
    let said = client::ask(&me, ask).unwrap_or_default();
    let (word, why) = said.split_once('\n').unwrap_or((&said, ""));
    let decision = match word {
        // This one call, and nothing more: no rule for the next ones is ever sent (`updatedPermissions`).
        "yes" => json!({"behavior": "allow"}),
        "no" => json!({"behavior": "deny", "message": format!("The host user said no to this{}. Do not try it in another way; ask them what they want instead.", if why.is_empty() { String::new() } else { format!(": {why}") })}),
        _ => return,
    };
    println!("{}", json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}));
}

/// `ph answer CODE yes|no [WHY]`, which the board runs for a key of the host user, and `ph answer ready`, by which it says once
/// that it shows what is held and can answer. A board that does not say so gets nothing to hold.
pub fn answer(a: &[String]) -> Result<String, String> {
    let ask = match a {
        [ready] if ready == "ready" => json!({"op": "answer", "text": "ready"}),
        [code, word, why @ ..] if ["yes", "no"].contains(&word.as_str()) => json!({"op": "answer", "name": code, "text": word, "title": client::one_line(&why.join(" "))}),
        _ => return Err("usage: ph answer CODE yes|no [WHY]".into()),
    };
    client::ask(&client::my_pane(), ask)
}
