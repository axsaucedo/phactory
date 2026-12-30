// An act that waits for the host user, written out in full: the command says itself what it does and where, so that nothing which changes
// between their yes and the command can make another act of it. Only such a one gets a card that does not hold the session up (permit.rs).
// Rejected: to bind a yes to whatever a short form meant when it was asked, since git and gh take the rest from settings, from the folder
// and from the other side at the moment at which they run.
use crate::command;
use crate::permit::{FAR, bare, git, out};
use std::path::Path;
use std::process::Command;
use std::time::Instant;

pub struct Full {
    /// The kind of act and what it is for: of one such there is one card.
    pub act: String,
    /// What the command does not say itself, for the card. It is looked up anew when the command comes again, and has to be the same.
    pub facts: String,
}

pub const FORMS: &str = "a forced push: git -C /WHOLE/PATH push --force-with-lease=BRANCH:OLD-HASH REMOTE NEW-HASH:refs/heads/BRANCH, and nothing beside it
a branch deleted on the other side: the same with :refs/heads/BRANCH at the end
a repository: gh repo edit|create|delete OWNER/REPO, without --source and --push
a release: gh release create|delete TAG -R OWNER/REPO, a new one with --target HASH, and each file by its whole path
Hashes have all their digits. It stands alone, with at most a cd before it, and without variables";

/// The act, or why it gets no card. `cwd` is empty if the agent does not say where the command runs.
pub fn read(command: &str, cwd: &str) -> Result<Full, String> {
    let parts = command::parts(command).unwrap_or_default();
    let (act, moved) = match &parts[..] {
        [act] => (act, false),
        [cd, act] if cd.words.len() == 2 && cd.words[0] == "cd" && cd.writes.is_empty() => (act, true),
        _ => return Err("it is not one act that ph can read for sure".into()),
    };
    if !act.writes.is_empty() {
        return Err("it writes into a file too".into());
    }
    let mut words: Vec<&str> = act.words.iter().map(String::as_str).collect();
    // A program by its whole path is one that the card shows.
    if words.first().is_some_and(|w| w.starts_with('/')) {
        words[0] = words[0].rsplit('/').next().unwrap_or("");
    }
    match words[..] {
        ["git", "-C", dir, "push", lease, remote, spec] => push(dir, lease, remote, spec),
        ["gh", "repo", what @ ("edit" | "create" | "delete"), repo, ref rest @ ..] if slug(repo) => {
            // Short options can stand in one word, and -s is --source.
            let brings = |o: &&str| o.starts_with('-') && (!o.starts_with("--") || ["--source", "--push", "--remote"].iter().any(|b| o.starts_with(b)));
            if what == "create" && rest.iter().any(brings) {
                return Err("it can bring commits along that no card shows: create the repository first, with long options, and then push".into());
            }
            Ok(Full { act: format!("{what} {repo}"), facts: format!("\nat: {}", host(repo)) })
        }
        ["gh", "release", what @ ("create" | "delete"), tag, ref rest @ ..] if !tag.starts_with('-') => release(what, tag, rest, if moved { "" } else { cwd }),
        _ => Err("it does not say everything itself".into()),
    }
}

