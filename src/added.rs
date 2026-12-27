// Plugins of other people: `ph plugins add, update` and `remove`. What is fetched is shown on a page, and only a
// key that the person presses there takes it. <PH_DIR>/plugins/.added/NAME then has where it is from and a fingerprint of
// each of its files, and one whose files are not those any more is off (`off`), whoever starts it. A folder that
// somebody put there by hand has no such file, and is used as it is. Not here: what a plugin.conf means (plug.rs).
use crate::plug::{self, Plugin};
use crate::quick::{self, Raw};
use crate::{client, index};
use serde_json::json;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Component, Path};
use std::process::{Command, Stdio};

/// All files of a plugin are read each time it is used, so it cannot be of any size.
const MOST: u64 = 20 << 20;
const BOLD: &str = "\x1b[1m";
const RED: &str = "\x1b[31m";
const YELLOW: &str = "\x1b[33m";
const GREEN: &str = "\x1b[32m";
const PLAIN: &str = "\x1b[0m";

/// Where one that was added is from, and what it was at the yes.
#[derive(Default)]
pub struct Record {
    pub source: String,
    /// In that repository; empty for all of it.
    pub folder: String,
    pub commit: String,
    prints: BTreeSet<String>,
}

impl Record {
    fn parse(text: &str) -> Record {
        let (head, prints) = text.split_once("\n\n").unwrap_or((text, ""));
        let get = |key: &str| head.lines().filter_map(|l| l.split_once(" = ")).find(|l| l.0 == key).map_or(String::new(), |l| l.1.to_string());
        Record { source: get("source"), folder: get("folder"), commit: get("commit"), prints: prints.lines().map(String::from).collect() }
    }

    fn text(&self) -> String {
        let prints: Vec<&str> = self.prints.iter().map(String::as_str).collect();
        format!("source = {}\nfolder = {}\ncommit = {}\n\n{}\n", self.source, self.folder, self.commit, prints.join("\n"))
    }

    pub fn from(&self) -> String {
        let folder = if self.folder.is_empty() { String::new() } else { format!(", folder {}", self.folder) };
        plain(&format!("{}{folder}, commit {}", self.source, short(&self.commit)))
    }
}

fn short(commit: &str) -> String {
    commit.chars().take(7).collect()
}

fn path(ph_dir: &str, name: &str) -> String {
    format!("{ph_dir}/plugins/.added/{name}")
}

/// What is known of one that was added; None for a folder that is his own.
pub fn record(ph_dir: &str, name: &str) -> Option<Record> {
    fs::read(path(ph_dir, name)).ok().map(|t| Record::parse(&String::from_utf8_lossy(&t)))
}

/// Why a plugin that was added is off: which files are not as they were at the yes. Empty if all are.
pub fn off(ph_dir: &str, name: &str, dir: &Path) -> String {
    let was = match fs::read(path(ph_dir, name)) {
        Ok(t) => Record::parse(&String::from_utf8_lossy(&t)).prints,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return String::new(),
        Err(e) => return format!("off: cannot read {}: {e}", path(ph_dir, name)),
    };
    let files = differ(&was, &prints(dir));
    if files.is_empty() { files } else { format!("off, since it is not what you said yes to: {files} changed; ph plugins update {name} shows it") }
}

/// The names of the files that are not the same in both.
fn differ(a: &BTreeSet<String>, b: &BTreeSet<String>) -> String {
    let files: BTreeSet<&str> = a.symmetric_difference(b).filter_map(|l| l.split_once("  ").map(|l| l.1)).collect();
    let some: Vec<&str> = files.iter().take(3).copied().collect();
    some.join(", ") + &if files.len() > 3 { format!(" and {} more", files.len() - 3) } else { String::new() }
}

/// Each file under it, by its path from there, and never through a link.
fn files(dir: &Path) -> Vec<String> {
    let (mut left, mut out) = (vec![dir.to_path_buf()], Vec::new());
    while let Some(d) = left.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                left.push(p);
            } else if e.file_name() != ".DS_Store" {
                // The Finder leaves those wherever he looks.
                out.push(p.strip_prefix(dir).unwrap_or(&p).display().to_string());
            }
        }
    }
    out.sort();
    out
}

