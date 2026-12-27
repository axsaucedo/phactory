// The phantom that is Claude Code itself: his one session behind the φ (core/lead.rs is the way
// in). ph writes its folder when it opens it, ~/.ph/phantom: what it is (lead.md), what it may do,
// and the notes it keeps, which are his and stay. ph tells it the state of things at each
// start and after each compaction (`state`) and with his words only what is new (`news`), so that he never has to brief it, and starts it
// again in its old conversation when it was killed (`run`). Not here: a loop of our own, and
// anything that a session of a project does.
pub mod alarm;
pub mod log;
pub mod panel;
pub mod wait;

use crate::client;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ABOUT: &str = include_str!("lead.md");
const MANDATE: &str = include_str!("mandate.md");
/// His notes, and what is in them at first: three files, as he decided on 26 December 2026, and that day the backlog.
const NOTES: [(&str, &str); 4] = [
    ("rules.md", "# Standing rules\n\nWhat you decided for good. All of it goes into every brief.\n"),
    ("tasks.md", "# Tasks\n\n## Projects\n\n## Now\n\n## Next\n\n## Waits for you\n\n## Done\n"),
    ("backlog.md", "<!-- Work that is not started, a heading for each project and a line for each piece of work. The top one is next. -->\n<!-- `- go   WHAT. Ends at WHERE`: you said yes to starting it. `- ask  WHAT`: it needs your word first. -->\n<!-- Only the phantom writes here: tell it `later: ...` or `sound before the sidebar`, or leave notes in ph view. -->\n"),
    ("log.md", "# Log\n\nWhat you said (written by ph) and what happened, a line each, in UTC.\n"),
];
/// What it is asked when its talk begins, so that its first words are how things stand. Never again in that talk.
const FIRST: &str = "How do things stand?";
/// Always this one, whatever the default is. The owner, 26 December 2026: "Let's make sure that phantom always starts at least with opus 5.6."
pub const MODEL: &str = "claude-opus-5-6";
/// Claude Code puts more than 10,000 letters of a hook into a file that nobody reads.
const MOST: usize = 9000;

pub fn dir() -> String {
    format!("{}/phantom", client::dir())
}

/// A text of ours for a model, with the folder that this ph has: the staging copy has another.
pub fn here(text: &str) -> String {
    text.replace("~/.ph", &client::dir())
}

pub fn file(name: &str) -> String {
    fs::read_to_string(format!("{}/{name}", dir())).unwrap_or_default()
}

/// MODEL, or what `ph phantom model=ID` set, for both its forms.
pub fn model() -> String {
    wait::settings()["model"].as_str().unwrap_or(MODEL).into()
}

fn me() -> String {
    std::env::current_exe().map_or("ph".into(), |p| p.to_string_lossy().into_owned())
}

fn knows(command: &str) -> bool {
    crate::rows::COMMANDS.iter().any(|c| c.name() == command)
}

/// Its rights and hooks, for Claude Code.
fn settings() -> String {
    let me = me();
    let hook = json!([{"hooks": [{"type": "command", "command": format!("'{me}' phantom-state --hook"), "timeout": 30}]}]);
    let mut events = json!({"SessionStart": hook});
    // With this one ph knows a lead that only waits from one that thinks, also where he has no `ph setup --notify`.
    let turn = json!([hook[0], {"hooks": [{"type": "command", "command": format!("'{me}' hook"), "timeout": 10}]}]);
    for e in ["UserPromptSubmit", "Stop"] {
        events[e] = turn.clone();
        if wait::on() {
            events[e].as_array_mut().into_iter().for_each(|a| a.push(wait::hooked(&me)));
        }
    }
    // A talk that goes on begins with no turn, and only a turn would have ph wait behind it.
    if wait::on() {
        let mut waits = wait::hooked(&me);
        waits["matcher"] = json!("resume");
        events["SessionStart"] = json!([hook[0], waits]);
    }
    let v = json!({"permissions": rights(), "hooks": events});
    serde_json::to_string_pretty(&v).unwrap_or_default() + "\n"
}

