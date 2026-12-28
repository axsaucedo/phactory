// The history of the phantom's notes, so that a spoiled one can be brought back. ph saves it in the hook at the end of each
// turn, in ~/.ph/phantom.git: outside of the phantom's folder, which the phantom writes itself and could otherwise change
// what git runs. What goes in is a short list of names, and never a file with a line that looks like a secret. No scanner
// finds each secret, so the list does most of the work. The simpler way, git in that folder, was not taken for that reason.
use super::dir;
use crate::{auto, client};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Read, Seek, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::process::{Command, Stdio};

/// All that ever leaves the phantom's folder. Not log.md, which has the words of the host user, nor the briefs and the talk.
const LISTED: [&str; 5] = ["rules.md", "tasks.md", "tasks/", "backlog.md", "kb/"];
const BIGGEST: u64 = 1_000_000;
const MAIN: &str = "refs/heads/main";

fn repo() -> String {
    format!("{}/phantom.git", client::dir())
}

/// Whether a file of that name belongs in the history. No hidden name, so no `..` and no `.git` either.
fn listed(name: &str) -> bool {
    let ours = LISTED.iter().any(|l| if l.ends_with('/') { name.starts_with(l) } else { name == *l });
    ours && name.ends_with(".md") && !name.contains(char::is_control) && name.split('/').all(|part| !part.is_empty() && !part.starts_with('.'))
}

/// The notes on that list as they are now: ordinary text files, and no link on the way to one, nor a second name of a file
/// that lies elsewhere.
fn notes() -> BTreeMap<String, Vec<u8>> {
    let mut left: Vec<String> = LISTED.iter().map(|l| l.trim_end_matches('/').into()).collect();
    let mut found = BTreeMap::new();
    while let Some(name) = left.pop() {
        let path = format!("{}/{name}", dir());
        let Ok(m) = fs::symlink_metadata(&path) else { continue };
        if m.is_dir() {
            left.extend(fs::read_dir(&path).into_iter().flatten().flatten().filter_map(|e| Some(format!("{name}/{}", e.file_name().to_str()?))));
        } else if m.is_file() && m.nlink() == 1 && m.len() < BIGGEST && listed(&name) {
            let mut text = Vec::new();
            let read = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(&path).and_then(|mut f| f.read_to_end(&mut text));
            if read.is_ok() && !text.contains(&0) {
                found.insert(name, text);
            }
        }
    }
    found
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

/// git on that repository, with nothing of the person's: no settings, so no hook, no signature and no address of theirs.
fn git(args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("git");
    std::env::vars_os().filter(|(k, _)| k.to_string_lossy().starts_with("GIT_")).for_each(|(k, _)| {
        cmd.env_remove(k);
    });
    cmd.env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null");
    cmd.arg(format!("--git-dir={}", repo())).args(args).current_dir(repo()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let run = || {
        let mut child = cmd.spawn()?;
        // One that ends early says so with its status.
        let _ = child.stdin.take().map(|mut i| i.write_all(input));
        child.wait_with_output()
    };
    // Not what git says: that can quote a note.
    let failed = || format!("git {} failed", args[0]);
    let mut run = run;
    run().ok().filter(|o| o.status.success()).map(|o| o.stdout).ok_or_else(failed)
}

/// Hands the phantom a line of ph's, with its next turn (wait.rs, `post`).
fn post(text: &str) {
    let line = format!("{}\n", json!({"t": auto::now(), "text": format!("From ph itself:\n{text}")}));
    let _ = fs::OpenOptions::new().create(true).append(true).open(format!("{}/.post", dir())).and_then(|mut f| {
        f.lock()?;
        f.write_all(line.as_bytes())
    });
}

/// At the end of a turn. A folder with a git of its own is its owner's to look after.
pub fn save() {
    if fs::symlink_metadata(format!("{}/.git", dir())).is_ok() || fs::create_dir_all(repo()).is_err() {
        return;
    }
    let _ = with(|k| {
        let failed = commit(k).is_err();
        if failed && !k.broken {
            post(&format!("The history of your notes in {} was not saved, since git failed there. ph tries again at the end of each turn.", repo()));
        }
        k.broken = failed;
    });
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
    if !fs::exists(format!("{}/HEAD", repo())).unwrap_or(false) {
        git(&["init", "--bare", "--quiet", "--template=", "--initial-branch=main"], b"")?;
    }
    let said = title(&names, &now);
    let from = if git(&["rev-parse", "--verify", "--quiet", MAIN], b"").is_ok() { format!("from {MAIN}^0\n") } else { String::new() };
    let head = format!("commit {MAIN}\ncommitter ph <ph@localhost> {} +0000\ndata {}\n{said}\n{from}", auto::now(), said.len());
    // It takes the files from here and never looks at a folder, so no .gitattributes has a say in it. And it is one process.
    git(&["fast-import", "--quiet", "--date-format=raw"], &[head.as_bytes(), &changes].concat())?;
    k.files = files;
    let _ = git(&["gc", "--auto", "--quiet"], b"");
    Ok(())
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
