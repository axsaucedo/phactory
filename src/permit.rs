// A permission question of Claude Code's that ph holds until the host user has answered it on the Phantom Floor. Claude Code runs
// `ph hook --hold` when it is about to ask, and waits for it: the daemon keeps the question, the Floor shows it, and the hook
// returns their yes or no for this one call. If there is none, for whatever reason, it returns nothing, and Claude Code asks in
// its own pane as ever. Not here: what is held and whose answer counts (core/permit.rs).
use crate::client;
use crate::command::{self, Act, Gone, Reading};
use crate::full;
use serde_json::{Value, json};
use std::process::Stdio;
use std::time::{Duration, Instant};

/// So many seconds the hook may wait, by its entry in Claude Code's settings (setup/agents.rs). Then the question goes to its own pane.
pub const HOLD: i64 = 86400;
/// So many seconds a yes counts for a command that did not wait for it.
pub const COUNTS: i64 = 900;
/// A longer one is answered in its pane only: nobody reads all of it on a card.
pub const MOST: usize = 6000;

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
    if let Some(ask) = ask_first(&said) {
        println!("{ask}");
    }
}

/// `ph hook --read lines`, for the tests: an event in each line, and for each a line with the answer, or an empty one.
pub fn before_each() {
    for l in std::io::stdin().lines().map_while(Result::ok) {
        println!("{}", ask_first(l.as_bytes()).unwrap_or_default());
    }
}

fn ask_first(said: &[u8]) -> Option<String> {
    let why = match serde_json::from_slice::<Value>(said) {
        Ok(e) => e["tool_input"]["command"].as_str().and_then(|c| waits(c, e["cwd"].as_str().unwrap_or("."))),
        // What cannot be read is no "nothing".
        Err(_) => command::mentions(&String::from_utf8_lossy(said)).then_some(UNSURE),
    }?;
    Some(json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "ask", "permissionDecisionReason": format!("ph asks the host user first, since {why}")}}).to_string())
}

const BRANCH: &str = "it deletes a branch on the other side whose work is not known to be merged there; if a merge comes first, run that as a command of its own";
const UNSURE: &str = "ph cannot tell what it does: a push, gh or GitHub's interface may be in it";

/// How long the other side may take to say where its branches stand. The hook that asks has 10 seconds in all.
pub const FAR: Duration = Duration::from_secs(5);

/// What git says in a folder, or None if it fails or takes longer than that. It asks nobody for a login: without one there is no answer.
pub fn git(at: &std::path::Path, until: Instant, a: &[&str]) -> Option<String> {
    let mut c = std::process::Command::new("git");
    c.envs([("GIT_TERMINAL_PROMPT", "0"), ("GIT_ASKPASS", "/usr/bin/false"), ("SSH_ASKPASS", "/usr/bin/false"), ("GIT_SSH_COMMAND", "ssh -oBatchMode=yes")]);
    out(c.args(["-c", "credential.interactive=false", "-C"]).arg(at).args(a), until)
}

pub fn out(c: &mut std::process::Command, until: Instant) -> Option<String> {
    let mut runs = c.stdin(Stdio::null()).stderr(Stdio::null()).stdout(Stdio::piped()).spawn().ok()?;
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
}

