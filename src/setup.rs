// `ph setup`: everything ph needs outside itself, in one place, by flags or by
// asking: the shader and the line in the Ghostty config, the prompt's colours
// and the lines in .zshrc, Neovim's keys, the app that shows banners, and the
// folder that Claude Code must trust. The configs are the owner's, so each is
// changed only when he says so, by whole lines under a comment that names this
// command, and every change is said and can be taken out again. Not here: what
// the shader is told (fx.rs), and the app itself (notify/cli.rs).
use crate::client;
use crate::fx;
use crate::notify;
use serde_json::Value;
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const COMMENT: &str = "# Added by `ph setup`. `ph setup --undo` takes it out again.";
/// What ph wrote before there was `ph setup`.
const OLD_COMMENT: &str = "# Added by `ph look install`. `ph look uninstall` takes it out again.";
const CHANGED: &str = "# `ph setup` put the test of PH_PANE in the next line. `ph setup --undo` takes it out again.";
/// The function without `cdp()`: where cdp is an alias, that is a syntax error
/// that ends the .zshrc. The alias would win over the function, so it goes.
const CDP: &str = "unalias cdp 2>/dev/null; function cdp { local d; d=$(ph project) && cd \"$d\"; }";
const NVIM: &str = include_str!("../shell/nvim.lua");
const PROMPT: &str = include_str!("../shell/prompt.zsh");
const USAGE: &str = "ph setup [--check | --all | --shader --ghostty --prompt --zshrc --neovim --notify --trust]\nph setup --undo [shader ghostty prompt zshrc neovim notify]";
const RELOAD: &str = "Reload Ghostty's config (cmd+shift+,), open a new window and run ph in it. Windows that\nare open already do not know the shader.";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Piece {
    Shader,
    Ghostty,
    Prompt,
    /// The three lines in .zshrc are one flag, but he is asked for each.
    Colours,
    Cdp,
    Tmux,
    Neovim,
    Notify,
    Trust,
}
use Piece::*;

const ALL: [Piece; 9] = [Shader, Ghostty, Prompt, Colours, Cdp, Tmux, Neovim, Notify, Trust];

#[derive(Clone, Copy, PartialEq)]
enum State {
    Done,
    Missing,
    Differs,
    NotApplicable,
}
use State::*;

impl Piece {
    fn flag(self) -> &'static str {
        match self {
            Shader => "shader",
            Ghostty => "ghostty",
            Prompt => "prompt",
            Colours | Cdp | Tmux => "zshrc",
            Neovim => "neovim",
            Notify => "notify",
            Trust => "trust",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Colours => "zshrc prompt",
            Cdp => "zshrc cdp",
            Tmux => "zshrc tmux",
            _ => self.flag(),
        }
    }

    fn what(self) -> &'static str {
        match self {
            Shader => "lines, tabs and states drawn as light in Ghostty",
            Ghostty => "has Ghostty load that shader",
            Prompt => "ph's colours for a powerlevel10k prompt",
            Colours => "loads those colours in every pane of ph",
            Cdp => "cdp goes to a project that you pick",
            Tmux => "a shell in a pane of ph does not attach to tmux",
            Neovim => "C-h/j/k/l leave Neovim at its edge into the next pane",
            Notify => "the app that shows a banner when an agent needs you",
            Trust => "Claude Code trusts the new folders of the quick prompt (C-a Space)",
        }
    }

    /// What it cannot do without.
    fn needs(self) -> Option<Piece> {
        match self {
            Ghostty => Some(Shader),
            Colours => Some(Prompt),
            _ => None,
        }
    }
}

// ---- files ----

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

/// A folder that a variable names, or this one.
fn folder(var: &str, default: String) -> String {
    std::env::var(var).ok().filter(|d| !d.is_empty()).unwrap_or(default)
}

fn ours(name: &str) -> String {
    format!("{}/{name}", client::dir())
}

/// A path as he would write it, with `~` for his home folder.
fn short(path: &str) -> String {
    let home = home();
    path.strip_prefix(&home).filter(|r| !home.is_empty() && r.starts_with('/')).map_or(path.into(), |r| format!("~{r}"))
}

/// A path to show, with where it really is when a symlink leads there.
fn told(path: &str) -> String {
    match fs::canonicalize(path) {
        Ok(real) if fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink()) => format!("{}\n  (a link to {})", short(path), real.display()),
        _ => short(path),
    }
}

/// A file of his, empty if there is none. A link that leads nowhere is an error.
fn read(path: &str) -> Result<String, String> {
    if fs::symlink_metadata(path).is_err() {
        return Ok(String::new());
    }
    fs::read_to_string(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("{} is a link that leads nowhere", short(path)),
        _ => format!("cannot read {}: {e}", short(path)),
    })
}

/// Write a file whole or not at all, through a symlink to the file it leads
/// to, with the permissions it had.
fn write(path: &str, text: &str) -> Result<(), String> {
    let real = match fs::canonicalize(path) {
        Ok(p) => p,
        Err(_) if fs::symlink_metadata(path).is_ok() => return Err(format!("{} is a link that leads nowhere", short(path))),
        Err(_) => path.into(),
    };
    let tmp = real.with_file_name(format!(".ph-config-{}", std::process::id()));
    let put = || {
        fs::create_dir_all(real.parent().unwrap_or(Path::new("/")))?;
        fs::write(&tmp, text)?;
        if let Ok(m) = fs::metadata(&real) {
            fs::set_permissions(&tmp, m.permissions())?;
        }
        fs::rename(&tmp, &real)
    };
    put().map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot write {}: {e}", short(path))
    })
}