/// The programs of ph that it may call, and where it may write, in both its forms. All else is refused without
/// asking: a question of its own would stand on a screen that he opens to hear how things are.
/// No clock either: ph wakes it (wait.rs), and each look on a clock costs the whole talk.
pub fn rights() -> Value {
    let me = me();
    let allow = ["Read", "Glob", "Grep", "Agent", "Edit(**)", "Bash(ph *)", "Bash(date *)", "Bash(date)"].map(String::from).into_iter().chain([format!("Bash({me} *)")]);
    // What it says to a session goes by `ph tell`, which types nothing into an open question. These could answer one.
    let typed = ["Bash(ph send *)", "Bash(ph press *)", "Bash(ph do *)"].into_iter().filter(|_| knows("tell"));
    let deny = ["Edit(log.jsonl)", "ScheduleWakeup", "CronCreate", "Workflow", "Edit(CLAUDE.md)", "Edit(.claude/**)", "Bash(ph setup *)", "Bash(ph kill-server *)", "Bash(ph kill-server)"].into_iter().chain(typed).map(String::from);
    json!({"defaultMode": "dontAsk", "allow": allow.collect::<Vec<_>>(), "deny": deny.chain([format!("Edit(/{})", client::mandate()), format!("Edit(/{})", client::ledger())]).collect::<Vec<_>>()})
}

fn put(name: &str, text: &str, ours: bool) -> Result<String, String> {
    let path = format!("{}/{name}", dir());
    match fs::read_to_string(&path) {
        Ok(old) if old == text || !ours => Ok(format!("already there, not changed: {path}\n")),
        _ => fs::write(&path, text).map(|_| format!("wrote {path}\n")).map_err(|e| format!("cannot write {path}: {e}")),
    }
}

/// His notes, which both forms keep: this one and the wrapper. What is there stays.
pub fn notes() -> Result<String, String> {
    // Its folder had another name until 26 December 2026. Claude Code finds a talk only from the folder it began in.
    if fs::rename(format!("{}/lead", client::dir()), dir()).is_ok() {
        let _ = fs::remove_file(format!("{}/.session", dir()));
    }
    fs::create_dir_all(dir()).map_err(|e| format!("cannot make {}: {e}", dir()))?;
    NOTES.iter().map(|(name, text)| put(name, text, false)).collect()
}

/// A mandate and its ledger, if there is none: `ph setup` and the phantom's start do it, so that it is no errand of his.
/// One that is there is his, and a new file is the only thing this can write. Says what it wrote.
pub fn mandate() -> Result<String, String> {
    let new = |path: &str, text: &str| match fs::OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut f) => f.write_all(text.as_bytes()).map(|_| true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }.map_err(|e| format!("cannot write {path}: {e}"));
    let (path, ledger) = (client::mandate(), client::ledger());
    fs::create_dir_all(client::dir()).map_err(|e| format!("cannot make {}: {e}", client::dir()))?;
    if !new(&path, &here(MANDATE))? {
        return Ok(String::new());
    }
    new(&ledger, "")?;
    Ok(format!("wrote {path}: what the phantom may approve for you, as yet only research that costs nothing. Change it in your editor; to read it: ph view {path}\n"))
}

/// `ph setup --undo`: both go if he has never changed a word of it and no yes was given. Else they are his and stay.
pub fn no_mandate() -> String {
    let same = |path: &str, text: &str| fs::read_to_string(path).is_ok_and(|t| t == text);
    let (path, ledger) = (client::mandate(), client::ledger());
    if !same(&path, &here(MANDATE)) || !same(&ledger, "") || fs::remove_file(&path).and_then(|_| fs::remove_file(&ledger)).is_err() {
        return String::new();
    }
    format!("deleted {path}, which you had not changed, and its empty ledger\n")
}

/// What it is told to be, for both its forms. A line that begins with [woken] is for Claude Code that ph wakes, one with
/// [waits] for one that runs the wait itself (`ph phantom wakes=off`), one with [wrapper] for the program of ours.
pub fn page(form: &str) -> String {
    let ours = format!("[{form}] ");
    // An instruction that names what is not there would make it fail at the worst time.
    let lines = ABOUT.lines().filter(|l| (l.starts_with(&ours) || !["[woken] ", "[waits] ", "[wrapper] "].iter().any(|o| l.starts_with(o))) && (knows("heavy") || !l.contains("HEAVY")));
    here(&lines.map(|l| l.strip_prefix(&ours).unwrap_or(l).replace("HEAVY", "ph heavy") + "\n").collect::<String>())
}

