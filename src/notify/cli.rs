// `ph notify`: the settings, a review of the log, and setting up the app that
// shows the banners. All of it runs in the command, not in the daemon.
use super::SETTINGS;
use crate::client;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const APP: &str = "φactory.app";
/// Where `make helper` puts it, from the repository.
pub const BUILT: &str = "target/helper/φactory.app";
/// How long `install` waits for his answer to macOS's question.
const ANSWER: Duration = Duration::from_secs(120);

/// The program that shows banners, in the app in ph's folder. The tests name
/// one of their own.
pub fn helper(dir: &str) -> String {
    std::env::var("PH_NOTIFY_HELPER").ok().filter(|h| !h.is_empty()).unwrap_or_else(|| in_app(&format!("{dir}/{APP}")))
}

fn in_app(app: &str) -> String {
    format!("{app}/Contents/MacOS/phactory-notify")
}

pub fn run(a: &[String]) -> Result<String, String> {
    let words: Vec<&str> = a.iter().map(String::as_str).collect();
    match words[..] {
        ["log", ref rest @ ..] => log(rest),
        ["install"] => install(BUILT, || false),
        ["install", app] => install(app, || false),
        ["test"] => test(),
        ["--json"] => ask("").map(|v| v.to_string()),
        _ => ask(&words.join(" ")).map(|v| show(&v)),
    }
}

/// The daemon's answer to `notify`: settings, how many today, where the log is.
fn ask(words: &str) -> Result<Value, String> {
    let r = client::call_from(&client::my_pane(), json!({"op": "notify", "text": words}))?;
    if r["ok"] != true {
        return Err(r["err"].as_str().unwrap_or("failed").into());
    }
    serde_json::from_str(r["text"].as_str().unwrap_or_default()).map_err(|e| e.to_string())
}

fn show(v: &Value) -> String {
    let mut out = String::new();
    for s in &SETTINGS {
        let choices = if s.choices.is_empty() { "a number".into() } else { s.choices.join(" ") };
        out.push_str(&format!("{:<8} {:<6} {}\n{:16}{choices}\n", s.name, v["settings"][s.name].as_str().unwrap_or(""), s.what, ""));
    }
    let log = v["log"].as_str().unwrap_or("");
    let since = read(log).first().map(|l| format!(", since {}", text(l, "time"))).unwrap_or_default();
    let verb = match v["settings"]["mode"].as_str() {
        Some("on") => "sent",
        Some("off") => return format!("{out}\nnothing is sent or written down"),
        _ => "would have been sent",
    };
    out.push_str(&format!("\ntoday: {} {verb}\nlog: {log}{since}; ph notify log shows it\n", v["sent"]));
    let app = helper(&client::dir());
    out + &match std::path::Path::new(&app).exists() {
        true => format!("app: installed, and macOS says: {}", permission(&app)),
        false => "app: not installed (ph setup --notify), so nothing can be shown yet".into(),
    }
}

fn permission(app: &str) -> String {
    let o = Command::new(app).arg("status").stdin(Stdio::null()).output();
    o.map_or_else(|e| e.to_string(), |o| String::from_utf8_lossy(if o.stdout.is_empty() { &o.stderr } else { &o.stdout }).trim().into())
}

// ---- the log ----

