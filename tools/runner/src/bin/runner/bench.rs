// The speed bench: the things the owner feels, measured for ph and for tmux
// side by side on the same machine in the same run, and compared with what
// the owner expects (adrs/verification.md) and with the stored baseline.
//
// Each measure is judged by its ratio to tmux, because both slow down
// together on a busy machine. Samples alternate between the two for the same
// reason. Latencies are what a terminal sees: from writing a key to the pty
// until the bytes that show its effect come out of it.
//
// tmux runs on a private server with no config, given what ph has by
// default: the mouse on and a history of 50,000 lines.
use crate::daemon::{Daemon, Proc, new_sock, sleep_ms};
use crate::proto::{Req, op};
use crate::term::{answer, find, ready, spawn_in_pty, write_all};
use crate::tmuxref::{kill_server, tmux, tmux_command};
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

struct Measure {
    name: &'static str,
    unit: &'static str,
    /// What the owner expects: at most so many times tmux, and at most so
    /// much. A change that misses one is brought to him; the number is not
    /// loosened to fit it.
    ratio: Option<f64>,
    most: Option<f64>,
    /// And no regression: at most so many times the baseline's ratio to tmux.
    grown: Option<f64>,
}

const fn expect(name: &'static str, unit: &'static str, ratio: Option<f64>, most: Option<f64>, grown: Option<f64>) -> Measure {
    Measure { name, unit, ratio, most, grown }
}

const MEASURES: &[Measure] = &[
    expect("attach", "ms", Some(1.0), None, Some(1.5)),
    expect("open a pane", "ms", Some(1.5), None, Some(1.5)),
    expect("echo, 1 pane", "ms", Some(2.0), Some(0.5), Some(1.5)),
    expect("echo, 22 panes", "ms", Some(2.0), Some(0.5), Some(1.5)),
    // No worse than with 1 pane. The two are measured half a minute apart, in
    // which the machine may have got busier, so what tmux lost is allowed.
    expect("echo, 22 panes over 1", "x", Some(1.0), None, None),
    expect("switch tab", "ms", Some(1.0), None, Some(1.5)),
    expect("switch focus", "ms", Some(1.0), None, Some(1.5)),
    expect("wheel through history", "ms", Some(1.0), None, Some(1.5)),
    expect("print 200,000 lines, attached", "ms", Some(1.0), None, Some(1.5)),
    expect("print 200,000 lines, no client", "ms", Some(1.0), None, Some(1.5)),
    expect("memory, 1 pane", "MB", None, None, Some(1.3)),
    expect("memory, 22 panes", "MB", None, None, Some(1.3)),
    expect("memory, each extra pane", "MB", None, Some(0.25), None),
    expect("idle CPU, 1 pane", "%", None, Some(1.0), None),
    expect("idle CPU, 22 panes", "%", None, Some(1.0), None),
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
/// some samples always get the processor at once. What makes only some keys
/// slow does not show in it, so the median is held against the baseline too.
fn times(v: &[Vec<f64>; 2]) -> Measured {
    let both = |part| [at(&v[0], part), at(&v[1], part)];
    Measured { judged: both(0.1), usual: Some((both(0.5), both(0.95))) }
}

/// CPU seconds a process has used, and its memory in MB: the physical
/// footprint, which Activity Monitor shows. The resident size that ps shows
/// leaves out what macOS has compressed, so on a full machine it falls by ten
/// times while nothing was given back, and it counts pages only ever read.
fn usage(pid: i32) -> (f64, f64) {
    unsafe extern "C" {
        /// How many ns a tick of the CPU times is, as a fraction.
        fn mach_timebase_info(out: *mut [u32; 2]) -> i32;
    }
    // SAFETY: both are plain data, filled by calls that write one of each.
    unsafe {
        let mut r: libc::rusage_info_v2 = std::mem::zeroed();
        let mut t = [0u32; 2];
        libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, (&raw mut r).cast());
        mach_timebase_info(&mut t);
        let ns = (r.ri_user_time + r.ri_system_time) as f64 * t[0] as f64 / t[1] as f64;
        (ns / 1e9, r.ri_phys_footprint as f64 / (1 << 20) as f64)
    }
}

