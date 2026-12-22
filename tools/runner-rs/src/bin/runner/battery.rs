// The robustness battery. Every part starts its own daemon, drives it only
// through the socket and looks at it only from outside (ps, lsof), so it
// knows nothing of the daemon's insides. Each part prints numbers and
// findings, and passes or fails on the rule written next to it.
use crate::daemon::{Daemon, children, cpu_pct, fakes_running, fd_count, kill, new_sock, rss_mb, sleep_ms, sock_prefix, thread_count};
use crate::proto::{Conn, Req, call, frame_bytes, hang_up, is_timeout, op, read_frame};
use crate::wf::{flatten, last_lines, quote_max, same_layout, settle};
use crate::{chosen, fake_path, make_temp};
use ph_tools::{Rng, mkdir_all, quote, write_file};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

#[derive(Default, Serialize)]
struct Part {
    name: String,
    pass: bool,
    rule: String,
    numbers: Map<String, Value>,
    findings: Option<Vec<String>>, // null when there are none
    seconds: f64,
}

impl Part {
    fn find(&mut self, f: String) {
        self.findings.get_or_insert_default().push(f);
    }
    fn number(&mut self, name: &str, v: impl Serialize) {
        self.numbers.insert(name.into(), json!(v));
    }
}

#[derive(Default, Serialize)]
pub struct BatterySummary {
    pub passed: usize,
    pub failed: usize,
    parts: Vec<Part>,
}

pub struct Opts {
    pub soak_seconds: u64,
    pub scale: f64, // multiplies the iteration counts
    pub seed: u64,  // shifts every random source in the battery, so two runs can differ
}

impl Opts {
    fn times(&self, n: f64, least: usize) -> usize {
        least.max((n * self.scale) as usize)
    }
}

type Run = fn(&Daemon, &mut Part, &Opts);
const ALL_PARTS: &[(&str, Run)] = &[
    ("soak", soak),
    ("churn", churn),
];

/// Copy phfake to a folder of this run's own, so every pgrep by its path (the
/// restart part counts and kills by it) sees only programs this run started,
/// and two batteries on one machine cannot kill each other's panes.
fn run_fake() -> String {
    let dst = make_temp("fake-") + "/phfake";
    if std::fs::copy(fake_path(), &dst).is_ok() { dst } else { fake_path() }
}

pub fn run_battery(cmd: &str, only: &str, opts: &Opts) -> BatterySummary {
    let mut sum = BatterySummary::default();
    let fake = run_fake();
    for (name, part) in ALL_PARTS.iter().filter(|(name, _)| chosen(only, name)) {
        let dir = make_temp(&format!("battery-{name}-"));
        let mut p = Part { name: name.to_string(), ..Default::default() };
        let start = Instant::now();
        println!("battery {name} ...");
        let d = Arc::new(Daemon::new(cmd, new_sock(), &dir, &fake, Duration::from_secs(2)));
        match d.start(false) {
            Err(e) => p.find(format!("daemon did not start: {e}")),
            Ok(()) => {
                let (stop, stopped) = channel();
                let d2 = d.clone();
                let dog = std::thread::spawn(move || watchdog(&d2, stopped));
                part(&d, &mut p, opts);
                drop(stop);
                let kills = dog.join().unwrap_or(0);
                if kills > 0 {
                    p.find(format!("watchdog: the daemon passed 3 GB resident and was killed {kills} times"));
                }
                d.close();
            }
        }
        p.seconds = start.elapsed().as_secs_f64();
        if p.pass {
            sum.passed += 1;
        } else {
            sum.failed += 1;
        }
        println!("battery {name} pass={} {}", p.pass, Value::Object(p.numbers.clone()));
        for f in p.findings.iter().flatten() {
            println!("  finding: {f}");
        }
        sum.parts.push(p);
    }
    sum
}

/// Kill a daemon that passes 3 GB resident, to protect the machine. Returns
/// how often it had to.
fn watchdog(d: &Daemon, stopped: std::sync::mpsc::Receiver<()>) -> usize {
    let mut kills = 0;
    while stopped.recv_timeout(Duration::from_millis(100)) == Err(RecvTimeoutError::Timeout) {
        if d.alive() && rss_mb(d.pid()) > 3000.0 {
            let _ = d.proc().signal(libc::SIGKILL);
            kills += 1;
        }
    }
    kills
}

