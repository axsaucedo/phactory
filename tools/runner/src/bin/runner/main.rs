//! runner: runs ph's workflows, battery and speed bench. It talks to the daemon only through
//! its socket and looks at it from outside (ps, lsof). It shares no code with
//! ph; src/lib.rs says why.
//!
//!   runner run --daemon-cmd 'CMD' --workflows DIR [--workflows DIR2] [--only NAME] [--repeat N] [--json FILE]
//!   runner battery --daemon-cmd 'CMD' [--only soak,churn,...] [--soak-seconds 600] [--seed N] [--for-seconds N] [--json FILE]
//!   runner bench --daemon-cmd 'CMD' --baseline FILE [--json FILE]          compare with the baseline
//!   runner bench-update --daemon-cmd 'CMD' --baseline FILE [--json FILE]   write it
//!
//! CMD starts a daemon in the foreground. It may use {sock} {state} {log} {dir}
//! and {restore} ("restore" when the runner restarts it after a crash, else empty).
//! See docs/protocol.md for what the daemon must speak.
mod battery;
mod bench;
mod daemon;
mod proto;
mod term;
mod tmuxref;
mod wf;

use daemon::{Daemon, end_run, env_or, new_sock, run_dir};
use serde::Serialize;
use std::os::unix::fs::DirBuilderExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use wf::{Outcome, Workflow, load_workflows, ms_since};

/// phfake next to this runner binary.
fn fake_path() -> String {
    let me = std::env::current_exe().unwrap_or_default();
    me.with_file_name("phfake").to_string_lossy().into_owned()
}

/// A new folder under PH_RUNNER_TMP (or tmp/runner).
fn make_temp(prefix: &str) -> String {
    let root = std::path::absolute(env_or("PH_RUNNER_TMP", "tmp/runner")).unwrap_or_default();
    let root = root.to_string_lossy();
    ph_tools::mkdir_all(&root, 0o700);
    loop {
        let t = std::time::UNIX_EPOCH.elapsed().unwrap_or_default().as_nanos() as u32;
        let dir = format!("{root}/{prefix}{t}");
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            _ => return dir, // a folder we cannot make fails at the daemon's start
        }
    }
}

/// Stop what the run started, remove its folder, and exit.
fn finish(code: i32) -> ! {
    end_run();
    std::process::exit(code);
}

static SIGNALLED: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_signal(sig: i32) {
    let b = sig as u8;
    // SAFETY: write(2) is async-signal-safe, and the byte lives on this stack.
    unsafe { libc::write(SIGNALLED.load(Ordering::SeqCst), (&raw const b).cast(), 1) };
}

/// On Ctrl-C, SIGTERM or a closed terminal, end the run as at its end. The
/// handler only writes to a pipe, and a thread does the work. A handler is
/// reset by exec, so the children still get these signals as usual (a mask
/// would be inherited and keep the daemons from stopping).
fn finish_on_signals() {
    let mut fds = [0; 2];
    // SAFETY: pipe(2) fills two fds; fcntl and signal take plain values.
    unsafe {
        if libc::pipe(fds.as_mut_ptr()) != 0 {
            return;
        }
        for fd in fds {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
        }
        SIGNALLED.store(fds[1], Ordering::SeqCst);
        for sig in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            libc::signal(sig, on_signal as *const () as libc::sighandler_t);
        }
    }
    std::thread::spawn(move || {
        let mut b = [0u8];
        // SAFETY: reads one byte into b.
        while unsafe { libc::read(fds[0], b.as_mut_ptr().cast(), 1) } != 1 {}
        eprintln!("runner: signal {}, stopping the run", b[0]);
        finish(128 + b[0] as i32);
    });
}

fn usage(msg: &str) -> ! {
    eprintln!("{msg}\nusage: runner run|battery|bench --daemon-cmd CMD ...");
    std::process::exit(2);
}

/// The runner is often started in a pane of the owner's own ph, whose PH_SOCK,
/// PH_DIR and PH_PANE lead to his session. Nothing a test starts may inherit
/// them, so only what is meant for the runner itself stays.
fn leave_his_ph() {
    const OURS: [&str; 5] = ["PH_BIN", "PH_RUNNER_TMP", "PH_NOTIFY_HELPER", "PH_VIEW_BIN", "PH_VERBOSE"];
    for (k, _) in std::env::vars_os().filter(|(k, _)| k.to_str().is_some_and(|k| k.starts_with("PH_") && !OURS.contains(&k))) {
        // SAFETY: the first thing main does, so there is no other thread.
        unsafe { std::env::remove_var(k) };
    }
}

fn number<T: std::str::FromStr>(flag: &str, value: &str) -> T {
    value.parse().unwrap_or_else(|_| usage(&format!("{flag}: not a number: {value}")))
}

