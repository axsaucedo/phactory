// `ph view`: a file to read over what is in front, in a popup. What draws the
// page is a program of its own, ph-view (the crate in view/), so that neither ph
// nor its daemon has WebKit or a layout of text in it. Not here: passing its
// pictures on (pictures.rs).
use crate::{client, look};
use serde_json::json;
use std::path::PathBuf;

/// In ph's own folder, where `make dev-reinstall` puts it, or beside ph.
fn viewer() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().map(|e| e.with_file_name("ph-view"));
    std::env::var_os("PH_VIEW_BIN").map(PathBuf::from).into_iter().chain([PathBuf::from(client::dir()).join("ph-view")]).chain(beside).find(|p| p.is_file())
}

pub fn view(a: &[String]) -> Result<String, String> {
    let flag = |f: &str| a.iter().any(|w| w == f);
    let file = a.iter().find(|w| !w.starts_with("--")).ok_or("which file?")?;
    if !flag("--rich") {
        return Err("only ph view --rich FILE is built (a spike)".into());
    }
    let path = std::fs::canonicalize(file).map_err(|e| format!("{file}: {e}"))?;
    let viewer = viewer().ok_or("no ph-view in ph's folder or beside ph; make dev-reinstall puts it there")?;
    let mut l = look::Look::default();
    let _ = l.change(&format!("theme={}", crate::find::theme()));
    let theme: Vec<String> = l.theme().iter().map(|c| format!("{:02x}{:02x}{:02x}", c.0, c.1, c.2)).collect();
    let notes = std::env::temp_dir().join(format!("ph-notes-{}", std::process::id()));
    let mut argv = vec!["env".to_string(), format!("PH_VIEW_THEME={}", theme.join(",")), format!("PH_VIEW_NOTES={}", notes.display())];
    // The daemon has not the environment of this shell.
    argv.extend(["PH_VIEW_LOG", "PH_VIEW_OPEN"].iter().filter_map(|k| Some(format!("{k}={}", std::env::var(k).ok()?))));
    argv.push(viewer.display().to_string());
    argv.extend(flag("--webkit").then(|| "--webkit".to_string()));
    argv.push(path.display().to_string());
    let cwd = std::env::current_dir().map_or(String::new(), |d| d.display().to_string());
    let me = client::my_pane();
    let pane = client::ask(&me, json!({"op": "popup", "cwd": cwd, "size": "90x92", "title": file, "argv": argv}))?;
    if !flag("--wait") {
        return Ok(pane);
    }
    // It ends when the pane is closed, however that is: an error, for ph wait.
    let _ = client::ask(&me, json!({"op": "wait", "panes": [pane], "state": "closed", "text": ""}));
    let said = std::fs::read_to_string(&notes).unwrap_or_else(|_| "closed without notes".into());
    let _ = std::fs::remove_file(&notes);
    Ok(said.trim_end().into())
}
