// The page of its tasks on the right half of the phantom's tab: `ph phantom-panel` in a pane of its own, which shows tasks.md with
// the editor of `ph view` and follows it. It is locked there: the phantom writes that file. The daemon opens and closes that pane (core/lead.rs). The notes he leaves there are in
// a file of the phantom's, which the hook that waits behind its turns looks at (wait.rs), so they arrive while the page is open.
// Not here: the page itself, which is the editor's.
use super::dir;
use crate::{client, view};
use serde_json::json;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Duration;

fn file() -> String {
    format!("{}/page-comments.txt", dir())
}

/// Runs the editor in this pane. After a restart it is there before his window is, and the editor needs to know that pictures
/// are shown: so it waits for that. What keeps the page away stands in its place, and never nothing.
pub fn show() -> i32 {
    let Some(editor) = view::editor() else {
        println!("The page of the phantom's tasks needs md-editor, which is not beside ph: make install puts it there.\nAny line closes this.");
        let _ = std::io::stdin().read_line(&mut String::new());
        return 0;
    };
    // It may have been taken away since the phantom opened.
    let _ = crate::lead::notes();
    super::wait::clear_had();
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
    let e = Command::new(editor).args(["-M", "--theme", &view::theme(), "--notes", &file()]).args(map.iter().flat_map(|m| ["--tab", m.as_str()])).arg("tasks.md").current_dir(dir()).exec();
    eprintln!("ph: cannot start md-editor: {e}");
    1
}

/// The comments that are in the file, each with its lines. The editor writes all of them anew each time, in the order of the page.
fn all() -> Vec<String> {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    let mut all: Vec<String> = Vec::new();
    for l in text.split_inclusive('\n') {
        match all.last_mut() {
            Some(c) if l.starts_with(char::is_whitespace) => c.push_str(l),
            _ => all.push(l.into()),
        }
    }
    all
}

/// The file and line that a comment is on, his words, and the text that it is about.
fn parts(c: &str) -> (&str, String, &str) {
    let (says, about) = c.find("\n    > ").map_or((c, ""), |i| c.split_at(i));
    let (page, words) = says.split_once(": ").unwrap_or(("", says));
    (page, format!("{} {words}", page.rsplit_once(':').map_or("", |p| p.0)), about)
}

/// Those that the phantom has not had. The page moves under them as it is written anew, so one with the same words counts as
/// had if the line or the text it is about is the same too. If in doubt it comes a second time, and none is lost.
fn fresh(now: &[String], had: &[String]) -> Vec<String> {
    let (mut new, mut had) = (now.to_vec(), had.to_vec());
    let close = |a: &str, b: &str| {
        let (a, b) = (parts(a), parts(b));
        a.1 == b.1 && (a.0 == b.0 || a.2 == b.2)
    };
    for same in [|a: &str, b: &str| a == b, close] {
        // Each had one stands for one that is there, or a second "yes" would go for the first.
        new.retain(|c| had.iter().position(|h| same(h, c)).map(|i| had.remove(i)).is_none());
    }
    new
}

/// The new ones, which the phantom then has had. Not one that he is still writing.
pub fn notes(had: &mut Vec<String>) -> Option<String> {
    let now: Vec<String> = all().into_iter().filter(|c| !c.lines().next().is_some_and(crate::notes::unfinished)).collect();
    let new = fresh(&now, had).concat();
    *had = now;
    (!new.is_empty()).then_some(new)
}

/// Leave only those in the file that the phantom has not had.
pub fn take_out(had: &mut Vec<String>) {
    if let Err(e) = std::fs::write(file(), fresh(&all(), had).concat()) {
        eprintln!("ph: cannot write {}: {e}", file());
    }
    had.clear();
}
