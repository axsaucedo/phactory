// An act that waits for the host user, written out in full: the command says itself what it does and where, so that nothing which changes
// between their yes and the command can make another act of it. Only such a one gets a card that does not hold the session up (permit.rs).
// Rejected: to bind a yes to whatever a short form meant when it was asked, since git and gh take the rest from settings, from the folder
// and from the other side at the moment at which they run.
use crate::command;
use crate::permit::{FAR, addresses, bare, git, out};
use std::path::Path;
use std::process::Command;
use std::time::Instant;

pub struct Full {
    /// The kind of act and what it is for: of one such there is one card.
    pub act: String,
    /// What the command does not say itself, for the card. It is looked up anew when the command comes again, and has to be the same.
    pub facts: String,
}

pub const FORMS: &str = "a forced push: git -C /WHOLE/PATH push --force-with-lease=BRANCH:OLD-HASH REMOTE NEW-HASH:refs/heads/BRANCH, with the name of the remote, and nothing beside it
a branch deleted on the other side: the same with :refs/heads/BRANCH at the end
a repository: gh repo edit|create|delete github.com/OWNER/REPO, a new one with nothing but --public, --private, --internal, --description, --homepage, --gitignore, --license, --team, --add-readme, --disable-issues and --disable-wiki
a release: gh release create|delete TAG -R github.com/OWNER/REPO, a new one with --target HASH, and each file by its whole path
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
    // Only git and gh by their names: the file at a path of its own could be another one by then.
    let words: Vec<&str> = act.words.iter().map(String::as_str).collect();
    match words[..] {
        ["git", "-C", dir, "push", lease, remote, spec] => push(dir, lease, remote, spec),
        ["gh", "repo", what @ ("edit" | "create" | "delete"), repo, ref rest @ ..] if slug(repo) => {
            if what == "create" && !plain(rest) {
                return Err("it has an option that ph does not let through for a new repository".into());
            }
            // A name can go over to another repository, and its number cannot.
            let facts = if what == "create" { String::new() } else { number(repo)? };
            Ok(Full { act: format!("{what} {repo}"), facts })
        }
        ["gh", "release", what @ ("create" | "delete"), tag, ref rest @ ..] if !tag.starts_with('-') => release(what, tag, rest, if moved { "" } else { cwd }),
        _ => Err("it does not say everything itself".into()),
    }
}

