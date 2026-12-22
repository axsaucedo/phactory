// The speed bench: the things the owner feels, measured for ph and for tmux
// side by side on the same machine in the same run, and compared with the
// stored baseline.
//
// Each measure is judged by its ratio to tmux, because both slow down
// together on a busy machine. Samples alternate between the two for the same
// reason. Latencies are what a terminal sees: from writing a key to the pty
// until the bytes that show its effect come out of it.
//
// tmux runs on a private server with no config, given what ph has by
// default: the mouse on and a history of 50,000 lines.
use crate::daemon::{Daemon, Proc, new_sock, rss_mb, sleep_ms};
use crate::proto::{Req, op};
use crate::term::{answer, find, ready, spawn_in_pty, write_all};
use crate::tmuxref::{tmux, tmux_command};
use crate::{fake_path, make_temp};
use ph_tools::write_file;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

const COLS: i64 = 160;
const ROWS: i64 = 50;
const FLOOD_LINES: usize = 200_000;
const FLOODS: usize = 6;

enum Limit {
    /// So many times the baseline's ratio to tmux.
    Ratio(f64),
    /// A fixed number for ph alone, where tmux may well be 0.
    Fixed(f64),
}
use Limit::*;

/// The measures: name, unit, and the most a result may be.
const MEASURES: &[(&str, &str, Limit)] = &[
    ("attach", "ms", Ratio(1.5)),
    ("open a pane", "ms", Ratio(1.5)),
    ("echo, 1 pane", "ms", Ratio(1.5)),
    ("echo, 22 panes", "ms", Ratio(1.5)),
    ("switch tab", "ms", Ratio(1.5)),
    ("switch focus", "ms", Ratio(1.5)),
    ("wheel through history", "ms", Ratio(1.5)),
    ("print 200,000 lines, attached", "ms", Ratio(1.5)),
    ("print 200,000 lines, no client", "ms", Ratio(1.5)),
    ("memory, 1 pane", "MB", Ratio(1.3)),
    ("memory, 22 panes", "MB", Ratio(1.3)),
    ("idle CPU, 1 pane", "%", Fixed(3.0)),
    ("idle CPU, 22 panes", "%", Fixed(3.0)),
];

/// ph or tmux, driven the same way.
struct Mux<'a> {
    ph: Option<&'a Daemon>, // None is tmux
    client: Option<Client>,
    prefix: &'static str,
}

impl Mux<'_> {
    fn command(&self, args: &[&str]) -> Command {
        match self.ph {
            Some(d) => d.ph_command("", &args.iter().map(|a| a.to_string()).collect::<Vec<_>>()),
            None => tmux_command(args),
        }
    }

    fn attach(&mut self) -> Result<(), String> {
        let mut cmd = self.command(if self.ph.is_some() { &[] } else { &["attach"] });
        cmd.env("TERM", "xterm-256color").env("LANG", "en_US.UTF-8");
        let (pty, proc) = spawn_in_pty(cmd, COLS, ROWS)?;
        self.client = Some(Client { pty, proc, got: Vec::new() });
        Ok(())
    }

    fn client(&mut self) -> &mut Client {
        self.client.as_mut().expect("a client is attached")
    }

    /// Run the command an agent would use to open a tab.
    fn open(&self, argv: &[&str]) -> Result<(), String> {
        let new: &[&str] = if self.ph.is_some() { &["new"] } else { &["new-window"] };
        let o = self.command(&[new, argv].concat()).output().map_err(|e| e.to_string())?;
        if o.status.success() { Ok(()) } else { Err(format!("cannot open a pane: {}", String::from_utf8_lossy(&o.stderr))) }
    }

    /// Split the pane in front.
    fn split(&self, dir: &str, argv: &[&str]) -> Result<(), String> {
        match self.ph {
            Some(d) => {
                let argv = argv.iter().map(|a| a.to_string()).collect();
                let rep = d.request(&Req { data: dir.into(), argv, ..op("split") });
                if rep.ok { Ok(()) } else { Err(rep.err) }
            }
            None => tmux(&[&["split-window", if dir == "v" { "-v" } else { "-h" }], argv].concat()).map(drop),
        }
    }

    /// Type into the pane in front with no client attached.
    fn send(&self, line: &str) -> Result<(), String> {
        match self.ph {
            Some(d) => {
                let rep = d.request(&Req { data: format!("{line}\r").into(), ..op("send") });
                if rep.ok { Ok(()) } else { Err(rep.err) }
            }
            None => tmux(&["send-keys", line, "Enter"]).map(drop),
        }
    }

    fn pid(&self) -> Result<i32, String> {
        match self.ph {
            Some(d) => Ok(d.pid()),
            None => tmux(&["display-message", "-p", "#{pid}"])?.trim().parse().map_err(|_| "tmux gives no pid".into()),
        }
    }
}

