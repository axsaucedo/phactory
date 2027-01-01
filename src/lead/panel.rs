// The page of its tasks on the right half of the phantom's tab: `ph phantom-panel` in a pane of its own, which shows tasks.md with
// the editor of `ph view` and follows it. It is locked there: the phantom writes that file. The daemon opens that pane and keeps it open (core/lead.rs). The notes he leaves there are in
// a file of the phantom's, which the hook that waits behind its turns looks at (wait.rs), so they arrive while the page is open.
// The Phactory Floor stands there in place of the page if it came with ph, or what a plugin or `ph set panel=` names. That writes into that file.
// Not here: the page itself, which is the editor's.
use super::dir;
use crate::{agents, client, notes, plug, view};
use serde_json::json;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Duration;

/// Python would write into the folder of a plugin, which is then not what the host user said yes to.
const NO_CACHE: (&str, &str) = ("PYTHONDONTWRITEBYTECODE", "1");

fn file() -> String {
    format!("{}/page-comments.txt", dir())
}

/// The command of the program that he has there in place of the page of its tasks. Of `floor` it is the whole path of the one that came
/// with ph, and the bare name if none did.
pub fn other() -> Option<String> {
    let (name, command) = now("panel");
    if ["on", "off"].contains(&&*name) { None } else if command.is_empty() { Some(name) } else { Some(command) }
}

/// What the host user set, and the plugin that counts if they set nothing.
fn settled(key: &str) -> (String, Option<(String, String)>) {
    let settings = super::wait::settings();
    let set = settings[key].as_str().unwrap_or_default().to_string();
    let by = serde_json::from_value::<plug::By>(settings["by"].clone()).unwrap_or_default().remove(key).filter(|_| set.is_empty());
    (set, by)
}

fn now(key: &str) -> (String, String) {
    let (set, by) = settled(key);
    plug::now(&client::dir(), key, &set, &by.map(|b| (key.to_string(), b)).into_iter().collect())
}

/// `ph phantom-map`: the map of a plugin, if its files are still those of the yes.
pub fn map() -> i32 {
    let command = settled("map").1.ok_or("no plugin has set a map".to_string()).and_then(|by| plug::set_by(&client::dir(), "map", &by));
    let why = match command {
        Ok(c) => format!("cannot start {c}: {}", Command::new("/bin/sh").args(["-c", &format!("exec {c}")]).env(NO_CACHE.0, NO_CACHE.1).exec()),
        Err(e) => e,
    };
    println!("{why}\nAny line closes this.");
    let _ = std::io::stdin().read_line(&mut String::new());
    1
}

