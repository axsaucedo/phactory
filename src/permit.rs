// A permission question of Claude Code's that ph holds until the host user has answered it on the Phactory Floor. Claude Code runs
// `ph hook --hold` when it is about to ask, and waits for it: the daemon keeps the question, the Floor shows it, and the hook
// returns their yes or no for this one call. If there is none, for whatever reason, it returns nothing, and Claude Code asks in
// its own pane as ever. Not here: what is held and whose answer counts (core/permit.rs).
use crate::client;
use crate::command::{self, Act, Gone, Reading};
use serde_json::{Value, json};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// So many seconds the hook may wait, by its entry in Claude Code's settings (setup/agents.rs). Then the question goes to its own pane.
pub const HOLD: i64 = 86400;
/// So many seconds a session waits for its card that nobody sits at. Then it is refused for now, and the session goes on with the rest.
pub const WAITS: u64 = 300;
/// A longer one is answered in its pane only: nobody reads all of it on a card.
const MOST: usize = 6000;

/// The rules by which Claude Code asks by itself, as they stand in its settings, by the host user's yes of 28 December 2026 to these acts and
/// not to every push, which would be far too many questions. They hold without ph too. What waits for a yes is decided in command.rs,
/// which reads the command. `*` is any text.
pub const ACTS: [&str; 12] = ["gh repo edit *--visibility*", "gh repo create *--public*", "gh repo delete *", "gh release create *", "git push *--force*", "git push -f*", "git push * -f*", "git push * +*", "git -C * push *--force*", "git -C * push -f*", "git -C * push * -f*", "git -C * push * +*"];

/// Whether Claude Code asks for a command by one of these rules.
fn by_rule(command: &str) -> bool {
    let has = |act: &str| {
        let mut rest = command;
        act.split('*').all(|part| rest.find(part).map(|i| rest = &rest[i + part.len()..]).is_some())
    };
    ACTS.iter().any(|a| has(a))
}

/// What of a command waits for their yes, in words, or None if nothing of it does.
fn waits(command: &str, cwd: &str) -> Option<&'static str> {
    Some(match command::read(command) {
        Reading::None => return None,
        Reading::Act(Act::DeleteBranch(Some(g))) => return unmerged(&g, cwd),
        Reading::Act(a) => match a {
            Act::Visibility => "it changes who can see a repository",
            Act::PublicRepo => "it creates a public repository",
            Act::DeleteRepo => "it deletes a repository",
            Act::Release => "it publishes a release",
            Act::ForcePush => "it pushes by force, over what stands there",
            Act::DeleteRelease => "it deletes a release",
            Act::DeleteBranch(_) => BRANCH,
        },
        Reading::Unsure => UNSURE,
    })
}

/// `ph hook --read`, which Claude Code runs before each command and waits for: whether it has to ask first. The question comes back by
/// `ph hook --hold`, so there is 1 card and 1 place that holds. Of any other command it says nothing.
pub fn before() {
    let mut said = Vec::new();
    let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut said);
    let why = match serde_json::from_slice::<Value>(&said) {
        Ok(e) => e["tool_input"]["command"].as_str().and_then(|c| waits(c, e["cwd"].as_str().unwrap_or("."))),
        // What cannot be read is no "nothing".
        Err(_) => command::mentions(&String::from_utf8_lossy(&said)).then_some(UNSURE),
    };
    if let Some(why) = why {
        println!("{}", json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": format!("ph asks the host user first, since {why}")}}));
    }
}

const BRANCH: &str = "it deletes a branch on the other side whose work is not known to be merged there; if a merge comes first, run that as a command of its own";
const UNSURE: &str = "ph cannot tell what it does: a push, gh or GitHub's interface may be in it";

/// How long the other side may take to say where its branches stand. The hook that asks has 10 seconds in all.
const FAR: Duration = Duration::from_secs(5);

