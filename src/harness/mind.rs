// The thinking: one `claude -p` on the owner's plan for each round, with ph and reading as its only tools, none of his settings
// and no memory of its own. What it wants written or started it says as actions, and hands.rs does them or
// refuses. Not here: when to think (harness.rs).
use super::hands::{self, Action};
use super::{Msg, known};
use crate::lead;
use crate::temp::clock;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

/// It looks with these, in one thought. What it may run is as for the other form (lead::rights), and it writes by its actions.
const TOOLS: &str = "Bash,Read,Glob,Grep";
/// Thoughts for one wake, each after the results of the actions before.
const ROUNDS: usize = 8;
const PATIENCE: Duration = Duration::from_secs(240);

#[derive(Deserialize)]
struct Answer {
    say: String,
    #[serde(default)]
    actions: Vec<Action>,
}

/// The process that thinks now: 0 for none, -1 once he has broken it off.
static THINKING: AtomicI32 = AtomicI32::new(0);

pub fn stop() {
    let pid = THINKING.swap(-1, Ordering::SeqCst);
    if pid > 0 {
        crate::pty::kill_group(pid, libc::SIGKILL);
    }
}

/// `claude`, or what PH_LEAD_MIND names: the stand-in of the tests. Never an API key: he said
/// that it thinks on his plan.
fn program() -> Command {
    let line = std::env::var("PH_LEAD_MIND").unwrap_or_else(|_| "claude".into());
    let mut words = line.split_whitespace();
    let mut c = Command::new(words.next().unwrap_or("claude"));
    c.args(words).current_dir(known::dir()).stderr(Stdio::null());
    for k in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL"] {
        c.env_remove(k);
    }
    // Without it the notes that Claude Code keeps on a folder come along.
    c.env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1");
    c
}

pub fn login() -> bool {
    lead::login(program()).is_none()
}

fn ask(model: &str, prompt: &str) -> Result<Answer, String> {
    use std::os::unix::process::CommandExt;
    let system = format!("{}\n{}\n{}", crate::told::PHANTOM, lead::page("wrapper"), hands::ACTIONS);
    let mut c = program();
    c.args(["-p", "--model", model, "--output-format", "stream-json", "--verbose", "--json-schema", &hands::schema().to_string(), "--system-prompt", &system]);
    c.args(["--tools", TOOLS, "--settings", &json!({"permissions": lead::rights()}).to_string(), "--permission-mode", "dontAsk"]);
    c.args(["--setting-sources", "", "--strict-mcp-config", "--no-session-persistence"]);
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).process_group(0).spawn().map_err(|e| format!("cannot run claude: {e}"))?;
    let pid = child.id() as i32;
    if THINKING.swap(pid, Ordering::SeqCst) == -1 {
        stop();
    }
    let (over, late) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        if late.recv_timeout(PATIENCE) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            crate::pty::kill_group(pid, libc::SIGKILL);
        }
    });
    let _ = child.stdin.take().map(|mut i| i.write_all(prompt.as_bytes()));
    // A record a line, the answer last. What it did meanwhile goes into the log as it happens.
    let mut v = Value::Null;
    for l in child.stdout.take().into_iter().flat_map(|o| BufReader::new(o).lines().map_while(Result::ok)) {
        let one: Value = serde_json::from_str(&l).unwrap_or_default();
        if one["type"] == "result" {
            v = one;
        } else {
            lead::log::did(&one);
        }
    }
    let _ = child.wait();
    drop(over);
    let _ = THINKING.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
    if v.is_null() {
        return Err("claude ended without an answer".into());
    }
    if v["is_error"] == true {
        return Err(v["result"].as_str().unwrap_or("claude failed").to_string());
    }
    serde_json::from_value(v["structured_output"].clone()).map_err(|e| format!("claude's answer cannot be read: {e}"))
}

/// One wake: think, act, think again with what came of it, until there is nothing more to do.
/// Every round is told all of it anew, so there is no conversation that could be lost.
pub fn wake(me: &str, model: &str, why: &str, tx: &Sender<Msg>) {
    THINKING.store(0, Ordering::SeqCst);
    let mut did = String::new();
    for round in 1..=ROUNDS {
        let sessions = lead::sessions();
        let said: String = known::said(40).iter().map(|(who, t)| format!("{who}: {t}\n")).collect();
        let mandate = Some(known::mandate()).filter(|m| !m.is_empty()).unwrap_or("There is none, so you may say yes to nothing.".into());
        let mut prompt = format!("# The owner's mandate ({})\n\n{mandate}\n\n{}\n{}\n{}\n# The day so far (you: the owner, phantom: you, ph: what happened, note: written there by another phantom or by him)\n\n{said}\n# The last of log.md\n\n{}\n\n# The last yes given in his name (the ledger)\n\n{}\n# The sessions now, {}, load {:.0}\n{sessions}\n\n# Why you are awake\n\n{why}\n", crate::client::mandate(), known::read("rules.md"), known::read("tasks.md"), known::read("learned.md"), lead::lately(), known::ledger_end(), clock(c"%A %Y-%m-%d %H:%M", false), crate::proc::load().unwrap_or_default());
        if !did.is_empty() {
            prompt += &format!("\n# What you have done about it already, and what came of it\n\n{did}\nSay only what is new. With no more actions you go back to sleep.\n");
        }
        if round == ROUNDS {
            prompt += "\nThis is your last round: say where it stands. Actions are not done any more.\n";
        }
        let answer = ask(model, &prompt);
        if THINKING.load(Ordering::SeqCst) == -1 {
            let _ = tx.send(Msg::End);
            return;
        }
        let a = match answer {
            Ok(a) => a,
            Err(error) => {
                // What is done already must not be done again.
                let why = if did.is_empty() { why.into() } else { format!("{why}\nBefore you were cut off you did this:\n{did}") };
                let _ = tx.send(Msg::Failed { why, error, login: login() });
                return;
            }
        };
        if !a.say.trim().is_empty() {
            let _ = tx.send(Msg::Say(a.say.trim().into()));
            did += &format!("you said: {}\n", a.say.trim());
        }
        if a.actions.is_empty() || round == ROUNDS {
            break;
        }
        for x in &a.actions {
            let r = hands::act(me, x, tx);
            lead::log::acted(&json!(x), &r);
            let r = r.unwrap_or_else(|e| e);
            did += &format!("{}: {r}\n", json!(x));
        }
    }
    let _ = tx.send(Msg::End);
}