/// Write a file of ours, unless it says that already.
fn put(path: &str, text: &str) -> Result<String, String> {
    if fs::read_to_string(path).is_ok_and(|t| t == text) {
        return Ok(format!("already there, not changed: {}\n", short(path)));
    }
    write(path, text)?;
    Ok(format!("wrote {}\n", short(path)))
}

fn delete(path: &str) -> Result<String, String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(format!("deleted {}\n", short(path))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot delete {}: {e}", short(path))),
    }
}

/// `text` with our comment and `line` at its end. A file that ends
/// without a newline ends without one after it too: by that `take` knows to
/// give it back as it was.
fn with_line(text: &str, line: &str) -> String {
    let block = format!("{COMMENT}\n{line}");
    if text.is_empty() || text.ends_with('\n') { format!("{text}{block}\n") } else { format!("{text}\n{block}") }
}

/// Add our comment and `line` to the end of a file of his.
fn append(file: &str, line: &str) -> Result<String, String> {
    let new = with_line(&read(file)?, line);
    if file == rc() {
        reaches_end(&new)?;
    }
    write(file, &new)?;
    Ok(format!("added to the end of {}:\n\n  {COMMENT}\n  {line}\n\n", told(file)))
}

/// Take our comment and `line` out of a file of his, and nothing else.
fn take(file: &str, line: &str) -> Result<String, String> {
    let text = read(file)?;
    for comment in [COMMENT, OLD_COMMENT] {
        let block = format!("{comment}\n{line}");
        let starts = |i: usize| i == 0 || text[..i].ends_with('\n');
        let Some(i) = text.match_indices(&block).map(|m| m.0).find(|&i| starts(i) && matches!(text[i + block.len()..].chars().next(), None | Some('\n'))) else { continue };
        let (before, after) = (&text[..i], &text[i + block.len()..]);
        write(file, &if let Some(after) = after.strip_prefix('\n') { format!("{before}{after}") } else { before.strip_suffix('\n').unwrap_or(before).into() })?;
        return Ok(format!("took out of {}:\n\n  {comment}\n  {line}\n\n", told(file)));
    }
    Ok(String::new())
}

// ---- Ghostty ----

/// The config files Ghostty reads, in its order (`loadDefaultFiles` in its
/// Config.zig, 1.4.0). It skips one that is missing or empty.
fn configs() -> (String, Vec<String>) {
    let home = home();
    let xdg = folder("XDG_CONFIG_HOME", format!("{home}/.config"));
    let first = format!("{xdg}/ghostty/config");
    let app = format!("{home}/Library/Application Support/com.mitchellh.ghostty/config");
    let all = [first.clone(), format!("{first}.ghostty"), app.clone(), format!("{app}.ghostty")];
    (first, all.into_iter().filter(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)).collect())
}

/// Where our line goes: the last file that Ghostty reads.
fn config() -> String {
    let (first, files) = configs();
    files.last().cloned().unwrap_or(first)
}

/// Whether a line of a config loads our file, however it is written.
fn loads(line: &str, conf: &str) -> bool {
    let Some((key, value)) = line.split_once('=') else { return false };
    let value = value.trim().trim_matches('"');
    let value = value.strip_prefix('?').unwrap_or(value).trim_matches('"');
    key.trim() == "config-file" && (value == conf || value == short(conf))
}

/// The config that loads our file already, if one does.
fn loaded_by(conf: &str) -> Result<Option<String>, String> {
    for f in configs().1 {
        if read(&f)?.lines().any(|l| loads(l, conf)) {
            return Ok(Some(f));
        }
    }
    Ok(None)
}

fn config_line() -> String {
    format!("config-file = ?{}", short(&ours("ghostty.conf")))
}

/// The shaders in our folder that ph wrote, now or in an older version.
fn shaders() -> Vec<String> {
    let dir = client::dir();
    let ours = |n: &str| n == "phactory.glsl" || n.strip_prefix("phactory-").and_then(|n| n.strip_suffix(".glsl")).is_some_and(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    let mut found: Vec<String> = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| ours(n)).map(|n| format!("{dir}/{n}")).collect();
    found.sort();
    found
}

fn shader() -> String {
    ours(&format!("phactory-{}.glsl", fx::shader_id()))
}

/// The file that loads the shader. PH_SHADER comes with it into every window
/// that has it: by that a client knows (client.rs), and by its value, which
/// one. The same value is in the shader's name: Ghostty means to load its
/// shaders again on a reload only when their names changed. 1.4 loads them
/// always, because it compares where the names are in memory, and we should not
/// depend on that.
fn conf_text() -> String {
    format!("# Written by `ph setup`, and written over by the next one.\ncustom-shader = {}\nenv = PH_SHADER={}\n", shader(), fx::shader_id())
}

// ---- .zshrc ----

/// The file zsh reads for every shell he types in.
fn rc() -> String {
    format!("{}/.zshrc", folder("ZDOTDIR", home()))
}

/// `||`, not `&&`: as the last line of a .zshrc that would leave a failure
/// behind in every other terminal, and his prompt shows those.
fn source_line() -> String {
    format!("[[ -z $PH_PANE ]] || source {}", short(&ours("prompt.zsh")))
}

fn comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

/// The words of a line of shell, without quotes, as paths from his home.
fn words(line: &str) -> impl Iterator<Item = String> {
    line.split(|c: char| c.is_whitespace() || "\"';()".contains(c)).map(|w| ["~/", "$HOME/", "${HOME}/"].iter().find_map(|h| w.strip_prefix(h)).map_or(w.into(), |r| format!("{}/{r}", home())))
}

