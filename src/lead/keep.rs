// The history of the phantom's notes, so that a spoiled one can be brought back. ph saves it in the hook at the end of each
// turn, in ~/.ph/phantom.git: outside of the phantom's folder, which the phantom writes itself and could otherwise change
// what git runs. What goes in is a short list of names, and never a file with a line that looks like a secret. No scanner
// finds each secret, so the list does most of the work. The simpler way, git in that folder, was not taken for that reason.
// With `ph set backup=ADDRESS` it is sent to a repository of the person's, and `ph phantom restore ADDRESS` brings the
// notes back from there. Not here: making that repository, and a history of anything but these notes.
use super::{NOTES, dir, wait::settings};
use crate::{auto, client};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Read, Seek, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// All that ever leaves the phantom's folder. Not log.md, which has the words of the host user, nor the briefs and the talk.
const LISTED: [&str; 5] = ["rules.md", "tasks.md", "tasks/", "backlog.md", "kb/"];
const BIGGEST: u64 = 1_000_000;
const MAIN: &str = "refs/heads/main";
/// Seconds between two sendings, unless the last one failed.
const PAUSE: i64 = 600;
/// So long sending may fail before the phantom hears of it: a Mac is without a network now and then.
const DAY: i64 = 24 * 3600;

fn repo() -> String {
    format!("{}/phantom.git", client::dir())
}

/// Whether a file of that name belongs in the history. No hidden name, so no `..` and no `.git` either.
fn listed(name: &str) -> bool {
    let ours = LISTED.iter().any(|l| if l.ends_with('/') { name.starts_with(l) } else { name == *l });
    ours && name.ends_with(".md") && !name.contains(char::is_control) && name.split('/').all(|part| !part.is_empty() && !part.starts_with('.'))
}

/// All that is there under those names but folders, and where a link leads is not looked at.
fn there() -> Vec<(String, fs::Metadata)> {
    let mut left: Vec<String> = LISTED.iter().map(|l| l.trim_end_matches('/').into()).collect();
    let mut found = Vec::new();
    while let Some(name) = left.pop() {
        let path = format!("{}/{name}", dir());
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => left.extend(fs::read_dir(&path).into_iter().flatten().flatten().filter_map(|e| Some(format!("{name}/{}", e.file_name().to_str()?)))),
            Ok(m) => found.push((name, m)),
            Err(_) => {}
        }
    }
    found
}

/// The notes on that list as they are now: ordinary text files, and no second name of a file that lies elsewhere.
fn notes() -> BTreeMap<String, Vec<u8>> {
    let fine = there().into_iter().filter(|(name, m)| m.is_file() && m.nlink() == 1 && m.len() < BIGGEST && listed(name));
    fine.filter_map(|(name, _)| {
        let mut text = Vec::new();
        fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(format!("{}/{name}", dir())).ok()?.read_to_end(&mut text).ok()?;
        (!text.contains(&0)).then_some((name, text))
    }).collect()
}

/// `ph.json` in that repository, so that who deletes the history begins anew in all.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Kept {
    /// What each file was when it was saved last: with nothing changed no git is started.
    files: BTreeMap<String, u64>,
    /// The files that are held back, and in how many lines, as the phantom was told.
    held: BTreeMap<String, usize>,
    /// It was told that git fails.
    broken: bool,
    /// How many commits there are, and how many of them had arrived at the address when it was sent to last.
    commits: u64,
    sent: u64,
    /// That address, when sending began last, and since when it fails, or 0.
    to: String,
    tried: i64,
    failing: i64,
    /// The phantom was told that it fails, and that the server did not say whether a stranger can read it.
    told: bool,
    unproven: bool,
}

fn with<T>(f: impl FnOnce(&mut Kept) -> T) -> std::io::Result<T> {
    let mut at = fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(format!("{}/ph.json", repo()))?;
    at.lock()?;
    let mut text = String::new();
    at.read_to_string(&mut text)?;
    let mut k = serde_json::from_str(&text).unwrap_or_default();
    let r = f(&mut k);
    at.set_len(0)?;
    at.rewind()?;
    at.write_all(json!(k).to_string().as_bytes())?;
    Ok(r)
}