fn hash(s: &str) -> bool {
    [40, 64].contains(&s.len()) && s.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// HOST/OWNER/REPO. Without the host gh takes the one of a variable or of its login.
fn slug(s: &str) -> bool {
    let word = |w: &str| !w.is_empty() && !w.starts_with(['-', '.']) && w.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    s.split('/').count() == 3 && s.split('/').next().is_some_and(|host| host.contains('.')) && s.split('/').all(word)
}

/// The number that GitHub gave a repository, as its interface says it now. A name from before a change of the name leads to it too, and is refused.
fn number(slug: &str) -> Result<String, String> {
    let (host, repo) = slug.split_once('/').unwrap_or_default();
    let said = out(Command::new("gh").args(["api", "--hostname", host, &format!("repos/{repo}"), "-q", r#""\(.id) \(.full_name)""#]), Instant::now() + FAR);
    let said = said.ok_or("gh could not ask the other side which repository that is now")?;
    match said.trim().split_once(' ') {
        Some((id, name)) if name.eq_ignore_ascii_case(repo) && !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) => Ok(format!("\nthe repository there now: number {id}")),
        _ => Err("that is not the name which the repository has now".into()),
    }
}

/// Whether a new repository has nothing but options that ph knows and that say all of it themselves. One that is not in these lists is refused,
/// also one that gh learns later. Short ones are not in them, since several can stand in one word.
fn plain(rest: &[&str]) -> bool {
    let mut words = rest.iter();
    while let Some(w) = words.next() {
        let (option, value) = w.split_once('=').map_or((*w, None), |(o, v)| (o, Some(v)));
        match option {
            "--description" | "--homepage" | "--gitignore" | "--license" | "--team" if value.is_some() || words.next().is_some() => {}
            "--public" | "--private" | "--internal" | "--add-readme" | "--disable-issues" | "--disable-wiki" => {}
            _ => return false,
        }
    }
    true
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
    let set = |keys: &[&str]| names.lines().any(|n| keys.contains(&n));
    let [mirror, vcs, receives] = ["mirror", "vcs", "receivepack"].map(|k| format!("remote.{remote}.{k}"));
    if set(&[&mirror, "push.recursesubmodules", "submodule.recurse", "push.followtags", "push.pushoption"]) {
        return Err("git's settings there push more than the command says (remote.NAME.mirror, push.recurseSubmodules, submodule.recurse, push.followTags or push.pushOption)".into());
    }
    if set(&[&vcs, &receives, "core.gitproxy"]) || names.lines().any(|n| n.starts_with("http.") && n.ends_with(".curloptresolve")) {
        return Err("git's settings there lead a push another way (remote.NAME.vcs, remote.NAME.receivepack, core.gitProxy or http.curloptResolve)".into());
    }
    let to = addresses(at, until, remote).ok_or("git knows no such remote there")?;
    // Without :// it is one of ssh if a : stands before the first /.
    let by_ssh = to.iter().any(|u| u.split_once("://").map_or_else(|| u.split('/').next().is_some_and(|h| h.contains(':')), |(kind, _)| kind.contains("ssh")));
    if to.iter().any(|u| u.starts_with("git://")) && std::env::var("GIT_PROXY_COMMAND").is_ok_and(|v| !v.is_empty()) {
        return Err("GIT_PROXY_COMMAND leads a push another way there".into());
    }
    let to: Vec<String> = to.iter().map(|u| bare(u)).collect::<Option<_>>().ok_or("ph cannot tell the host of the remote's address for sure: it knows a path, NAME@HOST:PATH, and https, ssh, git and file with plain signs")?;
    let ssh = if by_ssh { ssh(at, until, set(&["core.sshcommand"]))? } else { String::new() };
    let what = if new.is_empty() { "nothing: the branch is deleted".into() } else { git(at, until, &["log", "-1", "--no-show-signature", "--format=%h %s", new, "--"]).ok_or("there is no such commit there")?.trim().to_string() };
    Ok(Full { act: format!("push {branch} {}", to.join(" ")), facts: format!("\ntarget: {}{ssh}\nit puts there: {what}", to.join(" and ")) })
}

/// What git starts for ssh, if it is told so: first by the variable, then by its settings.
fn ssh(at: &Path, until: Instant, set: bool) -> Result<String, String> {
    let told = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let by = match told("GIT_SSH_COMMAND") {
        None if set => Some(git(at, until, &["config", "core.sshCommand"]).ok_or("git did not say its settings there")?),
        None => told("GIT_SSH"),
        by => by,
    };
    let Some(by) = by else { return Ok(String::new()) };
    // A shell reads it, and a new line there begins another command.
    if by.trim().contains('\n') {
        return Err("what git starts for ssh there has more than 1 line".into());
    }
    Ok(format!("\nssh is started as: {}", by.trim()))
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
    let (light, own) = (format!("refs/tags/{tag}"), format!("refs/tags/{tag}^{{}}"));
    let refs = git(Path::new("/"), Instant::now() + FAR, &["ls-remote", "--", &format!("https://{repo}"), &light, &own]).ok_or("git could not ask the other side for that tag: it needs a login for https there")?;
    // git finds other names too that only end so. A tag with words of its own has its commit behind the second.
    let find = |name: &str| refs.lines().filter_map(|l| l.split_once('\t')).find(|l| l.1 == name).map(|l| l.0);
    let there = find(&own).or_else(|| find(&light));
    if there.is_none() && what == "create" && !hash(target) {
        return Err("that tag is not there, and without --target HASH it would come from whatever stands there by then".into());
    }
    let mut facts = format!("{}\nthe tag there now: {}", number(repo)?, there.unwrap_or("none"));
    for f in files {
        let at = Path::new(cwd).join(f);
        // gh opens a pattern itself.
        if f.contains(['*', '?', '[', '\\']) {
            return Err("a file is a pattern: name each one".into());
        }
        if !at.is_absolute() || !at.is_file() {
            return Err(format!("ph finds no file {f}: write its whole path"));
        }
        let sum = out(Command::new("/usr/bin/shasum").args(["-a", "256", "--"]).arg(&at), Instant::now() + FAR).ok_or("a file took too long to read")?;
        facts += &format!("\nfile: {f} {}", sum.split_whitespace().next().unwrap_or("").trim_start_matches('\\'));
    }
    Ok(Full { act: format!("release {tag} {repo}"), facts })
}
