// `ph tell`: one message for the agents in several panes. The typing is the daemon's
// (core/tell.rs), and so is all about a yes in the owner's name (--yes): who may say it, the
// line of the mandate it stands on, and the ledger.
use crate::agents;
use crate::client;
use crate::rows;
use serde_json::{Value, json};

pub fn tell(a: &[String]) -> i32 {
    let as_json = a.iter().any(|w| w == "--json");
    let (wake, later) = (a.iter().any(|w| w == "--wake"), a.iter().any(|w| w == "--later"));
    let mut words: Vec<&String> = a.iter().filter(|w| !["--json", "--wake", "--later"].contains(&w.as_str())).collect();
    let yes = words.iter().position(|w| *w == "--yes").map(|i| words.drain(i..words.len().min(i + 2)).nth(1).map_or("", |l| l.as_str()));
    let Some((text, panes)) = words.split_last().filter(|w| !w.1.is_empty() && !w.0.trim().is_empty()) else {
        eprintln!("ph: {}", rows::usage("tell"));
        return 1;
    };
    // All of them are looked at before the first gets it.
    let panes: Vec<String> = panes.iter().map(|p| client::pane(p)).collect();
    let wrong = match yes {
        Some(_) if later => "a yes is not held for later",
        Some(_) if panes.len() > 1 => "a yes is for one pane, the one that asked",
        _ if wake && later => "--wake begins a turn and --later begins none: choose one",
        // To the daemon an empty line is no yes.
        Some("") => "the mandate has no line \"\"",
        _ => "",
    };
    if !wrong.is_empty() {
        eprintln!("ph: {wrong}; nothing was sent");
        return 1;
    }
    // Said at the end: whoever reads it may have stopped, which ends ph, and the others are to get it too.
    let (mut all, mut said, mut errors) = (Vec::new(), String::new(), String::new());
    // To all of them at once, since each takes the pause before its Enter and its agent's time to begin.
    let ask = |pane: &String| client::ask(json!({"op": "tell", "pane": pane, "text": text, "yes": yes.unwrap_or(""), "state": if later { "later" } else if wake { "wake" } else { "" }}));
    let answers: Vec<_> = std::thread::scope(|s| {
        let asked: Vec<_> = panes.iter().map(|p| s.spawn(|| ask(p))).collect();
        asked.into_iter().map(|a| a.join().unwrap_or_else(|_| Err("ph failed".into()))).collect()
    });
    for (pane, answer) in panes.into_iter().zip(answers) {
        let (answer, why) = match answer {
            Ok(answer) => (answer, String::new()),
            Err(why) => (String::new(), why),
        };
        if !why.is_empty() {
            // One that the daemon refused says that itself.
            errors += &if why.contains(" nothing was sent") { format!("ph: {why}\n") } else { format!("ph: {pane} did not get it: {why}\n") };
        } else {
            said += &format!("{pane} {answer}\n");
        }
        all.push(json!({"pane": pane, "answer": answer, "why": why}));
    }
    eprint!("{errors}");
    if as_json {
        println!("{}", Value::Array(all));
    } else {
        print!("{said}");
    }
    !errors.is_empty() as i32
}

/// `ph compact`: a request for each pane, which is answered when it is over there, and a line as soon as it is.
pub fn compact(a: &[String]) -> i32 {
    // All of them are looked at before the first begins, so that a text behind the names starts nothing.
    let there: Vec<Value> = match client::ask(json!({"op": "panes"})) {
        Ok(all) => serde_json::from_str(&all).unwrap_or_default(),
        Err(e) => {
            eprintln!("ph: {e}");
            return 1;
        }
    };
    let panes: Vec<String> = match a {
        // Every session but the phantom, hidden ones too. Which of them can be compacted now is for the daemon to say.
        [all] if all == "--all" => there.iter().filter(|p| p["pane"] != client::PHANTOM && agents::ALL.iter().any(|n| p["program"] == *n)).filter_map(|p| Some(p["pane"].as_str()?.into())).collect(),
        _ if a.iter().any(|w| w == "--all") => {
            eprintln!("ph: --all takes no names beside it; nothing was typed");
            return 1;
        }
        _ => a.iter().map(|p| client::pane(p)).collect(),
    };
    if panes.is_empty() {
        println!("no session runs here but the phantom");
    }
    if let Some(p) = panes.iter().find(|p| !there.iter().any(|t| t["pane"] == **p)) {
        eprintln!("ph: no such pane {p}; nothing was typed");
        return 1;
    }
    let one = |pane: &String| match client::ask(json!({"op": "compact", "pane": pane})) {
        Ok(said) => {
            println!("{pane:<8} {said}");
            0
        }
        Err(why) if why.starts_with("not ") || why.starts_with("not:") => {
            println!("{pane:<8} {why}");
            1
        }
        Err(why) => {
            eprintln!("ph: {why}");
            1
        }
    };
    std::thread::scope(|s| {
        let asked: Vec<_> = panes.iter().map(|p| s.spawn(|| one(p))).collect();
        asked.into_iter().map(|a| a.join().unwrap_or(1)).max().unwrap_or(0)
    })
}
