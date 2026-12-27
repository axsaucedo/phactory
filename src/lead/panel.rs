// The page of its tasks on the right half of the phantom's tab: `ph phantom-panel` in a pane of its own, which shows tasks.md with
// the reader of `ph view` and follows it. The daemon opens and closes that pane (core/lead.rs). The notes he leaves there are in
// a file of the phantom's, which the hook that waits behind its turns looks at (wait.rs), so they arrive while the page is open.
// Not here: the page itself, which is the reader's (view/).
use super::dir;
use crate::{client, view};
use serde_json::json;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Duration;

fn file() -> String {
    format!("{}/page-notes.txt", dir())
}

/// Runs the reader in this pane. After a restart it is there before his window is, and the reader needs to know that pictures
/// are shown: so it waits for that. What keeps the page away stands in its place, and never nothing.
pub fn show() -> i32 {
    let Some(viewer) = view::viewer() else {
        println!("The page of the phantom's tasks needs ph-view, which is not beside ph: make install puts it there.\nAny line closes this.");
        let _ = std::io::stdin().read_line(&mut String::new());
        return 0;
    };
    // It may have been taken away since the phantom opened.
    let _ = crate::lead::notes();
    let mut blind = 0;
    loop {
        let state = client::ask("", json!({"op": "state"})).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).unwrap_or_default();
        if state["pictures"] == true {
            break;
        }
        blind += state["clients"].as_i64().is_some_and(|n| n > 0) as u32;
        if blind == 3 {
            println!("The page of the phantom's tasks comes here in a window that shows pictures, as Ghostty does.\nph phantom panel=off takes this away.");
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    let map = super::wait::settings()["map"].as_str().map(String::from);
    let e = Command::new(viewer).args(["--watch", "--theme", &view::theme(), "--notes", &file()]).args(map.iter().flat_map(|m| ["--tab", m.as_str()])).arg("tasks.md").current_dir(dir()).exec();
    eprintln!("ph: cannot start the reader: {e}");
    1
}

/// The notes after the first `from` bytes, and where they end. Not one that he is still writing, which is the last.
pub fn notes(from: usize) -> Option<(String, usize)> {
    let all = std::fs::read_to_string(file()).ok()?;
    let new = all.get(from..).unwrap_or(&all);
    let last = new.match_indices('\n').map(|n| n.0 + 1).chain([0]).filter(|i| new[*i..].starts_with(|c: char| !c.is_whitespace())).max()?;
    let open = new[last..].lines().next().and_then(|l| l.split_once(": ")).is_some_and(|l| l.1.starts_with("(unfinished) "));
    let done = &new[..if open { last } else { new.len() }];
    (!done.is_empty()).then(|| (done.into(), all.len() - new.len() + done.len()))
}
