// `ph view`: a file to read over what is in front, or printed where it is typed.
// Markdown goes to ph-view, a program of its own (view/) that knows nothing of ph:
// it draws a page in the pane it is started in and adds notes to a file. Code and
// diffs go to bat or less, which he has. A plugin that says it opens a kind of file goes before
// all of these. Not here: how a page's pictures get to his
// terminal (pictures.rs).
use crate::{client, find, look, notes, plug};
use serde_json::{Value, json};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where `make install` puts ph-view, in the staging copy's folder for that one.
pub fn viewer() -> Option<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let asked = std::env::var_os("PH_VIEW_BIN").map(PathBuf::from);
    asked.into_iter().chain([PathBuf::from(client::dir()).join("ph-view"), PathBuf::from(home).join(".local/share/ph/ph-view")]).find(|p| p.is_file())
}

/// A program on his PATH, whole: the daemon's may be another.
fn have(name: &str) -> Option<String> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.is_file()).map(|p| p.display().to_string())
}

pub fn theme() -> String {
    let mut l = look::Look::default();
    let _ = l.change(&format!("theme={}", find::theme()));
    l.theme().map(|c| format!("{:02x}{:02x}{:02x}", c.0, c.1, c.2)).join(",")
}

#[derive(Default)]
struct Asked {
    file: String,
    diff: Option<String>,
    line: u32,
    place: &'static str,
    json: bool,
    print: bool,
    watch: bool,
    all: bool,
}

fn asked(a: &[String]) -> Result<Asked, String> {
    let mut r = Asked::default();
    let mut it = a.iter();
    while let Some(w) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{w} needs a value"));
        match w.as_str() {
            "--line" => r.line = value()?.parse().map_err(|_| "--line is a number")?,
            "--diff" => r.diff = Some(value()?),
            "--split" => r.place = "split",
            "--tab" => r.place = "tab",
            "--full" => r.place = "full",
            "--json" => r.json = true,
            "--wait" => return Err("--wait is gone: ph view says which file his notes come in when he closes the page, and ph wait PANE --state closed waits for that".into()),
            "--watch" => r.watch = true,
            "--print" => r.print = true,
            "--all" => r.all = true,
            "-" => {}
            o if o.starts_with("--") => return Err(format!("no option {o}; {}", crate::rows::usage("view"))),
            f if r.file.is_empty() => r.file = f.into(),
            f => return Err(format!("one file at a time, and {f} is a second")),
        }
    }
    Ok(r)
}

/// What to do with a file, by its name.
fn is(file: &str, kinds: &[&str]) -> bool {
    Path::new(file).extension().is_some_and(|e| kinds.iter().any(|k| e.eq_ignore_ascii_case(k)))
}

pub fn view(a: &[String]) -> Result<String, String> {
    let r = asked(a)?;
    if !r.file.is_empty() && r.diff.is_none() && !Path::new(&r.file).is_file() {
        return Err(format!("no file {}", r.file));
    }
    // A plugin that asks for a kind of its own hands it back to ph, and is not opened again.
    let plugin = plug::opener(&client::dir(), &r.file).filter(|p| r.diff.is_none() && !r.print && std::env::var("PH_PLUGIN").as_ref() != Ok(&p.name));
    let page = r.diff.is_none() && plugin.is_none() && (is(&r.file, &["md", "markdown"]) || r.file.is_empty());
    if r.watch && r.print {
        return Err("--print is over at once, and has nothing to watch".into());
    }
    if r.print {
        return Err(print(&r, page));
    }
    if r.file.is_empty() && r.diff.is_none() {
        return Err(crate::rows::usage("view"));
    }
    if r.diff.is_none() && plugin.is_none() && is(&r.file, &["html", "htm", "pdf", "png", "jpg", "jpeg", "gif", "webp", "svg", "heic"]) {
        let ok = Command::new("open").arg(&r.file).status().is_ok_and(|s| s.success());
        return match ok {
            true if r.json => Ok(json!({"pane": null, "notes": null}).to_string()),
            true => Ok(format!("opened {} outside of ph, which shows Markdown, code and diffs", r.file)),
            false => Err(format!("open {} failed", r.file)),
        };
    }
    let me = client::my_pane();
    let viewer = viewer().filter(|_| page && shows());
    if r.watch && viewer.is_none() {
        return Err(if page { "--watch needs a window that shows pictures, as Ghostty" } else { "--watch is for a page of Markdown" }.into());
    }
    let other = match &plugin {
        Some(p) => {
            let file = std::path::absolute(&r.file).map_err(|e| e.to_string())?;
            p.argv("view").map_err(|e| format!("the plugin {} opens such files: {e}", p.name))?.into_iter().chain([file.display().to_string()]).collect()
        }
        None if viewer.is_none() => reader(&r)?,
        None => Vec::new(),
    };
    let env: std::collections::BTreeMap<_, _> = plugin.iter().flat_map(|p| p.env()).collect();
    let notes = notes::begin(&client::dir(), if r.file.is_empty() { "diff" } else { &r.file })?;
    let argv = match &viewer {
        Some(v) => vec![v.display().to_string(), "--theme".into(), theme(), "--line".into(), r.line.to_string(), "--notes".into(), notes::draft(&notes).display().to_string()].into_iter().chain(r.watch.then(|| "--watch".into())).chain([r.file.clone()]).collect(),
        None => other,
    };
    let title = match &r.diff {
        Some(d) => format!("{} since {d}", if r.file.is_empty() { "all files" } else { &r.file }),
        None => r.file.clone(),
    };
    let cwd = std::env::current_dir().map_or(String::new(), |d| d.display().to_string());
    let pane = client::ask(&me, match r.place {
        "split" => json!({"op": "split", "pane": me, "data": client::b64("h"), "cwd": cwd, "argv": argv, "env": env, "notes": notes}),
        "tab" => json!({"op": "newtab", "cwd": cwd, "argv": argv, "env": env, "notes": notes}),
        _ => json!({"op": if r.place == "full" { "popup" } else { "page" }, "pane": if r.place == "full" { "" } else { &me }, "cwd": cwd, "size": "90x92", "title": title, "argv": argv, "env": env, "notes": notes}),
    })
    .inspect_err(|_| notes::forget(&notes))?;
    if ["split", "tab"].contains(&r.place) {
        client::ask(&me, json!({"op": "focus", "pane": pane}))?;
    }
    if r.json {
        return Ok(json!({"pane": pane, "notes": notes}).to_string());
    }
    let what = if viewer.is_some() { "the notes left with c, or \"no notes\"" } else { "\"no notes\", since only a page of Markdown takes them" };
    Ok(format!("{pane}\n{}\nThat file appears when this is closed, with {what}. To wait for it: ph wait {pane} --state closed", notes.display()))
}

