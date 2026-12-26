// The bench of driving ph from a program: what an agent does to a whole window, such as
// opening 15 sessions with their names and in their order. Each job is done in three ways:
//
//   commands    one ph command after another, as few and as good as today's commands allow
//   at once     the same commands, started together wherever their order does not matter
//   one caller  the same requests from one program that is already running. That is what a
//               form of the commands which takes all of it in one call would cost.
//
// How many programs and how many requests a job takes is the same on every machine at every
// load, so those are held to exactly. Requests are counted by a socket between the commands
// and the daemon, in a round whose times are not used.
//
// Times are judged as a multiple of what starting `ph version` takes in the same minute: a
// busy machine is slow at both. A window is attached, as the owner's is.
use crate::daemon::{Daemon, Proc, fake_bin, new_sock, run_dir, sleep_ms};
use crate::term::{answer, ready, spawn_in_pty};
use crate::{fake_path, make_temp};
use ph_tools::{b64_encode, mkdir_all, write_file};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// How long an agent of this bench takes from its start until it can be typed to.
const STARTS: u64 = 300;
/// Rounds that are timed, for each way.
const ROUNDS: usize = 7;

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Commands,
    AtOnce,
    OneCaller,
}

const WAYS: [(Way, &str); 3] = [(Way::Commands, "commands"), (Way::AtOnce, "at once"), (Way::OneCaller, "one caller")];

/// What one job took: its time, the programs it started and the requests it made.
#[derive(Default)]
struct Took {
    ms: Vec<f64>,
    programs: usize,
    requests: usize,
}

type All = BTreeMap<String, Took>;

struct Scene {
    d: Daemon,
    /// Where the commands find the daemon: at its socket, or at the one that counts.
    sock: String,
    way: Way,
    programs: AtomicUsize,
    requests: Arc<AtomicUsize>,
    window: Arc<Proc>,
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.window.end();
        self.d.close();
        let _ = std::fs::remove_dir_all(&self.d.dir);
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// One request, as docs/protocol.md has it.
fn ask(sock: &str, req: &Value) -> Result<String, String> {
    let e = |e: std::io::Error| e.to_string();
    let mut s = UnixStream::connect(sock).map_err(e)?;
    s.set_read_timeout(Some(Duration::from_secs(60))).map_err(e)?;
    let b = req.to_string();
    s.write_all(&[b"J", &(b.len() as u32).to_be_bytes()[..], b.as_bytes()].concat()).map_err(e)?;
    let mut got = Vec::new();
    s.read_to_end(&mut got).map_err(e)?;
    let v: Value = serde_json::from_slice(got.get(5..).unwrap_or_default()).map_err(|e| e.to_string())?;
    if v["ok"] == true { Ok(v["text"].as_str().unwrap_or("").into()) } else { Err(format!("{req}: {}", v["err"])) }
}

/// A socket that passes everything on to the daemon and counts the connections: a request is one.
fn counting(to: &str, n: Arc<AtomicUsize>) -> Result<String, String> {
    let (at, to) = (format!("{}/count{}.sock", run_dir(), crate::daemon::SOCK_N.fetch_add(1, Ordering::SeqCst)), to.to_string());
    let l = UnixListener::bind(&at).map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        for mut c in l.incoming().map_while(Result::ok) {
            n.fetch_add(1, Ordering::SeqCst);
            let to = to.clone();
            // One frame there and all of the answer back. No copy of a socket is made, so that dropping
            // it ends it.
            std::thread::spawn(move || -> std::io::Result<()> {
                let mut s = UnixStream::connect(to)?;
                let mut head = [0u8; 5];
                c.read_exact(&mut head)?;
                let mut b = vec![0; u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize];
                c.read_exact(&mut b)?;
                s.write_all(&[&head[..], &b].concat())?;
                b.clear();
                s.read_to_end(&mut b)?;
                c.write_all(&b)
            });
        }
    });
    Ok(at)
}