/// A line for each file, its SHA-256 and its name, as shasum prints them.
fn prints(dir: &Path) -> BTreeSet<String> {
    unsafe extern "C" {
        // Of libSystem, which every program of a Mac has, so no crate is needed for it.
        fn CC_SHA256(data: *const u8, len: u32, md: *mut u8) -> *mut u8;
    }
    let print = |f: String| {
        let p = dir.join(&f);
        // Where a link leads is what it is, and not what is there. A pipe would hold us.
        let data = match p.symlink_metadata() {
            Ok(m) if m.is_symlink() => fs::read_link(&p).map(|l| format!("link {}", l.display()).into_bytes()).unwrap_or_default(),
            Ok(m) if m.is_file() => fs::read(&p).unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut md = [0u8; 32];
        // SAFETY: it reads len bytes of data, which lives until then, and writes the 32 of md.
        unsafe { CC_SHA256(data.as_ptr(), data.len() as u32, md.as_mut_ptr()) };
        format!("{}  {}", md.iter().map(|b| format!("{b:02x}")).collect::<String>(), plain(&f))
    };
    files(dir).into_iter().map(print).collect()
}

/// Without what a terminal would act on, or what hides or turns round the text beside it.
fn plain(s: &str) -> String {
    s.chars().map(|c| if c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}') { '?' } else { c }).collect()
}

// ---- fetch ----

/// Git runs nothing of a stranger here: no hooks, no submodules, and no address that is a command.
fn git(at: &Path, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new("git");
    c.arg("-C").arg(at).args(["-c", "core.hooksPath=/dev/null", "-c", "protocol.ext.allow=never"]).args(args);
    c.env("GIT_TERMINAL_PROMPT", "0").env_remove("GIT_DIR").env_remove("GIT_WORK_TREE").env_remove("GIT_INDEX_FILE").stdin(Stdio::null());
    let o = c.output().map_err(|e| format!("cannot run git: {e}"))?;
    let said = String::from_utf8_lossy(&o.stderr);
    if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).trim().into()) } else { Err(format!("git {}: {}", args[0], plain(said.trim().lines().last().unwrap_or("it failed")))) }
}

/// A folder like ph's own with only the new files in it, which is looked at and then taken or deleted.
struct Stage(String);

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Fetches it, of that commit or the newest one. Nothing of it runs.
fn fetch(ph_dir: &str, name: &str, source: &str, folder: &str, commit: &str) -> Result<(Stage, Record), String> {
    if source.starts_with('-') || !Path::new(folder).components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(format!("{source} {folder} is not an address and a folder in it"));
    }
    // Those of pages that were ended before they could delete them.
    for e in fs::read_dir(format!("{ph_dir}/plugins")).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|t| t.as_secs() > 86400));
        if old && e.file_name().to_string_lossy().starts_with(".new-") {
            let _ = fs::remove_dir_all(e.path());
        }
    }
    let stage = Stage(format!("{ph_dir}/plugins/.new-{}", std::process::id()));
    let (got, to) = (Path::new(&stage.0).join("got"), Path::new(&stage.0).join("plugins"));
    let failed = |e: std::io::Error| format!("cannot write in {}: {e}", stage.0);
    fs::create_dir_all(&got).and_then(|_| fs::create_dir_all(&to)).map_err(failed)?;
    git(&got, &["init", "-q", "--template="])?;
    git(&got, &["fetch", "-q", "--depth", "1", "--no-tags", "--", source, if commit.is_empty() { "HEAD" } else { commit }])?;
    git(&got, &["checkout", "-q", "FETCH_HEAD"])?;
    let commit = git(&got, &["rev-parse", "HEAD"])?;
    fs::remove_dir_all(got.join(".git")).map_err(failed)?;
    let (from, dir) = (if folder.is_empty() { got.clone() } else { got.join(folder) }, to.join(name));
    if !from.join("plugin.conf").is_file() {
        return Err(format!("there is no plugin.conf in {}, so this is no plugin", if folder.is_empty() { source } else { folder }));
    }
    fs::rename(&from, &dir).map_err(failed)?;
    let all = files(&dir);
    if let Some(l) = all.iter().find(|f| dir.join(f).is_symlink()) {
        return Err(format!("{} is a link, which can lead out of the plugin; ph takes none with links", plain(l)));
    }
    if all.iter().filter_map(|f| dir.join(f).metadata().ok()).map(|m| m.len()).sum::<u64>() > MOST {
        return Err(format!("it has more than {} MB", MOST >> 20));
    }
    let r = Record { source: source.into(), folder: folder.into(), commit, prints: prints(&dir) };
    fs::write(format!("{}/record", stage.0), r.text()).map_err(failed)?;
    Ok((stage, r))
}

// ---- the commands ----