/// Runs the editor in this pane, or that program. After a restart it is there before his window is, and the editor needs to know that pictures
/// are shown: so it waits for that. What keeps the page away stands in its place, and never nothing.
pub fn show() -> i32 {
    let (other, editor) = (other(), view::editor());
    let missing = match other.as_deref() {
        Some("floor") => plug::floor().err(),
        None if editor.is_none() => Some("The page of the phantom's tasks needs md-editor, which is not beside ph: make install puts it there.".into()),
        _ => None,
    };
    if let Some(why) = missing {
        println!("{why}\nAny line closes this.");
        let _ = std::io::stdin().read_line(&mut String::new());
        return 0;
    }
    // It may have been taken away since the phantom opened.
    let _ = crate::lead::notes();
    super::wait::clear_had();
    let mut blind = 0;
    loop {
        let state = client::ask(json!({"op": "state"})).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).unwrap_or_default();
        if state["pictures"] == true {
            break;
        }
        blind += state["clients"].as_i64().is_some_and(|n| n > 0) as u32;
        if blind == 3 {
            println!("What stands beside the phantom comes here in a window that shows pictures, as Ghostty does.\nph set panel=off takes this away.");
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    let map = match settled("map") {
        // Its files can change while this pane is open, so they are looked at each time it opens.
        (_, Some(_)) => Some(format!("{} phantom-map", agents::quoted(&std::env::current_exe().unwrap_or_default().display().to_string()))),
        _ => Some(now("map")).filter(|m| m.0 != "off").map(|m| m.1),
    };
    // Anew, since hours can lie between the start of this pane and a window, in which the files of a plugin can change.
    if let Some(command) = self::other() {
        let me = std::env::current_exe().unwrap_or_default();
        let e = Command::new("/bin/sh").args(["-c", &command]).envs([("PH_BIN", me.display().to_string()), ("PH_SOCK", client::sock()), ("PH_PANE", client::my_pane()), ("PH_THEME", view::theme()), ("PH_GRAPH", map.unwrap_or_default()), ("PH_NOTES", file()), ("PH_ASKS", format!("{}/asks.json", dir())), ("PH_ANSWERS", format!("{}/answers.json", dir())),
            (NO_CACHE.0, NO_CACHE.1.into())]).current_dir(dir()).exec();
        eprintln!("ph: cannot start {command}: {e}");
        return 1;
    }
    let e = Command::new(editor.unwrap_or_default()).args(view::how_to_edit(&format!("{}/tasks.md", dir()))).args(["-M", "--theme", &view::theme(), "--notes", &file()]).args(map.iter().flat_map(|m| ["--tab", m.as_str()])).arg("tasks.md").current_dir(dir()).exec();
    eprintln!("ph: cannot start md-editor: {e}");
    1
}

/// `ph floor`, which a program there runs with an answer on its input. It arrives and never counts as typed by the host user: for that the
/// program of the pane asks the daemon itself.
pub fn send(args: &[String]) -> Result<String, String> {
    if !args.is_empty() {
        return Err("it is ph floor, with the answer on its input; nothing was sent".into());
    }
    let text = std::io::read_to_string(std::io::stdin()).map_err(|e| format!("cannot read the answer: {e}"))?;
    client::ask(json!({"op": "floor", "text": text}))
}

/// The comments that are in the file, each with its lines. The editor writes all of them anew each time, in the order of the page.
fn all() -> Vec<String> {
    notes::each(&std::fs::read_to_string(file()).unwrap_or_default())
}

/// The file and line that a comment is on, his words, and the text that it is about.
fn parts(c: &str) -> (&str, String, &str) {
    let (says, about) = c.find("\n    > ").map_or((c, ""), |i| c.split_at(i));
    let (page, words) = says.split_once(": ").unwrap_or(("", says));
    (page, format!("{} {words}", page.rsplit_once(':').map_or("", |p| p.0)), about)
}

/// Those that the phantom has not had. The page moves under them as it is written anew, so one with the same words counts as
/// had if the line or the text it is about is the same too. If in doubt it comes a second time, and none is lost. A program that
/// only adds to the file moves nothing: there two that say "yes" to two things are two.
fn fresh(now: &[String], had: &[String]) -> Vec<String> {
    let (mut new, mut had) = (now.to_vec(), had.to_vec());
    let close: fn(&str, &str) -> bool = |a, b| {
        let (a, b) = (parts(a), parts(b));
        a.1 == b.1 && (a.0 == b.0 || a.2 == b.2)
    };
    // Each had one stands for one that is there, or a second "yes" would go for the first.
    let mut drop = |new: &mut Vec<String>, same: fn(&str, &str) -> bool| new.retain(|c| had.iter().position(|h| same(h, c)).map(|i| had.remove(i)).is_none());
    drop(&mut new, |a, b| a == b);
    // Asked last and only then: this runs every few seconds, and `other` reads all files of a plugin.
    if !new.is_empty() && other().is_none() {
        drop(&mut new, close);
    }
    new
}

/// The new ones, which the phantom then has had. Not one that he is still writing.
pub fn untold(had: &mut Vec<String>) -> Option<Vec<String>> {
    let now: Vec<String> = all().into_iter().filter(|c| !c.lines().next().is_some_and(notes::unfinished)).collect();
    let new = fresh(&now, had);
    *had = now;
    (!new.is_empty()).then_some(new)
}

/// Leave only those in the file that the phantom has not had.
pub fn take_out(had: &mut Vec<String>) {
    // Whole or not at all, or a stop in the middle would lose those that it has not had.
    let tmp = format!("{}.tmp", file());
    if let Err(e) = std::fs::write(&tmp, fresh(&all(), had).concat()).and_then(|()| std::fs::rename(&tmp, file())) {
        eprintln!("ph: cannot write {}: {e}", file());
    }
    had.clear();
}