impl Scene {
    fn new(cmd: &str, way: Way, count: bool) -> Result<Scene, String> {
        let (dir, fake) = (make_temp("drive-"), fake_path());
        // An agent that takes a moment, as the real ones do, and is then the fake one.
        let (bin, slow) = (fake_bin(&fake), format!("{dir}/slow"));
        mkdir_all(&slow, 0o700);
        let script = format!("#!/bin/sh\nsleep 0.{STARTS}\nexec '{bin}/claude' \"$@\"\n");
        write_file(&format!("{slow}/claude"), script.as_bytes(), 0o755).map_err(|e| e.to_string())?;
        let path = format!("{slow}:{}", crate::daemon::env_or("PATH", ""));
        // The clock of the Mac and his own size of history, as in bench.rs.
        let d = Daemon::new(&format!("env -u PH_NOW_FILE PH_SCROLLBACK_BYTES=50331648 PATH={path} {cmd}"), new_sock(), &dir, &fake, Duration::from_secs(5));
        d.start(false)?;
        ask(&d.sock, &json!({"op": "newtab", "name": "home"}))?;
        let (mut pty, window) = spawn_in_pty(d.ph_command("", &[]), 160, 50)?;
        let w = window.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 64 << 10];
            while w.alive() {
                ready(&pty, libc::POLLIN, 200);
                if let Ok(n) = pty.read(&mut buf) {
                    answer(&pty, &buf[..n]);
                }
            }
        });
        let requests = Arc::new(AtomicUsize::new(0));
        let sock = if count { counting(&d.sock, requests.clone())? } else { d.sock.clone() };
        let s = Scene { d, sock, way, programs: AtomicUsize::new(0), requests, window };
        let end = Instant::now() + Duration::from_secs(5);
        while s.state()?["clients"] != 1 && Instant::now() < end {
            sleep_ms(2);
        }
        sleep_ms(100);
        Ok(s)
    }

    /// What the bench itself looks at, which is not counted.
    fn state(&self) -> Result<Value, String> {
        serde_json::from_str(&ask(&self.d.sock, &json!({"op": "state"}))?).map_err(|e| e.to_string())
    }

    /// The commands, each as a program of its own, typed in the pane `home`: one after the
    /// other, or together. What each printed.
    fn ph(&self, all: &[Vec<String>], together: bool) -> Result<Vec<String>, String> {
        let start = |a: &Vec<String>| {
            self.programs.fetch_add(1, Ordering::SeqCst);
            let mut c = self.d.ph_command("", a);
            c.env("PH_SOCK", &self.sock).env("PH_PANE", "home").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            c.spawn().map_err(|e| e.to_string())
        };
        let end = |a: &Vec<String>, c: std::process::Child| {
            let o = c.wait_with_output().map_err(|e| e.to_string())?;
            let text = |b: &[u8]| String::from_utf8_lossy(b).trim_end().to_string();
            if o.status.success() { Ok(text(&o.stdout)) } else { Err(format!("ph {}: {}", a.join(" "), text(&o.stderr))) }
        };
        if together && self.way == Way::AtOnce {
            let running = all.iter().map(|a| Ok((a, start(a)?))).collect::<Result<Vec<_>, String>>()?;
            return running.into_iter().map(|(a, c)| end(a, c)).collect();
        }
        all.iter().map(|a| end(a, start(a)?)).collect()
    }

    /// The same from one caller: a request each.
    fn all(&self, all: &[Value]) -> Result<Vec<String>, String> {
        all.iter().map(|r| ask(&self.sock, r)).collect()
    }

    fn time(&self, out: &mut All, job: &str, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let (p, r) = (self.programs.load(Ordering::SeqCst), self.requests.load(Ordering::SeqCst));
        let t = Instant::now();
        f().map_err(|e| format!("{job}: {e}"))?;
        let took = ms(t);
        let of = out.entry(job.into()).or_default();
        if self.sock == self.d.sock {
            of.ms.push(took);
        } else {
            of.programs = self.programs.load(Ordering::SeqCst) - p;
            of.requests = self.requests.load(Ordering::SeqCst) - r;
        }
        Ok(())
    }
}

fn words(s: &str) -> Vec<String> {
    s.split(' ').map(String::from).collect()
}

/// `move-tab` for each tab that is not in its place, first to last: `now` in the order of `want`.
fn moves(now: &mut Vec<String>, want: &[String]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (i, w) in want.iter().enumerate() {
        let Some(at) = now.iter().position(|n| n == w).filter(|at| *at != i) else { continue };
        let it = now.remove(at);
        now.insert(i, it);
        out.push((at + 1, i + 1));
    }
    out
}