fn main() {
    leave_his_ph();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else { usage("no command") };
    let (mut cmd, mut dirs, mut only, mut repeat, mut json) = (String::new(), Vec::new(), String::new(), 1, String::new());
    let mut baseline = String::new();
    let mut opts = battery::Opts { soak_seconds: 600, scale: 1.0, seed: 0, for_seconds: 0 };
    if let ("client-read", Some(sock)) = (command.as_str(), args.get(1)) {
        return battery::client_read(sock); // battery helper: a stream client to kill -9
    }
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        // --name value or --name=value, with one dash or two
        let name = a.trim_start_matches('-');
        let (name, value) = match name.split_once('=') {
            Some((n, v)) => (n, v.to_string()),
            None => (name, it.next().unwrap_or_else(|| usage(&format!("{a} needs a value"))).clone()),
        };
        match name {
            "daemon-cmd" => cmd = value,
            "workflows" => dirs.push(value), // repeatable
            "only" => only = value,
            "repeat" => repeat = number(a, &value),
            "json" => json = value,
            "baseline" => baseline = value,
            "soak-seconds" => opts.soak_seconds = number(a, &value),
            "scale" => opts.scale = number(a, &value), // 0.1 for a quick check
            "seed" => opts.seed = number(a, &value),
            "for-seconds" => opts.for_seconds = number(a, &value), // repeat the parts, a new seed a round
            _ => usage(&format!("unknown flag {a}")),
        }
    }
    if cmd.is_empty() {
        usage("--daemon-cmd is required");
    }
    finish_on_signals();
    run_dir();
    let start = Instant::now();
    let (summary, passed, failed) = match command.as_str() {
        "run" => {
            let s = run_workflows(&cmd, &dirs, &only, repeat);
            (serde_json::to_string_pretty(&s), s.passed, s.failed)
        }
        "battery" => {
            let s = battery::run_battery(&cmd, &only, &opts);
            (serde_json::to_string_pretty(&s), s.passed, s.failed)
        }
        "bench" | "bench-update" => match bench::run_bench(&cmd, &baseline, command == "bench-update") {
            Ok((all, passed, failed)) => (serde_json::to_string_pretty(&all), passed, failed),
            Err(e) => {
                eprintln!("bench: {e}");
                finish(1);
            }
        },
        _ => usage(&format!("unknown command {command}")),
    };
    // With --json the full summary goes to the file and the screen keeps
    // one line per workflow or part plus the total; without it, as before.
    let summary = summary.unwrap_or_default();
    if json.is_empty() {
        println!("{summary}");
    } else if let Err(e) = std::fs::write(&json, summary) {
        eprintln!("{json}: {e}");
    }
    println!("{passed} passed, {failed} failed in {:.1} s", start.elapsed().as_secs_f64());
    finish(if failed > 0 { 1 } else { 0 });
}

/// Whether `name` is in the comma separated list `only`, or the list is empty.
fn chosen(only: &str, name: &str) -> bool {
    only.is_empty() || only.split(',').any(|o| o == name)
}

#[derive(Default, Serialize)]
struct RunSummary {
    passed: usize,
    failed: usize,
    total_ms: f64,
    results: Vec<Outcome>,
}

fn run_workflows(cmd: &str, dirs: &[String], only: &str, repeat: usize) -> RunSummary {
    let mut wfs = Vec::new();
    for dir in dirs {
        wfs.extend(load_workflows(dir).unwrap_or_else(|e| usage(&e)).into_iter().map(Arc::new));
    }
    let mut sum = RunSummary::default();
    let start = Instant::now();
    for _ in 0..repeat.max(1) {
        for wf in wfs.iter().filter(|wf| chosen(only, &wf.name)) {
            let res = run_one(cmd, wf);
            if res.ok {
                sum.passed += 1;
                println!("PASS {:<34} steps={:<3} ms={:.0}", wf.name, res.steps, res.ms);
            } else {
                sum.failed += 1;
                println!("FAIL {:<34} line {}: {} -- {}", wf.name, res.line.unwrap_or(0), res.step, first_line(&res.msg));
                if let Some(f) = res.failure.as_ref().filter(|_| !env_or("PH_VERBOSE", "").is_empty()) {
                    println!("{f}");
                }
            }
            sum.results.push(res);
        }
    }
    sum.total_ms = ms_since(start);
    sum
}

fn first_line(s: &str) -> String {
    if s.chars().count() > 240 { s.chars().take(240).collect::<String>() + "..." } else { s.into() }
}

fn run_one(cmd: &str, wf: &Arc<Workflow>) -> Outcome {
    let dir = make_temp(&format!("{}-", wf.name));
    let d = Arc::new(Daemon::new(cmd, new_sock(), &dir, &fake_path(), Duration::from_secs(5)));
    if let Err(e) = d.start(false) {
        return Outcome { name: wf.name.clone(), msg: format!("daemon did not start: {e}"), ..Default::default() };
    }
    let (done, result) = channel();
    let (wf2, d2) = (wf.clone(), d.clone());
    std::thread::spawn(move || {
        let _ = done.send(wf::run(&wf2, &d2));
    });
    let res = result.recv_timeout(Duration::from_secs(120)).unwrap_or_else(|_| Outcome {
        name: wf.name.clone(),
        msg: "workflow hung: no result in 120 s".into(),
        ms: 30000.0,
        ..Default::default()
    });
    d.close();
    if res.ok {
        let _ = std::fs::remove_dir_all(&dir);
    }
    res
}