/// Whether a window is there that shows pictures.
fn shows() -> bool {
    let state = client::ask("", json!({"op": "state"})).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    state.is_some_and(|s| s["pictures"] == true)
}

/// What shows the log of a run, in a popup the daemon opens itself.
pub fn reading(file: &str) -> Result<Vec<String>, String> {
    reader(&Asked { file: file.into(), ..Default::default() })
}

/// bat has colours and numbers, less is on every Mac, and `q` leaves both. Not his
/// editor: it takes longer to start, and a file to read should not be one to change.
fn reader(r: &Asked) -> Result<Vec<String>, String> {
    let less = format!("less -R +{}g", r.line.saturating_sub(10).max(1));
    let bat = have("bat").map(|b| vec![b, "--paging=always".into(), "--style=numbers".into(), format!("--pager={less}")]);
    let Some(from) = &r.diff else {
        let mut argv = bat.unwrap_or_else(|| ["less", "-RN", &format!("+{}g", r.line.saturating_sub(10).max(1))].map(String::from).into());
        if r.line > 0 && argv.len() == 4 {
            argv.extend(["--highlight-line".into(), r.line.to_string()]);
        }
        argv.extend(["--".into(), r.file.clone()]);
        return Ok(argv);
    };
    let git = |more: &[&str]| {
        let mut c = Command::new("git");
        c.arg("diff").args(more).arg(from).arg("--").args(Some(&r.file).filter(|f| !f.is_empty()));
        c
    };
    match git(&["--quiet"]).status().map(|s| s.code()) {
        Ok(Some(1)) => {}
        Ok(Some(0)) => return Err(format!("nothing has changed since {from}")),
        _ => return Err(format!("git diff {from} failed")),
    }
    let show = bat.map_or(vec!["less".into(), "-R".into()], |b| [b, vec!["-l".into(), "diff".into()]].concat());
    // The words go in as they are, after the script.
    let script = r#"f=$1; r=$2; shift 2; git --no-pager diff --no-color "$r" -- ${f:+"$f"} | "$@""#;
    Ok(["/bin/sh", "-c", script, "sh", &r.file, from].map(String::from).into_iter().chain(show).collect())
}

/// Into the output here, with no pane and no daemon. Returns only if that failed.
fn print(r: &Asked, page: bool) -> String {
    let mut c = match viewer().filter(|_| page) {
        Some(v) => {
            let mut c = Command::new(v);
            c.args(["--print", "--theme", &theme()]).args(r.all.then_some("--all"));
            c
        }
        None => {
            let mut c = Command::new(have("bat").unwrap_or("cat".into()));
            c.args(have("bat").map(|_| "--paging=never"));
            c
        }
    };
    if r.diff.is_some() {
        return "--print is for a file".into();
    }
    format!("cannot start it: {}", c.args(Some(&r.file).filter(|f| !f.is_empty())).exec())
}