/// The panes of the tabs, first tab first. Each has one.
fn order(state: &Value) -> Vec<String> {
    state["tabs"].as_array().into_iter().flatten().filter_map(|t| t["panes"][0]["name"].as_str()).map(String::from).collect()
}

impl Scene {
    fn commands(&self) -> bool {
        self.way != Way::OneCaller
    }

    fn open(&self, names: &[String]) -> Result<(), String> {
        let dir = |n: &str| format!("{}/work/{n}", self.d.dir);
        if self.commands() {
            let new: Vec<_> = names.iter().map(|n| words(&format!("new -n {n} -c {} claude --session-id id-{n}", dir(n)))).collect();
            self.ph(&new, true).map(drop)
        } else {
            let new: Vec<_> = names.iter().map(|n| json!({"op": "newtab", "from": "home", "name": n, "cwd": dir(n), "argv": ["claude", "--session-id", format!("id-{n}")]})).collect();
            self.all(&new).map(drop)
        }
    }

    fn ready(&self, names: &[String], state: &str) -> Result<(), String> {
        if self.commands() {
            self.ph(&[words(&format!("wait {} --all --state {state} --timeout 60", names.join(" ")))], false).map(drop)
        } else {
            ask(&self.sock, &json!({"op": "wait", "from": "home", "panes": names, "all": true, "state": state, "timeout_ms": 60000})).map(drop)
        }
    }

    /// Every tab gets a name, and its place in the order of `want`.
    fn arrange(&self, want: &[String]) -> Result<(), String> {
        let mut now: Vec<String> = if self.commands() {
            let ls: Value = serde_json::from_str(&self.ph(&[words("ls --json")], false)?[0]).map_err(|e| e.to_string())?;
            ls.as_array().into_iter().flatten().filter_map(|p| p["pane"].as_str()).map(String::from).collect()
        } else {
            order(&serde_json::from_str(&ask(&self.sock, &json!({"op": "state"}))?).map_err(|e| e.to_string())?)
        };
        let names: Vec<(usize, String)> = now.iter().enumerate().skip(1).map(|(i, n)| (i + 1, format!("tab-{n}"))).collect();
        let want: Vec<String> = [&["home".to_string()], want].concat();
        let moves = moves(&mut now, &want);
        if self.commands() {
            self.ph(&names.iter().map(|(i, n)| words(&format!("rename-tab {i} {n}"))).collect::<Vec<_>>(), true)?;
            self.ph(&moves.iter().map(|(a, b)| words(&format!("move-tab {a} {b}"))).collect::<Vec<_>>(), false)?;
        } else {
            self.all(&names.iter().map(|(i, n)| json!({"op": "rename-tab", "tab": i, "name": n})).collect::<Vec<_>>())?;
            self.all(&moves.iter().map(|(a, b)| json!({"op": "move-tab", "tab": a, "to": b})).collect::<Vec<_>>())?;
        }
        Ok(())
    }

    /// The window is what was asked for.
    fn is(&self, want: &[String]) -> Result<(), String> {
        let s = self.state()?;
        let tabs: Vec<_> = s["tabs"].as_array().into_iter().flatten().skip(1).filter_map(|t| t["name"].as_str()).map(String::from).collect();
        let named: Vec<_> = want.iter().map(|n| format!("tab-{n}")).collect();
        if order(&s)[1..] == *want && tabs == named { Ok(()) } else { Err(format!("wanted {named:?}, there is {tabs:?}")) }
    }

    fn send(&self, names: &[String], line: &str) -> Result<(), String> {
        if self.commands() {
            let send = |n: &String| ["send", n, line, "--enter"].map(String::from).to_vec();
            self.ph(&names.iter().map(send).collect::<Vec<_>>(), true).map(drop)
        } else {
            self.all(&names.iter().map(|n| json!({"op": "send", "from": "home", "pane": n, "data": b64_encode(format!("{line}\r").as_bytes())})).collect::<Vec<_>>()).map(drop)
        }
    }

    fn read(&self, names: &[String]) -> Result<Vec<String>, String> {
        if self.commands() {
            self.ph(&names.iter().map(|n| words(&format!("read {n}"))).collect::<Vec<_>>(), true)
        } else {
            self.all(&names.iter().map(|n| json!({"op": "read", "pane": n})).collect::<Vec<_>>())
        }
    }

