// The server that sessions of Codex share when they were started without `-c` (0.180.0, tried on 31 December 2026). It runs the turns and
// the commands of all of them, so none of its processes may be ended for one session. Codex's own protocol can stop one: WebSocket over a
// Unix socket, one JSON message in each text frame (`codex app-server generate-ts --experimental` writes its types).
use crate::proto;
use serde_json::{Value, json};
use std::io::{Error, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

const SOCKET: &str = "app-server-control/app-server-control.sock";
/// It answers in milliseconds. Whoever closes a pane waits for nothing here.
const ANSWERS: Duration = Duration::from_secs(5);
/// No prompt that is shorter says whose session it is.
const SAYS: usize = 8;
/// More than any answer has.
const MOST: u64 = 1 << 28;

/// Whether a server has a socket in that home. It may be left from one that has ended.
pub fn is_there(home: &str) -> bool {
    std::path::Path::new(&format!("{home}/{SOCKET}")).exists()
}

struct Talk {
    to: UnixStream,
    asked: u64,
}

impl Talk {
    fn new(home: &str) -> std::io::Result<Talk> {
        // The one in the home is a link to a short path: that of a socket may have 104 bytes.
        let mut to = UnixStream::connect(std::fs::canonicalize(format!("{home}/{SOCKET}"))?)?;
        if !proto::is_ours(&to) {
            return Err(Error::other("another user's"));
        }
        to.set_read_timeout(Some(ANSWERS))?;
        to.set_write_timeout(Some(ANSWERS))?;
        to.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n")?;
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut b = [0];
            to.read_exact(&mut b)?;
            head.push(b[0]);
            if head.len() > 8192 {
                return Err(Error::other("no end of its head"));
            }
        }
        if !head.starts_with(b"HTTP/1.1 101") {
            return Err(Error::other("no WebSocket"));
        }
        let mut t = Talk { to, asked: 0 };
        t.ask("initialize", json!({"clientInfo": {"name": "ph", "version": env!("CARGO_PKG_VERSION")}, "capabilities": {"experimentalApi": true}}))?.ok_or(Error::other("it takes no client"))?;
        t.send(&json!({"method": "initialized"}))?;
        Ok(t)
    }

    /// One text frame. A client has to mask what it sends, and a mask of zeros leaves it as it is.
    fn send(&mut self, m: &Value) -> std::io::Result<()> {
        let b = m.to_string().into_bytes();
        let mut f = vec![0x81];
        match b.len() {
            n @ ..126 => f.push(0x80 | n as u8),
            n => {
                f.push(0x80 | 126);
                f.extend(u16::try_from(n).map_err(Error::other)?.to_be_bytes());
            }
        }
        f.extend([0; 4]);
        f.extend(b);
        self.to.write_all(&f)
    }

    /// The next whole message. What the server asks or tells meanwhile is not for us.
    fn message(&mut self) -> std::io::Result<Vec<u8>> {
        let mut all = Vec::new();
        loop {
            let mut h = [0; 2];
            self.to.read_exact(&mut h)?;
            let n = match h[1] & 127 {
                126 => {
                    let mut b = [0; 2];
                    self.to.read_exact(&mut b)?;
                    u16::from_be_bytes(b) as u64
                }
                127 => {
                    let mut b = [0; 8];
                    self.to.read_exact(&mut b)?;
                    u64::from_be_bytes(b)
                }
                n => n as u64,
            };
            if n + all.len() as u64 > MOST {
                return Err(Error::other("too long"));
            }
            let mut b = vec![0; n as usize];
            self.to.read_exact(&mut b)?;
            match h[0] & 15 {
                0..=2 => all.extend(b),
                8 => return Err(Error::other("it has closed")),
                _ => continue,
            }
            if h[0] & 0x80 != 0 {
                return Ok(all);
            }
        }
    }

    /// None if the server refuses it. An error is one of the connection, after which it answers nothing more.
    fn ask(&mut self, method: &str, params: Value) -> std::io::Result<Option<Value>> {
        self.asked += 1;
        self.send(&json!({"id": self.asked, "method": method, "params": params}))?;
        loop {
            let m: Value = serde_json::from_slice(&self.message()?).unwrap_or_default();
            if m["id"] == self.asked && m.get("method").is_none() {
                return Ok(m.get("result").cloned());
            }
        }
    }

    fn threads(&mut self) -> std::io::Result<Vec<Thread>> {
        let all = self.ask("thread/loaded/list", json!({}))?.ok_or(Error::other("it lists no threads"))?;
        let ids = all["data"].as_array().into_iter().flatten().filter_map(|i| i.as_str());
        // One to which nothing was said yet is refused ("is not materialized yet"). It has no turn, so it is left out.
        ids.filter_map(|id| {
            let mut read = match self.ask("thread/read", json!({"threadId": id, "includeTurns": true})) {
                Ok(read) => read?,
                Err(broken) => return Some(Err(broken)),
            };
            let t = read["thread"].take();
            let last = t["turns"].as_array().and_then(|t| t.last()).cloned().unwrap_or_default();
            // One that was typed while it worked is in the same turn.
            let said = t["turns"].as_array().into_iter().flatten().filter_map(|t| t["items"].as_array()).flatten().filter(|i| i["type"] == "userMessage");
            let text = |s: &Value| s["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<String>();
            Some(Ok(Thread {
                id: id.into(),
                parent: t["parentThreadId"].as_str().map(String::from),
                prompts: said.map(|s| letters(&text(s))).collect(),
                turn: last["id"].as_str().filter(|_| last["status"] == "inProgress").map(String::from),
            }))
        })
        .collect()
    }
}

struct Thread {
    id: String,
    /// The one that started this as a subagent.
    parent: Option<String>,
    /// All its prompts, in letters and digits alone: a screen breaks lines and draws around them.
    prompts: Vec<String>,
    /// The turn that it is in.
    turn: Option<String>,
}

/// So much of a prompt is compared.
fn letters(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).take(200).collect()
}