impl Daemon {
    /// Send a request; how long it took and whether a reply came in time.
    fn timed(&self, r: Req) -> (Duration, bool) {
        let t0 = Instant::now();
        let ok = self.call(&r).is_ok();
        (t0.elapsed(), ok)
    }

    fn ok(&self, r: Req) -> bool {
        self.timed(r).1
    }

    /// Open a tab or a split that runs phfake with these arguments.
    fn open(&self, r: Req, args: &[&str]) -> bool {
        let argv = std::iter::once(self.fake.as_str()).chain(args.iter().copied()).map(String::from).collect();
        self.ok(Req { argv, ..r })
    }

    fn crash_note(&self, p: &mut Part, what: &str) -> bool {
        if self.alive() {
            return false;
        }
        p.find(format!("daemon died during {what}: {}", one_line(&self.stderr(600))));
        true
    }
}

fn newtab(name: &str) -> Req<'_> {
    Req { name, ..op("newtab") }
}

fn split<'a>(pane: &'a str, name: &'a str, dir: &str) -> Req<'a> {
    Req { pane, name, data: dir.into(), ..op("split") }
}

fn ui_size(cols: usize, rows: usize) -> Req<'static> {
    Req { cols: cols as i64, rows: rows as i64, ..op("ui-size") }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Serialize)]
struct Sample {
    t: f64,
    #[serde(rename = "rss_mb")]
    rss: f64,
    fds: i64,
    threads: i64,
    cpu: f64,
    state_ms: f64,
}

fn take(d: &Daemon, t0: Instant) -> Sample {
    let (took, _) = d.timed(op("state"));
    let pid = d.pid();
    Sample {
        t: t0.elapsed().as_secs_f64(),
        rss: rss_mb(pid),
        fds: fd_count(pid),
        threads: thread_count(pid),
        cpu: cpu_pct(pid),
        state_ms: took.as_micros() as f64 / 1000.0,
    }
}

/// Soak: 22 panes over 8 tabs, agents cycling states with bursts.
/// Rule: alive; no state request over 1 s; from the first quarter to the end,
/// resident memory grows less than max(20 MB, 20 %), fds by at most 2,
/// threads by at most 4.
fn soak(d: &Daemon, p: &mut Part, o: &Opts) {
    p.rule = "alive; state < 1 s; from 25% to end: RSS growth < max(20 MB, 20%), fds +2, threads +4".into();
    d.ok(ui_size(200, 60));
    d.ok(op("attach"));
    let mut n = 0;
    for per in [3, 3, 3, 3, 3, 3, 2, 2] {
        for i in 0..per {
            n += 1;
            let (name, before, seed) = (format!("s{n}"), format!("s{}", n - 1), n.to_string());
            let r = if i == 0 { newtab(&name) } else { split(&before, &name, if i == 2 { "v" } else { "h" }) };
            d.open(r, &["soak", &seed]);
        }
    }
    // one client reading everything, as the owner's attached terminal would
    let client = d.call(&op("subscribe")).ok().filter(|(rep, _)| rep.ok).and_then(|(_, mut br)| {
        let c = br.get_ref().s.try_clone().ok();
        std::thread::spawn(move || while read_frame(&mut br).is_ok() {});
        c
    });
    let t0 = Instant::now();
    let mut ss: Vec<Sample> = Vec::new();
    while t0.elapsed() < Duration::from_secs(o.soak_seconds) {
        sleep_ms(5000);
        if d.crash_note(p, "soak") {
            break;
        }
        ss.push(take(d, t0));
        d.ok(Req { b: 1, ..op("tab") });
    }
    if let Some(c) = client {
        hang_up(&c);
    }
    let worst = ss.iter().map(|s| s.state_ms).fold(0.0, f64::max);
    p.number("samples", &ss);
    p.number("panes", n);
    p.number("worst_state_ms", worst);
    if ss.len() < 4 || !d.alive() {
        return;
    }
    let (a, z) = (&ss[ss.len() / 4], &ss[ss.len() - 1]);
    p.number("rss_mb_quarter_end", [a.rss, z.rss]);
    // Memory is judged on the mean of the second quarter against the mean of
    // the last quarter, not on two single samples: with full scrollbacks the
    // C library frees whole pages, so resident memory saw-tooths by 30 to 40 MB
    // and one sample at the end decides nothing.
    let mean = |xs: &[Sample], f: fn(&Sample) -> f64| xs.iter().map(f).sum::<f64>() / xs.len() as f64;
    let q = ss.len() / 4;
    let (ma, mz) = (mean(&ss[q..2 * q], |s| s.rss), mean(&ss[ss.len() - q..], |s| s.rss));
    p.number("rss_mb_mean_q2_q4", [ma, mz]);
    p.number("fds_quarter_end", [a.fds, z.fds]);
    p.number("threads_quarter_end", [a.threads, z.threads]);
    p.number("mean_cpu_pct", mean(&ss, |s| s.cpu));
    p.pass = worst < 1000.0 && mz - ma < f64::max(20.0, ma * 0.2) && z.fds - a.fds <= 2 && z.threads - a.threads <= 4;
}

