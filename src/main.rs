// ph: the phactory multiplexer. One daemon owns every pane; `ph` attaches to
// it, and the other commands are thin clients of its socket.
mod agents;
mod client;
mod copy;
mod core;
mod draw;
mod input;
mod layout;
mod proto;
mod pty;
mod screen;
mod server;
mod stream;
mod vt;

use serde_json::{Value, json};
use std::io::{Read, Write};

const HELP: &str = "ph: tabs and panes for agents, in your terminal.

  ph                          attach, starting the daemon if it is not running
  ph attach <pane>            one pane on its own, passed straight through
  ph ls [--json]              tabs and panes: program, folder, state, message
  ph new [-c DIR] [-n NAME] [--json] [CMD ARGS...]
                              a new tab in DIR (default: here) running CMD
                              (default: your shell); prints the pane's name
  ph send <pane> <text> [--enter]
                              type text into a pane (--enter presses Enter after)
  ph read <pane> [--history]  the pane's visible text (--history: scrollback too)
  ph wait <pane> --state S[,S2] [--text TEXT] [--timeout SECS] [--json]
                              wait until the pane's agent reports one of the states
                              (working blocked done idle error none), or until TEXT
                              is on the pane's screen; exit 1 on timeout
  ph close <pane>             close a pane and end its program
  ph move left|right|up|down  focus the pane next to this one (for an editor at
                              its edge; see the README for Neovim)
  ph kill-server              stop the daemon and every pane, forget the layout
  ph --skill                  print the skill that teaches an agent to use ph

Panes are named p1, p2, ... (a bare number works too). Inside a pane,
PH_PANE is its own name. Keys: C-a is the prefix; C-a d detaches.
State lives in ~/.ph (PH_DIR); the socket is ~/.ph/ph.sock (PH_SOCK).";

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| a.get(i).cloned().unwrap_or_default();
    let flag = |f: &str| a.iter().any(|x| x == f);
    let opt = |f: &str| a.iter().position(|x| x == f).and_then(|i| a.get(i + 1)).cloned();
    let code = match arg(0).as_str() {
        "daemon" => {
            let restore = a.iter().skip(3).any(|x| x == "restore");
            server::run(server::Args { sock: arg(1), state: arg(2), log: a.get(3).filter(|l| *l != "restore").cloned().unwrap_or_default(), restore })
        }
        "handover-check" => core::check_handover(&arg(1)),
        "do" => {
            println!("{}", raw(&arg(1), &arg(2)));
            0
        }
        "screen-text" => screen_text(&arg(1), &arg(2)),
        "" => match client::ensure_daemon() {
            Ok(()) => client::attach(None),
            Err(e) => fail(&e),
        },
        "attach" if a.len() > 1 => client::attach(Some(&pane(&arg(1)))),
        "ls" => ls(flag("--json")),
        "new" => {
            let mut i = 1;
            while i < a.len() {
                match a[i].as_str() {
                    "-c" | "-n" => i += 2,
                    "--json" => i += 1,
                    _ => break,
                }
            }
            let argv = a[i.min(a.len())..].to_vec();
            let here = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
            let r = call(json!({"op": "newtab", "cwd": opt("-c").unwrap_or(here), "name": opt("-n").unwrap_or_default(), "argv": argv}));
            done(r, flag("--json"), |v| v["text"].as_str().unwrap_or("").to_string())
        }
        "send" if a.len() > 2 => {
            let text: Vec<&str> = a[2..].iter().filter(|x| *x != "--enter").map(String::as_str).collect();
            let b64 = |s: &[u8]| base64::Engine::encode(&base64::engine::general_purpose::STANDARD, s);
            let mut r = call(json!({"op": "send", "pane": pane(&arg(1)), "data": b64(text.join(" ").as_bytes())}));
            if flag("--enter") && r.as_ref().is_ok_and(|v| v["ok"] == true) {
                r = call(json!({"op": "key", "pane": pane(&arg(1)), "data": b64(b"Enter")}));
            }
            done(r, false, |_| String::new())
        }
        "read" if a.len() > 1 => done(call(json!({"op": "read", "pane": pane(&arg(1)), "history": flag("--history")})), flag("--json"), |v| v["text"].as_str().unwrap_or("").to_string()),
        "wait" if a.len() > 1 => {
            let secs: f64 = opt("--timeout").and_then(|t| t.parse().ok()).unwrap_or(0.0);
            let r = call(json!({"op": "wait", "pane": pane(&arg(1)), "state": opt("--state").unwrap_or_default(), "text": opt("--text").unwrap_or_default(), "timeout_ms": (secs * 1000.0) as i64}));
            done(r, flag("--json"), |v| v["text"].as_str().unwrap_or("").to_string())
        }
        "move" if a.len() > 1 => {
            let d = match arg(1).as_str() {
                "left" => "L",
                "right" => "R",
                "up" => "U",
                "down" => "D",
                _ => fail_exit("ph move left|right|up|down"),
            };
            let from = std::env::var("PH_PANE").unwrap_or_default();
            done(call(json!({"op": "move-focus", "pane": from, "dir": d})), false, |_| String::new())
        }
        "close" if a.len() > 1 => done(call(json!({"op": "kill", "pane": pane(&arg(1))})), false, |_| String::new()),
        // Hot reload spike: the daemon re-executes into the ph binary on disk.
        // It returns once the new build answers: the old one answers nothing
        // after its reply.
        "reload" => {
            let r = done(call(json!({"op": "reload"})), false, |_| String::new());
            let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
            while r == 0 && client::check_version().is_err() && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            r
        }
        "kill-server" => done(call(json!({"op": "kill-server"})), false, |_| String::new()),
        "--skill" | "skill" => {
            print!("{}", include_str!("../skills/ph/SKILL.md"));
            0
        }
        "-h" | "--help" | "help" => {
            println!("{HELP}");
            0
        }
        other => {
            eprintln!("ph: unknown command {other:?}\n\n{HELP}");
            2
        }
    };
    std::process::exit(code)
}

