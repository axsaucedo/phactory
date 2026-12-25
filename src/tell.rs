// `ph tell`: one message for the agents in several panes. The typing is the daemon's
// (core/tell.rs).
use crate::client;
use crate::rows;
use serde_json::{Value, json};

pub fn tell(a: &[String]) -> i32 {
    let as_json = a.iter().any(|w| w == "--json");
    let words: Vec<&String> = a.iter().filter(|w| *w != "--json").collect();
    let Some((text, panes)) = words.split_last().filter(|w| !w.1.is_empty() && !w.0.trim().is_empty()) else {
        eprintln!("ph: {}", rows::usage("tell"));
        return 1;
    };
    let me = client::my_pane();
    let (mut all, mut code) = (Vec::new(), 0);
    for pane in panes.iter().map(|p| client::pane(p)) {
        let (answer, why) = match client::ask(&me, json!({"op": "tell", "pane": pane, "text": text})) {
            Ok(answer) => (answer, String::new()),
            Err(why) => (String::new(), why),
        };
        if !why.is_empty() {
            code = 1;
            eprintln!("ph: {pane} did not get it: {why}");
        } else if !as_json {
            println!("{pane} {answer}");
        }
        all.push(json!({"pane": pane, "answer": answer, "why": why}));
    }
    if as_json {
        println!("{}", Value::Array(all));
    }
    code
}