/// Whether zsh can parse this .zshrc and reads it to its end, tried in a shell
/// of its own before anything is written. What it cannot parse, an alias in the
/// place of a function's name say, ends the file there and then, and with it
/// all he has below. The shell has no terminal, and is told that it is in tmux
/// and in a pane, so that the file does not start tmux.
fn reaches_end(text: &str) -> Result<(), String> {
    let (try_it, end) = (ours(&format!(".zshrc-try-{}", std::process::id())), ours(&format!(".zshrc-end-{}", std::process::id())));
    let run = || -> Result<(), String> {
        use std::os::unix::fs::OpenOptionsExt;
        use std::os::unix::process::CommandExt;
        let fail = |e: std::io::Error| format!("cannot try the new .zshrc: {e}");
        fs::create_dir_all(client::dir()).map_err(fail)?;
        // His .zshrc may have secrets: only he can read the copy.
        let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&try_it).map_err(fail)?;
        f.write_all(format!("{text}\nprint -r yes >| \"$PH_SETUP_END\"\n").as_bytes()).map_err(fail)?;
        let zsh = |args: &[&str]| {
            let mut c = Command::new("zsh");
            c.args(args).arg(&try_it).env("PH_SETUP_END", &end).env("PH_PANE", "setup").env("TMUX", "ph-setup,0,0");
            c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            // SAFETY: setsid is async-signal-safe.
            unsafe {
                c.pre_exec(|| {
                    libc::setsid();
                    Ok(())
                })
            };
            c
        };
        if !zsh(&["-fn"]).status().map_err(fail)?.success() {
            return Err(format!("not written: zsh cannot parse {} with the new line in it. zsh -n {} says where", short(&rc()), short(&rc())));
        }
        let mut child = zsh(&["-fic", "source \"$0\""]).spawn().map_err(fail)?;
        let until = Instant::now() + TRY;
        while child.try_wait().map_err(fail)?.is_none() {
            if stopped() || Instant::now() > until {
                // SAFETY: a signal to the group of our child, which is not reaped yet.
                unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
                let _ = child.wait();
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        match Path::new(&end).exists() {
            true => Ok(()),
            false if stopped() => Err("stopped; not written".into()),
            false => Err(format!("not written: zsh stops before the end of {}, so what is added there would not count. Open a new shell and see what it says", short(&rc()))),
        }
    };
    let done = run();
    let _ = fs::remove_file(&try_it);
    let _ = fs::remove_file(&end);
    done
}

/// How long his .zshrc may take, once.
const TRY: Duration = Duration::from_secs(20);

/// Whether a line of a .zshrc sources our colours, however it is written.
fn sources(line: &str) -> bool {
    let prompt = ours("prompt.zsh");
    !comment(line) && words(line).any(|w| w == prompt)
}

/// Whether a line is what loads or configures powerlevel10k, which sets its
/// colours afresh.
fn loads_p10k(line: &str) -> bool {
    !comment(line) && (line.contains("p10k.zsh") || line.contains("powerlevel10k")) && !line.contains("instant-prompt")
}

/// Which file has a line like this: his .zshrc, or one that it names (his
/// aliases, say).
fn rc_has(is: impl Fn(&str) -> bool) -> Result<Option<String>, String> {
    let text = read(&rc())?;
    let small = |f: &String| f.starts_with('/') && fs::metadata(f).is_ok_and(|m| m.is_file() && m.len() < 256 << 10);
    let named: Vec<String> = text.lines().filter(|l| !comment(l) && !sources(l)).flat_map(words).filter(small).collect();
    let has = |t: &str| t.lines().any(|l| !comment(l) && is(l));
    if has(&text) {
        return Ok(Some(rc()));
    }
    Ok(named.into_iter().find(|f| fs::read_to_string(f).is_ok_and(|t| has(&t))))
}

fn defines_cdp(line: &str) -> bool {
    let l = line.trim_start();
    ["cdp()", "cdp ()", "function cdp", "alias cdp="].iter().any(|d| l.starts_with(d))
}

/// Where a command in this line starts or attaches to tmux.
fn starts_tmux(line: &str) -> Option<usize> {
    line.match_indices("tmux").map(|m| m.0).find(|&i| {
        let (before, after) = (&line[..i], &line[i + 4..]);
        let next = after.split_whitespace().find(|w| !w.starts_with('-')).unwrap_or("");
        let word = !before.ends_with(|c: char| c.is_alphanumeric() || "_-.$~{[".contains(c)) && (after.is_empty() || after.starts_with([' ', ';']));
        let asked = ["-v", "which", "type", "man"].iter().any(|w| before.trim_end().ends_with(w));
        word && !asked && (matches!(next.trim_end_matches(';'), "" | "a" | "at" | "attach" | "attach-session" | "new" | "new-session") || matches!(next, "||" | "&&" | "}"))
    })
}

/// The line with a test of PH_PANE beside its `-z $TMUX`, if it is one of the
/// two forms we know, `[[ ... ]]` and `[ ... ]`, and what follows depends on
/// that test alone.
fn with_test(line: &str) -> Option<String> {
    let end = starts_tmux(line).unwrap_or(line.len());
    let at = line[..end].find("-z ")?;
    let var = line[at + 3..].split_whitespace().next()?;
    let known = matches!(var.trim_matches('"'), "$TMUX" | "${TMUX}" | "${TMUX:-}");
    let (before, to) = (line[..at].trim_end(), at + 3 + line[at + 3..].find(var)? + var.len());
    let between = line[to..end].replace("; then", "");
    if !known || line[..end].matches("-z ").count() > 1 || line[..end].contains("||") || between.contains(';') || between.contains(" -o ") || line[..at].contains('!') {
        return None;
    }
    let within = |open: &str, close: &str| before.rfind(open).is_some_and(|o| before.rfind(close).is_none_or(|c| c < o));
    let test = if within("[[", "]]") { TESTS[0] } else if within("[ ", " ]") || before.ends_with('[') { TESTS[1] } else { return None };
    Some(format!("{}{test}{}", &line[..to], &line[to..]))
}

const TESTS: [&str; 2] = [" && -z $PH_PANE", " ] && [ -z \"$PH_PANE\""];

enum Attaches {
    No,
    /// It does, and not in a pane of ph.
    Outside,
    /// The lines to change, by their number from 0, and what they become.
    Change(Vec<(usize, String)>),
    /// A line that does it in a way we do not know.
    Unknown(usize, String),
}

/// Whether the .zshrc attaches to tmux by itself. What he does by hand, in an
/// alias or a function, is not that.
fn attaches(text: &str) -> Attaches {
    let lines: Vec<&str> = text.lines().collect();
    let (mut found, mut change, mut inside) = (false, Vec::new(), false);
    for (i, l) in lines.iter().enumerate() {
        let function = l.contains("()") || l.trim_start().starts_with("function ");
        if inside || function {
            inside = if inside { !l.starts_with('}') } else { l.trim_end().ends_with('{') };
            continue;
        }
        if comment(l) || l.trim_start().starts_with("alias ") || !(l.contains("$TMUX") || l.contains("${TMUX")) {
            continue;
        }
        // On the line itself, or in the block that its `if` opens.
        let block = l.trim_start().starts_with("if ") && lines[i + 1..].iter().take_while(|b| b.trim() != "fi").any(|b| !comment(b) && starts_tmux(b).is_some());
        if starts_tmux(l).is_none() && !block {
            continue;
        }
        found = true;
        if l.contains("PH_PANE") {
            continue;
        }
        // Our comment goes above the line, so that must not go on from another.
        let goes_on = i > 0 && ["\\", "&&", "||", "|"].iter().any(|e| lines[i - 1].trim_end().ends_with(e));
        match with_test(l).filter(|_| !goes_on) {
            Some(new) => change.push((i, new)),
            None => return Attaches::Unknown(i, l.to_string()),
        }
    }
    match (found, change.is_empty()) {
        (false, _) => Attaches::No,
        (true, true) => Attaches::Outside,
        _ => Attaches::Change(change),
    }
}

/// Take our test out of the lines under our comment.
fn undo_tmux() -> Result<String, String> {
    let (file, text) = (rc(), read(&rc())?);
    let (mut out, mut said, mut marked) = (String::new(), String::new(), false);
    for l in text.split_inclusive('\n') {
        if l.trim() == CHANGED {
            marked = true;
            continue;
        }
        let test = TESTS.iter().find(|t| marked && l.contains(**t));
        if marked && test.is_none() {
            said += &format!("{} has our comment, but the line under it has changed since: look at it yourself\n", told(&file));
            out += &format!("{CHANGED}\n");
        }
        let was = test.map_or(l.to_string(), |t| l.replacen(t, "", 1));
        if test.is_some() {
            said += &format!("changed back in {}:\n\n  {}\n\n", told(&file), was.trim_end());
        }
        out += &was;
        marked = false;
    }
    if out != text {
        write(&file, &out)?;
    }
    Ok(said)
}

// ---- Neovim ----

fn nvim() -> String {
    format!("{}/nvim", folder("XDG_CONFIG_HOME", format!("{}/.config", home())))
}

/// The file in his Neovim config that asks ph to move, if one does.
fn moves(dir: &Path, deep: usize) -> Option<String> {
    let mut all: Vec<_> = fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    all.sort();
    all.into_iter().find_map(|p| {
        if p.is_dir() {
            return if deep > 0 { moves(&p, deep - 1) } else { None };
        }
        let asks = |l: &str| !l.trim_start().starts_with("--") && !l.trim_start().starts_with('"') && l.contains("move") && ["ph move", "'ph'", "\"ph\""].iter().any(|w| l.contains(w));
        let config = p.extension().is_some_and(|e| e == "lua" || e == "vim");
        (config && fs::read_to_string(&p).is_ok_and(|t| t.lines().any(asks))).then(|| p.to_string_lossy().into_owned())
    })
}

// ---- Claude Code ----

/// The folder whose trust covers ph's own: Claude Code asks for a folder
/// unless it, or one above it, has been trusted. In a repository it looks no
/// higher than the repository (seen with 2.1.357).
fn trusted() -> Option<String> {
    let file = format!("{}/.claude.json", folder("CLAUDE_CONFIG_DIR", home()));
    let known: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
    let dir = fs::canonicalize(client::dir()).unwrap_or_else(|_| client::dir().into());
    let top = dir.ancestors().position(|d| d.join(".git").exists()).unwrap_or(usize::MAX);
    dir.ancestors().take(top.saturating_add(1)).map(|d| d.to_string_lossy().into_owned()).find(|d| known["projects"][d]["hasTrustDialogAccepted"] == true)
}

fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()))
}