/// An attached client in a pty that this thread reads itself, so nothing
/// stands between the bytes arriving and the clock.
struct Client {
    pty: File,
    proc: Arc<Proc>,
    got: Vec<u8>, // since the last settle
}

impl Drop for Client {
    fn drop(&mut self) {
        self.proc.end();
    }
}

impl Client {
    /// Read once, waiting up to `ms`. Whether anything came.
    fn read(&mut self, ms: i32) -> bool {
        let mut buf = [0u8; 64 << 10];
        ready(&self.pty, libc::POLLIN, ms);
        let Ok(n) = self.pty.read(&mut buf) else { return false };
        answer(&self.pty, &buf[..n]);
        self.got.extend_from_slice(&buf[..n]);
        n > 0
    }

    /// Let the screen come to rest and forget what was drawn.
    fn settle(&mut self) {
        let mut last = Instant::now();
        while last.elapsed() < Duration::from_millis(15) {
            if self.read(5) {
                last = Instant::now();
            }
        }
        self.got.clear();
    }

    /// Wait until the client has drawn `what`, or anything if it is empty.
    fn wait(&mut self, what: &str) -> Result<(), String> {
        let start = Instant::now();
        let mut from = 0;
        while start.elapsed() < Duration::from_secs(10) {
            if !self.got.is_empty() && (what.is_empty() || find(&self.got[from..], what).is_some()) {
                return Ok(());
            }
            from = self.got.len().saturating_sub(what.len());
            self.read(20);
        }
        Err(format!("waited 10 s for {what:?} on the screen"))
    }

    fn write(&self, keys: &str) -> Result<(), String> {
        write_all(&self.pty, keys.as_bytes())
    }