/// All that it needs, put in place each time ph opens it, so that he has no step to take: what is ph's is
/// written anew, as after an upgrade, and his notes never are.
fn place() -> Result<String, String> {
    let d = dir();
    let mut said = notes()? + &mandate()?;
    fs::create_dir_all(format!("{d}/.claude")).map_err(|e| format!("cannot make {d}: {e}"))?;
    said += &(put("CLAUDE.md", &page(if wait::on() { "woken" } else { "waits" }), true)? + &put(".claude/settings.json", &settings(), true)?);
    Ok(said)
}

/// `ph setup --phantom`: the same without opening it, and it is chosen.
pub fn setup() -> Result<String, String> {
    let said = place()?;
    client::ensure_daemon()?;
    let how = client::ask("", json!({"op": "phantom", "text": "claude"})).map_err(|e| format!("{said}{e}"))?;
    Ok(format!("{said}{how}\nClaude Code asks once whether you trust that folder.\n"))
}

/// `ph setup --undo phantom`: ph's two files go, his notes stay.
pub fn undo() -> Result<String, String> {
    let d = dir();
    let mut said = String::new();
    for name in ["CLAUDE.md", ".claude/settings.json"] {
        if fs::remove_file(format!("{d}/{name}")).is_ok() {
            said += &format!("deleted {d}/{name}\n");
        }
    }
    let _ = fs::remove_dir(format!("{d}/.claude"));
    client::ask("", json!({"op": "phantom", "text": "off"}))?;
    Ok(if said.is_empty() { "nothing to take out\n".into() } else { format!("{said}ph has no phantom now. Your notes stay in {d}\n") })
}

/// The command that ph runs for φ: a pane called `phantom`, with `run` in it.
pub fn open() -> Result<(), String> {
    notes()?;
    client::ask("", json!({"op": "newtab", "cwd": dir(), "name": client::PHANTOM, "argv": [me(), "phantom-run"], "no_focus": true})).map(|_| ())
}

/// Runs Claude Code in this pane, always in the one conversation of the lead, and once more when
/// it was killed. When he ends it himself the pane goes with it.
pub fn run() -> i32 {
    if let Err(e) = place() {
        eprintln!("ph: {e}");
        return 1;
    }
    let d = dir();
    let id = fs::read_to_string(format!("{d}/.session")).ok().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| {
        let new = Command::new("/usr/bin/uuidgen").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_lowercase()).unwrap_or_default();
        let _ = fs::write(format!("{d}/.session"), &new);
        new
    });
    let mut short = 0;
    loop {
        // A conversation in which nothing was said is not on the disk, and its id can be used again.
        let old = fs::metadata(file(".transcript").trim()).is_ok();
        let began = Instant::now();
        // An old one is asked nothing: each start of ph and each time he opens it again would put the question in his chat.
        // The hook still tells it the state, and waits for what needs him.
        let how: &[&str] = if old { &["--resume", id.trim(), "--name", client::PHANTOM, "--append-system-prompt", crate::told::PHANTOM] } else { &["--session-id", id.trim(), "--name", client::PHANTOM, "--append-system-prompt", crate::told::PHANTOM, FIRST] };
        let ended = Command::new("claude").args(["--model", &model()]).args(how).current_dir(&d).status();
        let status = match ended {
            Ok(s) if s.success() => return 0,
            Ok(s) => s.to_string(),
            Err(e) => e.to_string(),
        };
        short = if began.elapsed() < Duration::from_secs(10) { short + 1 } else { 0 };
        // What a killed program leaves of the terminal's settings.
        let _ = Command::new("/bin/stty").arg("sane").status();
        if short > 1 {
            eprintln!("\r\nph: the phantom does not start: claude ended with {status}. {}", login(Command::new("claude")).unwrap_or_default());
            return 1;
        }
    }
}

/// What is wrong with his login, if something is. After a sign-out from the Mac the programs that
/// ph had started are in no session of his any more: they have no name for him and no keychain.
pub fn login(mut claude: Command) -> Option<String> {
    let cure = "He has to run `ph restart` in a new terminal window. Until then sessions may look busy and cannot work.";
    let say = |c: &str, a: &[&str]| Command::new(c).args(a).stdin(Stdio::null()).stderr(Stdio::null()).output().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()));
    if say("/usr/bin/id", &["-un"]).is_ok_and(|(_, name)| name.trim().parse::<u32>().is_ok()) {
        return Some(format!("ph has lost his login, as after a sign-out from the Mac. {cure}"));
    }
    match claude.args(["auth", "status"]).stdin(Stdio::null()).stderr(Stdio::null()).output().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned())) {
        Ok((ok, text)) if !ok || text.replace(' ', "").contains("\"loggedIn\":false") => Some(format!("Claude Code is not logged in. If the owner was signed out of the Mac: {cure} Otherwise he logs in with `claude auth login`.")),
        _ => None,
    }
}