fn fail_exit(e: &str) -> ! {
    std::process::exit(fail(e))
}

fn fail(e: &str) -> i32 {
    eprintln!("ph: {e}");
    1
}

/// "3" means pane p3.
fn pane(s: &str) -> String {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) { format!("p{s}") } else { s.to_string() }
}

/// One request, one reply, on its own connection. `from` says which pane
/// asked, when the caller runs inside one.
fn call(mut req: Value) -> Result<Value, String> {
    req["from"] = json!(std::env::var("PH_PANE").unwrap_or_default());
    req["v"] = json!(proto::PROTO);
    if req["op"] != "kill-server" {
        client::check_version()?;
    }
    let reply = raw(&client::sock(), &req.to_string());
    serde_json::from_str(&reply).map_err(|_| if reply.is_empty() { format!("no daemon on {}", client::sock()) } else { reply })
}

pub fn raw(sock: &str, req: &str) -> String {
    let Ok(mut s) = std::os::unix::net::UnixStream::connect(sock) else { return String::new() };
    let _ = s.write_all(&proto::frame(b'J', req.as_bytes()));
    let mut out = Vec::new();
    let _ = s.read_to_end(&mut out);
    if out.len() >= 5 { String::from_utf8_lossy(&out[5..]).into_owned() } else { String::new() }
}

/// Print a reply: JSON as it is, or the text `f` makes of it. Errors go to
/// stderr with exit 1.
fn done(r: Result<Value, String>, as_json: bool, f: impl Fn(&Value) -> String) -> i32 {
    match r {
        Ok(v) if v["ok"] == true => {
            let t = if as_json { v.to_string() } else { f(&v) };
            if !t.is_empty() {
                println!("{}", t.trim_end_matches('\n'));
            }
            0
        }
        Ok(v) => fail(v["err"].as_str().unwrap_or("failed")),
        Err(e) => fail(&e),
    }
}

/// `ph ls`: one line per pane, or a JSON list an agent can read.
fn ls(as_json: bool) -> i32 {
    let v = match call(json!({"op": "state"})) {
        Ok(v) if v["ok"] == true => v,
        Ok(v) => return fail(v["err"].as_str().unwrap_or("failed")),
        Err(e) => return fail(&e),
    };
    let s: Value = serde_json::from_str(v["text"].as_str().unwrap_or("{}")).unwrap_or_default();
    let mut rows = Vec::new();
    for (i, t) in s["tabs"].as_array().into_iter().flatten().enumerate() {
        for p in t["panes"].as_array().into_iter().flatten() {
            rows.push(json!({
                "tab": i + 1, "tab_name": t["name"], "pane": p["name"], "program": p["prog"], "folder": p["cwd"],
                "state": p["shown"], "kind": p["kind"], "message": p["msg"], "session": p["session"],
                "focused": t["active"] == true && p["name"] == s["focus"],
            }));
        }
    }
    if as_json {
        println!("{}", Value::Array(rows));
        return 0;
    }
    let home = std::env::var("HOME").unwrap_or_default();
    for r in rows {
        let folder = r["folder"].as_str().unwrap_or("").replacen(&home, "~", 1);
        let msg = [r["kind"].as_str().unwrap_or(""), r["message"].as_str().unwrap_or("")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(": ");
        println!(
            "{}{} {:<5} {:<10} {:<8} {}{}",
            if r["focused"] == true { "*" } else { " " },
            r["tab"],
            r["pane"].as_str().unwrap_or(""),
            r["program"].as_str().unwrap_or(""),
            r["state"].as_str().unwrap_or(""),
            folder,
            if msg.is_empty() { String::new() } else { format!("  {msg}") }
        );
    }
    0
}

/// Hidden, for the workflows: feed stdin into a fresh libghostty-vt
/// terminal of COLS x ROWS, as the owner's terminal would see it, and print
/// its cells: text per row, the style of every cell, the cursor and the
/// modes that say whether a client left the terminal as it found it.
fn screen_text(cols: &str, rows: &str) -> i32 {
    let (Ok(c), Ok(r)) = (cols.parse::<u16>(), rows.parse::<u16>()) else { return fail("usage: ph screen-text COLS ROWS < bytes") };
    let mut b = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut b);
    let Ok(mut t) = vt::Terminal::new(c, r) else { return fail("cannot make a terminal") };
    t.vt_write(&b);
    let mut d = screen::dump(&t);
    let m = |x| t.mode(x).unwrap_or(false);
    d["cursor_visible"] = json!(t.cursor_visible().unwrap_or(false));
    d["modes"] = json!(format!(
        "alt={} mouse={} paste={} focus={} kitty={}",
        t.alt_screen().unwrap_or(false) as u8,
        t.mouse_tracking().unwrap_or(false) as u8,
        m(vt::Mode::BRACKETED_PASTE) as u8,
        m(vt::Mode::FOCUS_EVENTS) as u8,
        t.kitty_flags().unwrap_or(0)
    ));
    println!("{d}");
    0
}