fn read(path: &str) -> Vec<Value> {
    std::fs::read_to_string(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

/// `7d` or `12h` in milliseconds.
fn span(s: &str) -> Result<u64, String> {
    let wrong = || format!("{s:?} is not a time; say for example --since 7d, or 12h");
    let hours = match s.chars().last() {
        Some('d') => 24,
        Some('h') => 1,
        _ => return Err(wrong()),
    };
    s[..s.len() - 1].parse::<u32>().map(|n| n as u64 * hours * 3_600_000).map_err(|_| wrong())
}

/// `ph notify log`: day by day what was sent or would have been, and why the
/// rest was not. At the end, what other values of `work` would have given.
fn log(a: &[&str]) -> Result<String, String> {
    let (mut since, mut as_json) = ("7d", false);
    let mut words = a.iter();
    while let Some(w) = words.next() {
        match *w {
            "--json" => as_json = true,
            "--since" => since = words.next().ok_or("--since needs a value")?,
            _ => return Err("ph notify log [--since 7d] [--json]".into()),
        }
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let from = now.saturating_sub(span(since)?);
    let path = ask("")?;
    let lines: Vec<Value> = read(text(&path, "log")).into_iter().filter(|l| l["t"].as_u64().unwrap_or(0) >= from).collect();
    if as_json {
        return Ok(Value::Array(lines).to_string());
    }
    if lines.is_empty() {
        return Ok(format!("nothing was decided in the last {since}"));
    }
    let mut days: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for l in &lines {
        days.entry(text(l, "time").get(..10).unwrap_or("")).or_default().push(l);
    }
    let sent = |l: &&&Value| text(l, "decision") != "nothing";
    let mut out = String::new();
    for (day, all) in &days {
        let yes: Vec<_> = all.iter().filter(sent).collect();
        let of = |state: &str| yes.iter().filter(|l| text(l, "state") == state).count();
        let logged = yes.iter().filter(|l| text(l, "decision") == "log").count();
        let what = if logged == yes.len() { "would have been sent" } else if logged == 0 { "sent" } else { "sent, or would have been" };
        out.push_str(&format!("{day}  {} {what}: {} blocked, {} failed, {} finished\n", yes.len(), of("blocked"), of("error"), of("done")));
        for l in &yes {
            out.push_str(&format!("  {}  {}: {}\n", text(l, "time").get(11..16).unwrap_or(""), text(l, "title"), text(l, "body")));
        }
        let mut why: BTreeMap<String, usize> = BTreeMap::new();
        for l in all.iter().filter(|l| !sent(l)) {
            *why.entry(format!("{}, {}", text(l, "state"), text(l, "why"))).or_default() += 1;
        }
        let mut why: Vec<_> = why.into_iter().collect();
        why.sort_by_key(|(w, n)| (std::cmp::Reverse(*n), w.clone()));
        if !why.is_empty() {
            out.push_str(&format!("  not sent: {}\n", why.iter().map(|(w, n)| format!("{n} {w}")).collect::<Vec<_>>().join("; ")));
        }
    }
    // The ends that only `work` held back would have been sent with a lower
    // one, so both together are what any value gives.
    let ends: Vec<u64> = lines.iter().filter(|l| text(l, "state") == "done" && (sent(&l) || text(l, "why") == "worked too short")).filter_map(|l| l["worked"].as_u64()).collect();
    if ends.is_empty() {
        return Ok(out);
    }
    let with = |s: u64| format!("work={s}: {}", ends.iter().filter(|w| **w >= s).count());
    out.push_str(&format!("\nfinished agents in all of it, with {}", [30, 60, 120, 300, 600].map(with).join(", ")));
    Ok(out)
}

// ---- the app ----

/// Where the app is once it is installed.
pub fn app() -> String {
    format!("{}/{APP}", client::dir())
}

/// Whether the app was built, and we are in the repository where.
pub fn built() -> bool {
    std::path::Path::new(&in_app(BUILT)).exists()
}

/// Whether the app is installed, and is the one that was built, as far as
/// that can be seen from here.
pub fn installed() -> Option<bool> {
    let here = std::fs::read(in_app(&app())).ok()?;
    Some(std::fs::read(in_app(BUILT)).map_or(true, |b| b == here))
}

/// `stop` ends the wait for his answer.
pub fn install(from: &str, stop: fn() -> bool) -> Result<String, String> {
    if !std::path::Path::new(&in_app(from)).exists() {
        return Err(format!("there is no app at {from}. In the repository, `make helper` builds it; then run this there, or say where it is"));
    }
    let (dir, app) = (client::dir(), app());
    let tmp = format!("{dir}/.{APP}.new");
    let fail = |e: std::io::Error| format!("cannot write {app}: {e}");
    std::fs::create_dir_all(&dir).map_err(fail)?;
    let _ = std::fs::remove_dir_all(&tmp);
    if !Command::new("/usr/bin/ditto").args([from, &tmp]).status().map_err(fail)?.success() {
        return Err(format!("cannot copy {from}"));
    }
    if std::path::Path::new(&app).exists() {
        std::fs::remove_dir_all(&app).map_err(fail)?;
    }
    std::fs::rename(&tmp, &app).map_err(fail)?;
    println!("installed {app}");
    if signed_ad_hoc(&app) {
        println!("It is signed ad hoc, which works on this Mac. `make helper-sign` signs it with your Apple Development identity; do that first if you can, and run this again.");
    }
    let bin = in_app(&app);
    if std::env::var_os("PH_NOTIFY_DRY").is_some() {
        let _ = Command::new(&bin).arg("ask").status();
        return Ok("macOS was not asked: this is a test".into());
    }
    // Started this way once, macOS knows the app from then on: before, it
    // refuses everything from it without a question.
    if !Command::new("/usr/bin/open").args(["-g", "-n", &app, "--args", "ask"]).status().map_err(fail)?.success() {
        return Err(format!("macOS does not start {app}"));
    }
    println!("macOS now asks at the top right of the screen whether φactory may send notifications.\nPoint at the question and click Allow, which only shows while you point (it may be under\nOptions). Do not close it: that counts as a no.\nwaiting for your answer...");
    let until = Instant::now() + ANSWER;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let word = permission(&bin);
        if stop() {
            return Ok("installed. ph no longer waits for your answer to macOS; ph notify says how it stands".into());
        }
        if word.starts_with("allowed") {
            return Ok(format!("{word}. `ph notify test` shows one banner; `ph notify mode=on` sends them for real."));
        }
        if word == "denied" || Instant::now() > until {
            return Err(format!("macOS says: {word}. Allow it in System Settings, Notifications, φactory; `ph notify` says how it stands"));
        }
    }
}

fn signed_ad_hoc(app: &str) -> bool {
    let o = Command::new("/usr/bin/codesign").args(["-dv", app]).output();
    o.is_ok_and(|o| String::from_utf8_lossy(&o.stderr).contains("Signature=adhoc"))
}

/// One banner now, whatever the mode is, that leads to this pane.
fn test() -> Result<String, String> {
    let panes = client::panes();
    let here = client::my_pane();
    let pane = if here.is_empty() { panes.iter().find(|p| p["focused"] == true).map(|p| text(p, "pane").to_string()).unwrap_or_default() } else { here };
    let app = helper(&client::dir());
    let sock = std::path::absolute(client::sock()).map_or(client::sock(), |p| p.to_string_lossy().into_owned());
    let o = Command::new(&app).args(["post", "+test", &pane, &sock, "none", "φactory test", &format!("a click brings Ghostty forward, at pane {pane}")]).output();
    match o {
        Ok(o) if o.status.success() => Ok("sent. Go to another tab and click the banner: Ghostty comes forward and this pane is in front.".into()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().trim_start_matches("phactory-notify: ").into()),
        Err(_) => Err("the app that shows banners is not installed; ph setup --notify does that".into()),
    }
}