/// No settings of the person's: so no hook, no signature, no address of theirs and no login.
fn plain(cmd: &mut Command) {
    std::env::vars_os().filter(|(k, _)| k.to_string_lossy().starts_with("GIT_")).for_each(|(k, _)| {
        cmd.env_remove(k);
    });
    cmd.env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null");
}

/// git on that repository, on this Mac alone.
fn git(args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    plain(&mut cmd);
    cmd.arg(format!("--git-dir={}", repo())).args(args).current_dir(repo()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let run = cmd.spawn().and_then(|mut child| {
        // One that ends early says so with its status.
        let _ = child.stdin.take().map(|mut i| i.write_all(input));
        child.wait_with_output()
    });
    // Not what git says: that can quote a note.
    run.ok().filter(|o| o.status.success()).map(|o| o.stdout).ok_or_else(|| format!("git {} failed", args[0]))
}

/// git over the network, for `secs` at most, and what it said last if it failed. It never asks: with `login` the person's own
/// settings and keys answer, and without, nothing of theirs does, also not `~/.netrc`.
fn far(args: &[&str], login: bool, secs: u64) -> Result<(), String> {
    let mut cmd = Command::new("git");
    if !login {
        plain(&mut cmd);
        cmd.env("HOME", repo()).env("XDG_CONFIG_HOME", repo());
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0").env("GIT_ASKPASS", "/usr/bin/false").env("SSH_ASKPASS_REQUIRE", "never").env("LC_ALL", "C");
    cmd.arg(format!("--git-dir={}", repo())).args(args).current_dir(repo()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    // SAFETY: setsid is async-signal-safe. Without a terminal ssh cannot ask in the pane of the phantom.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    };
    let mut child = cmd.spawn().map_err(|e| format!("git cannot be started: {e}"))?;
    let end = Instant::now() + Duration::from_secs(secs);
    while matches!(child.try_wait(), Ok(None)) {
        if Instant::now() > end {
            crate::pty::kill_group(child.id() as i32, libc::SIGKILL);
            let _ = child.wait();
            return Err(format!("timed out after {secs} seconds"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    if out.status.success() { Ok(()) } else { Err(said) }
}

/// Hands the phantom a line of ph's, with its next turn (wait.rs, `post`).
fn post(text: &str) {
    let line = format!("{}\n", json!({"t": auto::now(), "text": format!("From ph itself:\n{text}")}));
    let _ = fs::OpenOptions::new().create(true).append(true).open(format!("{}/.post", dir())).and_then(|mut f| {
        f.lock()?;
        f.write_all(line.as_bytes())
    });
}

/// A folder with a git of its own is its owner's to look after.
fn own() -> bool {
    fs::symlink_metadata(format!("{}/.git", dir())).is_ok()
}

/// At the end of a turn, and when an address is given. It waits for no network: another program sends (`send`).
pub fn save() {
    if own() || fs::create_dir_all(repo()).is_err() {
        return;
    }
    let to = address_now();
    let due = with(|k| {
        let failed = commit(k).is_err();
        if failed && !k.broken {
            post(&format!("The history of your notes in {} was not saved, since git failed there. ph tries again at the end of each turn.", repo()));
        }
        k.broken = failed;
        if k.to != to {
            (k.to, k.sent, k.tried, k.failing, k.told, k.unproven) = (to.clone(), 0, 0, 0, false, false);
        }
        let due = !to.is_empty() && k.commits > k.sent && (k.failing > 0 || !(0..PAUSE).contains(&(auto::now() - k.tried)));
        if due {
            k.tried = auto::now();
        }
        due
    });
    if due.unwrap_or(false) {
        // In a group of its own, so that it outlives the hook.
        let _ = Command::new(super::me()).arg("phantom-send").process_group(0).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

fn commit(k: &mut Kept) -> Result<(), String> {
    let now = notes();
    let (mut files, mut held, mut names, mut changes) = (k.files.clone(), BTreeMap::new(), Vec::new(), Vec::new());
    // Gone, and not merely something that ph does not save, as a link in its place: then its last good version stays.
    files.retain(|name, _| {
        let gone = fs::symlink_metadata(format!("{}/{name}", dir())).is_err_and(|e| e.kind() == ErrorKind::NotFound);
        if gone {
            changes.extend(format!("D {name}\n").bytes());
            names.push(name.clone());
        }
        !gone
    });
    for (name, text) in &now {
        let mut print = DefaultHasher::new();
        text.hash(&mut print);
        let print = print.finish();
        if files.get(name) == Some(&print) {
            continue;
        }
        let lines: Vec<String> = String::from_utf8_lossy(text).lines().enumerate().filter(|(_, l)| secret(l)).map(|(i, _)| (i + 1).to_string()).collect();
        if secret(name) || !lines.is_empty() {
            if lines.len().max(1) > k.held.get(name).copied().unwrap_or(0) {
                let place = if secret(name) { format!("The name of a file in {}/", name.split('/').next().unwrap_or("")) } else { format!("{name}, line {},", lines.join(" and ")) };
                post(&format!("{place} looks like a secret, so ph keeps that file out of the history of your notes. The last good version stays there. Take the secret out, and the file is saved again."));
            }
            held.insert(name.clone(), lines.len().max(1));
            continue;
        }
        changes.extend(format!("M 100644 inline {name}\ndata {}\n", text.len()).bytes());
        changes.extend(text);
        changes.push(b'\n');
        names.push(name.clone());
        files.insert(name.clone(), print);
    }
    k.held = held;
    if names.is_empty() {
        return Ok(());
    }
    begin()?;
    let said = title(&names, &now);
    let mut from = if git(&["rev-parse", "--verify", "--quiet", MAIN], b"").is_ok() { format!("from {MAIN}^0\n") } else { String::new() };
    if k.files.is_empty() {
        // What was there before is not known, as after a restore: from now on only what ph lets in.
        from += "deleteall\n";
    }
    let head = format!("commit {MAIN}\ncommitter ph <ph@localhost> {} +0000\ndata {}\n{said}\n{from}", auto::now(), said.len());
    // It takes the files from here and never looks at a folder, so no .gitattributes has a say in it. And it is one process.
    git(&["fast-import", "--quiet", "--date-format=raw"], &[head.as_bytes(), &changes].concat())?;
    k.files = files;
    k.commits += 1;
    let _ = git(&["gc", "--auto", "--quiet"], b"");
    Ok(())
}

fn begin() -> Result<(), String> {
    if fs::exists(format!("{}/HEAD", repo())).unwrap_or(false) {
        return Ok(());
    }
    fs::create_dir_all(repo()).map_err(|e| format!("cannot make {}: {e}", repo()))?;
    git(&["init", "--bare", "--quiet", "--template=", "--initial-branch=main"], b"").map(|_| ())
}

/// The first line of a commit: what is new in kb/log.md, else the names.
fn title(names: &[String], now: &BTreeMap<String, Vec<u8>>) -> String {
    const LOG: &str = "kb/log.md";
    let new = names.iter().any(|n| n == LOG).then(|| git(&["cat-file", "blob", &format!("{MAIN}:{LOG}")], b"").ok()).flatten().and_then(|old| {
        let (old, new) = (String::from_utf8_lossy(&old), String::from_utf8_lossy(now.get(LOG)?));
        new.lines().find(|l| !l.trim().is_empty() && !old.lines().any(|o| o == *l)).map(|l| l.trim_start_matches("- ").to_string())
    });
    let said = new.filter(|l| !secret(l)).unwrap_or_else(|| names.join(", "));
    client::one_line(&said).chars().take(200).collect()
}

/// Whether a line looks like it holds a secret. Rather once too often: the file is only held back, and the phantom told.
fn secret(line: &str) -> bool {
    line.contains("-----BEGIN") && line.contains("PRIVATE KEY") || password(line) || random(line) || named(line)
}

/// `name:password@` in an address. In `host:80/@name` the number is a port.
fn password(line: &str) -> bool {
    line.split("://").skip(1).any(|rest| {
        let who = rest.split_whitespace().next().unwrap_or("").split_once('@').and_then(|(who, _)| who.split_once(':'));
        who.is_some_and(|(_, word)| !word.is_empty() && !word.split_once('/').is_some_and(|(port, _)| port.chars().all(|c| c.is_ascii_digit())))
    })
}

/// 24 or more letters and digits in a row, or with - and _ among them if they are mixed as nobody writes a name. Not where a
/// link leads, which is the name of a file or of a page, and not the id of a session.
fn random(line: &str) -> bool {
    let mut parts = line.split("](");
    let text = parts.next().unwrap_or("").to_string() + &parts.map(|p| p.split_once(')').map_or("", |(_, after)| after)).collect::<Vec<_>>().join(" ");
    let both = |w: &str| w.contains(|c: char| c.is_ascii_digit()) && w.contains(|c: char| c.is_ascii_alphabetic());
    let id = |w: &str| w.len() == 36 && w.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && w.chars().all(|c| c == '-' || c.is_ascii_hexdigit());
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_').filter(|w| w.len() >= 24 && both(w) && !id(w)).any(|w| {
        let turns = w.as_bytes().windows(2).filter(|p| p[0].is_ascii_digit() && p[1].is_ascii_alphabetic() || p[0].is_ascii_alphabetic() && p[1].is_ascii_digit()).count();
        let mixed = turns >= 3 && w.contains(|c: char| c.is_ascii_uppercase()) && w.contains(|c: char| c.is_ascii_lowercase());
        mixed || w.split(['-', '_']).any(|w| w.len() >= 24 && both(w))
    })
}

/// A word such as password, and up to 6 words later `is`, `:` or `=` with something behind it that has letters and digits.
fn named(line: &str) -> bool {
    let low = line.to_ascii_lowercase();
    let word = |w: &str| ["password", "passwd", "passphrase", "secret", "token", "credential"].iter().any(|k| w.contains(k)) || w.ends_with("key") || ["keys", "pwd", "pin", "pass"].contains(&w);
    let marks = [" is ", ":", "="].iter().flat_map(|m| low.match_indices(m)).map(|(at, m)| (at, at + m.len()));
    marks.into_iter().any(|(before, after)| {
        let value = low[after..].trim_start_matches(|c: char| !c.is_alphanumeric()).split_whitespace().next().unwrap_or("").trim_end_matches(|c: char| !c.is_alphanumeric());
        let holds = value.len() >= 6 && value.contains(|c: char| c.is_ascii_digit()) && value.contains(|c: char| c.is_ascii_alphabetic());
        holds && !value.contains("://") && !value.ends_with(".md") && low[..before].split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).rev().take(7).any(word)
    })
}

/// Where the history may go to and come from. An address with a password is not repeated in the answer, nor kept anywhere.
pub fn address(to: &str) -> Result<(), String> {
    const HOW: &str = "an address is https://HOST/PATH, git@HOST:PATH, ssh://git@HOST/PATH, or the whole path of a repository on this Mac";
    let word = Err("that address has a name or a password in it, and ph keeps none: leave it out, and git takes the login that it knows for that server".to_string());
    if to.contains(char::is_control) {
        return Err(HOW.into());
    }
    if to.starts_with('/') || to.starts_with("file:///") {
        return Ok(());
    }
    if password(to) {
        return word;
    }
    if let Some(rest) = to.strip_prefix("https://") {
        let host = rest.split('/').next().unwrap_or("");
        return if host.contains('@') || named(to) { word } else if host.is_empty() || to.contains(' ') { Err(HOW.into()) } else { Ok(()) };
    }
    let (host, path) = to.strip_prefix("ssh://").map_or_else(|| to.split_once(':'), |rest| rest.split_once('/')).unwrap_or_default();
    // git@HOST:PATH has no second @, and NAME:PASSWORD@HOST:PATH has it behind the colon.
    if !to.starts_with("ssh://") && path.contains('@') {
        return word;
    }
    let fine = host.starts_with(|c: char| c.is_ascii_alphanumeric()) && !host.contains('/') && !path.is_empty() && !path.starts_with(':') && !to.contains(' ') && (to.starts_with("ssh://") || !to.contains("://"));
    if fine { Ok(()) } else { Err(HOW.into()) }
}

/// The address as a stranger would open it. None for a folder on this Mac.
fn web(to: &str) -> Option<String> {
    if to.starts_with('/') || to.starts_with("file://") {
        return None;
    }
    if to.starts_with("https://") {
        return Some(to.into());
    }
    let (host, path) = to.strip_prefix("ssh://").map_or_else(|| to.split_once(':'), |rest| rest.split_once('/'))?;
    let host = host.rsplit('@').next()?.split(':').next()?;
    Some(format!("https://{host}/{}", path.trim_start_matches('/')))
}

/// Whether a stranger can read it, asked without any login. None: its server gave no answer that says so.
fn public(to: &str) -> Option<bool> {
    let Some(web) = web(to) else { return Some(false) };
    match far(&["ls-remote", "--quiet", "--", &web, "HEAD"], false, 30) {
        Ok(()) => Some(true),
        Err(e) => ["could not read Username", "Authentication failed", "not found", "error: 401", "error: 403", "error: 404"].iter().any(|w| e.contains(w)).then_some(false),
    }
}

/// What `ph set backup=ADDRESS` set, or nothing.
fn address_now() -> String {
    settings()["backup"].as_str().unwrap_or("").into()
}

/// `ph phantom-send`: one at a time, and what it finds out is kept for the end of the next turn.
pub fn send() {
    let Ok(one) = fs::File::create(format!("{}/ph.send", repo())) else { return };
    if one.try_lock().is_err() {
        return;
    }
    let to = address_now();
    let Ok(commits) = with(|k| k.commits) else { return };
    if to.is_empty() {
        return;
    }
    // Asked each time, since a repository can be made public later.
    let known = public(&to);
    let went = if known == Some(true) { Err(String::new()) } else { far(&["push", "--quiet", "--", &to, &format!("{MAIN}:{MAIN}")], true, 300) };
    let _ = with(|k| {
        if k.to != to {
            return;
        }
        let Err(why) = went else {
            (k.sent, k.failing, k.told) = (commits, 0, false);
            if known.is_none() && !std::mem::replace(&mut k.unproven, true) {
                post(&format!("ph sent the history of your notes to {to}, but its server did not say whether a stranger can read it. Tell the host user, who can look whether that repository is private."));
            }
            return;
        };
        if k.failing == 0 {
            k.failing = auto::now();
        }
        if !k.told && known == Some(true) {
            k.told = true;
            post(&format!("ph sends the history of your notes no more: {to} can be read by anybody, without a login. Tell the host user, who can make that repository private, or run `ph set backup=off`."));
        } else if !k.told && auto::now() - k.failing >= DAY {
            k.told = true;
            post(&format!("The history of your notes has not reached {to} for a day. ph tries again at the end of each turn. git says: {}. Tell the host user.", last(&why)));
        }
    });
}

/// The line of git's that says why. One that looks like a secret is not handed on.
fn last(said: &str) -> String {
    let line = said.lines().rev().find(|l| ["fatal:", "error:", "! ["].iter().any(|w| l.contains(w))).or(said.lines().last()).unwrap_or("nothing");
    if secret(line) { "nothing that ph can repeat".into() } else { client::one_line(line).chars().take(300).collect() }
}

fn left_alone() -> Result<(), String> {
    if own() { Err(format!("{} has a git of its own, which ph leaves alone: it keeps no history of it and restores nothing into it", dir())) } else { Ok(()) }
}

/// `ph set backup=ADDRESS`, with whatever else is set in the same command. The daemon says whether who asks may, and keeps the address.
pub fn set(words: &[String]) -> Result<String, String> {
    left_alone()?;
    let to = words.iter().filter_map(|w| w.strip_prefix("backup=")).next_back().unwrap_or("").trim();
    // Looked at here first, so that a password goes into no request.
    for w in words.iter().filter_map(|w| w.strip_prefix("backup=")).filter(|w| *w != "off") {
        address(w.trim())?;
    }
    fs::create_dir_all(repo()).map_err(|e| format!("cannot make {}: {e}", repo()))?;
    let known = if to == "off" { Some(false) } else { public(to) };
    if known == Some(true) {
        return Err(format!("{to} can be read by anybody, without a login, so ph sends no notes there. Make that repository private, or name another. Nothing was changed"));
    }
    let said = client::ask(json!({"op": "set", "argv": words}))?;
    // At once, also with an address that is set already: who has just asked for a backup takes it for one, and may leave this Mac.
    let _ = with(|k| k.tried = 0);
    save();
    Ok(said + if known.is_none() { "\nIts server did not say whether a stranger can read it. Look whether that repository is private." } else { "" })
}

/// `ph phantom restore ADDRESS`. Only what is on the list and an ordinary file comes out of what is there, and only into notes that nobody has used. The
/// history goes on from the one that came, so that the next sending fits onto it.
pub fn restore(from: &str) -> Result<String, String> {
    left_alone()?;
    address(from)?;
    client::ensure_daemon()?;
    client::ask(json!({"op": "phantom", "text": "restore"}))?;
    const CAME: &str = "refs/ph/came";
    let as_made = |name: &str| NOTES.iter().any(|(n, text)| *n == name && fs::read_to_string(format!("{}/{name}", dir())).is_ok_and(|t| t == *text));
    let used = || there().into_iter().filter(|(name, _)| !name.contains("/.")).find(|(name, m)| !m.is_file() || !as_made(name)).map(|(name, _)| name);
    let refuse = |name: String| format!("{}/{name} is not as ph made it: notes are only brought back into a folder that nobody has used. Nothing was changed", dir());
    if let Some(name) = used() {
        return Err(refuse(name));
    }
    begin()?;
    far(&["fetch", "--quiet", "--no-tags", "--", from, &format!("+{MAIN}:{CAME}")], true, 300).map_err(|e| {
        let empty = e.contains("couldn't find remote ref");
        if empty { format!("{from} is empty: no notes of a phantom were ever sent there. Nothing was changed") } else { format!("nothing came from {from}, and nothing was changed. git says: {}", last(&e)) }
    })?;
    let list = git(&["ls-tree", "-r", "-z", CAME], b"")?;
    let all: Vec<&str> = list.split(|b| *b == 0).filter(|l| !l.is_empty()).map(|l| std::str::from_utf8(l).unwrap_or("")).collect();
    let mut notes = Vec::new();
    for (what, name) in all.iter().filter_map(|l| l.split_once('\t')).filter(|(what, name)| what.starts_with("100") && listed(name)) {
        let text = git(&["cat-file", "blob", what.rsplit(' ').next().unwrap_or("")], b"")?;
        if (text.len() as u64) < BIGGEST {
            notes.push((name, text));
        }
    }
    if notes.is_empty() {
        return Err(format!("there are no notes of a phantom in {from}. Nothing was changed"));
    }
    with(|k| {
        // Again, since a turn of the phantom may have ended meanwhile.
        if let Some(name) = used() {
            return Err(refuse(name));
        }
        for (name, text) in &notes {
            let path = format!("{}/{name}", dir());
            let folder = path.rsplit_once('/').map_or("", |p| p.0);
            fs::create_dir_all(folder).and_then(|_| fs::write(&path, text)).map_err(|e| format!("cannot write {path}: {e}"))?;
        }
        // The history of this Mac until now stays as a branch.
        let _ = git(&["update-ref", "refs/ph/before", MAIN], b"");
        git(&["update-ref", MAIN, CAME], b"")?;
        k.files.clear();
        Ok(())
    }).map_err(|e| format!("cannot write in {}: {e}", repo()))??;
    let names: String = notes.iter().map(|(name, _)| format!("  {name}\n")).collect();
    let left = all.len() - notes.len();
    let out = if left > 0 { format!("{left} more there are no notes of a phantom, and stay out.\n") } else { String::new() };
    Ok(format!("brought {} into {}:\n{names}{out}What the phantom may approve does not come back: that is {}.\nIt reads the notes at its next start: ph close phantom starts it anew. To send them there from now on: ph set backup={from}", if notes.len() == 1 { "1 note".into() } else { format!("{} notes", notes.len()) }, dir(), client::mandate()))
}
