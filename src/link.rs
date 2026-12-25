// `ph link LINK`: what alt+click on a link or a path does (a spike, see
// research/spikes/link-open/REPORT.md). Run by the daemon in the folder of the pane.
// A folder opens in Neovim in a popup, a file in `ph view`, a web address outside of
// ph. The program ~/.ph/link, if it is there, gets the link instead: the one setting.
use crate::{client, view};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn link(link: &str) -> Result<String, String> {
    let own = Path::new(&client::dir()).join("link");
    if own.is_file() {
        return run(Command::new(own).arg(link));
    }
    if ["http://", "https://", "mailto:"].iter().any(|s| link.starts_with(s)) {
        return run(Command::new("open").arg(link));
    }
    let (path, line) = place(link)?;
    let path = path.canonicalize().map_err(|_| format!("{} is not on this machine", path.display()))?.display().to_string();
    if Path::new(&path).is_dir() {
        return client::ask(&client::my_pane(), json!({"op": "popup", "cwd": path, "size": "90x92", "title": path.rsplit('/').next(), "argv": ["nvim", path]}));
    }
    view::view(&["--line".into(), line.to_string(), path])
}

fn run(c: &mut Command) -> Result<String, String> {
    if c.status().is_ok_and(|s| s.success()) { Ok(String::new()) } else { Err(format!("{} failed", c.get_program().display())) }
}

/// The file or folder that a link or a word means, and the line in it.
fn place(link: &str) -> Result<(PathBuf, u32), String> {
    let url = link.strip_prefix("vscode://file").or(link.strip_prefix("file://"));
    let mut path = match url {
        // file://host/path: another machine's, unless it is this one.
        Some(rest) => {
            let (host, path) = rest.split_at(rest.find('/').ok_or("no path in it")?);
            let here = Command::new("hostname").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_lowercase()).unwrap_or_default();
            if !["", "localhost", &here].contains(&host.to_lowercase().as_str()) {
                return Err(format!("it is on {host}"));
            }
            decoded(path)
        }
        // Not to `open`, as Ghostty would not without asking: it starts any app.
        None if link.contains("://") => return Err("ph opens files and web addresses only".into()),
        None => link.replacen("~/", &format!("{}/", std::env::var("HOME").unwrap_or_default()), link.starts_with("~/") as usize),
    };
    // x.rs#L10, x.rs:10 and x.rs:10:5, unless a file is called that.
    let mut line = 0;
    while !Path::new(&path).exists() {
        let Some((rest, n)) = path.rsplit_once("#L").or(path.rsplit_once(':')) else { break };
        let Ok(n) = n.parse() else { break };
        (path, line) = (rest.to_string(), n);
    }
    Ok((path.into(), line))
}

/// `%C3%A9` as the bytes it stands for.
fn decoded(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = s.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}