fn hash(s: &str) -> bool {
    [40, 64].contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// OWNER/REPO, or HOST/OWNER/REPO.
fn slug(s: &str) -> bool {
    let word = |w: &str| !w.is_empty() && !w.starts_with(['-', '.']) && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (2..=3).contains(&s.split('/').count()) && s.split('/').all(word)
}

fn host(repo: &str) -> String {
    let named = (repo.split('/').count() == 3).then(|| repo.split('/').next().unwrap_or("").to_string());
    named.or_else(|| std::env::var("GH_HOST").ok().filter(|h| !h.is_empty())).unwrap_or("github.com".into())
}

fn push(dir: &str, lease: &str, remote: &str, spec: &str) -> Result<Full, String> {
    let form = || "it is not in the form for a push".to_string();
    let (branch, old) = lease.strip_prefix("--force-with-lease=").and_then(|l| l.split_once(':')).ok_or_else(form)?;
    let (new, to) = spec.split_once(':').ok_or_else(form)?;
    let plain = !branch.is_empty() && !branch.starts_with('-') && branch.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c));
    if !plain || !hash(old) || !(new.is_empty() || hash(new)) || to != format!("refs/heads/{branch}") || remote.starts_with('-') || !dir.starts_with('/') {
        return Err(form());
    }
    let (at, until) = (Path::new(dir), Instant::now() + FAR);
    let names = git(at, until, &["config", "--list", "--name-only"]).ok_or("git did not say its settings there")?;
    if names.lines().any(|n| n.starts_with("remote.") && n.ends_with(".mirror") || n == "push.recursesubmodules") {
        return Err("git's settings there push more than the command says (remote.NAME.mirror or push.recurseSubmodules)".into());
    }
    // One remote can have several addresses, and a push goes to all of them.
    let to = git(at, until, &["remote", "get-url", "--push", "--all", "--", remote]).or_else(|| remote.contains(['/', ':']).then(|| remote.into())).ok_or("git knows no such remote there")?;
    let to: Vec<String> = to.lines().map(|l| bare(l.into())).collect();
    let what = if new.is_empty() { "nothing: the branch is deleted".into() } else { git(at, until, &["log", "-1", "--no-show-signature", "--format=%h %s", new, "--"]).ok_or("there is no such commit there")?.trim().to_string() };
    Ok(Full { act: format!("push {branch} {}", to.join(" ")), facts: format!("\ntarget: {}\nit puts there: {what}", to.join(" and ")) })
}

fn release(what: &str, tag: &str, rest: &[&str], cwd: &str) -> Result<Full, String> {
    let (mut repo, mut target, mut files) = ("", "", Vec::new());
    let mut words = rest.iter();
    while let Some(w) = words.next() {
        let (option, mut value) = w.split_once('=').filter(|_| w.starts_with("--")).map_or((*w, None), |(o, v)| (o, Some(v)));
        let takes = ["-R", "--repo", "--target", "-t", "--title", "-n", "--notes", "-F", "--notes-file", "--notes-start-tag", "--discussion-category"].contains(&option);
        if takes && value.is_none() {
            value = Some(*words.next().ok_or("an option has no value")?);
        }
        match (option, value) {
            ("-R" | "--repo", Some(v)) => repo = v,
            ("--target", Some(v)) => target = v,
            ("-F" | "--notes-file", Some(v)) => files.push(v),
            (_, Some(_)) if takes => {}
            ("-d" | "--draft" | "-p" | "--prerelease" | "--latest" | "--generate-notes" | "--verify-tag" | "--fail-on-no-commits" | "-y" | "--yes" | "--cleanup-tag", _) => {}
            (o, _) if o.starts_with('-') => return Err(format!("ph does not know the option {o} there")),
            (..) => files.push(w.split('#').next().unwrap_or(w)),
        }
    }
    if !slug(repo) || what == "delete" && !files.is_empty() {
        return Err("it does not say everything itself".into());
    }
    let (host, until) = (host(repo), Instant::now() + FAR);
    let path = repo.strip_prefix(&format!("{host}/")).unwrap_or(repo);
    let refs = git(Path::new("/"), until, &["ls-remote", "--", &format!("https://{host}/{path}"), &format!("refs/tags/{tag}"), &format!("refs/tags/{tag}^{{}}")]).ok_or("the other side did not say whether that tag is there")?;
    // The last one is the commit of a tag that has words of its own.
    let there = refs.lines().last().and_then(|l| l.split_whitespace().next());
    if there.is_none() && what == "create" && !hash(target) {
        return Err("that tag is not there, and without --target HASH it would come from whatever stands there by then".into());
    }
    let mut facts = format!("\nat: {host}\nthe tag there now: {}", there.unwrap_or("none"));
    for f in files {
        let at = Path::new(cwd).join(f);
        if !at.is_absolute() || !at.is_file() {
            return Err(format!("ph finds no file {f}: write its whole path"));
        }
        let sum = out(Command::new("/usr/bin/shasum").args(["-a", "256", "--"]).arg(&at), Instant::now() + FAR).ok_or("a file took too long to read")?;
        facts += &format!("\nfile: {f} {}", sum.split_whitespace().next().unwrap_or("").trim_start_matches('\\'));
    }
    Ok(Full { act: format!("release {tag} {repo}"), facts })
}
