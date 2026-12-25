// `ph tell`: one message for the agents in several panes. The typing is the daemon's
// (core/tell.rs). With --yes it is a yes in the owner's name: under a line of the mandate,
// which only he writes, and with a line in the ledger.
use crate::client;
use crate::rows;
use serde_json::{Value, json};

pub fn tell(a: &[String]) -> i32 {
    let as_json = a.iter().any(|w| w == "--json");
    let mut words: Vec<&String> = a.iter().filter(|w| *w != "--json").collect();
    let yes = words.iter().position(|w| *w == "--yes").map(|i| words.drain(i..words.len().min(i + 2)).nth(1).map_or("", |l| l.as_str()));
    let Some((text, panes)) = words.split_last().filter(|w| !w.1.is_empty() && !w.0.trim().is_empty()) else {
        eprintln!("ph: {}", rows::usage("tell"));
        return 1;
    };
    let me = client::my_pane();
    let text = match yes.map(|line| allowed(line, &me, panes, text)).transpose() {
        Ok(yes) => yes.unwrap_or_else(|| text.to_string()),
        Err(e) => {
            eprintln!("ph: {e}; nothing was sent");
            return 1;
        }
    };
    let (mut all, mut code) = (Vec::new(), 0);
    for pane in panes.iter().map(|p| client::pane(p)) {
        let (answer, why) = match client::ask(&me, json!({"op": "tell", "pane": pane, "text": text})) {
            Ok(answer) => (answer, String::new()),
            Err(why) => (String::new(), why),
        };
        if !why.is_empty() {
            code = 1;
            if yes.is_some() && let Err(e) = note(&format!("{pane} did not get the yes above: {why}")) {
                eprintln!("ph: {e}");
            }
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

/// The words of a yes under line `n` of the mandate, once the ledger has it: the session
/// that gets it looks there, and counts a yes without a line in it for nothing.
fn allowed(n: &str, me: &str, panes: &[&String], text: &str) -> Result<String, String> {
    let (mandate, one) = (format!("{}/mandate.md", client::dir()), |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" "));
    let [pane] = panes else { return Err("a yes is for one pane, the one that asked".into()) };
    if !caller_is_lead(me) {
        return Err("only the lead says yes in the owner's name, from its own pane".into());
    }
    let all = std::fs::read_to_string(&mandate).map_err(|e| format!("cannot read the mandate, {mandate}: {e}"))?;
    let who = all.lines().find_map(|l| l.trim().strip_prefix("**Who:**")).unwrap_or("").to_lowercase();
    if !who.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().windows(2).any(|w| w == ["the", "lead"]) {
        return Err(format!("the Who line of {mandate} does not name \"the lead\", so the lead may say yes to nothing; only the owner changes that"));
    }
    let number = !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    let line = all.lines().find_map(|l| l.trim().strip_prefix(n)?.strip_prefix(". ")).filter(|_| number).ok_or_else(|| format!("{mandate} has no line {n:?}"))?;
    note(&format!("{} asked, {me} said yes: {} (line {n}: {})", client::pane(pane), one(text), one(line)))?;
    Ok(format!("Yes, under line {n} of the owner's mandate: \"{line}\"\n{text}\nDo not rely on this message: read line {n} yourself in {mandate}, and go on only if it covers what you asked for. The yes is noted in {}.", ledger()))
}

/// Whether pane `me` is the lead's: its pane is called `lead`, and its tab has the mark of
/// it (`lead` in the snapshot). Without a daemon, or outside of a pane, nobody is.
/// MERGE: a ph without the way in to the lead has no such mark, and there the name is all.
/// Once both are in main, `unwrap_or(true)` becomes `unwrap_or(false)`.
fn caller_is_lead(me: &str) -> bool {
    let state: Value = client::ask(me, json!({"op": "state"})).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let tabs = state["tabs"].as_array().into_iter().flatten();
    me == "lead" && tabs.filter(|t| t["lead"].as_bool().unwrap_or(true)).any(|t| t["panes"].as_array().is_some_and(|p| p.iter().any(|p| p["name"] == me)))
}

fn ledger() -> String {
    format!("{}/mandate-ledger.md", client::dir())
}

/// One more line in the ledger, with the time of the clock, in UTC.
fn note(what: &str) -> Result<(), String> {
    use std::io::Write;
    let mut buf = [0u8; 32];
    // SAFETY: gmtime_r fills a tm we own, and strftime writes at most the size it is given.
    let n = unsafe {
        let (t, mut tm) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
        libc::gmtime_r(&t, &mut tm);
        libc::strftime(buf.as_mut_ptr().cast(), buf.len(), c"%Y-%m-%d %H:%M:%S UTC".as_ptr(), &tm)
    };
    let line = format!("- {}: {what}\n", String::from_utf8_lossy(&buf[..n]));
    std::fs::OpenOptions::new().create(true).append(true).open(ledger()).and_then(|mut f| f.write_all(line.as_bytes())).map_err(|e| format!("cannot write {}: {e}", ledger()))
}