/// Why the branches that a push deletes need a yes, or None if all of them are in the main branch of the other side, as that says itself now,
/// or are no branches there. The copy here may be old: somebody else can have pushed since. What cannot be found out is not merged.
fn unmerged(g: &Gone, cwd: &str) -> Option<&'static str> {
    let at = std::path::Path::new(cwd).join(&g.folder);
    if !at.is_absolute() {
        return Some(BRANCH); // the agent does not say where it runs, and another folder can have another remote
    }
    let until = Instant::now() + FAR;
    let git = |a: &[&str]| {
        let mut c = std::process::Command::new("git");
        // It asks nobody for a login: without one there is no answer, and then there is a card.
        c.envs([("GIT_TERMINAL_PROMPT", "0"), ("GIT_ASKPASS", "/usr/bin/false"), ("SSH_ASKPASS", "/usr/bin/false"), ("GIT_SSH_COMMAND", "ssh -oBatchMode=yes")]);
        c.args(["-c", "credential.interactive=false", "-C"]).arg(&at).args(a).stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped());
        let mut runs = c.spawn().ok()?;
        let mut out = runs.stdout.take()?;
        let (say, said) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = std::io::Read::read_to_string(&mut out, &mut text).map(|_| say.send(text));
        });
        let text = said.recv_timeout(until.saturating_duration_since(Instant::now()));
        if text.is_err() {
            let _ = runs.kill();
        }
        runs.wait().is_ok_and(|s| s.success()).then_some(text.ok()?)
    };
    let to = git(&["remote", "get-url", "--push", "--", &g.remote]).map_or(g.remote.clone(), |t| t.trim().to_string());
    let Some(refs) = git(&["ls-remote", "--symref", "--", &to, "HEAD", "refs/heads/*"]) else { return Some(BRANCH) };
    let find = |name: &str| refs.lines().filter_map(|l| l.split_once('\t')).find(|(at, n)| *n == name && !at.starts_with("ref:")).map(|(at, _)| at);
    let main = refs.lines().find_map(|l| l.strip_prefix("ref: ")?.strip_suffix("\tHEAD"));
    let (Some(main), Some(top)) = (main, find("HEAD")) else { return Some(BRANCH) };
    let names: Vec<String> = g.branches.iter().map(|b| format!("refs/heads/{b}")).collect();
    let tips: Vec<&str> = names.iter().filter_map(|n| find(n)).collect();
    if names.iter().any(|n| n == main) {
        return Some(BRANCH);
    }
    // After a merge on GitHub its commit is not here yet. It is fetched as it is: no branch, no FETCH_HEAD and no tag here changes.
    let here = || git(&["cat-file", "-e", &format!("{top}^{{commit}}")]).is_some();
    if !tips.is_empty() && !here() && (git(&["fetch", "-q", "--no-write-fetch-head", "--no-tags", "--refmap=", "--no-recurse-submodules", "--no-auto-maintenance", "--", &to, main]).is_none() || !here()) {
        return Some("it deletes a branch on the other side whose work is not known to be merged there: run git fetch first, then ph can see it");
    }
    (!tips.iter().all(|tip| git(&["merge-base", "--is-ancestor", tip, top]).is_some())).then_some(BRANCH)
}

/// Where a push goes, without a password in the address, and the commit in its folder. Only of a plain `git push` or
/// `git -C FOLDER push`: of any other command, such as one behind `cd`, it says nothing, since a wrong target is worse than none.
fn target(e: &Value) -> String {
    let command = e["tool_input"]["command"].as_str().unwrap_or("");
    let cwd = std::path::Path::new(e["cwd"].as_str().unwrap_or("."));
    // A sign that does not show has no parts there, so another one stands for it. Only the name of a branch may have that one.
    const UNSEEN: char = '\u{fffd}';
    let command: String = command.chars().map(|c| if command::hidden(c) && !c.is_control() { UNSEEN } else { c }).collect();
    let parts = command::parts(&command).unwrap_or_default();
    let words: Vec<&str> = if let [one] = &parts[..] { one.words.iter().map(String::as_str).collect() } else { Vec::new() };
    let (at, rest) = match words[..] {
        ["git", "push", ref rest @ ..] => (cwd.to_path_buf(), rest),
        ["git", "-C", folder, "push", ref rest @ ..] if !folder.contains(UNSEEN) => (cwd.join(folder), rest),
        _ => return String::new(),
    };
    if !at.is_absolute() {
        return String::new();
    }
    let git = |a: &[&str]| std::process::Command::new("git").arg("-C").arg(&at).args(a).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty());
    let bare = |url: String| match url.split_once("://") {
        Some((kind, rest)) => format!("{kind}://{}", rest.rsplit_once('@').map_or(rest, |r| r.1)),
        None => url,
    };
    // Options with a word of their own would be taken for the remote: then it says nothing.
    let odd = rest.iter().any(|w| ["-o", "--push-option", "--receive-pack", "--exec", "--repo"].iter().any(|o| w.starts_with(o)) || w.starts_with('-') && w.contains(UNSEEN));
    let usual = || git(&["symbolic-ref", "HEAD"]).and_then(|b| git(&["for-each-ref", "--format=%(push:remotename)", &b])).unwrap_or("origin".into());
    let remote = rest.iter().find(|w| !w.starts_with('-')).map_or_else(usual, |w| w.to_string());
    let to = git(&["remote", "get-url", "--push", &remote]).filter(|_| !odd && !remote.contains(UNSEEN)).map(|u| format!("\ntarget: {}", bare(u))).unwrap_or_default();
    to + &git(&["log", "-1", "--no-show-signature", "--format=%h %s (%D)"]).map(|c| format!("\ncommit there now: {c}")).unwrap_or_default()
}