/// One line on one pane, cut where a person would stop reading.
fn line(p: &Value) -> String {
    let text = |k: &str| p[k].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    let waits = p["children"].as_array().map_or(0, Vec::len);
    // Of one that has ended: with ph done its message is what shows it.
    let silent = if p["shown"] == "done" && p["why_done"] == "" { "it did not say how it ended" } else { "" };
    let either = [("yes", text("yes")), ("no", text("no"))].iter().filter(|e| !e.1.is_empty()).map(|(k, t)| format!("{k}: {t}")).collect::<Vec<_>>().join(", ");
    let mut parts = vec![text("about"), text("needs"), either, text("msg"), silent.into()];
    parts.dedup(); // a need is the message too, while nothing else is
    let said = parts.iter().filter(|t| !t.is_empty()).map(|t| t.chars().take(160).collect::<String>()).collect::<Vec<_>>().join(" | ");
    let folder = p["cwd"].as_str().unwrap_or("");
    // A time and no count of minutes: a line that says nothing new is then the same text as the last time, and is not told again.
    let now = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_secs() as i64);
    let since = p["waiting_since"].as_i64().map(|t| format!(", waits since {} UTC", crate::temp::clock_at(t, if now - t < 20 * 3600 { c"%H:%M" } else { c"%Y-%m-%d %H:%M" }, true))).unwrap_or_default();
    // His word for it is the name of its tab.
    let name = [p["name"].as_str().unwrap_or(""), p["tab"].as_str().unwrap_or("")];
    let yours = match p["parent"].as_str().unwrap_or("") {
        "" => String::new(),
        by if by == client::my_pane() => ", started by you".into(),
        by => format!(", worker of {by}"),
    };
    format!("- {}{} ({}{}{since}{yours}){}{said}\n", name[0], if name[1].is_empty() || name[0] == name[1] { String::new() } else { format!(" \"{}\"", name[1]) }, folder.rsplit('/').next().unwrap_or(""), if waits > 0 { format!(", +{waits}") } else { String::new() }, if said.is_empty() { "" } else { ": " })
}

/// The first line of all that it is told: the time, the numbers, and the wait if it waits itself.
fn head(title: &str, since: u64, told: &[&Value]) -> String {
    let wait = if wait::on() { String::new() } else { format!(" To wait from here: ph wait --any --since {since}") };
    let at_work = told.iter().filter(|p| !needs(p) && p["shown"] == "working").count();
    format!("# {title}, from ph at {} UTC: sessions {}, need him {}, at work {at_work}.{wait}\n", crate::temp::clock(c"%Y-%m-%d %H:%M", true), told.len(), told.iter().filter(|p| needs(p)).count())
}

fn gone() -> String {
    login(Command::new("claude")).map(|l| format!("\n## THE LOGIN IS GONE\n{l}\n")).unwrap_or_default()
}

/// Claude Code puts a longer text of a hook into a file that nobody reads.
fn cut(mut out: String) -> String {
    if out.len() > MOST {
        let end = (0..=MOST).rev().find(|i| out.is_char_boundary(*i)).unwrap_or(0);
        out.truncate(end);
        out += "\n(cut here. ph ls --screens has every session, and the files in your folder the rest. Shorten the files.)\n";
    }
    out
}

/// The last yes given in his name, a line each.
fn yes() -> Vec<String> {
    let ledger = fs::read_to_string(client::ledger()).unwrap_or_default();
    let yes: Vec<&str> = ledger.lines().filter(|l| !l.trim().is_empty()).collect();
    yes[yes.len().saturating_sub(5)..].iter().map(|l| (*l).into()).collect()
}