/// Churn: panes and clients opened and closed thousands of times.
/// Rule: alive; after each phase fds return within 2 of the start, no zombie
/// children, no extra children, resident memory grows less than 30 MB overall.
fn churn(d: &Daemon, p: &mut Part, o: &Opts) {
    p.rule = "alive; after each phase fds within +2, 0 zombies, no leftover children; RSS growth < 30 MB".into();
    d.ok(ui_size(160, 50));
    d.open(newtab("base"), &["sh"]);
    sleep_ms(300);
    let pid = d.pid();
    let (fd0, rss0, kids0) = (fd_count(pid), rss_mb(pid), children(pid).0.len());
    let check = |p: &mut Part, phase: &str| {
        sleep_ms(1500);
        if d.crash_note(p, phase) {
            return false;
        }
        let fd = fd_count(pid);
        let (kids, z) = children(pid);
        let kids = kids.len();
        p.number(&format!("{phase}_fds"), [fd0, fd]);
        p.number(&format!("{phase}_children"), [kids0, kids]);
        p.number(&format!("{phase}_zombies"), z);
        let mut good = true;
        if fd - fd0 > 2 {
            p.find(format!("{phase}: file descriptors grew from {fd0} to {fd}"));
            good = false;
        }
        if z > 0 || kids > kids0 {
            p.find(format!("{phase}: {kids} children left ({z} zombies), {kids0} at start"));
            good = false;
        }
        good
    };
    let n = o.times(1000.0, 10);
    let mut bad = 0;
    for _ in 0..n {
        if !d.open(newtab("c"), &["sh"]) {
            bad += 1;
        }
        d.ok(Req { pane: "c", ..op("kill") });
    }
    p.number("create_close_cycles", n);
    let g1 = check(p, "create_close");
    for _ in 0..n {
        d.ok(op("attach"));
        d.ok(op("subscribe")); // and hang up
        d.ok(op("detach"));
    }
    p.number("attach_detach_cycles", n);
    let g2 = check(p, "attach_detach");
    let storms = o.times(200.0, 4);
    let mut r = Rng(7 + o.seed);
    for _ in 0..storms {
        d.open(split("base", "x1", "h"), &["sh"]);
        d.open(split("x1", "x2", "v"), &["sh"]);
        d.open(split("x2", "x3", "h"), &["sh"]);
        for _ in 0..10 {
            d.ok(ui_size(40 + r.intn(200), 10 + r.intn(60)));
        }
        for pane in ["x1", "x2", "x3"] {
            d.ok(Req { pane, ..op("kill") });
        }
    }
    p.number("split_resize_storms", storms);
    let g3 = check(p, "storms");
    let rss = rss_mb(pid);
    p.number("rss_mb_start_end", [rss0, rss]);
    p.number("requests_without_reply", bad);
    if rss - rss0 > 30.0 {
        p.find(format!("resident memory grew from {rss0:.0} MB to {rss:.0} MB"));
    }
    p.pass = g1 && g2 && g3 && d.alive() && rss - rss0 <= 30.0 && bad == 0;
}