/// An address without a password, or None if it is not in one of the plain forms of which ph knows for sure which part is the host: a path here,
/// NAME@HOST:PATH, or KIND://NAME:PASSWORD@HOST:PORT/PATH. git and curl read all else each in a way of its own, and look for a host further on too.
/// The name stays for ssh, where it can lead to another folder, and has no password there.
pub fn bare(url: &str) -> Option<String> {
    let only = |s: &str, more: &str| s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.~+".contains(c) || more.contains(c));
    let Some((kind, rest)) = url.split_once("://") else {
        let Some((at, path)) = url.split_once(':').filter(|(at, _)| !at.contains('/')) else { return Some(url.into()) };
        let (name, host) = at.split_once('@').unwrap_or(("", at));
        return (!host.is_empty() && only(name, "") && only(host, "") && only(path, "/ %")).then(|| url.into());
    };
    if kind == "file" {
        return rest.starts_with('/').then(|| url.into());
    }
    let web = ["https", "http"].contains(&kind);
    let (at, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let (login, host) = at.split_once('@').unwrap_or(("", at));
    // git gives ssh all that stands before the @ as the name.
    let (name, password) = if web { login.split_once(':').unwrap_or((login, "")) } else { (login, "") };
    // An address of IPv6 stands in brackets.
    let (inner, port) = match host.strip_prefix('[').and_then(|h| h.split_once(']')) {
        Some((h, port)) => (h, port.strip_prefix(':').or(port.is_empty().then_some(""))?),
        None => host.split_once(':').unwrap_or((host, "")),
    };
    let signs = if web { "!$&'()*+,;=%" } else { "" };
    let plain = !inner.is_empty() && only(inner, if host.starts_with('[') { ":" } else { "" }) && port.chars().all(|c| c.is_ascii_digit());
    let known = web || ["ssh", "git", "git+ssh", "ssh+git"].contains(&kind);
    let stays = if web || name.is_empty() { String::new() } else { format!("{name}@") };
    (known && plain && only(name, signs) && only(password, signs) && only(path, if web { "/%" } else { "/" })).then(|| format!("{kind}://{stays}{host}{path}"))
}

/// Where a push to a remote goes: to all of its addresses. Not as they are typed, since git's settings can make another of one.
pub fn addresses(at: &std::path::Path, until: Instant, remote: &str) -> Option<Vec<String>> {
    Some(git(at, until, &["remote", "get-url", "--push", "--all", "--", remote])?.lines().map(String::from).collect())
}

/// Why the branches that a push deletes need a yes, or None if all of them are in the main branch of the other side, as that says itself now,
/// or are no branches there. The copy here may be old: somebody else can have pushed since. What cannot be found out is not merged.
fn unmerged(g: &Gone, cwd: &str) -> Option<&'static str> {
    let at = std::path::Path::new(cwd).join(&g.folder);
    if !at.is_absolute() {
        return Some(BRANCH); // the agent does not say where it runs, and another folder can have another remote
    }
    let until = Instant::now() + FAR;
    let git = |a: &[&str]| git(&at, until, a);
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
    // Options with a word of their own would be taken for the remote: then it says nothing.
    let odd = rest.iter().any(|w| ["-o", "--push-option", "--receive-pack", "--exec", "--repo"].iter().any(|o| w.starts_with(o)) || w.starts_with('-') && w.contains(UNSEEN));
    let usual = || git(&["symbolic-ref", "HEAD"]).and_then(|b| git(&["for-each-ref", "--format=%(push:remotename)", &b])).unwrap_or("origin".into());
    let remote = rest.iter().find(|w| !w.starts_with('-')).map_or_else(usual, |w| w.to_string());
    let shown = |u: &String| bare(u).unwrap_or("an address of which ph cannot tell the host for sure".into());
    let to = addresses(&at, Instant::now() + FAR, &remote).filter(|_| !odd && !remote.contains(UNSEEN)).map(|all| format!("\ntarget: {}", all.iter().map(shown).collect::<Vec<_>>().join(" and "))).unwrap_or_default();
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
        "card" => format!("This waits for the host user's yes ({why}), and it is on their card now. Go on with the rest, and do not try it in another way. ph tells you their answer. After a yes run exactly the same command again, once, within {} minutes.", COUNTS / 60),
        "full" => format!("This waits for the host user's yes ({why}), and 5 cards of this session wait already, so it is refused. Go on with the rest until they are answered."),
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
    let why = waits(command, cwd)?;
    if !alone() {
        return card(command, cwd, says, child, why);
    }
    at_once(&json!({"tool_name": "Bash", "cwd": cwd, "tool_input": {"command": command}}), Some(why), says, child, LATER_NO_MENU)?.err()
}

/// The same for an event `said` that has no command where ph knows one.
pub fn unread(said: &str) -> Option<String> {
    let word = |w: &str| matches!(w.to_lowercase().as_str(), "push" | "gh");
    let speaks = said.to_lowercase().contains("api.github") || said.split(|c: char| !c.is_alphanumeric()).any(word);
    let why = "ph cannot read what the agent is about to run, and it speaks of a push, gh or GitHub's interface";
    match (speaks, alone()) {
        (false, _) => None,
        (_, false) => card(said, "", "", "", why),
        _ => at_once(&json!({"tool_name": "Bash", "tool_input": {"command": said}}), Some(why), "", "", LATER_NO_MENU)?.err(),
    }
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
    Some(no(word, reason).unwrap_or_else(|| no_card(why)))
}