/// How things stand, for the lead to read at a start and after a compaction: from its notes, and from ph now. Its rules
/// come first and the sessions last, so that the cut of a long state falls on what `ph ls --screens` gives again.
pub fn state(since: u64) -> String {
    let panes = panes();
    let mut out = gone();
    let plain = |name: &str| file(name).lines().filter(|l| !l.starts_with("# ") && !l.trim().is_empty()).map(String::from).collect::<Vec<_>>();
    out += &format!("\n## Your rules.md\n{}\n", plain("rules.md").join("\n"));
    // Named and shown here: it looked for them in its own folder, and said that there was no yes.
    let yes = yes();
    let new = if fs::read_to_string(client::mandate()).is_ok_and(|t| t == here(MANDATE)) { " It is still as ph wrote it: tell him once that it is there for him to change." } else { "" };
    // With its lines, or it reads the file before each yes, which is a step more.
    let mandate = fs::read_to_string(client::mandate()).unwrap_or_default();
    let lines: String = mandate.lines().filter(|l| l.contains("Who:") || l.starts_with(|c: char| c.is_ascii_digit())).map(|l| format!("{l}\n")).collect();
    out += &format!("\n## Yes in his name\nBy {}.{new}\n{lines}The last ones in {}:\n{}\n", client::mandate(), client::ledger(), if yes.is_empty() { "none so far".into() } else { yes.join("\n") });
    // The names of what it knows, so that it looks there before it answers from memory. The owner, 27 December 2026: "you
    // log things EAGERLY". Before the tasks, which are long.
    let kb = file("kb/index.md");
    if !kb.trim().is_empty() {
        out += &format!("\n## Your kb/index.md\n{}\n", kb.trim());
    }
    // Without what stands under Projects, which it reads in the file when it needs it.
    let mut under = false;
    let tasks: Vec<String> = plain("tasks.md").into_iter().filter(|l| { if l.starts_with("## ") { under = l.trim() == "## Projects"; } !under }).collect();
    out += &format!("\n## Your tasks.md\n{}\n", tasks.join("\n"));
    out += &format!("\n## The last of your log.md\n{}\n", lately());
    out += &sessions();
    head("How things stand", since, &told(&panes)) + &cut(out)
}

/// With his words: the first line, and under it only what differs from `known`, which is what it was told the last
/// time. A session that is not named is as it was, so each old copy in its talk stays short.
fn news(since: u64, known: &str, facts: &[(String, String)], panes: &[Value]) -> String {
    let known: Vec<(&str, &str)> = known.lines().filter_map(|l| l.split_once('\t')).collect();
    let mut new: String = facts.iter().filter(|(name, text)| !known.contains(&(name.as_str(), text.as_str()))).map(|(_, text)| format!("- {text}\n")).collect();
    let mut closed: Vec<&str> = known.iter().map(|k| k.0).filter(|name| !name.is_empty() && !facts.iter().any(|f| f.0 == *name)).collect();
    closed.dedup();
    closed.iter().for_each(|name| new += &format!("- {name}: closed\n"));
    let out = gone() + &if new.is_empty() { String::new() } else { format!("\n## New since you last heard\n{new}") };
    head("Only what is new, the rest is as before (ph ls --screens)", since, &told(panes)) + &cut(out)
}

/// The sessions that it hears of: the agents, and a shell only when it needs him.
fn told(panes: &[Value]) -> Vec<&Value> {
    panes.iter().filter(|p| needs(p) || !["unknown", "none"].contains(&p["shown"].as_str().unwrap_or(""))).collect()
}

/// What it is told again when it changes, a line each: every session under its title, with its name before it so that
/// one that is closed can be said, and the last yes given in his name.
fn facts(panes: &[Value]) -> Vec<(String, String)> {
    let title = |p: &Value| GROUPS.iter().find(|(_, of)| if of.is_empty() { needs(p) } else { p["shown"] == *of }).map_or("", |g| g.0);
    let sessions = told(panes).into_iter().map(|p| (p["name"].as_str().unwrap_or("").to_string(), format!("{}: {}", title(p), line(p).trim_start_matches("- ").trim_end())));
    sessions.chain(yes().into_iter().map(|l| (String::new(), format!("Yes in his name: {l}")))).collect()
}

/// The titles under which the sessions stand, and the state that each is for. The first is for all that need him.
const GROUPS: [(&str, &str); 7] = [("Needs him", ""), ("At work", "working"), ("Stopped, and he may not have seen it", "done"), ("Ended with an error", "error"), ("At rest", "idle"), ("An agent that has not said its state", "unknown"), ("A shell or another program", "none")];

