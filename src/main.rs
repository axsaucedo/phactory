// ph: the phactory multiplexer. One daemon owns every pane; `ph` attaches to
// it, and the other commands are thin clients of its socket.
mod agents;
mod client;
mod copy;
mod core;
mod draw;
mod find;
mod fx;
mod index;
mod input;
mod layout;
mod look;
mod marks;
mod notify;
mod proc;
mod proto;
mod pty;
mod quick;
mod rows;
mod screen;
mod server;
mod setup;
mod stream;
mod temp;
mod vt;

use serde_json::{Value, json};

const HELP: &str = "φactory (ph): tabs and panes for agents, in your terminal.

  ph, ph attach               attach, starting the daemon if it is not running
  ph attach <pane>            one pane on its own, passed straight through
  ph ls [--json]              the session, its tabs and their panes: program, state,
                              folder, message (--json: a flat list for agents)
  ph new [-c DIR] [-n NAME] [--json] [CMD ARGS...]
                              a new tab in DIR (default: here) running CMD
                              (default: your shell); prints the pane's name.
                              Its own options come before CMD
  ph popup [--size 80x80] [--at 50x50] [--title TEXT] [-c DIR] [--json] [CMD ARGS...]
                              a pane that floats over the tab in front and takes
                              the keys until CMD ends (default: your shell) or
                              Escape closes it. Size and place in percent
  ph send <pane> <text> [--enter]
                              type text into a pane (--enter presses Enter after)
  ph read <pane> [--history]  the pane's visible text (--history: scrollback too)
  ph wait <pane> --state S[,S2] [--text TEXT] [--timeout SECS] [--json]
                              wait until the pane is in one of the states, as ph ls
                              shows them (working blocked done idle error unknown
                              none), or until TEXT is on the pane's screen; exit 1
                              on timeout
  ph close <pane>             close a pane and end its program; a temporary one is
                              discarded, and held for a day
  ph quick [--right | --below | --tab] [--agent claude|codex|copilot] [-c DIR] [PROMPT]
                              start an agent with PROMPT in a new tab: Claude Code in
                              a temporary folder (or in DIR); prints the pane's name.
                              Without PROMPT, a box to type it in (C-a Space)
  ph keep [<pane or session>] [--name NAME] [--to DIR]
                              a temporary session stays: it gets a name, and its
                              folder moves to ~/.ph/kept, or to DIR
  ph tmp list [--json]        temporary work that is open, was left behind, or was
                              discarded and is still held
  ph tmp restore [NAME]       what was discarded comes back in a new tab (without
                              NAME, the latest); after a day it is deleted
  ph tmp clean [--older-than 7d]
                              discard what was left behind
  ph find [words] [--sessions | --projects] [--agent A] [--project DIR]
          [--live] [--temporary] [--all] [--json]
                              agent sessions, past and running, and projects that
                              have all the words, one a line, its id first. Looks in
                              titles, folders and all you typed (--all: also what
                              agents ran by themselves)
  ph show <id>                what a session was about, or what happened in a project
  ph open <id> [--tab | --right | --below | --here]
                              resume a session, or open a shell in a project; one
                              that runs in a pane is shown there
  ph finder                   the palette (C-a f): panes and sessions with fzf, or by
                              its first character @ agents, / files, > commands, ? keys
  ph keys                     every key and what it does (C-a ?)
  ph keys direct=off          give the keys without C-a (ctrl+p, ctrl+s, ...) back to
                              the programs; direct=on, the default, takes them again
  ph project                  pick a project with fzf and print its folder
  ph move left|right|up|down  focus the pane next to this one (for an editor at
                              its edge; see the README for Neovim)
  ph rename-tab <tab> [NAME]  name a tab by its number (without NAME: after its
                              first pane's folder)
  ph look [glow=high pad=2 ...]
                              how ph looks: what is set and what there is to choose
                              from, or change some of it at once, kept for next time
  ph notify [mode=on wait=10 ...]
                              notifications when an agent needs you: what is set, or
                              change it. mode=log, the default, only writes down
                              what it would send; mode=off does neither. Where
                              you are and what you look at makes no difference
  ph notify log [--since 7d] [--json]
                              what was sent or would have been, and what not and why
  ph notify install [APP]     is ph setup --notify; with APP, the app from there
  ph notify test              one notification now
  ph kill-server              stop the daemon and every pane, forget the layout
  ph setup                    set up everything ph needs outside itself: asks for
                              each piece, says first what it would change, and can
                              remember your answers
  ph setup minimal|standard|full
                              the same without questions: only files in ~/.ph; with
                              your Ghostty, zsh and Neovim configs; all there is
  ph setup --again            once more what you chose before, for after an upgrade
  ph setup --check            how each piece stands, and what would put it right;
                              changes nothing
  ph setup --all, or --shader --ghostty --prompt --zshrc --neovim --notify --hook
           --trust
                              do these at once. --ghostty and --zshrc add lines to
                              your own configs, --neovim a file to yours
  ph setup --undo [PIECE...]  take out what ph setup put in (PIECE: shader ...)
  ph --skill                  print the skill that teaches an agent to use ph

Panes are named p1, p2, ... (a bare number works too). Inside a pane,
PH_PANE is its own name. Keys: C-a is the prefix; C-a d detaches.
State lives in ~/.ph (PH_DIR); the socket is ~/.ph/ph.sock (PH_SOCK).
ph --dev opens the staging copy, the build from make dev-reinstall, in a Ghostty window of
its own, with its own shader and prompt. It lives in ~/.ph-dev, beside this one.
ph --dev COMMAND ... is that command for the staging copy, here (ph --dev ls).";

/// The staging copy: `ph --dev` is the build that `make dev-reinstall` put beside
/// ph as `ph-dev`, on a folder of its own, so it runs next to the real one and
/// can be broken freely. A `ph` typed in one of its panes means that build too,
/// and `ph-dev` never means the real folder.
fn dev(a: &mut Vec<String>) {
    let asked = a.first().is_some_and(|x| x == "--dev");
    if asked {
        a.remove(0);
        if a.is_empty() {
            a.push("dev-window".into());
        }
    }
    let Ok(me) = std::env::current_exe() else { return };
    let mine = me.file_name().is_some_and(|n| n == "ph-dev");
    if !asked && !mine && !client::staging() {
        return;
    }
    // A socket named for the real one would win over the folder.
    if asked || !client::staging() {
        // SAFETY: nothing else runs yet.
        unsafe { std::env::remove_var("PH_SOCK") };
    }
    if !client::staging() {
        // SAFETY: as above.
        unsafe { std::env::set_var("PH_DIR", format!("{}/.ph-dev", std::env::var("HOME").unwrap_or_default())) };
    }
    if mine {
        return;
    }
    use std::os::unix::process::CommandExt;
    let e = std::process::Command::new(me.with_file_name("ph-dev")).args(a.iter()).exec();
    eprintln!("ph: no ph-dev beside ph ({e}); make dev-reinstall builds it");
    std::process::exit(1);
}

/// `ph --dev` with nothing after it: a Ghostty of its own, with his config and
/// after it the file that `ph setup --shader` wrote for the staging copy, which
/// has the staging shader and starts the staging copy. That file is named on the
/// command line and not in another file: Ghostty reads the files that a config
/// names in the order it finds them, so it comes after the real `ghostty.conf`.
/// With PH_DEV_DRY it only says what it would run.
fn dev_window() -> i32 {
    let conf = format!("{}/ghostty.conf", client::dir());
    if !std::path::Path::new(&conf).exists() {
        return fail(&format!("no {conf}; make dev-reinstall writes it"));
    }
    let args = ["-n", "-a", "Ghostty", "--args", &format!("--config-file={conf}")];
    if std::env::var_os("PH_DEV_DRY").is_some() {
        println!("open {}", args.join(" "));
        return 0;
    }
    // From here, and not from the window, which has no PATH of his.
    if let Err(e) = client::ensure_daemon() {
        return fail(&e);
    }
    let mut open = std::process::Command::new("open");
    for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_str().is_some_and(|k| k.starts_with("PH_") || k.starts_with("TMUX"))) {
        open.env_remove(k);
    }
    match open.args(args).status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => fail(&format!("cannot run open: {e}")),
    }
}

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    dev(&mut a);
    let arg = |i: usize| a.get(i).cloned().unwrap_or_default();
    let flag = |f: &str| a.iter().any(|x| x == f);
    let opt = |f: &str| a.iter().position(|x| x == f).and_then(|i| a.get(i + 1)).cloned();
    if arg(0) == "look" {
        client::mend_palette();
    }
    let code = match arg(0).as_str() {
        "daemon" => {
            let restore = a.iter().skip(3).any(|x| x == "restore");
            server::run(server::Args { sock: arg(1), state: arg(2), log: a.get(3).filter(|l| *l != "restore").cloned().unwrap_or_default(), restore })
        }
        "do" => {
            println!("{}", client::raw(&arg(1), &arg(2)));
            0
        }
        "screen-text" => match (arg(1).parse(), arg(2).parse()) {
            (Ok(cols), Ok(rows)) => match screen::replay(cols, rows, std::io::stdin()) {
                Ok(d) => {
                    println!("{d}");
                    0
                }
                Err(e) => fail(&e),
            },
            _ => fail("usage: ph screen-text COLS ROWS < bytes"),
        },
        "attach" if a.len() > 1 => client::attach(Some(&pane(&arg(1))), |_| None),
        "" | "attach" => match client::ensure_daemon() {
            Ok(()) => client::attach(None, setup::hint),
            Err(e) => fail(&e),
        },
        "ls" => ls(flag("--json")),
        "new" => {
            // Our own options end at the first word that is not one of them,
            // or at --. The rest is the program's, whatever it looks like.
            let mut rest = a[1..].iter().peekable();
            let (mut dir, mut name, mut as_json) = (".".to_string(), String::new(), false);
            while let Some(o) = rest.next_if(|o| matches!(o.as_str(), "-c" | "-n" | "--json" | "--")) {
                match o.as_str() {
                    "--" => break,
                    "--json" => as_json = true,
                    _ => match rest.next() {
                        Some(v) if o == "-c" => dir = v.clone(),
                        Some(v) => name = v.clone(),
                        None => fail_exit(&format!("{o} needs a value")),
                    },
                }
            }
            // From where it was typed: the daemon is in another folder.
            let cwd = std::fs::canonicalize(&dir).map_or(dir, |d| d.to_string_lossy().into_owned());
            let r = call(json!({"op": "newtab", "cwd": cwd, "name": name, "argv": rest.collect::<Vec<_>>(), "parent": client::my_pane()}));
            done(r, as_json, |v| v["text"].as_str().unwrap_or("").to_string())
        }
        "popup" => {
            let mut rest = a[1..].iter().peekable();
            let mut r = json!({"op": "popup", "cwd": ""});
            let (mut dir, mut as_json) = (".".to_string(), false);
            while let Some(o) = rest.next_if(|o| matches!(o.as_str(), "-c" | "--size" | "--at" | "--title" | "--json" | "--")) {
                match o.as_str() {
                    "--" => break,
                    "--json" => as_json = true,
                    _ => match rest.next() {
                        Some(v) if o == "-c" => dir = v.clone(),
                        Some(v) => r[&o[2..]] = json!(v),
                        None => fail_exit(&format!("{o} needs a value")),
                    },
                }
            }
            r["cwd"] = json!(std::fs::canonicalize(&dir).map_or(dir, |d| d.to_string_lossy().into_owned()));
            r["argv"] = json!(rest.collect::<Vec<_>>());
            done(call(r), as_json, |v| v["text"].as_str().unwrap_or("").to_string())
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
        "find" => find::find(&a[1..]),
        "show" if a.len() > 1 => say(find::show(&a[1..])),
        "open" if a.len() > 1 => say(find::open(&a[1..])),
        "finder" => find::finder(&a[1..], ""),
        "keys" if arg(1).starts_with("direct=") => done(call(json!({"op": "look", "text": arg(1)})), false, |_| format!("the keys without C-a are {}", &arg(1)[7..])),
        "keys" => find::finder(&a[1..], "?"),
        "move-to" => say(find::move_to(&a[1..])),
        "project" => find::project(),
        "quick" => match quick::quick(&a[1..]) {
            Ok(pane) if pane.is_empty() => 0,
            r => say(r),
        },
        "index" => say(find::index()),
        "move" if a.len() > 1 => {
            let d = match arg(1).as_str() {
                "left" => "L",
                "right" => "R",
                "up" => "U",
                "down" => "D",
                _ => fail_exit("ph move left|right|up|down"),
            };
            done(call(json!({"op": "move-focus", "pane": client::my_pane(), "dir": d})), false, |_| String::new())
        }
        "rename-tab" if a.len() > 1 => match arg(1).parse::<i64>() {
            Ok(tab) => done(call(json!({"op": "rename-tab", "tab": tab, "name": a[2..].join(" ")})), false, |_| String::new()),
            Err(_) => fail("ph rename-tab <tab number> [name]"),
        },
        "dev-window" if client::staging() => dev_window(),
        "shader-note" => setup::shader_note(),
        "setup" => setup::main(&a[1..]),
        "look" => done(call(json!({"op": "look", "text": a[1..].join(" ")})), false, |v| v["text"].as_str().unwrap_or("").to_string()),
        "notify" if arg(1) == "install" => setup::notify_install(a.get(2)),
        "notify" => say(notify::cli::run(&a[1..])),
        "close" if a.len() > 1 => done(call(json!({"op": "kill", "pane": pane(&arg(1))})), false, |_| String::new()),
        "keep" => say(find::keep(&a[1..])),
        "tmp" => match (arg(1).as_str(), &a[a.len().min(2)..]) {
            ("" | "list", rest) => say(find::tmp_list(rest)),
            ("restore", rest) => say(find::tmp_restore(rest)),
            ("clean", rest) => say(find::tmp_clean(rest)),
            _ => fail("ph tmp list [--json], ph tmp restore [NAME], or ph tmp clean [--older-than 7d]"),
        },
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

/// What a command that needs no daemon did, or why it could not.
fn say(r: Result<String, String>) -> i32 {
    match r {
        Ok(t) => {
            println!("{t}");
            0
        }
        Err(e) => fail(&e),
    }
}

/// "3" means pane p3.
fn pane(s: &str) -> String {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) { format!("p{s}") } else { s.to_string() }
}

/// One request from here, which may be a pane.
fn call(req: Value) -> Result<Value, String> {
    client::call_from(&client::my_pane(), req)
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

/// `ph ls`: the session, its tabs and their panes for a person to read, or
/// with --json a flat list of panes for an agent.
fn ls(as_json: bool) -> i32 {
    let v = match call(json!({"op": "state"})) {
        Ok(v) if v["ok"] == true => v,
        Ok(v) => return fail(v["err"].as_str().unwrap_or("failed")),
        Err(e) => return fail(&e),
    };
    let s: Value = serde_json::from_str(v["text"].as_str().unwrap_or("{}")).unwrap_or_default();
    // The popup is in no tab: it comes last, as tab 0.
    let popup = Some(json!({"active": true, "name": "popup", "shown": s["popup"]["shown"], "panes": [s["popup"]]})).filter(|_| s["popup"].is_object());
    let all: Vec<&Value> = s["tabs"].as_array().into_iter().flatten().chain(&popup).collect();
    let tabs: Vec<(&Value, &Vec<Value>)> = all.iter().filter_map(|t| Some((*t, t["panes"].as_array()?))).collect();
    let count_tabs = tabs.len() - popup.is_some() as usize;
    let number = |i: usize| if i < count_tabs { i + 1 } else { 0 };
    let focused = |t: &Value, p: &Value| t["active"] == true && p["name"] == s["focus"];
    if as_json {
        let rows = tabs.iter().enumerate().flat_map(|(i, (t, panes))| {
            panes.iter().map(move |p| {
                json!({
                    "tab": number(i), "tab_name": t["name"], "pane": p["name"], "program": p["prog"], "folder": p["cwd"],
                    "state": p["shown"], "kind": p["kind"], "message": p["msg"], "session": p["session"],
                    "focused": focused(t, p), "temporary": p["temporary"] != "",
                })
            })
        });
        println!("{}", Value::Array(rows.collect()));
        return 0;
    }
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let panes = tabs.iter().map(|t| t.1.len()).sum();
    let attached = if s["clients"].as_i64().unwrap_or(0) > 0 { "attached" } else { "not attached" };
    println!("session: {}, {} ({attached})", count(count_tabs, "tab"), count(panes, "pane"));
    let home = std::env::var("HOME").unwrap_or_default();
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    for (i, (t, panes)) in tabs.iter().enumerate() {
        println!("{:>2} {:<21} {}", Some(number(i)).filter(|n| *n > 0).map(|n| n.to_string()).unwrap_or_default(), text(&t["name"]), text(&t["shown"]));
        for p in panes.iter() {
            let mark = if focused(t, p) { "*" } else { " " };
            println!("   {mark} {:<6} {:<12} {:<8} {}", text(&p["name"]), text(&p["prog"]), text(&p["shown"]), short_folder(&text(&p["cwd"]), &home) + if p["temporary"] == "" { "" } else { "  temporary" });
            // On its own line, so a long question does not hide the columns.
            let msg: Vec<String> = [text(&p["kind"]), text(&p["msg"])].into_iter().filter(|x| !x.is_empty()).collect();
            if !msg.is_empty() {
                println!("            {}", msg.join(": "));
            }
        }
    }
    0
}

/// A folder for `ph ls`: `~` for home, and only its end if it is long, so
/// the line fits 80 columns.
fn short_folder(cwd: &str, home: &str) -> String {
    const WIDTH: usize = 46;
    let f = match cwd.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => cwd.to_string(),
    };
    let n = f.chars().count();
    if n <= WIDTH { f } else { format!("...{}", f.chars().skip(n - (WIDTH - 3)).collect::<String>()) }
}
