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
    // All of them are looked at before the first gets it.
    let panes: Vec<String> = panes.iter().map(|p| client::pane(p)).collect();
    let me = client::my_pane();
    let text = match yes.map(|line| allowed(line, &me, &panes, text)).transpose() {
        Ok(yes) => yes.unwrap_or_else(|| text.to_string()),
        Err(e) => {
            eprintln!("ph: {e}; nothing was sent");
            return 1;
        }
    };
    // Said at the end: whoever reads it may have stopped, which ends ph, and the others are to get it too.
    let (mut all, mut said, mut errors) = (Vec::new(), String::new(), String::new());
    // To all of them at once, since each takes the pause before its Enter and its agent's time to begin.
    let ask = |pane: &String| client::ask(&me, json!({"op": "tell", "pane": pane, "text": text, "yes": yes.unwrap_or("")}));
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
            if yes.is_some() && let Err(e) = note(&format!("{pane} did not get the yes above: {why}")) {
                errors += &format!("ph: {e}\n");
            }
            errors += &format!("ph: {pane} did not get it: {why}\n");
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

/// The words of a yes under line `n` of the mandate, once the ledger has it: the session
/// that gets it looks there, and counts a yes without a line in it for nothing.
fn allowed(n: &str, me: &str, panes: &[String], text: &str) -> Result<String, String> {
    let (mandate, one) = (client::mandate(), |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" "));
    let [pane] = panes else { return Err("a yes is for one pane, the one that asked".into()) };
    let state: Value = client::ask(me, json!({"op": "state"})).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if !caller_is_lead(&state, me) {
        return Err("only the global session says yes in the owner's name, from its own pane".into());
    }
    let all = std::fs::read_to_string(&mandate).map_err(|e| format!("cannot read the mandate, {mandate}: {e}"))?;
    let who = all.lines().find_map(|l| l.trim().strip_prefix("**Who:**")).unwrap_or("").to_lowercase();
    if !who.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().windows(2).any(|w| w == ["global", "session"] || w == ["the", "lead"]) {
        return Err(format!("the Who line of {mandate} does not name \"the global session\", so the global session may say yes to nothing; only the owner changes that"));
    }
    let number = !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    let line = all.lines().find_map(|l| l.trim().strip_prefix(n)?.strip_prefix(". ")).filter(|_| number).ok_or_else(|| format!("{mandate} has no line {n:?}"))?;
    let need = panes_of(&state).find(|p| p["name"] == *pane).and_then(|p| p["needs"].as_str()).filter(|n| !n.is_empty()).map_or(String::new(), |n| format!(" for \"{}\"", one(n)));
    note(&format!("{pane} asked{need}, {me} said yes: {} (line {n}: {})", one(text), one(line)))?;
    Ok(format!("Yes, under line {n} of the owner's mandate: \"{line}\"\n{text}\nDo not rely on this message: read line {n} yourself in {mandate}, and go on only if it covers what you asked for. The yes is noted in {}.", client::ledger()))
}

/// Whether pane `me` is the global session's: its pane is called `global`, and its tab has the mark of
/// it (`lead` in the snapshot). Without a daemon, or outside of a pane, nobody is.
fn caller_is_lead(state: &Value, me: &str) -> bool {
    let tabs = state["tabs"].as_array().into_iter().flatten();
    client::is_global(me) && tabs.filter(|t| t["lead"] == true).any(|t| t["panes"].as_array().is_some_and(|p| p.iter().any(|p| p["name"] == me)))
}

fn panes_of(state: &Value) -> impl Iterator<Item = &Value> {
    state["tabs"].as_array().into_iter().flatten().flat_map(|t| t["panes"].as_array().into_iter().flatten())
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
    std::fs::OpenOptions::new().create(true).append(true).open(client::ledger()).and_then(|mut f| f.write_all(line.as_bytes())).map_err(|e| format!("cannot write {}: {e}", client::ledger()))
}
