//! `codex app-server --listen unix:// FILE`: the server that sessions of Codex share, for the calls that ph makes of it. The shapes are those of
//! the types that `codex app-server generate-ts --experimental` of 0.180.0 writes, and its refusals are the sentences in that program. WebSocket
//! on a Unix socket, to which a link in $CODEX_HOME leads, as in the real one.
//!
//! FILE has a thread in each line, `ID|PARENT|TURN|COMMAND|PROMPT`: PARENT is empty for a session, TURN for one at rest, COMMAND if none runs in the
//! background, and with no PROMPT nothing was said in it yet; several stand with " / " between them. One whose ID begins with "leaves" is let go of after its first clean-up. The one word `silent` instead: it takes a connection and answers nothing.
//! Each turn that it was told to end and each clean-up of commands is a line in the file `told`.
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};

struct Thread {
    id: String,
    parent: Option<String>,
    turn: Option<String>,
    command: Option<String>,
    prompt: String,
    /// `TurnStatus`.
    status: &'static str,
}

pub fn main(file: &str) {
    let env = |n: &str| std::env::var(n).unwrap_or_default();
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let silent = text.trim() == "silent";
    let threads = text.lines().filter_map(|l| {
        let w: Vec<&str> = l.splitn(5, '|').collect();
        let [id, parent, turn, command, prompt] = w[..] else { return None };
        let some = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
        Some(Thread { id: id.into(), parent: some(parent), turn: some(turn), command: some(command), prompt: prompt.into(), status: "inProgress" })
    });
    let threads = Arc::new(Mutex::new(threads.collect::<Vec<_>>()));
    // Beside ph's own, whose path is short and which goes with the run: a socket's may have 104 bytes.
    let (dir, own) = (format!("{}/app-server-control", env("CODEX_HOME")), format!("{}.cx", env("PH_SOCK")));
    let _ = std::fs::create_dir_all(&dir);
    let listener = UnixListener::bind(&own).expect("a socket for the stand-in");
    std::os::unix::fs::symlink(&own, format!("{dir}/app-server-control.sock")).expect("the link to it");
    // Nobody ends it but the workflow, so it ends itself if that broke off.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(120));
        std::process::exit(0);
    });
    std::fs::write("server", std::process::id().to_string()).expect("its number");
    for to in listener.incoming().flatten() {
        let threads = threads.clone();
        std::thread::spawn(move || if silent { std::thread::sleep(std::time::Duration::from_secs(120)) } else { let _ = talk(to, &threads); });
    }
}

fn talk(mut to: UnixStream, threads: &Mutex<Vec<Thread>>) -> std::io::Result<()> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut b = [0];
        to.read_exact(&mut b)?;
        head.push(b[0]);
    }
    // The answer to the key of the example in RFC 6455, which ph sends.
    to.write_all(b"HTTP/1.1 101 Switching Protocols\r\nconnection: Upgrade\r\nupgrade: websocket\r\nsec-websocket-accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\r\n")?;
    let (mut ready, mut experimental) = (false, false);
    loop {
        let m: Value = serde_json::from_slice(&frame(&mut to)?).unwrap_or_default();
        let Some(id) = m.get("id").cloned() else { continue }; // `initialized`, which has no answer
        let (method, p) = (m["method"].as_str().unwrap_or(""), &m["params"]);
        let said = match method {
            "initialize" => {
                (ready, experimental) = (true, p["capabilities"]["experimentalApi"] == true);
                Ok(json!({"userAgent": "codex-tui/0.180.0 (Mac OS 27.3.1; arm64) xterm-256color (ph; 1)", "codexHome": std::env::var("CODEX_HOME").unwrap_or_default(), "platformFamily": "unix", "platformOs": "macos"}))
            }
            _ if !ready => Err("Not initialized".to_string()),
            "thread/backgroundTerminals/clean" | "thread/backgroundTerminals/list" if !experimental => Err(format!("{method} requires experimentalApi capability")),
            _ => answer(method, p, &mut threads.lock().unwrap()),
        };
        // It tells everybody what changes, in between.
        send(&mut to, &json!({"method": "thread/status/changed", "params": {"threadId": "another", "status": {"type": "idle"}}}))?;
        send(&mut to, &said.map_or_else(|e| json!({"id": id, "error": {"code": -32600, "message": e}}), |r| json!({"id": id, "result": r})))?;
    }
}