    /// Wait, uncounted and untimed, until all of the screens have it.
    fn shows(&self, names: &[String], what: &str) -> Result<(), String> {
        for n in names {
            ask(&self.d.sock, &json!({"op": "wait", "panes": [n], "text": what, "timeout_ms": 20000}))?;
        }
        Ok(())
    }
}

/// Jobs a to e, one after the other on the same panes.
fn jobs(cmd: &str, way: Way, n: usize, count: bool, out: &mut All) -> Result<(), String> {
    let s = Scene::new(cmd, way, count)?;
    let names: Vec<String> = (1..=n).map(|i| format!("w{i}")).collect();
    for n in &names {
        mkdir_all(&format!("{}/work/{n}", s.d.dir), 0o700);
    }
    s.time(out, "open", || {
        s.open(&names)?;
        s.ready(&names, "idle")
    })?;
    // The order is turned round: the most moves there can be.
    let want: Vec<String> = names.iter().rev().cloned().collect();
    if way == Way::AtOnce {
        // Panes that were opened together stand in any order; the same work as for the others.
        let mut now = order(&s.state()?);
        for (a, b) in moves(&mut now, &[&["home".to_string()], &names[..]].concat()) {
            ask(&s.d.sock, &json!({"op": "move-tab", "tab": a, "to": b}))?;
        }
    }
    s.time(out, "arrange", || s.arrange(&want))?;
    s.is(&want)?;
    s.time(out, "send", || s.send(&names, "hello there"))?;
    s.shows(&names, "said: hello there")?;
    let mut screens = Vec::new();
    s.time(out, "read", || s.read(&names).map(|r| screens = r))?;
    if let Some(bad) = screens.iter().find(|r| !r.contains("said: hello there")) {
        return Err(format!("read: {bad:?}"));
    }
    s.time(out, "tell", || match way {
        Way::Commands => s.ph(&[[&["tell".to_string()], &names[..], &["go on".to_string()]].concat()], false).map(drop),
        Way::AtOnce => s.ph(&names.iter().map(|n| ["tell", n, "go on"].map(String::from).to_vec()).collect::<Vec<_>>(), true).map(drop),
        // As one program can: each on a connection of its own, all of them open.
        Way::OneCaller => std::thread::scope(|t| {
            let all: Vec<_> = names.iter().map(|n| (&s, n)).map(|(s, n)| t.spawn(move || ask(&s.sock, &json!({"op": "tell", "from": "home", "pane": n, "text": "go on"})))).collect();
            all.into_iter().try_for_each(|h| h.join().unwrap_or_else(|_| Err("a thread ended".into())).map(drop))
        }),
    })?;
    // All of them end their turn half a second after the wait began. What is measured is from the
    // last of them until the caller knows.
    let last = std::sync::Mutex::new(Instant::now());
    let mut told = Duration::ZERO;
    let mut only = All::new();
    s.time(&mut only, "wait", || {
        std::thread::scope(|t| {
            let ends = t.spawn(|| {
                sleep_ms(500);
                for n in &names {
                    ask(&s.d.sock, &json!({"op": "send", "from": "home", "pane": n, "data": b64_encode(b"finish\r")}))?;
                }
                *last.lock().unwrap() = Instant::now();
                Ok::<_, String>(())
            });
            s.ready(&names, "done")?;
            ends.join().unwrap_or_else(|_| Err("a thread ended".into()))?;
            told = last.lock().unwrap().elapsed();
            Ok(())
        })
    })?;
    let (of, one) = (out.entry("wait".into()).or_default(), only.remove("wait").unwrap_or_default());
    if count {
        (of.programs, of.requests) = (one.programs, one.requests);
    } else {
        of.ms.push(told.as_secs_f64() * 1000.0);
    }
    Ok(())
}

