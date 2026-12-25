// The thinking: one `claude -p` on the owner's plan for each round, with no tools, no settings
// and no memory of its own. What it wants done it says as actions, and hands.rs does them or
// refuses. Not here: when to think (harness.rs).
use super::hands::{self, Action};
use super::{Msg, fleet, known};
use crate::temp::local;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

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
    for k in ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL", "PH_PANE"] {
        c.env_remove(k);
    }
    // Without it the notes that Claude Code keeps on a folder come along.
    c.env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1");
    c
}

pub fn login() -> bool {
    program().args(["auth", "status"]).stdin(Stdio::null()).output().is_ok_and(|o| o.status.success())
}

fn ask(model: &str, prompt: &str) -> Result<Answer, String> {
    use std::os::unix::process::CommandExt;
    let system = format!("{}\n\n{}\n\n# The skill of ph, which every agent has\n\n{}", known::LEAD.trim_end(), hands::ACTIONS, crate::rows::skill());
    let mut c = program();
    c.args(["-p", "--model", model, "--output-format", "json", "--json-schema", &hands::schema().to_string(), "--system-prompt", &system]);
    c.args(["--tools", "", "--setting-sources", "", "--strict-mcp-config", "--no-session-persistence"]);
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
    let mut out = String::new();
    let _ = child.stdout.take().map(|mut o| o.read_to_string(&mut out));
    let _ = child.wait();
    drop(over);
    let _ = THINKING.compare_exchange(pid, 0, Ordering::SeqCst, Ordering::SeqCst);
    let v: Value = serde_json::from_str(&out).map_err(|_| "claude ended without an answer".to_string())?;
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
        let sessions = fleet::now(me).map_or_else(|e| format!("ph does not answer: {e}"), |f| f.table(me, true));
        let said: String = known::said(40).iter().map(|(who, t)| format!("{who}: {t}\n")).collect();
        let mandate = Some(known::mandate()).filter(|m| !m.is_empty()).unwrap_or("There is none, so you may say yes to nothing.".into());
        let mut prompt = format!("# The owner's mandate (~/.ph/mandate.md)\n\n{mandate}\n\n{}\n{}\n{}\n# The day so far (you: the owner, lead: you, ph: what happened)\n\n{said}\n# The last yes given in his name (the ledger)\n\n{}\n# The sessions now, {}, load {:.0}\n\n{sessions}\n# Why you are awake\n\n{why}\n", known::read("rules.md"), known::read("tasks.md"), known::read("learned.md"), known::ledger_end(), local(c"%A %Y-%m-%d %H:%M"), super::load());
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
            let r = hands::act(me, x, tx).unwrap_or_else(|e| e);
            did += &format!("{}: {r}\n", json!(x));
        }
    }
    let _ = tx.send(Msg::End);
}