fn needs(p: &Value) -> bool {
    p["shown"] == "blocked" || p["needs"].as_str().is_some_and(|n| !n.is_empty())
}

fn snapshot() -> Value {
    client::ask("", json!({"op": "state"})).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// All panes but the lead's.
fn panes() -> Vec<Value> {
    snapshot()["tabs"].as_array().into_iter().flatten().filter(|t| t["phantom"] != true).flat_map(|t| {
        let mut panes = t["panes"].as_array().cloned().unwrap_or_default();
        panes.iter_mut().for_each(|p| p["tab"] = t["name"].clone());
        panes
    }).filter(|p| p["name"] != client::PHANTOM).collect()
}

/// `ph ls --screens`: all that says what is running, in one call: each session with its subagents, the last commit where it
/// works and the end of its screen, and the automations. One look had been a call for the list, one for the screens and
/// one for the automations, and the owner, 26 December 2026: "it seems every single step does ask for multiple steps so
/// let's make sure things are fast".
pub fn screens() -> String {
    let auto = crate::auto::cli::run(&[]).unwrap_or_else(|e| e);
    format!("{}\n## Automations\n{auto}\n", listed(true)).trim_start().into()
}

/// What stands under a session's line there. One at rest has said its last word, so a few lines do.
fn under(p: &Value, commits: &mut std::collections::BTreeMap<String, String>) -> String {
    let cut = |t: &str| t.chars().take(160).collect::<String>();
    let mut out = String::new();
    for c in p["children"].as_array().into_iter().flatten() {
        let text = |k: &str| client::one_line(c[k].as_str().unwrap_or(""));
        out += cut(&format!("    subagent {}: {} since {} {}", text("name"), text("state"), crate::auto::clock(c["since"].as_i64().unwrap_or(0)), text("question"))).trim_end();
        out.push('\n');
    }
    let folder = p["cwd"].as_str().unwrap_or("").to_string();
    let commit = commits.entry(folder.clone()).or_insert_with(|| {
        let o = Command::new("git").args(["-C", &folder, "log", "-1", "--format=%h %cr: %s"]).stdin(Stdio::null()).output();
        o.map(|o| cut(String::from_utf8_lossy(&o.stdout).trim())).unwrap_or_default()
    });
    if !commit.is_empty() {
        out += &format!("    last commit there: {commit}\n");
    }
    // What a "done" is held against: a file that it names and that is not there is how a false one is found.
    if p["shown"] == "done" || p["shown"] == "idle" {
        let mut names: Vec<String> = fs::read_dir(&folder).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned() + if e.path().is_dir() { "/" } else { "" }).filter(|n| !n.starts_with('.')).collect();
        names.sort();
        names.truncate(40);
        out += &format!("    in its folder: {}\n", names.join(" "));
    }
    let lines: Vec<&str> = p["text"].as_str().unwrap_or("").lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    let most = if p["shown"] == "idle" { 3 } else { 12 };
    lines[lines.len().saturating_sub(most)..].iter().for_each(|l| out += &format!("    | {}\n", cut(l)));
    out
}

/// The sessions, by what they want of him, the longest wait first.
pub fn sessions() -> String {
    listed(false)
}

fn listed(look: bool) -> String {
    let mut commits = Default::default();
    let (mut out, mut panes) = (String::new(), panes());
    panes.sort_by_key(|p| p["waiting_since"].as_i64().unwrap_or(i64::MAX)); // the longest wait first
    for (title, of) in GROUPS {
        if !look && ["unknown", "none"].contains(&of) {
            continue;
        }
        let rows: String = panes.iter().filter(|p| if of.is_empty() { needs(p) } else { !needs(p) && p["shown"] == of }).map(|p| line(p) + &if look { under(p, &mut commits) } else { String::new() }).collect();
        if !rows.is_empty() {
            out += &format!("\n## {title}\n{rows}");
        }
    }
    if panes.is_empty() {
        out += "\nNo session is open.\n";
    }
    out
}