/// Daemon memory, and its CPU over 2 seconds with a client attached and nothing
/// happening. Before that the daemon gets the second after which it looks at
/// what the new panes run.
fn at_rest(out: &mut Results, m: &mut [Mux; 2], memory: &'static str, cpu: &'static str) -> Result<(), String> {
    let pids = [m[0].pid()?, m[1].pid()?];
    for mux in m.iter_mut() {
        mux.client().settle();
    }
    sleep_ms(1300);
    out.insert(memory, Measured { judged: pids.map(|p| usage(p).1), usual: None });
    let before = pids.map(|p| usage(p).0);
    let start = Instant::now();
    sleep_ms(2000);
    let after = pids.map(|p| usage(p).0);
    let percent = |i: usize| (after[i] - before[i]) / start.elapsed().as_secs_f64() * 100.0;
    out.insert(cpu, Measured { judged: [percent(0), percent(1)], usual: None });
    Ok(())
}

/// Type one character into `cat` and wait for its echo, then rub it out.
fn echo(m: &mut [Mux; 2]) -> Result<Measured, String> {
    let v = samples(100, m, |_, mux| {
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

    let v = samples(24, &mut m, |_, mux| {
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

    let v = samples(16, &mut m, |_, mux| {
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
    let of = |name: &str, i: usize| out[name].judged[i];
    let over = [0, 1].map(|i| of("echo, 22 panes", i) / of("echo, 1 pane", i));
    let each = [0, 1].map(|i| (of("memory, 22 panes", i) - of("memory, 1 pane", i)) / 21.0);
    out.insert("echo, 22 panes over 1", Measured { judged: over, usual: None });
    out.insert("memory, each extra pane", Measured { judged: each, usual: None });
    let v = samples(40, &mut m, |i, mux| {
        let mark = ["A", "B", "C", "D", "E", "F", "G", "H"][i % 8].repeat(8);
        // In ph by its number, since no letter is the next tab there: also two keys, and the same tabs in the same order.
        let next = if mux.ph.is_some() { format!("{}{}", mux.prefix, i % 8 + 1) } else { format!("{}n", mux.prefix) };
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
    // ph as the owner runs it: its own history size, where the workflows use a small
    // one, and the clock of the Mac, not the file that they may write a time to. At each
    // key ph would look for that file, which took a sixth of an echo.
    let d = Daemon::new(&format!("env -u PH_NOW_FILE PH_SCROLLBACK_BYTES=50331648 {cmd}"), new_sock(), &dir, &fake_path(), Duration::from_secs(5));
    let measured = d.start(false).and_then(|()| measure(&d, &dir));
    d.close();
    kill_server();
    let _ = std::fs::remove_dir_all(&dir);
    measured
}

/// The most the ratio to tmux may be by the baseline, if it has one.
fn grown(e: &Measure, before: &Value) -> Option<f64> {
    Some(before["ratio"].as_f64()? * e.grown?)
}

/// How much the ratio of the medians may grow. Over 12 runs it stayed within
/// 1.4 times its middle, but for one attach.
const MEDIAN_GROWN: f64 = 1.75;

/// With more than this many programs waiting for each processor nothing gets
/// one at once. A key passes through more threads in ph than in tmux, so its
/// echo then takes 3 times tmux's and not 2, which says nothing of a change.
const SWAMPED: f64 = 8.0;

/// Programs that wait for a processor, for each there is, over the last minute.
pub fn load() -> f64 {
    let mut l = [0f64; 1];
    // SAFETY: getloadavg writes at most the one number asked for.
    unsafe { libc::getloadavg(l.as_mut_ptr(), 1) };
    l[0] / std::thread::available_parallelism().map_or(1.0, |n| n.get() as f64)
}

/// Why nothing can be timed here, if so. At low priority (`taskpolicy -c utility`, as `ph heavy` runs
/// what it is given) macOS stretches a wait of 8 ms, which is ph's between two frames, to about 40. tmux
/// has no such wait, so ph would look 100 times slower than it is.
pub fn low_priority() -> Option<String> {
    let (_keep, never) = std::sync::mpsc::channel::<()>();
    let mut waits: Vec<f64> = (0..15).map(|_| Instant::now()).map(|t| (never.recv_timeout(Duration::from_millis(8)), ms(t)).1).collect();
    waits.sort_by(f64::total_cmp);
    (waits[7] > 20.0).then(|| format!("this runs at low priority: a wait of 8 ms took {:.0}. Start it without ph heavy or taskpolicy, when the Mac is quiet", waits[7]))
}

/// What a measure misses, in words; nothing if all is well.
fn misses(e: &Measure, m: &Measured, before: &Value) -> Vec<String> {
    let [ph, tmux] = m.judged;
    let over = |value: f64, most: Option<f64>| most.filter(|most| value > *most);
    let mut out = Vec::new();
    if let Some(r) = over(ph / tmux, e.ratio) {
        out.push(format!("expected at most {r} times tmux"));
    }
    // A time in ms is meant for the machine as it was for the baseline: when
    // tmux takes longer than it did then, so may we.
    let busy = before["tmux"].as_f64().filter(|_| e.unit == "ms").map_or(1.0, |was| (tmux / was).max(1.0));
    if let Some(n) = over(ph / busy, e.most) {
        out.push(format!("expected at most {n} {}", e.unit));
    }
    if let Some(r) = over(ph / tmux, grown(e, before)) {
        out.push(format!("was {:.2} times tmux, so at most {r:.2}", before["ratio"].as_f64().unwrap_or_default()));
    }
    let median = |who: &str| before[who][0].as_f64();
    if let (Some(([a, b], _)), Some(was)) = (m.usual, median("ph_median_p95").zip(median("tmux_median_p95")).map(|(a, b)| a / b))
        && a / b > was * MEDIAN_GROWN
    {
        out.push(format!("the median was {was:.2} times tmux's and is {:.2}, so some are slow", a / b));
    }
    out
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
        let slow: Vec<&str> = MEASURES.iter().filter(|e| measured.get(e.name).is_some_and(|m| !misses(e, m, &old[e.name]).is_empty())).map(|e| e.name).collect();
        if !slow.is_empty() {
            println!("over the limit, measuring again: {}", slow.join("; "));
            let mut again = measure_once(cmd)?;
            for name in slow {
                measured.extend(again.remove_entry(name));
            }
        }
    }

    let swamped = load() > SWAMPED;
    let (mut all, mut passed, mut failed) = (Map::new(), 0, 0);
    println!("{:<30} {:>9} {:>9} {:>7} {:>8} {:>8} {:>7}   {:>19} {:>19}", "", "ph", "tmux", "ratio", "expected", "and", "was", "ph median / p95", "tmux median / p95");
    for e in MEASURES {
        let (name, unit) = (e.name, e.unit);
        let Some(m) = measured.get(name) else { continue };
        let missed = misses(e, m, &old[name]);
        let Measured { judged: [ph, tmux], usual } = m;
        let ratio = ph / tmux;
        let ok = missed.is_empty() || (swamped && e.unit == "ms");
        let show = |v: Option<f64>| v.filter(|v| v.is_finite()).map_or("-".into(), |v| format!("{v:.2}"));
        print!("{name:<30} {ph:>6.2} {unit:<2} {tmux:>6.2} {unit:<2} {:>7} {:>8} {:>8} {:>7}", show(Some(ratio)), e.ratio.map_or("-".into(), |r| format!("{r}x")), e.most.map_or("-".into(), |n| format!("{n} {unit}")), show(old[name]["ratio"].as_f64()));
        let mut entry = json!({"unit": unit, "ph": ph, "tmux": tmux, "ratio": ratio, "ok": ok});
        if let Some((median, p95)) = usual {
            print!("   {:>10.2} / {:>6.2} {:>10.2} / {:>6.2}", median[0], p95[0], median[1], p95[1]);
            entry["ph_median_p95"] = json!([median[0], p95[0]]);
            entry["tmux_median_p95"] = json!([median[1], p95[1]]);
        }
        println!("{}", match missed.join("; ") {
            m if m.is_empty() => m,
            m if ok => format!("   not judged, the machine is swamped: {m}"),
            m => format!("   MISSED: {m}"),
        });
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
