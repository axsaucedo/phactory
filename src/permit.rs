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

/// The acts that come to the Phactory Floor, as the ask rules in Claude Code's settings name them (docs/guide.md): what goes public,
/// what deletes or releases, and a force push. By the host user's yes of 28 December 2026 to these, and not to every push, which
/// would be far too many questions. Any other question stays in its own pane. `*` is any text.
pub const ACTS: [&str; 12] = ["gh repo edit *--visibility*", "gh repo create *--public*", "gh repo delete *", "gh release create *", "git push *--force*", "git push -f*", "git push * -f*", "git push * +*", "git -C * push *--force*", "git -C * push -f*", "git -C * push * -f*", "git -C * push * +*"];

/// Whether a command does one of them, also behind another one or a variable.
fn acts(command: &str) -> bool {
    let has = |act: &str| {
        let mut rest = command;
        act.split('*').all(|part| rest.find(part).map(|i| rest = &rest[i + part.len()..]).is_some())
    };
    ACTS.iter().any(|a| has(a))
}

/// Where a command of git's or gh's goes: the address of the repository it is run in, without a password in it, and the commit there.
fn target(e: &Value) -> String {
    let command = e["tool_input"]["command"].as_str().unwrap_or("");
    let cwd = e["cwd"].as_str().unwrap_or(".");
    let words: Vec<&str> = command.split_whitespace().collect();
    let at = words.windows(2).find(|w| w[0] == "-C").map_or(cwd.into(), |w| std::path::Path::new(cwd).join(w[1].trim_matches(['"', '\''])));
    let git = |a: &[&str]| std::process::Command::new("git").arg("-C").arg(&at).args(a).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty());
    let bare = |url: String| match url.split_once("://") {
        Some((kind, rest)) => format!("{kind}://{}", rest.rsplit_once('@').map_or(rest, |r| r.1)),
        None => url,
    };
    let to = git(&["remote", "get-url", "--push", "origin"]).map(|u| format!("\ntarget: {}", bare(u))).unwrap_or_default();
    to + &git(&["log", "-1", "--format=%h %s (%D)"]).map(|c| format!("\ncommit: {c}")).unwrap_or_default()
}

/// The question in the words of the agent's own record, by which the two are known to be one.
pub fn words(e: &Value) -> String {
    let what = ["command", "file_path"].iter().find_map(|k| e["tool_input"][k].as_str()).map_or(String::new(), |w| format!(": {w}"));
    client::one_line(&format!("approve {}{what}", e["tool_name"].as_str().unwrap_or("a tool")))
}

/// All of what is asked: the tool, the folder and each field of its input.
fn whole(e: &Value) -> String {
    let mut t = format!("tool: {}\nfolder: {}", e["tool_name"].as_str().unwrap_or("?"), e["cwd"].as_str().unwrap_or("?"));
    for (k, v) in e["tool_input"].as_object().into_iter().flatten() {
        let v = v.as_str().map_or_else(|| v.to_string(), String::from);
        t += &if v.contains('\n') { format!("\n{k}:\n    {}", v.replace('\n', "\n    ")) } else { format!("\n{k}: {v}") };
    }
    client::plain(&(t + &target(e)))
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
    let text = if text.len() > MOST || !e["tool_input"]["command"].as_str().is_some_and(acts) { String::new() } else { text };
    let ask = json!({"op": "permit", "pane": me, "name": e["agent_id"].as_str().unwrap_or(""), "data": client::b64(&words(e)), "text": text});
    let said = client::ask(ask).unwrap_or_default();
    let (word, why) = said.split_once('\n').unwrap_or((&said, ""));
    let decision = match word {
        // This one call, and nothing more: no rule for the next ones is ever sent (`updatedPermissions`).
        "yes" => json!({"behavior": "allow"}),
        "no" => json!({"behavior": "deny", "message": format!("The host user said no to this{}. Do not try it in another way; ask them what they want instead.", if why.is_empty() { String::new() } else { format!(": {why}") })}),
        _ => return,
    };
    println!("{}", json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}));
}