/// The prompts that were sent, on the screen of a Codex: each from its mark at the start of a line to the next line that starts there. The last
/// mark of all is that of its input or of a menu. What a command has printed is moved in, so a prompt of another session that is quoted there
/// is none.
fn sent(text: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut open = false;
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix('\u{203a}') {
            all.push(rest.into());
            open = true;
        } else if let Some(one) = all.last_mut().filter(|_| open && (l.starts_with(' ') || l.is_empty())) {
            one.push_str(l);
        } else {
            open = false;
        }
    }
    all.pop();
    all.iter().map(|p| letters(p)).collect()
}

/// The last prompt with all of ph's own word behind it, which it sends to many: that alone says of no session which it is.
fn own(all: &[String]) -> Option<&[String]> {
    let at = all.iter().rposition(|p| p != "continue")?;
    (all[at].chars().count() >= SAYS).then(|| &all[at..])
}

/// The sessions that were sent the prompt on this screen: one, or more that are alike.
fn fits(all: &[Thread], text: &str) -> Vec<String> {
    let shown = sent(text);
    let Some(shown) = own(&shown) else { return Vec::new() };
    all.iter().filter(|t| t.parent.is_none() && own(&t.prompts) == Some(shown)).map(|t| t.id.clone()).collect()
}

/// These sessions with all subagents below them, each after the one that started it.
fn whole(all: &[Thread], roots: Vec<String>) -> Vec<String> {
    let (mut mine, mut at) = (roots, 0);
    while at < mine.len() {
        let below: Vec<String> = all.iter().filter(|t| t.parent.as_ref() == Some(&mine[at]) && !mine.contains(&t.id)).map(|t| t.id.clone()).collect();
        mine.extend(below);
        at += 1;
    }
    mine
}

/// Stop the session whose pane shows `text`, with its subagents and all commands of both, and say how many turns that ended. The other
/// sessions of the server go on. Only the last prompt that was sent there says which one it is: the id that ph has for a pane can be that of another
/// Codex which began in the same folder at the same moment. If no session or more than one has that prompt, nothing is stopped (None).
pub fn halt(home: &str, text: &str) -> std::io::Result<Option<usize>> {
    let mut t = Talk::new(home)?;
    let one = fits(&t.threads()?, text);
    if one.len() != 1 {
        return Ok(None);
    }
    let mut ended = 0;
    // Twice: a subagent may have been about to begin one more.
    for _ in 0..2 {
        let all = t.threads()?;
        // The session first, so that it takes no result of a subagent and goes on.
        for id in whole(&all, one.clone()) {
            if let Some(turn) = all.iter().find(|t| t.id == id).and_then(|t| t.turn.as_ref()) {
                // One that has just ended by itself is refused.
                ended += t.ask("turn/interrupt", json!({"threadId": id, "turnId": turn}))?.is_some() as usize;
            }
            // Refused if the server has let go of the thread meanwhile, and then nothing of it is left to end.
            t.ask("thread/backgroundTerminals/clean", json!({"threadId": id}))?;
        }
    }
    Ok(Some(ended))
}

/// Whether a command runs that may be of the session whose pane shows `text`, which `halt` could not tell from others: one of those that are
/// alike, or of any if none has that prompt.
pub fn may_run(home: &str, text: &str) -> std::io::Result<bool> {
    let mut t = Talk::new(home)?;
    let all = t.threads()?;
    let alike = fits(&all, text);
    let of = if alike.is_empty() { all.iter().map(|t| t.id.clone()).collect() } else { whole(&all, alike) };
    for id in of {
        let runs = t.ask("thread/backgroundTerminals/list", json!({"threadId": id}))?;
        if runs.is_some_and(|r| r["data"].as_array().is_some_and(|d| !d.is_empty())) {
            return Ok(true);
        }
    }
    Ok(false)
}