/// The question in the words of the agent's own record, by which the two are known to be one.
pub fn words(e: &Value) -> String {
    let what = ["command", "file_path"].iter().find_map(|k| e["tool_input"][k].as_str()).map_or(String::new(), |w| format!(": {w}"));
    client::one_line(&format!("approve {}{what}", e["tool_name"].as_str().unwrap_or("a tool")))
}

/// All of what is asked: the tool, the folder and each field of its input.
fn whole(e: &Value, target: &str, why: &str) -> String {
    let mut t = format!("tool: {}\nfolder: {}", e["tool_name"].as_str().unwrap_or("?"), e["cwd"].as_str().unwrap_or("?"));
    for (k, v) in e["tool_input"].as_object().into_iter().flatten() {
        let v = v.as_str().map_or_else(|| v.to_string(), String::from);
        t += &if v.contains('\n') { format!("\n{k}:\n    {}", v.replace('\n', "\n    ")) } else { format!("\n{k}: {v}") };
    }
    let why = if why.is_empty() { String::new() } else { format!("\nit waits since: {why}") };
    client::plain(&(t + target + &why))
}

/// What the agent says of its command, for the title of the card. It is a word of the agent's and may be wrong: the text is what counts.
fn title(says: &str) -> String {
    client::plain(&says.split_whitespace().collect::<Vec<_>>().join(" ")).chars().take(200).collect()
}

/// An agent may end the shell that runs this and not this. Then nobody would hear the answer.
fn ends_with_its_shell() {
    std::thread::spawn(|| {
        // SAFETY: getppid only answers.
        let by = unsafe { libc::getppid() };
        while by != 1 && unsafe { libc::getppid() } == by {
            std::thread::sleep(Duration::from_millis(500));
        }
        std::process::exit(0);
    });
}

/// What the agent is told for an answer that is no yes, or None for an empty one.
fn no(word: &str, why: &str) -> Option<String> {
    Some(match word {
        "no" => format!("The host user said no to this{}. Do not try it in another way; ask them what they want instead.", if why.is_empty() { String::new() } else { format!(": {why}") }),
        "late" => format!("Nobody has answered this on the host user's card within {} minutes, so it is refused for now. Go on with the rest, and do not try it in another way. If it still matters at the end, tell them with ph needs what waits. Once they are there, run it again: their yes counts only on the card that comes then.", WAITS / 60),
        "hangs" => "ph does not answer, so nobody can be asked, and this is refused for now. Go on with the rest, and do not try it in another way.".into(),
        _ => return None,
    })
}

/// So long before the time of its hook is over it says no by itself: Codex and Copilot run the command then.
const BEFORE: u64 = 60;

/// Why a command may not run now, or None: nothing of it waits for a yes, or the host user has said it on the card. For the hook of an
/// agent that runs before a tool and shows no question of its own, so whatever is not a yes is a no. `cwd` is where the command runs, empty
/// if the agent does not say it, and `child` the id of its subagent, if one asks.
pub fn refused(command: &str, cwd: &str, says: &str, child: &str) -> Option<String> {
    card(command, cwd, says, child, waits(command, cwd)?)
}

/// The same for an event `said` that has no command where ph knows one.
pub fn unread(said: &str) -> Option<String> {
    let word = |w: &str| matches!(w.to_lowercase().as_str(), "push" | "gh");
    let speaks = said.to_lowercase().contains("api.github") || said.split(|c: char| !c.is_alphanumeric()).any(word);
    if speaks { card(said, "", "", "", "ph cannot read what the agent is about to run, and it speaks of a push, gh or GitHub's interface") } else { None }
}

fn too_long(why: &str) -> String {
    format!("This waits for the host user's yes ({why}), and it is too long for a card, so it is refused. Run what needs the yes as a short command of its own.")
}