/// What ended its wait and how to wait again, if that is what it is woken by: Claude Code gives
/// the notice of a command that ended behind it to this hook as if it were his words.
fn woken(prompt: &str) -> Option<(String, String)> {
    let path = prompt.trim_start().strip_prefix("<task-notification>")?.split_once("<output-file>")?.1.split_once("</output-file>")?.0;
    let said = fs::read_to_string(path).ok()?;
    // Claude Code adds a line of its own with the exit code.
    let (what, since) = said.rsplit_once("\nsince ")?;
    let mut rest = since.lines();
    let since = rest.next()?.parse::<u64>().ok()?;
    // Its alarm and its stall, if it gave them.
    let with = rest.next().and_then(|l| l.strip_prefix("with ")).map(|w| format!(" {w}")).unwrap_or_default();
    Some((what.into(), format!("ph wait --any --since {since}{with}")))
}

/// It was woken and is about to end its turn. With no wait behind it it would hear of nothing more, which a model
/// forgets: so it is held, once. Not when he has typed since, and not when no session works or waits for him and no time is to come: nothing would.
fn held(given: &Value) -> Option<Value> {
    if wait::on() {
        return None;
    }
    let path = format!("{}/.woken", dir());
    let again = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    let waits = given["background_tasks"].as_array().into_iter().flatten().any(|t| t["command"].as_str().is_some_and(|c| c.contains("wait --any")));
    let any = panes().iter().any(|p| p["shown"] == "working" || p["shown"] == "blocked");
    ((any || again.contains("--until")) && !waits && given["stop_hook_active"] != true).then(|| json!({"decision": "block", "reason": format!("I was woken and do not wait again yet, so I would hear of nothing more. I run this in the background (run_in_background) and then end my turn: {again}")}))
}

/// What he typed goes into its log.md, by ph and not by the model, which forgets: a new start then still knows what he
/// said. Not what another session or a program put in the box.
fn note(given: &Value) {
    let said = given["prompt"].as_str().unwrap_or("");
    if given["hook_event_name"] != "UserPromptSubmit" || log::who(said) != "he" {
        return;
    }
    he_said(said);
}

/// Both forms do it, so that the other one knows it after a change.
pub fn he_said(what: &str) {
    let line = format!("- {} UTC, he said: {}\n", crate::temp::clock(c"%Y-%m-%d %H:%M", true), client::one_line(what));
    let _ = fs::OpenOptions::new().create(true).append(true).open(format!("{}/log.md", dir())).and_then(|mut f| f.write_all(line.as_bytes()));
}

/// The last of log.md, a line each.
pub fn lately() -> String {
    let log = file("log.md");
    let last: Vec<String> = log.lines().filter(|l| l.starts_with("- ")).map(|l| l.chars().take(300).collect()).collect();
    last[last.len().saturating_sub(12)..].join("\n")
}

/// `ph phantom-state`, and with --hook what Claude Code runs at its starts, after a compaction and with
/// his words. With his words it is one line and what is new since the last time, else the whole state.
pub fn tell(hook: bool) {
    let mut given = String::new();
    if hook {
        let _ = std::io::stdin().read_to_string(&mut given);
    }
    let given: Value = serde_json::from_str(&given).unwrap_or_default();
    if hook {
        // Of the talk before too, if this is the start of another. A log that fails must not stop a turn.
        let _ = log::gather();
        note(&given);
    }
    if given["hook_event_name"] == "Stop" {
        return held(&given).into_iter().for_each(|v| println!("{v}"));
    }
    // Asked for before the sessions, so that nothing falls between the two.
    let since = snapshot()["since"].as_u64().unwrap_or(0);
    let panes = panes();
    let facts = facts(&panes);
    let text = if given["hook_event_name"] == "UserPromptSubmit" { news(since, &file(".said"), &facts, &panes) } else { state(since) };
    if hook {
        if given["hook_event_name"] == "SessionStart" {
            wait::begins(since);
        }
        print!("{}", wait::ended());
        let _ = fs::remove_file(format!("{}/.woken", dir()));
        if let Some((what, again)) = given["prompt"].as_str().and_then(woken).filter(|_| !wait::on()) {
            let _ = fs::write(format!("{}/.woken", dir()), &again);
            println!("Your wait has ended:\n{what}\nYou hear of nothing more until you wait again. Before you end this turn, run this in the background (run_in_background): {again}\n");
        }
        let _ = fs::write(format!("{}/.transcript", dir()), given["transcript_path"].as_str().unwrap_or(""));
        let _ = fs::write(format!("{}/.said", dir()), facts.iter().map(|(name, text)| format!("{name}\t{text}\n")).collect::<String>());
    }
    print!("{text}");
}