fn terminal() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

fn trust_step() -> String {
    format!("cd {} && claude     (say yes to its question, then /exit)", short(&client::dir()))
}

// ---- each piece ----

/// How a piece stands, and what there is to know of it.
fn state(p: Piece) -> (State, String) {
    look(p).unwrap_or_else(|e| (Differs, e))
}

fn look(p: Piece) -> Result<(State, String), String> {
    let no_zsh = || !std::env::var("SHELL").unwrap_or_default().ends_with("zsh") && fs::symlink_metadata(rc()).is_err();
    Ok(match p {
        Shader => {
            let conf = ours("ghostty.conf");
            match fs::read_to_string(&conf) {
                Err(_) => (Missing, format!("no {}", short(&conf))),
                Ok(t) if t == conf_text() && fs::read_to_string(shader()).is_ok_and(|t| t == fx::SHADER) => (Done, short(&shader())),
                Ok(_) => (Differs, format!("{} is from another ph", short(&conf))),
            }
        }
        Ghostty => match loaded_by(&ours("ghostty.conf"))? {
            Some(f) => (Done, told(&f)),
            None => (Missing, format!("no line in {}", told(&config()))),
        },
        Prompt => {
            let file = ours("prompt.zsh");
            match fs::read_to_string(&file) {
                Err(_) => (Missing, format!("no {}", short(&file))),
                Ok(t) if t == PROMPT => (Done, short(&file)),
                Ok(_) => (Differs, format!("{} is from another ph", short(&file))),
            }
        }
        Colours | Cdp | Tmux if no_zsh() => (NotApplicable, "you do not use zsh".into()),
        Colours => {
            let text = read(&rc())?;
            let last = |is: fn(&str) -> bool| text.lines().enumerate().filter(|l| is(l.1)).last().map(|l| l.0);
            match (last(sources), last(loads_p10k)) {
                (Some(us), Some(p10k)) if us < p10k => (Differs, format!("line {} of {} loads the colours before line {} loads powerlevel10k, which sets its own", us + 1, short(&rc()), p10k + 1)),
                (Some(_), _) => (Done, told(&rc())),
                _ => match rc_has(sources)? {
                    Some(f) => (Done, told(&f)),
                    None => (Missing, format!("no line in {}", told(&rc()))),
                },
            }
        }
        Cdp => match (rc_has(|l| l.contains("ph project"))?, rc_has(defines_cdp)?) {
            (Some(f), _) => (Done, told(&f)),
            (None, Some(f)) => (Differs, format!("you have a cdp of your own in {}", told(&f))),
            _ => (Missing, format!("no cdp in {}", told(&rc()))),
        },
        Tmux => match attaches(&read(&rc())?) {
            Attaches::No => (NotApplicable, format!("{} does not attach to tmux", short(&rc()))),
            Attaches::Outside => (Done, told(&rc())),
            Attaches::Change(c) => (Missing, format!("line {} of {} attaches to tmux inside a pane of ph too", c[0].0 + 1, told(&rc()))),
            Attaches::Unknown(i, l) => (Differs, format!("line {} of {} may attach to tmux inside a pane of ph, and is not one that ph setup knows how to change. Add a test of $PH_PANE to it yourself:\n  {}", i + 1, told(&rc()), l.trim())),
        },
        Neovim => {
            let file = format!("{}/after/plugin/ph.lua", nvim());
            match (read(&file)?, moves(Path::new(&nvim()), 4)) {
                _ if !Path::new(&nvim()).is_dir() => (NotApplicable, format!("no {}", short(&nvim()))),
                (t, _) if t == NVIM => (Done, short(&file)),
                (t, _) if t.starts_with("-- Written by `ph setup") => (Differs, format!("{} is from another ph", short(&file))),
                (_, Some(f)) => (Done, told(&f)),
                (t, None) if t.is_empty() => (Missing, format!("nothing in {} asks ph to move", short(&nvim()))),
                _ => (Differs, format!("{} is there and is not from ph setup", short(&file))),
            }
        }
        Notify => match notify::cli::installed() {
            Some(true) => (Done, short(&notify::cli::app())),
            Some(false) => (Differs, format!("{} is not the one that was built here", short(&notify::cli::app()))),
            None if notify::cli::built() => (Missing, format!("built, but not in {}", short(&client::dir()))),
            None => (Missing, "not built yet: run make helper in ph's repository, and this there".into()),
        },
        Trust => match trusted() {
            _ if !on_path("claude") => (NotApplicable, "claude is not on your PATH".into()),
            Some(d) => (Done, format!("{} is trusted, and with it all below it", short(&d))),
            None => (Missing, format!("Claude Code will ask in every new folder in {}", short(&ours("tmp")))),
        },
    })
}