fn answer(method: &str, p: &Value, threads: &mut Vec<Thread>) -> Result<Value, String> {
    if method == "thread/loaded/list" {
        return Ok(json!({"data": threads.iter().map(|t| &t.id).collect::<Vec<_>>(), "nextCursor": null}));
    }
    let id = p["threadId"].as_str().unwrap_or("");
    let t = threads.iter_mut().find(|t| t.id == id).ok_or(format!("thread not found: {id}"))?;
    match method {
        "thread/read" if t.prompt.is_empty() && p["includeTurns"] == true => Err(format!("thread {id} is not materialized yet; includeTurns is unavailable before first user message")),
        "thread/read" => Ok(json!({"thread": thread(t, p["includeTurns"] == true), "readState": null})),
        "turn/interrupt" => {
            let asked = p["turnId"].as_str().unwrap_or("");
            let turn = t.turn.as_deref().filter(|_| t.status == "inProgress").ok_or("no active turn to interrupt")?;
            if turn != asked {
                return Err(format!("expected active turn id `{asked}` but found `{turn}`"));
            }
            told(&format!("ended {id} {turn}"));
            t.status = "interrupted";
            Ok(json!({}))
        }
        "thread/backgroundTerminals/clean" => {
            told(&format!("cleaned {id}"));
            t.command = None;
            if id.starts_with("leaves") {
                threads.retain(|t| t.id != id);
            }
            Ok(json!({}))
        }
        "thread/backgroundTerminals/list" => {
            let one = |c: &String| json!({"itemId": "item-2", "processId": "1", "command": c, "cwd": "/work", "osPid": null, "cpuPercent": null, "rssKb": null});
            Ok(json!({"data": t.command.iter().map(one).collect::<Vec<_>>(), "nextCursor": null}))
        }
        _ => Err(format!("the stand-in has no {method}")),
    }
}

/// `Thread` with one `Turn`, every key of theirs.
fn thread(t: &Thread, whole: bool) -> Value {
    let works = t.turn.is_some() && t.status == "inProgress";
    let source = match &t.parent {
        Some(p) => json!({"subAgent": {"thread_spawn": {"parent_thread_id": p, "depth": 1, "agent_path": "/root/one", "agent_nickname": null, "agent_role": null}}}),
        None => json!("vscode"),
    };
    let turn = json!({
        "id": t.turn.as_deref().unwrap_or("an-old-one"), "clientTurnId": null, "rootTurnId": null, "itemsView": "full", "error": null,
        "status": if t.turn.is_some() { t.status } else { "completed" }, "startedAt": 1767225600, "completedAt": null, "durationMs": null,
        "items": t.prompt.split(" / ").map(|p| json!({"type": "userMessage", "id": "item-1", "clientId": null, "content": [{"type": "text", "text": p, "text_elements": []}]})).collect::<Vec<_>>(),
    });
    json!({
        "id": t.id, "environments": null, "extra": null, "sessionId": t.parent.as_ref().unwrap_or(&t.id), "forkedFromId": null, "attachedToThreadId": null,
        "parentThreadId": t.parent, "preview": t.prompt, "ephemeral": false, "section": null, "sectionEnteredAt": null, "projectId": null,
        "historyMode": "legacy", "modelProvider": "openai", "model": null, "reasoningEffort": null, "createdAt": 1767225600, "updatedAt": 1767225600,
        "recencyAt": null, "status": if works { json!({"type": "active", "activeFlags": []}) } else { json!({"type": "idle"}) }, "path": null, "cwd": "/work",
        "cliVersion": "0.180.0", "originator": null, "source": source, "canAcceptDirectInput": null, "threadSource": null, "agentNickname": null,
        "agentRole": null, "gitInfo": null, "name": null, "daybreakEnabled": null, "daybreakProgramPropagationEnrolled": null,
        "turns": if whole { vec![turn] } else { vec![] },
    })
}

fn told(line: &str) {
    let f = std::fs::OpenOptions::new().create(true).append(true).open("told");
    let _ = f.and_then(|mut f| writeln!(f, "{line}"));
}

/// One frame of a client, which has to be masked.
fn frame(to: &mut UnixStream) -> std::io::Result<Vec<u8>> {
    let mut h = [0; 2];
    to.read_exact(&mut h)?;
    if h[1] & 0x80 == 0 || h[0] & 15 == 8 {
        return Err(std::io::Error::other("not masked, or closed"));
    }
    let mut n = (h[1] & 127) as usize;
    if n > 125 {
        let mut b = vec![0; if n == 126 { 2 } else { 8 }];
        to.read_exact(&mut b)?;
        n = b.iter().fold(0, |n, b| n << 8 | *b as usize);
    }
    let (mut mask, mut b) = ([0; 4], vec![0; n]);
    to.read_exact(&mut mask)?;
    to.read_exact(&mut b)?;
    b.iter_mut().enumerate().for_each(|(i, b)| *b ^= mask[i % 4]);
    Ok(b)
}

fn send(to: &mut UnixStream, m: &Value) -> std::io::Result<()> {
    let b = m.to_string().into_bytes();
    let mut f = vec![0x81];
    match b.len() {
        n @ ..126 => f.push(n as u8),
        n @ ..65536 => {
            f.push(126);
            f.extend((n as u16).to_be_bytes());
        }
        n => {
            f.push(127);
            f.extend((n as u64).to_be_bytes());
        }
    }
    f.extend(b);
    to.write_all(&f)
}