fn card(command: &str, cwd: &str, says: &str, child: &str, why: &str) -> Option<String> {
    ends_with_its_shell();
    let folder = if cwd.is_empty() { "the agent does not say it" } else { cwd };
    let mut e = json!({"tool_name": "Bash", "cwd": cwd, "tool_input": {"command": command}});
    let target = target(&e);
    e["cwd"] = folder.into();
    let text = whole(&e, &target, why);
    if text.len() > MOST {
        return Some(too_long(why));
    }
    let ask = json!({"op": "permit", "pane": client::my_pane(), "title": title(says), "name": child, "kind": "no-menu", "data": client::b64(&words(&e)), "text": text});
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || say.send(client::ask(ask)));
    let said = said.recv_timeout(Duration::from_secs(HOLD as u64 - BEFORE)).map_or("over".into(), |r| r.unwrap_or("hangs".into()));
    let (word, reason) = said.split_once('\n').unwrap_or((&said, ""));
    if word == "yes" {
        return None;
    }
    let none = || format!("This waits for the host user's yes ({why}), and there is no card for it now: the Phactory Floor is not open, or the card was taken back before they answered. So it is refused for now. Go on with the rest, and do not try it in another way. If it still matters at the end, tell them with ph needs what waits.");
    Some(no(word, reason).unwrap_or_else(none))
}

/// `ph hook --read codex`, with the event `PreToolUse` of Codex 0.180.0 (https://learn.chatgpt.com/docs/hooks, read on 30 December 2026).
/// It says no with the reason, or nothing, and then Codex goes on as it would have, with its own question if it has one. Never yes. Its
/// `cwd` is the folder of the session, and the command may run in another, so it does not count as said.
pub fn codex() {
    let mut said = Vec::new();
    let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut said);
    if client::my_pane().is_empty() {
        return;
    }
    let said = String::from_utf8_lossy(&said);
    let e: Value = serde_json::from_str(&said).unwrap_or_default();
    let why = match e["tool_input"]["command"].as_str() {
        Some(command) => refused(command, "", "", e["agent_id"].as_str().unwrap_or("")),
        None => unread(&said),
    };
    if let Some(why) = why {
        println!("{}", json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": why}}));
    }
}

/// `ph hook --hold`, with the event `PermissionRequest`. Says the decision to Claude Code, or nothing.
pub fn hold(e: &Value) {
    ends_with_its_shell();
    let command = e["tool_input"]["command"].as_str().unwrap_or("");
    let why = waits(command, e["cwd"].as_str().unwrap_or("."));
    let (me, text) = (client::my_pane(), whole(e, &target(e), why.unwrap_or("")));
    // Without the text the daemon hears of the question, for a subagent's row, and does not hold it.
    let asks = why.is_some() || by_rule(command);
    // Where nobody sees a menu it has to end in a no, also if ph has gone or hangs. Else Claude Code asks in its own pane.
    let alone = crate::told::NOBODY_SITS.iter().any(|k| std::env::var(k).is_ok_and(|v| !v.is_empty()));
    let long = asks && text.len() > MOST;
    let text = if long || !asks { String::new() } else { text };
    let says = title(e["tool_input"]["description"].as_str().unwrap_or(""));
    let ask = json!({"op": "permit", "pane": me, "title": says, "name": e["agent_id"].as_str().unwrap_or(""), "data": client::b64(&words(e)), "text": text});
    let said = client::ask(ask).unwrap_or_else(|_| if alone { "hangs".into() } else { String::new() });
    let (word, reason) = said.split_once('\n').unwrap_or((&said, ""));
    let decision = match word {
        // This one call, and nothing more: no rule for the next ones is ever sent (`updatedPermissions`).
        "yes" => json!({"behavior": "allow"}),
        _ => match no(word, reason).or((long && alone).then(|| too_long(why.unwrap_or("Claude Code asks for it by a rule")))) {
            Some(message) => json!({"behavior": "deny", "message": message}),
            None => return,
        },
    };
    println!("{}", json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}));
}

/// `ph hook --read copilot`, which Copilot runs before each shell command (`PreToolUse`, told.rs). It says no with the reason, or nothing, and then
/// Copilot goes on as if it had not asked. Never yes: that would stand above what the host user has denied Copilot by its own options.
pub fn copilot() {
    if client::my_pane().is_empty() {
        return;
    }
    let mut said = Vec::new();
    let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut said);
    let e: Value = serde_json::from_slice(&said).unwrap_or_default();
    let input = &e["tool_input"];
    let word = |v: &Value| v.as_str().unwrap_or("").to_string();
    let no = match input["command"].as_str() {
        Some(command) => {
            // A shell that Copilot goes on with stands where it was opened, which can be another folder than the event says.
            let cwd = if input["shellId"].is_null() { word(&e["cwd"]) } else { String::new() };
            refused(command, &cwd, &word(&input["description"]), &word(&e["agent_id"]))
        }
        None => unread(&String::from_utf8_lossy(&said)),
    };
    if let Some(why) = no {
        println!("{}", json!({"permissionDecision": "deny", "permissionDecisionReason": why}));
    }
}