/// What `apply` would do, for the question.
fn plan(p: Piece) -> String {
    let add = |file: &str, line: &str| format!("add to the end of {}:\n\n  {COMMENT}\n  {line}\n", told(file));
    match p {
        Shader => format!("write {} and {}", short(&shader()), short(&ours("ghostty.conf"))),
        Ghostty => add(&config(), &config_line()),
        Prompt => format!("write {}", short(&ours("prompt.zsh"))),
        Colours => add(&rc(), &source_line()) + "\n  At the end, because powerlevel10k sets its own colours when it is loaded.\n",
        Cdp => add(&rc(), CDP),
        Tmux => match read(&rc()).map(|t| attaches(&t)) {
            Ok(Attaches::Change(c)) => format!("change in {}:\n\n{}", told(&rc()), c.iter().map(|(i, l)| format!("  line {}, to: {}\n", i + 1, l.trim())).collect::<String>()),
            _ => String::new(),
        },
        Neovim => format!("write {}/after/plugin/ph.lua", short(&nvim())),
        Notify => format!("copy it to {} and start it once, so that macOS asks you whether it may send notifications", short(&notify::cli::app())),
        Trust => format!("start claude once in {}, where you say yes to its question and leave with /exit", short(&client::dir())),
    }
}

/// Do a piece. `asked`: he saw what it changes and said yes, so it may also
/// take the place of something of his own.
fn apply(p: Piece, asked: bool) -> Result<String, String> {
    let (state, about) = state(p);
    if state == NotApplicable {
        return Ok(format!("nothing to do: {about}\n"));
    }
    if p.flag() == "zshrc" {
        read(&rc())?; // what cannot be read cannot be judged
    }
    let there = |f: &str| format!("already there, not changed: {}\n", told(f));
    match p {
        Shader => {
            let mut said = put(&shader(), fx::SHADER)? + &put(&ours("ghostty.conf"), &conf_text())?;
            for old in shaders().iter().filter(|f| **f != shader()) {
                said += &delete(old)?;
            }
            Ok(said)
        }
        Ghostty => {
            let by_hand = |e| format!("{e}\nAdd this line to your Ghostty config yourself:\n\n  {}", config_line());
            if let Some(f) = loaded_by(&ours("ghostty.conf")).map_err(by_hand)? {
                return Ok(there(&f));
            }
            let why = if configs().1.len() > 1 { "Ghostty reads more than one config file; this is the last it reads.\n" } else { "" };
            append(&config(), &config_line()).map(|s| s + why).map_err(by_hand)
        }
        Prompt => put(&ours("prompt.zsh"), PROMPT),
        Colours => match state {
            Done => Ok(there(&rc())),
            Differs => match take(&rc(), &source_line())? {
                said if said.is_empty() => Err(format!("{about}. That line is your own: move it to the end")),
                said => append(&rc(), &source_line()).map(|a| said.clone() + &a).map_err(|e| said + &e),
            },
            _ => append(&rc(), &source_line()),
        },
        Cdp => match state {
            Done => Ok(there(&rc())),
            Differs if !asked => Ok(format!("not changed: {about}\nph setup asks whether ph's may take its place.\n")),
            _ => append(&rc(), CDP),
        },
        Tmux => {
            let text = read(&rc())?;
            let Attaches::Change(c) = attaches(&text) else { return if state == Done { Ok(there(&rc())) } else { Err(about) } };
            let new = |(i, l): (usize, &str)| c.iter().find(|c| c.0 == i).map_or(l.to_string(), |c| format!("{CHANGED}\n{}{}", c.1, if l.ends_with('\n') { "\n" } else { "" }));
            let changed = text.split_inclusive('\n').enumerate().map(new).collect::<String>();
            reaches_end(&changed)?;
            write(&rc(), &changed)?;
            Ok(format!("changed in {}:\n\n{}\n", told(&rc()), c.iter().map(|(_, l)| format!("  {CHANGED}\n  {}\n", l.trim())).collect::<String>()))
        }
        Neovim => {
            let file = format!("{}/after/plugin/ph.lua", nvim());
            match state {
                Done => Ok(format!("already there, not changed: {about}\n")),
                Differs if !read(&file)?.starts_with("-- Written by `ph setup") => Err(format!("{about}, so it stays as it is")),
                _ => put(&file, NVIM),
            }
        }
        Notify if state == Done => Ok(format!("already there, not changed: {about}\n")),
        Notify => notify::cli::install(notify::cli::BUILT, stopped).map(|s| s + "\nSigning it with your own identity is a step of its own, which uses your keychain: make helper-sign,\nand then ph setup --notify again.\n"),
        Trust if state == Done => Ok(format!("nothing to do: {about}\n")),
        Trust if !terminal() => Ok(format!("only you can do this, in a terminal, once:\n\n  {}\n", trust_step())),
        Trust => {
            let dir = client::dir();
            fs::create_dir_all(&dir).map_err(|e| format!("cannot make {dir}: {e}"))?;
            println!("starting claude in {}. Say yes to its question, then leave with /exit.", short(&dir));
            Command::new("claude").current_dir(&dir).status().map_err(|e| format!("cannot start claude: {e}"))?;
            match trusted() {
                Some(d) => Ok(format!("{} is trusted now, and with it all below it\n", short(&d))),
                None => Err(format!("{} is still not trusted. Once more, or by hand:\n\n  {}", short(&dir), trust_step())),
            }
        }
    }
}