    /// Milliseconds from sending keys until `what` is drawn.
    fn time(&mut self, keys: &str, what: &str) -> Result<f64, String> {
        self.settle();
        let t = Instant::now();
        self.write(keys)?;
        self.wait(what)?;
        Ok(ms(t))
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// Take `n` samples from each, turn by turn.
fn samples(n: usize, m: &mut [Mux; 2], mut f: impl FnMut(usize, &mut Mux) -> Result<f64, String>) -> Result<[Vec<f64>; 2], String> {
    let mut out = [Vec::new(), Vec::new()];
    for i in 0..n {
        for (mux, out) in m.iter_mut().zip(&mut out) {
            out.push(f(i, mux).map_err(|e| format!("{}: {e}", if mux.ph.is_some() { "ph" } else { "tmux" }))?);
        }
    }
    for v in &mut out {
        v.sort_by(f64::total_cmp);
    }
    Ok(out)
}

fn at(v: &[f64], part: f64) -> f64 {
    v[((v.len() - 1) as f64 * part).round() as usize]
}

/// What was measured for ph and tmux: the number that is judged, and for
/// times also the median and the 95th percentile.
#[derive(Default)]
struct Measured {
    judged: [f64; 2],
    usual: Option<([f64; 2], [f64; 2])>,
}

type Results = BTreeMap<&'static str, Measured>;

/// The fast tenth is judged: on a busy machine it is what stays put, because
/// some samples always get the processor at once. Something that makes only
/// some keys slow shows in the median and the 95th percentile, not here.
fn times(v: &[Vec<f64>; 2]) -> Measured {
    let both = |part| [at(&v[0], part), at(&v[1], part)];
    Measured { judged: both(0.1), usual: Some((both(0.5), both(0.95))) }
}

/// CPU seconds a process has used, to a hundredth.
fn cpu_seconds(pid: i32) -> f64 {
    let o = Command::new("ps").args(["-o", "cputime=", "-p", &pid.to_string()]).output();
    let text = o.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into_owned());
    text.trim().split(':').fold(0.0, |t, part| t * 60.0 + part.parse::<f64>().unwrap_or(0.0))
}

/// Daemon memory, and its CPU over 2 seconds with a client attached and nothing happening.
fn at_rest(out: &mut Results, m: &mut [Mux; 2], memory: &'static str, cpu: &'static str) -> Result<(), String> {
    let pids = [m[0].pid()?, m[1].pid()?];
    for mux in m.iter_mut() {
        mux.client().settle();
    }
    out.insert(memory, Measured { judged: pids.map(rss_mb), usual: None });
    let before = pids.map(cpu_seconds);
    let start = Instant::now();
    sleep_ms(2000);
    let after = pids.map(cpu_seconds);
    let percent = |i: usize| (after[i] - before[i]) / start.elapsed().as_secs_f64() * 100.0;
    out.insert(cpu, Measured { judged: [percent(0), percent(1)], usual: None });
    Ok(())
}

/// Type one character into `cat` and wait for its echo, then rub it out.
fn echo(m: &mut [Mux; 2]) -> Result<Measured, String> {
    let v = samples(60, m, |_, mux| {
        let t = mux.client().time("%", "%")?;
        mux.client().write("\x7f")?;
        Ok(t)
    })?;
    Ok(times(&v))
}

fn measure(d: &Daemon, dir: &str) -> Result<Results, String> {
    // A pane that shows a mark of 8 equal letters, so any redraw of it has
    // the whole mark, and then waits for typing.
    let pane = format!("{dir}/pane.sh");
    write_file(&pane, b"#!/bin/sh\nprintf '%s\\n' \"$1$1$1$1$1$1$1$1\"\nexec cat\n", 0o755).map_err(|e| e.to_string())?;
    // Prints the flood for each line typed. The mark is not in what is typed
    // and differs each time, since the last one may be drawn again. The file says it is done when nobody is attached to see it.
    let flood = format!("{dir}/flood.sh");
    write_file(&flood, b"#!/bin/sh\nwhile read -r f; do cat \"$1/lines\"; echo \"done-$f\"; : > \"$1/$f\"; done\n", 0o755).map_err(|e| e.to_string())?;
    let lines: String = (0..FLOOD_LINES).map(|i| format!("line {i:06} {}\n", "x".repeat(48))).collect();
    write_file(&format!("{dir}/lines"), lines.as_bytes(), 0o600).map_err(|e| e.to_string())?;

    let mut out = Results::new();
    let first = d.request(&Req { argv: vec![pane.clone(), "A".into()], ..op("newtab") });
    if !first.ok {
        return Err(first.err);
    }
    let (cols, rows) = (COLS.to_string(), ROWS.to_string());
    let new = ["new-session", "-d", "-x", &cols, "-y", &rows, &pane, "A"];
    let options = [";", "set", "-g", "mouse", "on", ";", "set", "-g", "history-limit", "50000"];
    tmux(&[&new[..], &options].concat())?;
    let mut m = [Mux { ph: Some(d), client: None, prefix: "\x01" }, Mux { ph: None, client: None, prefix: "\x02" }];

    let v = samples(15, &mut m, |_, mux| {
        mux.client = None;
        sleep_ms(20);
        let t = Instant::now();
        mux.attach()?;
        mux.client().wait("AAAAAAAA")?;
        Ok(ms(t))
    })?;
    out.insert("attach", times(&v));
    at_rest(&mut out, &mut m, "memory, 1 pane", "idle CPU, 1 pane")?;
    out.insert("echo, 1 pane", echo(&mut m)?);

    let v = samples(12, &mut m, |_, mux| {
        mux.client().settle();
        let t = Instant::now();
        mux.open(&[&pane, "Z"])?;
        mux.client().wait("ZZZZZZZZ")?;
        let t = ms(t);
        mux.client().time("\x04", "AAAAAAAA")?; // end it: the first tab is back
        Ok(t)
    })?;
    out.insert("open a pane", times(&v));

    // 22 panes: the first tab's one and 7 tabs of 3.
    for mux in &mut m {
        for mark in ["B", "C", "D", "E", "F", "G", "H"] {
            mux.open(&[&pane, mark])?;
            mux.split("h", &[&pane, "."])?;
            mux.split("v", &[&pane, "."])?;
        }
        mux.client().settle();
    }
    at_rest(&mut out, &mut m, "memory, 22 panes", "idle CPU, 22 panes")?;
    out.insert("echo, 22 panes", echo(&mut m)?);
    let v = samples(40, &mut m, |i, mux| {
        let mark = ["A", "B", "C", "D", "E", "F", "G", "H"][i % 8].repeat(8);
        let next = format!("{}n", mux.prefix);
        mux.client().time(&next, &mark)
    })?;
    out.insert("switch tab", times(&v));
    let v = samples(40, &mut m, |_, mux| {
        let next = if mux.ph.is_some() { "\x0c" } else { "\x02o" };
        mux.client().time(next, "")
    })?;
    out.insert("switch focus", times(&v));

    // Last, since tmux keeps the memory of a history that has gone.
    for mux in &mut m {
        mux.open(&[&flood, dir])?;
    }
    let v = samples(FLOODS, &mut m, |i, mux| mux.client().time(&format!("seen{i}\r"), &format!("done-seen{i}")))?;
    out.insert("print 200,000 lines, attached", times(&v));
    let v = samples(30, &mut m, |_, mux| mux.client().time("\x1b[<64;20;20M", ""))?;
    out.insert("wheel through history", times(&v));
    for mux in &mut m {
        mux.client().time(&"\x1b[<65;20;20M".repeat(40), &format!("done-seen{}", FLOODS - 1))?; // back to the bottom
        mux.client().settle();
    }
    let v = samples(FLOODS, &mut m, |i, mux| {
        mux.client = None;
        let done = format!("{dir}/unseen{i}{}", mux.ph.is_some());
        let name = done.rsplit('/').next().unwrap_or("");
        let t = Instant::now();
        mux.send(name)?;
        while !std::path::Path::new(&done).exists() {
            if t.elapsed() > Duration::from_secs(10) {
                return Err("a flood with no client took over 10 s".into());
            }
            sleep_ms(1);
        }
        Ok(ms(t))
    })?;
    out.insert("print 200,000 lines, no client", times(&v));
    Ok(out)
}

fn measure_once(cmd: &str) -> Result<Results, String> {
    let dir = make_temp("bench-");
    // ph's own history size, where the workflows use a small one.
    let d = Daemon::new(&format!("env PH_SCROLLBACK_BYTES=50331648 {cmd}"), new_sock(), &dir, &fake_path(), Duration::from_secs(5));
    let measured = d.start(false).and_then(|()| measure(&d, &dir));
    d.close();
    let _ = tmux(&["kill-server"]);
    let _ = std::fs::remove_dir_all(&dir);
    measured
}

/// What is judged of a measure, and its limit: none if it has no baseline yet.
fn judge(limit: &Limit, m: &Measured, before: &Value) -> (f64, Option<f64>) {
    let [ph, tmux] = m.judged;
    match limit {
        Ratio(times) => (ph / tmux, before["ratio"].as_f64().map(|r| r * times)),
        Fixed(most) => (ph, Some(*most)),
    }
}

/// Run the bench, print the table and compare with the baseline (or write it).
/// Returns the summary and how many measures passed and failed.
pub fn run_bench(cmd: &str, baseline: &str, update: bool) -> Result<(Value, usize, usize), String> {
    let old: Value = std::fs::read(baseline).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let mut measured = measure_once(cmd)?;
    if update {
        // A baseline from one odd run would make later runs fail or hide a
        // regression, so it is the middle one of three, measure by measure.
        let (mut b, mut c) = (measure_once(cmd)?, measure_once(cmd)?);
        for (name, a) in &mut measured {
            let mut three = [std::mem::take(a), b.remove(name).unwrap_or_default(), c.remove(name).unwrap_or_default()];
            three.sort_by(|x, y| f64::total_cmp(&(x.judged[0] / x.judged[1]), &(y.judged[0] / y.judged[1])));
            *a = std::mem::take(&mut three[1]);
        }
    } else {
        // A real slowdown shows twice; on a swamped machine one odd number
        // does not.
        let over = |name: &str, m: &Measured| {
            let limit = MEASURES.iter().find(|(n, ..)| *n == name).map(|(_, _, limit)| judge(limit, m, &old[name]));
            limit.is_some_and(|(value, limit)| limit.is_some_and(|l| value > l))
        };
        let slow: Vec<&str> = measured.iter().filter(|(n, m)| over(n, m)).map(|(n, _)| *n).collect();
        if !slow.is_empty() {
            println!("over the limit, measuring again: {}", slow.join("; "));
            let mut again = measure_once(cmd)?;
            for name in slow {
                measured.extend(again.remove_entry(name));
            }
        }
    }

    let (mut all, mut passed, mut failed) = (Map::new(), 0, 0);
    println!("{:<30} {:>9} {:>9} {:>7} {:>6}   {:>19} {:>19}", "", "ph", "tmux", "ratio", "limit", "ph median / p95", "tmux median / p95");
    for (name, unit, limit) in MEASURES {
        let Some(m) = measured.get(name) else { continue };
        let (value, limit) = judge(limit, m, &old[name]);
        let Measured { judged: [ph, tmux], usual } = m;
        let ratio = ph / tmux;
        let ok = limit.is_none_or(|l| value <= l);
        let show = |v: Option<f64>| v.filter(|v| v.is_finite()).map_or("-".into(), |v| format!("{v:.2}"));
        print!("{name:<30} {ph:>6.2} {unit:<2} {tmux:>6.2} {unit:<2} {:>7} {:>6}", show(Some(ratio)), show(limit));
        let mut entry = json!({"unit": unit, "ph": ph, "tmux": tmux, "ratio": ratio, "ok": ok});
        if let Some((median, p95)) = usual {
            print!("   {:>10.2} / {:>6.2} {:>10.2} / {:>6.2}", median[0], p95[0], median[1], p95[1]);
            entry["ph_median_p95"] = json!([median[0], p95[0]]);
            entry["tmux_median_p95"] = json!([median[1], p95[1]]);
        }
        println!("{}", if ok { "" } else { "   SLOWER" });
        if ok {
            passed += 1;
        } else {
            failed += 1;
        }
        all.insert(name.to_string(), entry);
    }
    let all = Value::Object(all);
    if update {
        let text = serde_json::to_string_pretty(&all).unwrap_or_default() + "\n";
        std::fs::write(baseline, text).map_err(|e| format!("{baseline}: {e}"))?;
        return Ok((all, passed + failed, 0));
    }
    if old.is_null() {
        return Err(format!("no baseline in {baseline}: run make bench-update"));
    }
    Ok((all, passed, failed))
}