fn no_card(why: &str) -> String {
    format!("This waits for the host user's yes ({why}), and there is no card for it now: the Phantom Floor is not open, or the card was taken back before they answered. So it is refused for now. Go on with the rest, and do not try it in another way. If it still matters at the end, tell them with ph needs what waits.")
}

/// Nobody sits at this session (told.rs), so whatever it asks is answered at once.
fn alone() -> bool {
    crate::told::NOBODY_SITS.iter().any(|k| std::env::var(k).is_ok_and(|v| !v.is_empty()))
}

/// The answer for such a session: Ok lets the command run, since the host user has said yes to this very one, and Err is why not. None if its menu
/// stands in the pane and they look at it. `why` is what waits for their yes, if something of it does.
fn at_once(e: &Value, why: Option<&str>, says: &str, child: &str, kind: &str) -> Option<Result<(), String>> {
    // What the agent says of its command can be in other words the next time, and is no part of what the yes is for.
    let mut e = e.clone();
    if let Some(input) = e["tool_input"].as_object_mut() {
        input.remove("description");
    }
    let (e, command) = (&e, e["tool_input"]["command"].as_str().unwrap_or(""));
    let card = match why {
        None if by_rule(command) => Err("A rule for dangerous acts matched the text of this command, and ph finds none of them in it. Run each step by itself, and it will not match.".into()),
        None => Err("Claude Code would ask for a permission here, and nobody sits at this session to give it. Go on without it, or in a way that needs none. If it matters at the end, tell the host user with ph needs what waits.".into()),
        Some(why) if whole(e, "", why).len() > MOST => Err(too_long(why)),
        Some(why) => full::read(command, e["cwd"].as_str().unwrap_or("")).map_err(|no| format!("This needs the host user's yes ({why}), and ph can put it on their card only if it is written out in full, and {no}. The forms:\n{}", full::FORMS)),
    };
    let once = format!("\na yes counts for this very command, once, within {} minutes", COUNTS / 60);
    let (text, act) = card.as_ref().map_or(Default::default(), |f| (whole(e, &f.facts, why.unwrap_or("")) + &once, f.act.clone()));
    let ask = json!({"op": "permit", "pane": client::my_pane(), "title": title(says), "name": child, "kind": kind, "data": client::b64(&words(e)), "text": text, "about": act, "no": why.unwrap_or("nothing that waits for a yes")});
    let said = client::ask(ask).unwrap_or("hangs".into());
    match (said.as_str(), card, why) {
        ("yes", Ok(_), _) => Some(Ok(())),
        ("", ..) if kind == LATER => None,
        ("refused", Err(no), _) => Some(Err(no)),
        (word, _, why) => Some(Err(no(word, why.unwrap_or("")).unwrap_or_else(|| no_card(why.unwrap_or("Claude Code asks for it"))))),
    }
}

/// The two kinds of such a question: the agent may show a menu of its own, or never does.
const LATER: &str = "later";
const LATER_NO_MENU: &str = "later no-menu";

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
    let (says, child) = (title(e["tool_input"]["description"].as_str().unwrap_or("")), e["agent_id"].as_str().unwrap_or(""));
    let decision = if alone() {
        at_once(e, why, &says, child, LATER)
    } else {
        // Without the text the daemon hears of the question, for a subagent's row, and does not hold it.
        let text = whole(e, &target(e), why.unwrap_or(""));
        let text = if (why.is_some() || by_rule(command)) && text.len() <= MOST { text } else { String::new() };
        let said = client::ask(json!({"op": "permit", "pane": client::my_pane(), "title": says, "name": child, "data": client::b64(&words(e)), "text": text})).unwrap_or_default();
        let (word, reason) = said.split_once('\n').unwrap_or((&said, ""));
        if word == "yes" { Some(Ok(())) } else { no(word, reason).map(Err) }
    };
    let decision = match decision {
        // This one call, and nothing more: no rule for the next ones is ever sent (`updatedPermissions`).
        Some(Ok(())) => json!({"behavior": "allow"}),
        Some(Err(message)) => json!({"behavior": "deny", "message": message}),
        None => return,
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