/// Job f: N stopped sessions come back, each in a tab of its own with a name, in their order.
fn recovery(cmd: &str, way: Way, n: usize, count: bool, as_it_was: bool, out: &mut All) -> Result<(), String> {
    let s = Scene::new(cmd, way, count)?;
    let names: Vec<String> = (1..=n).map(|i| format!("w{i}")).collect();
    let dir = |n: &str| format!("{}/work/{n}", s.d.dir);
    for n in &names {
        let mut c = std::process::Command::new(fake_path());
        c.args(["transcript", "claude", &format!("id-{n}"), &dir(n), "cli", "5m", "what was asked before"]).env("STORE", format!("{}/claude", s.d.dir)).current_dir(&s.d.dir);
        if !c.status().is_ok_and(|s| s.success()) {
            return Err("no transcript".into());
        }
    }
    if as_it_was {
        // As it was done on 26 December, without its sleeps: a shell, the command typed into it, then the
        // tabs. They had been opened in another order, so nearly all had to be moved.
        let mixed: Vec<String> = names.iter().rev().cloned().collect();
        return s.time(out, "recovery as it was done", || {
            for n in &mixed {
                s.ph(&[words(&format!("new -n {n} -c {}", dir(n)))], false)?;
                s.ph(&[["send", n, &format!("claude --resume id-{n}"), "--enter"].map(String::from).to_vec()], false)?;
            }
            s.ready(&names, "idle")?;
            s.arrange(&names)
        }).and_then(|()| s.is(&names));
    }
    s.time(out, "recovery", || {
        let argv = |n: &str| ["claude".to_string(), "--resume".into(), format!("id-{n}")];
        if s.commands() {
            let new: Vec<_> = names.iter().map(|n| [words(&format!("new -n {n} -c {}", dir(n))), argv(n).to_vec()].concat()).collect();
            s.ph(&new, true)?;
        } else {
            s.all(&names.iter().map(|n| json!({"op": "newtab", "from": "home", "name": n, "cwd": dir(n), "argv": argv(n)})).collect::<Vec<_>>())?;
        }
        s.arrange(&names)?;
        s.ready(&names, "idle")
    })?;
    s.is(&names)
}

/// What starting ph costs, and one round trip to a daemon with these panes.
fn start_of_ph(cmd: &str) -> Result<(Vec<f64>, Vec<f64>), String> {
    let s = Scene::new(cmd, Way::Commands, false)?;
    let (mut start, mut trip) = (Vec::new(), Vec::new());
    for _ in 0..40 {
        let t = Instant::now();
        s.ph(&[words("version")], false)?;
        start.push(ms(t));
        let t = Instant::now();
        ask(&s.sock, &json!({"op": "version"}))?;
        trip.push(ms(t));
    }
    Ok((start, trip))
}

fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    v
}

/// Run it for each number of panes, and print what each job took.
pub fn run_drive(cmd: &str, sizes: &[usize]) -> Result<(Value, usize, usize), String> {
    let mut all = Map::new();
    println!("load {:.1} for each processor; an agent takes {STARTS} ms to start, which is in open and recovery", crate::bench::load());
    for &n in sizes {
        let mut out: BTreeMap<&str, All> = BTreeMap::new();
        let (mut start, mut trip) = start_of_ph(cmd)?;
        for round in 0..=ROUNDS {
            for (way, called) in WAYS {
                let of = out.entry(called).or_default();
                let run = |of: &mut All| {
                    jobs(cmd, way, n, round == 0, of)?;
                    recovery(cmd, way, n, round == 0, false, of)?;
                    if way == Way::Commands { recovery(cmd, way, n, round == 0, true, of) } else { Ok(()) }
                };
                run(of).map_err(|e| format!("{called}, {n} panes: {e}"))?;
            }
        }
        let more = start_of_ph(cmd)?;
        start.extend(more.0);
        trip.extend(more.1);
        let (start, trip) = (sorted(start), sorted(trip));
        let mid = |v: &[f64]| v[v.len() / 2];
        println!("\n{n} panes. Starting ph: {:.1} ms (fastest {:.1}); one request: {:.2} ms", mid(&start), start[0], mid(&trip));
        println!("{:<26} {:<11} {:>9} {:>17} {:>9} {:>9}", "", "", "median", "fastest-slowest", "programs", "requests");
        for (way, jobs) in out {
            for (job, t) in jobs {
                let v = sorted(t.ms);
                println!("{job:<26} {way:<11} {:>6.0} ms {:>7.0} - {:>4.0} ms {:>9} {:>9}", mid(&v), v[0], v[v.len() - 1], t.programs, t.requests);
                all.insert(format!("{n} {job}, {way}"), json!({"ms": v, "start": mid(&start), "programs": t.programs, "requests": t.requests}));
            }
        }
    }
    let n = all.len();
    Ok((Value::Object(all), n, 0))
}