/// `ph plugins add ADDRESS [FOLDER]`.
pub fn add(address: &str, folder: &str) -> Result<String, String> {
    let dir = client::dir();
    let folder = folder.trim_matches('/');
    // Git runs in a folder of its own, where a path from here leads nowhere.
    let source = fs::canonicalize(address).map_or(address.to_string(), |p| p.display().to_string());
    let name = [folder, source.trim_end_matches('/')].into_iter().find(|w| !w.is_empty()).and_then(|w| w.rsplit(['/', ':']).next()).unwrap_or_default().trim_end_matches(".git").to_string();
    if plug::owned(&name) {
        return Err(format!("ph {name} is ph's own command, so no plugin can have that name"));
    }
    if Path::new(&format!("{dir}/plugins/{name}")).exists() {
        return Err(format!("there is a plugin {name} already{}", if record(&dir, &name).is_some() { format!("; ph plugins update {name} looks for a newer one") } else { String::new() }));
    }
    let (stage, _) = fetch(&dir, &name, &source, folder, "")?;
    plug::read(&stage.0, &name)?;
    show(stage, &name, &format!("add the plugin {name}? ph plugins add {address} {folder}"))
}

/// Its page, in a popup of the person. An agent cannot say yes for them, so that they are asked is all it gets.
fn show(stage: Stage, name: &str, asks: &str) -> Result<String, String> {
    let me = client::my_pane();
    if client::panes().iter().any(|p| p["pane"] == me.as_str() && !["", "none"].contains(&p["state"].as_str().unwrap_or(""))) {
        client::ask(&me, json!({"op": "needs", "pane": me, "text": client::one_line(asks.trim())}))?;
        return Err("only the person can say yes to a plugin. They see now that you ask, and the command shows them its page in a shell".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
    client::ask(&me, json!({"op": "popup", "cwd": client::dir(), "title": format!("plugin {name}"), "size": "80x90", "argv": [exe, "plugins", "yes", stage.0, name]}))?;
    std::mem::forget(stage); // it is the page's now
    Ok(format!("{name}: its page is open, and y there takes it"))
}

/// `ph plugins update [NAME]`: with a name its page, else a line for each that was added.
pub fn update(name: &str) -> Result<String, String> {
    let dir = client::dir();
    let one = |name: &str| -> Result<Option<Stage>, String> {
        let r = record(&dir, name).ok_or(format!("{name} was not added from anywhere, so there is nothing newer; its folder is yours"))?;
        let (stage, new) = fetch(&dir, name, &r.source, &r.folder, "")?;
        let is = prints(&Path::new(&dir).join("plugins").join(name));
        Ok((new.prints != r.prints || is != r.prints).then_some(stage))
    };
    if !name.is_empty() {
        return match one(name)? {
            Some(stage) => show(stage, name, &format!("look at the change of the plugin {name}? ph plugins update {name}")),
            None => Ok(format!("{name}: nothing new")),
        };
    }
    let mut names: Vec<String> = fs::read_dir(format!("{dir}/plugins/.added")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.retain(|n| Path::new(&format!("{dir}/plugins/{n}")).exists());
    names.sort();
    let say = |n: &String| match one(n) {
        Ok(None) => format!("{n}: nothing new"),
        Ok(Some(_)) => format!("{n}: it differs from yours; ph plugins update {n} shows how"),
        Err(e) => format!("{n}: {e}"),
    };
    Ok(if names.is_empty() { "no plugin was added from anywhere".into() } else { names.iter().map(say).collect::<Vec<_>>().join("\n") })
}

/// `ph plugins remove NAME`.
pub fn remove(name: &str) -> Result<String, String> {
    let dir = client::dir();
    let folder = format!("{dir}/plugins/{name}");
    if record(&dir, name).is_none() {
        return Err(if !name.is_empty() && Path::new(&folder).is_dir() { format!("{name} was not added from anywhere, so this may be the only copy; delete {folder} yourself") } else { format!("there is no plugin {name}") });
    }
    // Without a ph that runs there is no feed to end.
    let _ = client::ask("", json!({"op": "plugins", "name": name, "text": "stop"}));
    let kept = away(&dir, name)?;
    fs::remove_file(path(&dir, name)).map_err(|e| e.to_string())?;
    let data = format!("{dir}/plugins-data/{name}");
    let left = if Path::new(&data).exists() { format!("\nWhat it had saved is still there: {data}") } else { String::new() };
    Ok(format!("{name} is gone{kept}{left}"))
}

/// Takes the folder of one that was added away. What somebody changed in it has no other copy, so that is kept, and said.
fn away(dir: &str, name: &str) -> Result<String, String> {
    let folder = format!("{dir}/plugins/{name}");
    if !Path::new(&folder).exists() {
        return Ok(String::new());
    }
    let failed = |e: std::io::Error| format!("cannot take {folder} away: {e}");
    if off(dir, name, Path::new(&folder)).is_empty() {
        return fs::remove_dir_all(&folder).map(|_| String::new()).map_err(failed);
    }
    let to = format!("{dir}/plugins-data/{name}/changed-{}", index::now());
    fs::create_dir_all(format!("{dir}/plugins-data/{name}")).and_then(|_| fs::rename(&folder, &to)).map_err(failed)?;
    Ok(format!(". Its files had been changed on this Mac, and are kept in {to}"))
}

// ---- the page ----

/// `ph plugins yes STAGE NAME`, which `show` opens and nobody types.
pub fn page(stage: &str, name: &str) -> Result<String, String> {
    let (dir, stage) = (client::dir(), Stage(stage.into()));
    if !stage.0.starts_with(&format!("{dir}/plugins/.new-")) {
        std::mem::forget(stage);
        return Err("ph plugins add opens this page".into());
    }
    let new = plug::read(&stage.0, name)?;
    let mut r = Record::parse(&fs::read_to_string(format!("{}/record", stage.0)).map_err(|e| e.to_string())?);
    // What he sees now is what he says yes to, whatever is in the folder by then.
    r.prints = prints(&new.dir);
    let old = record(&dir, name);
    let diff = old.as_ref().map(|_| diff(&dir, &stage.0, name));
    let mut tty = Raw::enter();
    loop {
        draw(&about(&dir, &new, &r, old.as_ref(), diff.as_deref()), &if diff.is_some() { [("y", "take it"), ("d", "read what changed"), ("r", "read all of it"), ("Esc", "leave it as it is")].to_vec() } else { [("y", "add it"), ("r", "read its files"), ("Esc", "no")].to_vec() });
        match key() {
            'y' => break,
            'd' if diff.is_some() => tty = read(tty, &stage.0, diff.as_deref().unwrap_or_default())?,
            'r' => tty = read(tty, &stage.0, &whole(&new.dir))?,
            '\x1b' => return Ok(String::new()),
            _ => {}
        }
    }
    let said = match take(&dir, &new, &r, old.is_some()) {
        Ok(t) => format!("{GREEN}{t}{PLAIN}"),
        Err(e) => format!("{RED}Nothing was changed: {}{PLAIN}", plain(&e)),
    };
    draw(&[said], &[("Enter", "closes this")]);
    while !['\r', '\x1b'].contains(&key()) {}
    drop(tty);
    Ok(String::new())
}

/// The yes. The record is there before the files, so whatever stops this between the two leaves it off and never unlooked at.
fn take(dir: &str, new: &Plugin, r: &Record, update: bool) -> Result<String, String> {
    let (name, folder) = (&new.name, format!("{dir}/plugins/{}", new.name));
    client::ask(&client::my_pane(), json!({"op": "plugins", "name": name, "text": "yes"}))?;
    if !update && Path::new(&folder).exists() {
        return Err(format!("there is a plugin {name} by now"));
    }
    let kept = away(dir, name)?;
    fs::create_dir_all(format!("{dir}/plugins/.added")).and_then(|_| fs::write(path(dir, name), r.text())).and_then(|_| fs::rename(&new.dir, &folder)).map_err(|e| e.to_string())?;
    let p = plug::read(dir, name)?;
    let all = plug::all(dir);
    let feed = client::ask("", if p.get("feed").is_empty() { json!({"op": "plugins", "name": name, "text": "stop"}) } else { json!({"op": "plugins", "name": name}) });
    let key = p.key(&all).ok().filter(|k| !k.is_empty()).map(|k| format!(" C-{} {k} opens it.", client::leader()));
    let run = (!p.get("run").is_empty()).then(|| format!(" ph {name} runs it."));
    let feed = feed.err().map(|e| format!(" Its feed did not start: {}", plain(&e)));
    Ok(format!("{name} is there{kept}.{}{}{}", key.unwrap_or_default(), run.unwrap_or_default(), feed.unwrap_or_default()))
}

/// What a plugin runs, and when: his keys for it, in words.
fn runs(p: &Plugin) -> Vec<(String, String)> {
    let place = p.place().unwrap_or("popup");
    let place = match place {
        "popup" => "in a popup".to_string(),
        "tab" => "in a tab".into(),
        p => format!("{p} of a pane"),
    };
    let key = if p.wants().is_empty() { String::new() } else { format!("C-{} {}, ", client::leader(), p.wants()) };
    let opens = if p.get("opens").is_empty() { String::new() } else { format!(", for files {}", p.get("opens")) };
    let when = [("feed", "all the time, from the start of ph".to_string()), ("run", format!("when you type ph {}", p.name)), ("view", format!("{key}{place}{opens}")), ("test", format!("only for ph plugins test {}", p.name))];
    when.into_iter().filter(|w| !p.get(w.0).is_empty()).map(|w| (p.get(w.0).to_string(), w.1)).collect()
}

fn about(dir: &str, new: &Plugin, r: &Record, old: Option<&Record>, diff: Option<&str>) -> Vec<String> {
    let name = &new.name;
    let mut out = vec![format!("{BOLD}{name}{PLAIN}  {}", new.get("about")), String::new(), format!("From {}", r.from())];
    out.push(format!("{YELLOW}Nobody has looked at it for you.{PLAIN}"));
    out.push(String::new());
    out.push(format!("{BOLD}It runs as you:{PLAIN} it can read, change and delete what you can. ph cannot hold it back."));
    out.push(String::new());
    let had = old.and_then(|_| plug::read(dir, name).ok());
    let was = had.as_ref().map(runs);
    for (what, when) in runs(new) {
        let new = was.as_ref().is_some_and(|w| !w.contains(&(what.clone(), when.clone())));
        out.push(format!("  {}{what:<24}{PLAIN} {when}{}", if new { YELLOW } else { "" }, if new { " (this is new)" } else { "" }));
    }
    out.push(String::new());
    let all = files(&new.dir);
    let texts: Vec<Option<String>> = all.iter().map(|f| text(&new.dir.join(f))).collect();
    out.push(format!("{} files, {} lines to read", all.len(), texts.iter().flatten().map(|t| t.lines().count()).sum::<usize>()));
    for f in all.iter().zip(&texts).filter(|f| f.1.is_none()).map(|f| f.0) {
        use std::os::unix::fs::PermissionsExt;
        if new.dir.join(f).metadata().is_ok_and(|m| m.permissions().mode() & 0o111 != 0) {
            out.push(format!("{YELLOW}{} is a built program, which nobody can read{PLAIN}", plain(f)));
        }
    }
    let others: Vec<Plugin> = plug::all(dir).into_iter().filter(|p| p.name != *name).collect();
    let wrong = new.problems(&others, None);
    if !wrong.is_empty() {
        out.extend([String::new(), format!("{RED}As it is, this does not work:{PLAIN}")]);
        out.extend(wrong.iter().map(|w| format!("  {}", plain(&w.replace(&format!("{}/", new.dir.display()), "./")))));
    }
    if let (Some(old), Some(diff)) = (old, diff) {
        let changed = differ(&old.prints, &prints(&Path::new(dir).join("plugins").join(name)));
        if !changed.is_empty() {
            out.extend([String::new(), format!("{RED}Changed on this Mac after your yes, so it is off:{PLAIN} {changed}")]);
            out.push("Below, - is what is on this Mac now and + is what y puts there. What is there now is kept.".into());
        }
        out.extend([String::new(), format!("{BOLD}Your {} and this {}:{PLAIN}", short(&old.commit), short(&r.commit))]);
        out.extend(diff.lines().map(|l| match l.chars().next() {
            Some('+') => format!("{GREEN}{l}{PLAIN}"),
            Some('-') => format!("{RED}{l}{PLAIN}"),
            Some(' ' | '@') => l.into(),
            _ => format!("{BOLD}{l}{PLAIN}"),
        }));
    }
    out
}

/// What is on this Mac against the new one, with a line for the name of each file.
fn diff(dir: &str, stage: &str, name: &str) -> String {
    let (old, new) = (format!("plugins/{name}"), format!("{}/plugins/{name}", stage.strip_prefix(&format!("{dir}/")).unwrap_or(stage)));
    let o = Command::new("git").arg("-C").arg(dir).args(["diff", "--no-index", "--no-ext-diff", "--no-textconv", "--no-color", "--no-renames", "--src-prefix=", "--dst-prefix=", "--", &old, &new]).env_remove("GIT_DIR").stdin(Stdio::null()).output();
    let text = o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let (mut out, mut head, mut from) = (Vec::new(), false, String::new());
    let file = |l: &str| l.strip_prefix(&format!("{new}/")).or(l.strip_prefix(&format!("{old}/"))).map(String::from);
    for l in text.lines() {
        // The head of a file ends with its first @@, and one that is no text has only a line.
        if l.starts_with("diff --git ") {
            head = true;
        } else if head && l.starts_with("@@") {
            head = false;
            out.push(plain(l));
        } else if !head {
            out.push(plain(l));
        } else if let Some(f) = l.strip_prefix("--- ") {
            from = file(f).unwrap_or_default();
        } else if let Some(f) = l.strip_prefix("+++ ") {
            out.push(match (from.is_empty(), file(f)) {
                (true, f) => format!("{} (new)", f.unwrap_or_default()),
                (_, None) => format!("{from} (gone)"),
                (_, Some(f)) => f,
            });
        } else if l.starts_with("Binary files ") {
            out.push(l.replace(&format!("{new}/"), "").replace(&format!("{old}/"), ""));
        }
    }
    out.join("\n")
}

/// A file as text that shows all that is in it; None if it is no text.
fn text(file: &Path) -> Option<String> {
    let t = String::from_utf8(fs::read(file).ok()?).ok().filter(|t| !t.contains('\0'))?;
    Some(t.lines().map(|l| plain(&l.replace('\t', "    "))).collect::<Vec<_>>().join("\n"))
}

fn whole(dir: &Path) -> String {
    files(dir).iter().map(|f| format!("======== {} ========\n{}\n", plain(f), text(&dir.join(f)).unwrap_or("(no text)".into()))).collect::<Vec<_>>().join("\n")
}

/// In less, on a screen of its own, and back.
fn read(tty: Raw, stage: &str, t: &str) -> Result<Raw, String> {
    let file = format!("{stage}/read.txt");
    fs::write(&file, t).map_err(|e| e.to_string())?;
    drop(tty);
    // No LESS of his: with -R in it a file could hide its lines.
    let _ = Command::new("/usr/bin/less").arg("-~").arg(&file).env_remove("LESS").env_remove("LESSOPEN").env("LESSSECURE", "1").status();
    Ok(Raw::enter())
}

/// The lines, cut to the window, and the keys always in sight below them.
fn draw(lines: &[String], keys: &[(&str, &str)]) {
    let (cols, rows) = quick::size();
    let all: Vec<String> = lines.iter().flat_map(|l| wrap(l, cols.saturating_sub(4).max(20))).collect();
    let room = rows.saturating_sub(4).max(1);
    let mut out = String::from("\x1b[?25l\x1b[2J\x1b[H\r\n");
    let shown = if all.len() > room { room - 1 } else { all.len() };
    all[..shown].iter().for_each(|l| out += &format!("  {l}{PLAIN}\r\n"));
    if shown < all.len() {
        out += &format!("  ... and {} lines more\r\n", all.len() - shown);
    }
    let keys: Vec<String> = keys.iter().map(|k| format!("{BOLD}{}{PLAIN} {}", k.0, k.1)).collect();
    quick::out((out + "\r\n  " + &keys.join("   ")).as_bytes());
}

/// At its spaces, and what goes on begins as far in as the line did. Colours take no room.
fn wrap(l: &str, cols: usize) -> Vec<String> {
    let wide = |s: &str| {
        let mut ink = false;
        s.chars().filter(|c| { let was = ink; ink = *c == '\x1b' || ink && *c != 'm'; !was && !ink }).count()
    };
    let indent = " ".repeat(l.len() - l.trim_start().len());
    let (mut out, mut line) = (Vec::new(), String::new());
    for w in l.split_inclusive(' ') {
        if wide(&line) + wide(w.trim_end()) > cols && !line.trim().is_empty() {
            out.push(std::mem::replace(&mut line, indent.clone()));
        }
        line += w;
    }
    out.push(line);
    out
}

/// The next key that this page knows, Escape when nobody is there any more.
fn key() -> char {
    let mut b = [0u8; 64];
    loop {
        match std::io::stdin().read(&mut b) {
            Ok(n) if n > 0 => match &b[..n] {
                b"\x1b" | b"\x1b[27u" | b"\x03" | b"\x1b[99;5u" => return '\x1b',
                [c @ (b'y' | b'd' | b'r' | b'\r')] => return *c as char,
                _ => {}
            },
            _ => return '\x1b',
        }
    }
}