/// Take a piece out, and what cannot be without it. Empty if there was nothing.
fn undo(p: Piece) -> Result<String, String> {
    match p {
        Shader => shaders().into_iter().chain([ours("ghostty.conf")]).map(|f| delete(&f)).collect(),
        Ghostty => {
            let mut said = String::new();
            for f in configs().1 {
                said += &take(&f, &config_line())?;
                if read(&f)?.lines().any(|l| loads(l, &ours("ghostty.conf"))) {
                    said += &format!("{} still loads {}, in a line of your own: take that out too\n", told(&f), short(&ours("ghostty.conf")));
                }
            }
            Ok(said)
        }
        Prompt => match rc_has(sources)? {
            // Without the file, that line is an error in every new pane.
            Some(f) => Ok(format!("{} is not deleted: {} loads it, in a line of your own. Take that out first\n", short(&ours("prompt.zsh")), told(&f))),
            None => delete(&ours("prompt.zsh")),
        },
        Colours => take(&rc(), &source_line()),
        Cdp => take(&rc(), CDP),
        Tmux => undo_tmux(),
        Neovim => {
            let file = format!("{}/after/plugin/ph.lua", nvim());
            if !read(&file)?.starts_with("-- Written by `ph setup") {
                return Ok(String::new());
            }
            let said = delete(&file)?;
            // The folders, if they were made for it: one with a file in it stays.
            let _ = fs::remove_dir(format!("{}/after/plugin", nvim())).and_then(|_| fs::remove_dir(format!("{}/after", nvim())));
            Ok(said)
        }
        Notify => match fs::remove_dir_all(notify::cli::app()) {
            Ok(()) => Ok(format!("deleted {}\n", short(&notify::cli::app()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("cannot delete {}: {e}", short(&notify::cli::app()))),
        },
        Trust => Ok(String::new()),
    }
}

// ---- the command ----

/// He pressed Ctrl-C. Nothing stops in the middle of a change: the piece in
/// hand is finished, or was not begun, and then we stop.
static STOPPED: AtomicBool = AtomicBool::new(false);

fn stopped() -> bool {
    STOPPED.load(Ordering::Relaxed)
}

extern "C" fn on_stop(_: libc::c_int) {
    STOPPED.store(true, Ordering::Relaxed);
}

fn catch_stop() {
    // SAFETY: sigaction with a handler that only stores to an atomic. No
    // SA_RESTART, so that the read of an answer ends too.
    unsafe {
        let mut a: libc::sigaction = std::mem::zeroed();
        a.sa_sigaction = on_stop as *const () as libc::sighandler_t;
        libc::sigaction(libc::SIGINT, &a, std::ptr::null_mut());
    }
}

/// A line that he types, or none at the end of the input or on Ctrl-C. Not
/// read_line, which goes on after a signal.
fn answer() -> Option<String> {
    let mut b = [0u8; 1024];
    // SAFETY: read into a local buffer.
    let n = unsafe { libc::read(0, b.as_mut_ptr().cast(), b.len()) };
    (n > 0 && !stopped()).then(|| String::from_utf8_lossy(&b[..n as usize]).trim().to_lowercase())
}

fn say(text: &str) {
    print!("{text}");
    let _ = std::io::stdout().flush();
}

/// `text` with every line after the first moved in under it.
fn under(text: &str, by: usize) -> String {
    text.trim_end().replace('\n', &format!("\n{:by$}", "")).replace(&format!("\n{:by$}\n", ""), "\n\n")
}

/// The command that does these pieces.
fn command(pieces: &[Piece]) -> String {
    let mut flags: Vec<String> = pieces.iter().map(|p| format!(" --{}", p.flag())).collect();
    flags.dedup();
    format!("ph setup{}", flags.concat())
}

/// What puts a piece right that is not: a flag, or his own hand.
fn fix(p: Piece, s: State) -> Option<String> {
    match (p, s) {
        (_, Done | NotApplicable) => None,
        (Cdp, Differs) => Some("ph setup (it asks whether ph's may take its place)".into()),
        (Tmux, Differs) => Some("by hand".into()),
        (Trust, _) => Some(format!("ph setup --trust, or {}", trust_step())),
        (Notify, _) if !notify::cli::built() => Some("make helper && ph setup --notify, in ph's repository".into()),
        _ => Some(command(&[p])),
    }
}

/// `ph setup --check`: how every piece stands. Changes nothing.
fn check() -> i32 {
    let mut left = Vec::new();
    for p in ALL {
        let (s, about) = state(p);
        let word = match s {
            Done => "done",
            Missing => "missing",
            Differs => "differs",
            NotApplicable => "not applicable",
        };
        println!("{:<14} {word:<15} {}", p.name(), under(&about, 31));
        if let Some(f) = fix(p, s) {
            println!("{:31}-> {f}", "");
            left.push(p);
        }
    }
    println!("\n{}", if left.is_empty() { "everything is set up".into() } else { format!("{} of {} to do. ph setup asks for each, and says first what it would change.", left.len(), ALL.len()) });
    0
}

/// Do these pieces, and first what they need. Says each as it is done, and
/// goes on after one that fails. When he is asked for one, what it needs is
/// only said if it was missing, and nothing is named again.
fn run(pieces: &[Piece], asked: bool) -> Vec<Piece> {
    let mut all: Vec<Piece> = Vec::new();
    for p in pieces.iter().flat_map(|p| [p.needs(), Some(*p)]).flatten() {
        if !all.contains(&p) {
            all.push(p);
        }
    }
    let mut failed = Vec::new();
    for p in all.into_iter().filter(|p| !asked || pieces.contains(p) || state(*p).0 != Done) {
        let name = if asked { String::new() } else { format!("{}\n", p.name()) };
        if stopped() {
            failed.push(p);
            continue;
        }
        match apply(p, asked) {
            Ok(said) => println!("{name}  {}\n", under(&said, 2)),
            Err(e) => {
                eprintln!("{name}  ph: {}\n", under(&e, 2));
                failed.push(p);
            }
        }
    }
    failed
}

/// What is left to do outside ph for these pieces to show.
fn next(done: &[Piece]) {
    if done.contains(&Shader) || done.contains(&Ghostty) {
        println!("{RELOAD}");
    }
    if done.iter().any(|p| matches!(p, Colours | Cdp | Tmux)) {
        println!("New shells have the new lines; exec zsh in one that is open.");
    }
    if done.contains(&Neovim) {
        println!("Neovim has its keys when it is started again.");
    }
}

/// `ph setup` in a terminal: one question for each piece that is not done.
fn walk() -> i32 {
    println!("What ph needs outside itself, one by one. Nothing is changed before you say yes.\nEnter takes the answer in capitals, Ctrl-C stops.\n");
    let (mut done, mut skipped, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    for p in ALL {
        let (s, about) = state(p);
        println!("{}: {}", p.name(), p.what());
        // A piece whose question makes no sense is only told.
        let hand = fix(p, s).filter(|_| (p, s) == (Tmux, Differs) || (p == Notify && !notify::cli::built()));
        if s == Done || s == NotApplicable {
            println!("  {}: {}\n", if s == Done { "done" } else { "not applicable" }, under(&about, 2));
            continue;
        }
        println!("  now: {}", under(&about, 2));
        if let Some(how) = hand {
            println!("  to do it: {how}\n");
            skipped.push(p);
            continue;
        }
        println!("  would {}", under(&plan(p), 2));
        // Yes for files of our own; no for his, and for what asks him more.
        let yes = matches!(p, Shader | Prompt);
        let answer = loop {
            say(if yes { "  do it? [Y/n] " } else { "  do it? [y/N] " });
            match answer().as_deref() {
                None => break None,
                Some("") => break Some(yes),
                Some("y" | "yes") => break Some(true),
                Some("n" | "no") => break Some(false),
                _ => println!("  y or n"),
            }
        };
        println!();
        match answer {
            None => {
                STOPPED.store(true, Ordering::Relaxed);
                break;
            }
            Some(false) => skipped.push(p),
            Some(true) => match run(&[p], true) {
                f if f.is_empty() => done.push(p),
                f => failed.extend(f),
            },
        }
        if stopped() {
            break;
        }
    }
    let names = |l: &[Piece]| l.iter().map(|p| p.name()).collect::<Vec<_>>().join(", ");
    if stopped() {
        println!("stopped. What was done is whole; ph setup goes on from here.");
    }
    println!("done now: {}", if done.is_empty() { "nothing".into() } else { names(&done) });
    for (what, l) in [("failed", &failed), ("skipped", &skipped)] {
        for p in l {
            println!("{what}: {:<14} later: {}", p.name(), fix(*p, state(*p).0).unwrap_or_else(|| command(&[*p])));
        }
    }
    next(&done);
    if stopped() { 130 } else { !failed.is_empty() as i32 }
}

fn undo_all(pieces: &[Piece]) -> i32 {
    // The line that needs a file goes before the file.
    let mut all: Vec<Piece> = ALL.into_iter().filter(|p| pieces.contains(p) || p.needs().is_some_and(|n| pieces.contains(&n))).collect();
    all.sort_by_key(|p| p.needs().is_none());
    let (mut said, mut code) = (false, 0);
    for p in all {
        match undo(p) {
            Ok(t) => {
                said |= !t.is_empty();
                say(&t);
            }
            Err(e) => {
                eprintln!("ph: {e}");
                (said, code) = (true, 1);
            }
        }
    }
    if !said {
        println!("nothing to take out");
    } else if pieces.contains(&Shader) || pieces.contains(&Ghostty) {
        println!("Reload Ghostty's config (cmd+shift+,) and ph draws with cells in new windows.");
    }
    if pieces.contains(&Trust) {
        println!("Trust in {} is Claude Code's own record, which ph does not touch.", short(&client::dir()));
    }
    code
}

pub fn main(a: &[String]) -> i32 {
    let wrong = |e: &str| {
        eprintln!("ph: {e}{USAGE}");
        2
    };
    let piece = |w: &str| -> Vec<Piece> { ALL.into_iter().filter(|p| p.flag() == w).collect() };
    catch_stop();
    match a.first().map(String::as_str) {
        None if terminal() => return walk(),
        None => return check(),
        Some("--check") if a.len() == 1 => return check(),
        Some("--undo") => {
            let named: Vec<Vec<Piece>> = a[1..].iter().map(|w| piece(w.trim_start_matches("--"))).collect();
            if let Some(i) = named.iter().position(Vec::is_empty) {
                return wrong(&format!("there is no piece {:?} to take out\n", a[i + 1]));
            }
            return undo_all(&if named.is_empty() { ALL.to_vec() } else { named.concat() });
        }
        _ => {}
    }
    let mut pieces = Vec::new();
    for w in a {
        match w.strip_prefix("--").map(piece) {
            _ if w == "--all" => pieces.extend(ALL),
            Some(p) if !p.is_empty() => pieces.extend(p),
            _ => return wrong(&format!("ph setup has no {w:?}\n")),
        }
    }
    let failed = run(&pieces, false);
    next(&pieces);
    if stopped() { 130 } else { !failed.is_empty() as i32 }
}

/// `ph look install` and `uninstall`, from before `ph setup`: the same pieces
/// as they did then. To go after one version.
pub fn old(a: &[String]) -> i32 {
    let words: Vec<&str> = a.iter().map(String::as_str).collect();
    let (pieces, now): (&[Piece], &str) = match words[..] {
        ["install"] => (&[Shader, Prompt, Ghostty], "ph setup --ghostty --prompt"),
        ["install", "--no-config"] => (&[Shader, Prompt], "ph setup --shader --prompt"),
        ["install", "--zshrc"] => (&[Shader, Prompt, Ghostty, Colours], "ph setup --ghostty --zshrc"),
        ["uninstall"] => (&[Shader, Prompt], "ph setup --undo ghostty shader prompt"),
        _ => {
            eprintln!("ph: use ph setup:\n{USAGE}");
            return 1;
        }
    };
    println!("use ph setup: this is now {now}\n");
    catch_stop();
    if words[0] == "uninstall" {
        return undo_all(pieces);
    }
    let failed = run(pieces, false);
    if !pieces.contains(&Ghostty) {
        println!("Your Ghostty config is not changed. ph setup --ghostty adds this line to its end:\n\n  {}\n", config_line());
    }
    if !pieces.contains(&Colours) && state(Colours).0 == Missing {
        println!("Your .zshrc is not changed. ph setup --zshrc adds this line to its end:\n\n  {}\n", source_line());
    }
    println!("{RELOAD}");
    !failed.is_empty() as i32
}

/// What to tell him on the status line when he attaches: something ph has is
/// not set up, so that it does not stay unseen. `other`: this window has the
/// shader of another ph.
pub fn hint(other: bool) -> Option<(&'static str, &'static str)> {
    if other && look(Shader).is_ok_and(|s| s.0 == Done) {
        return Some(("shader", "this window has an older one; reload Ghostty's config and open a new window"));
    }
    if other {
        return Some(("shader", "this window has that of another ph; run ph setup"));
    }
    (Path::new(&ours("prompt.zsh")).exists() && state(Colours).0 == Missing).then_some(("prompt", "your .zshrc does not load its colours; run ph setup"))
}
