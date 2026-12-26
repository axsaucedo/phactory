// `ph setup`: everything ph needs outside itself, in one place, by flags or by
// asking: the shader and the line in the Ghostty config, the prompt's colours
// and the lines in .zshrc, Neovim's keys, what his agents read about ph, the app
// that shows notifications, four hooks by which Claude Code says when it has ended
// a turn and which subagent asks, his own hook that shows them too, and the folder that Claude Code must
// trust. A profile is a word for some of its flags; what he chose is kept as
// flags too, in setup.conf. The configs are the owner's, so each is
// changed only when he says so, by whole lines under a comment that names this
// command (Claude Code's settings, which can have no comment, by four whole hooks), and every change is said and can be taken out again. Not here: what
// the shader is told (fx.rs), the app itself (notify/cli.rs), and what a logo is (marks.rs).
use crate::client;
use crate::fx;
use crate::lead;
use crate::marks;
use crate::notify;
use crate::proc;
use serde_json::Value;
use std::fs;
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const COMMENT: &str = "# Added by `ph setup`. `ph setup --undo` takes it out again.";
/// What ph wrote before there was `ph setup`, still in configs of then: a line under it is ours to take out.
const OLD_COMMENT: &str = "# Added by `ph look install`. `ph look uninstall` takes it out again.";
/// Loads the prompt's colours: in a pane of the staging copy those of the staging copy.
/// `||`, not `&&`: as the last line of a .zshrc that would leave a failure
/// behind in every other terminal, and his prompt shows those.
const SOURCE: &str = "[[ -z $PH_PANE ]] || source ${PH_DIR:-$HOME/.ph}/prompt.zsh";
/// The same from before the staging copy had colours of its own. It still counts.
const OLD_SOURCE: &str = "[[ -z $PH_PANE ]] || source ~/.ph/prompt.zsh";
const RETIRED: &str = "# `ph setup` switched the next line off: another one does the same. `ph setup --undo` puts it back.";
const CHANGED: &str = "# `ph setup` put the test of PH_PANE in the next line. `ph setup --undo` takes it out again.";
/// The function without `cdp()`: where cdp is an alias, that is a syntax error
/// that ends the .zshrc. The alias would win over the function, so it goes.
const CDP: &str = "unalias cdp 2>/dev/null; function cdp { local d; d=$(ph project) && cd \"$d\"; }";
const NVIM: &str = include_str!("../shell/nvim.lua");
const PROMPT: &str = include_str!("../shell/prompt.zsh");
const USAGE: &str = "ph setup [check | minimal | standard | full | mine | --again] [FLAG...]
  FLAG: --shader --ghostty --prompt --zshrc --neovim --agents --notify --hook --trust, or --all of them
        --sign or --ad-hoc, --notifications (with --notify), --hook=line or --hook=skip
        --zshrc-prompt --zshrc-cdp --zshrc-tmux (one line of --zshrc)
ph setup --phantom
ph setup --undo [shader ghostty prompt zshrc neovim agents notify hook] | phantom";
/// A word for some flags. What is in none of them: a cdp of his own is
/// replaced only by his yes, and the look's defaults are what ph has anyway.
const PROFILES: [(&str, &str); 3] = [
    ("minimal", "--shader --prompt"),
    ("standard", "--shader --ghostty --prompt --zshrc --neovim --agents"),
    ("full", "--shader --ghostty --prompt --zshrc --neovim --agents --notify --sign --notifications --hook=line --trust"),
];
/// Near the top of his own hook script: in a pane of ph it says nothing.
const GUARD: &str = "[ -n \"$PH_PANE\" ] && exit 0";
/// The section of a .zshrc that has sections.
const SECTION: &str = "phactory (ph)";
const AD_HOC: &str = "Signed ad hoc means signed by nobody: fine on the Mac it was built on, but software that guards\na company's Mac may stop it.";
const LEFT: &str = "\nWhat is left of ph is its programs, and ~/.ph with your settings, logs and temporary work. To be rid of all of it:

  ph kill-server      ends every pane
  make uninstall      in ph's repository: takes out what make install put there
  rm -rf ~/.ph        look first at ~/.ph/kept and ~/.ph/tmp, where work of yours may be";
const RELOAD: &str = "The first time: reload Ghostty's config (cmd+shift+,), open a new window and run ph in it.\nAfter that ph does it by itself: a window with an older shader gets this one when ph starts in it.";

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
    Agents,
    Notify,
    Hook,
    Trust,
}
use Piece::*;

const ALL: [Piece; 11] = [Shader, Ghostty, Prompt, Colours, Cdp, Tmux, Neovim, Agents, Notify, Hook, Trust];

/// How to do a piece, where there is more than one way.
#[derive(Default)]
struct How {
    /// Sign the app for notifications with his identity. None: ask, if we can.
    sign: Option<bool>,
    banners: bool,
    /// `line` or `skip`. None: ask, if we can.
    hook: Option<String>,
    /// He has said that ph's cdp may take the place of his own.
    replace: bool,
}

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
            Agents => "agents",
            Notify => "notify",
            Hook => "hook",
            Trust => "trust",
        }
    }

    /// The pieces that a flag without its dashes means.
    fn named(word: &str) -> Vec<Piece> {
        ALL.into_iter().filter(|p| p.flag() == word || p.name().replace(' ', "-") == word).collect()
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
            Agents => "Claude Code, Codex and Copilot know that they are in ph, and how to use it",
            Notify => "the app that shows a notification when an agent needs you",
            Hook => "one notification, not two, when Claude Code needs you and a hook of yours says so as well",
            Trust => "Claude Code trusts the new folders of the quick prompt",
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

/// Whether ph is told to live elsewhere than in `~/.ph`, as the staging copy and
/// a test are. Setup then writes in that folder and nowhere else: his own
/// configs belong to the real ph.
fn apart() -> bool {
    client::dir().trim_end_matches('/') != format!("{}/.ph", home())
}

fn kept_out(p: Piece) -> bool {
    apart() && !matches!(p, Shader | Prompt)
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

/// Where the copy of a file of his is, as it was before ph changed it: beside it, where he
/// finds it without ph, and beside the link if it is one, not in the repository that has his configs.
fn copy_of(path: &str) -> String {
    format!("{path}.before-ph")
}

/// Change a file of his. The first time a copy of it is made, and never written over.
/// Says where that is. None of a file that has something of ph in it already: that is not
/// as it was before, and ph may have made it.
fn change(path: &str, text: &str) -> Result<String, String> {
    let copy = copy_of(path);
    let had = fs::symlink_metadata(&copy).is_ok();
    let now = read(path)?;
    let first = !had && fs::metadata(path).is_ok() && !["Added by `ph ", RETIRED, CHANGED, "ph hook"].iter().any(|m| now.contains(m));
    if first {
        fs::copy(path, &copy).map_err(|e| {
            let _ = fs::remove_file(&copy);
            format!("not changed: cannot make a copy of {} first: {e}", short(path))
        })?;
    }
    write(path, text)?;
    let locked = if fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) { "it is read-only, and was changed all the same\n" } else { "" };
    Ok(locked.to_string() + &match (first, had) {
        (true, _) => format!("a copy of it as it was: {}\n\n", short(&copy)),
        // From an earlier piece, an earlier setup or himself: ph cannot tell what is in it.
        (_, true) => format!("no new copy of it: there is one from before, which stays: {}\n\n", short(&copy)),
        _ => String::new(),
    })
}

/// Every file of his that a piece may change.
fn his_files() -> Vec<String> {
    if apart() {
        return Vec::new();
    }
    let told = instructions();
    let other = told.iter().filter_map(|f| f.strip_suffix("AGENTS.override.md").map(|d| format!("{d}AGENTS.md"))).collect::<Vec<_>>();
    [rc()].into_iter().chain(all_configs()).chain(told).chain(other).chain(settings()).chain(own_hooks().scripts).collect()
}

/// After an undo: `was` is what the file said before it. A copy that is no longer needed
/// goes, and so does a file that is there only because ph made it.
fn tidy(file: &str, was: &str, whole: bool) -> Result<String, String> {
    let (now, copy) = (read(file)?, copy_of(file));
    // Settings that ph made, or that were empty, are left with this.
    let blank = |t: &str| t.trim().is_empty() || (whole && t.trim() == "{}");
    if fs::symlink_metadata(&copy).is_ok() {
        let first = read(&copy)?;
        if now != first && !(blank(&now) && first.trim().is_empty()) {
            return Ok(if whole { format!("{} has changes of your own since ph setup, so the copy from before stays: {}\n", short(file), short(&copy)) } else { String::new() });
        }
        if now != first || fs::metadata(file).is_err() {
            write(file, &first)?;
        }
        return delete(&copy);
    }
    if now == was || !blank(&now) || !fs::symlink_metadata(file).is_ok_and(|m| m.is_file()) {
        return Ok(String::new());
    }
    let said = delete(file)?;
    if let Some(dir) = file.strip_suffix("/ghostty/config") {
        // Only if they are empty.
        let _ = fs::remove_dir(format!("{dir}/ghostty")).and_then(|_| fs::remove_dir(dir));
    }
    Ok(said)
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

/// Change the lines of `text`. A file that ended without a newline ends
/// without one after it too: by that alone it can be given back as it was.
fn edit(text: &str, change: impl FnOnce(&mut Vec<String>)) -> String {
    // Not lines(), which would drop the \r of a file that has them.
    let whole = text.strip_suffix('\n').unwrap_or(text);
    let mut lines: Vec<String> = if text.is_empty() { Vec::new() } else { whole.split('\n').map(str::to_string).collect() };
    change(&mut lines);
    let end = if lines.is_empty() || !(text.is_empty() || text.ends_with('\n')) { "" } else { "\n" };
    lines.join("\n") + end
}

/// `text` with our comment and `line` in it, and where they are.
fn with_line(file: &str, text: &str, line: &str) -> (String, String) {
    let place = if file == rc() { place(text, line) } else { Place::end() };
    let new = edit(text, |lines| {
        let at = place.at.min(lines.len());
        lines.splice(at..at, place.before.into_iter().chain([COMMENT.into(), line.into()]).chain(place.after));
    });
    (new, place.said)
}

/// Add our comment and `line` to a file of his: at its end, or in a .zshrc
/// where they belong.
fn append(file: &str, line: &str) -> Result<String, String> {
    let (new, place) = with_line(file, &read(file)?, line);
    if file == rc() {
        reaches_end(&new)?;
    }
    let copy = change(file, &new)?;
    Ok(format!("added {place} {}:\n\n  {COMMENT}\n  {line}\n\n{copy}", told(file)))
}

/// Take our comment and `line` out of a file of his, and our section with
/// them if nothing else is in it.
fn take(file: &str, line: &str) -> Result<String, String> {
    let text = read(file)?;
    let lines: Vec<&str> = text.lines().collect();
    let Some(i) = lines.windows(2).position(|w| [COMMENT, OLD_COMMENT].contains(&w[0]) && w[1] == line) else { return Ok(String::new()) };
    let new = edit(&text, |lines| {
        let comment = lines[i].clone();
        lines.drain(i..i + 2);
        let heads = headers(lines);
        let Some(h) = heads.iter().position(|h| h.title == SECTION && h.at < i).filter(|h| comment == COMMENT && heads.get(h + 1).is_none_or(|n| n.at >= i)) else { return };
        let (at, end) = (heads[h].at, heads.get(h + 1).map_or(lines.len(), |n| n.at));
        if lines[at + 3..end].iter().any(|l| !l.trim().is_empty()) {
            // The blank line that came with it.
            if lines[i - 1].is_empty() {
                lines.remove(i - 1);
            }
        } else if end == lines.len() {
            lines.drain(at - (at > 0 && lines[at - 1].is_empty()) as usize..);
        } else {
            lines.drain(at..end);
        }
    });
    write(file, &new)?;
    Ok(format!("took out of {}:\n\n  {}\n  {line}\n\n", told(file), lines[i]))
}

// ---- Ghostty ----

/// The config files Ghostty reads, in its order (`loadDefaultFiles` in its
/// Config.zig, 1.4.0). It skips one that is missing or empty.
fn all_configs() -> [String; 4] {
    let home = home();
    let xdg = folder("XDG_CONFIG_HOME", format!("{home}/.config"));
    let first = format!("{xdg}/ghostty/config");
    let app = format!("{home}/Library/Application Support/com.mitchellh.ghostty/config");
    [first.clone(), format!("{first}.ghostty"), app.clone(), format!("{app}.ghostty")]
}

/// The first of them, and those that are there.
fn configs() -> (String, Vec<String>) {
    let all = all_configs();
    (all[0].clone(), all.into_iter().filter(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)).collect())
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
    let ours = |n: &str| n == "phactory.glsl" || n.strip_prefix("phactory-").and_then(|n| n.strip_suffix(".glsl")).map(|n| n.strip_suffix("-bars").unwrap_or(n)).is_some_and(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    let mut found: Vec<String> = fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| ours(n)).map(|n| format!("{dir}/{n}")).collect();
    found.sort();
    found
}

/// Those of this build, where they go and what is in them.
fn our_shaders() -> [(String, String); 2] {
    fx::shaders().map(|(name, text)| (ours(&name), text))
}

/// Ghostty takes these two for tabs of its own, also while it has only one. Taking that
/// away (`unbind`) is not enough: a key that is nothing to Ghostty goes on to AppKit, whose
/// windows with tabs keep these two for themselves, and no program sees them. So they are
/// bound, to what every key does anyway, and `unconsumed` has Ghostty send the key as well.
/// Not `ignore`, which sends nothing.
const TAB_KEYS: &str = "keybind = unconsumed:ctrl+tab=scroll_to_bottom\nkeybind = unconsumed:ctrl+shift+tab=scroll_to_bottom\n";

const TAB_NOTE: &str = "It gives ctrl+tab and ctrl+shift+tab to ph, for its tabs. For Ghostty's own cmd+shift+] and cmd+shift+[ stay.";

/// The file that loads the shader. PH_SHADER comes with it into every window
/// that has it: by that a client knows (client.rs), and by its value, which
/// one. The same value is in the shader's name: Ghostty means to load its
/// shaders again on a reload only when their names changed. 1.4 loads them
/// always, because it compares where the names are in memory, and we should not
/// depend on that.
///
/// Ours needs no animation loop: the daemon's numbers ask for a picture whenever
/// something moves. With the loop, which Ghostty has on by default for any
/// shader, the window in front is drawn anew every 8 ms for nothing. A shader
/// of his own may need it, and what he wrote about it himself stays.
fn conf_text() -> String {
    let head = "# Written by `ph setup`, and written over by the next one.\n";
    // The staging window takes his own shaders back, so there it is always off.
    let still = if !client::staging() && configs().1.iter().any(|f| has_shaders(f, 0)) { "" } else { "custom-shader-animation = false\n" };
    let shaders = our_shaders().map(|s| format!("custom-shader = {}\n", s.0)).concat();
    let ours = format!("{shaders}{still}{TAB_KEYS}env = PH_SHADER={}\n", fx::shader_id());
    if !client::staging() {
        return format!("{head}{ours}");
    }
    // The Ghostty that `ph --dev` opens reads his config and then this. Its
    // command is the staging copy and no shell, so his .zshrc, which may attach to the
    // real ph, does not run. It must not bring back his windows, or save over them.
    let exe = std::env::current_exe().unwrap_or_default();
    format!(
        "{head}# Only for the window of `ph --dev`, after your own config: an empty value takes back what that set.\ncustom-shader =\n{ours}env = PH_DIR={}\ninitial-command =\ncommand = direct:{} attach\nwindow-save-state = never\nquit-after-last-window-closed = true\n",
        client::dir(),
        exe.display()
    )
}

/// Whether a Ghostty config, or one that it loads, has shaders of his own or
/// says when they are drawn. Ours is not one of them.
fn has_shaders(file: &str, deep: u8) -> bool {
    let dir = file.rsplit_once('/').map_or("", |f| f.0);
    fs::read_to_string(file).unwrap_or_default().lines().filter_map(|l| l.split_once('=')).any(|(key, value)| {
        let value = value.trim().trim_matches('"').trim_start_matches('?').trim_matches('"');
        match key.trim() {
            "custom-shader" | "custom-shader-animation" => !value.is_empty(),
            "config-file" if deep < 4 && value != ours("ghostty.conf") && value != short(&ours("ghostty.conf")) => {
                let path = value.strip_prefix("~/").map_or_else(|| if value.starts_with('/') { value.into() } else { format!("{dir}/{value}") }, |r| format!("{}/{r}", home()));
                has_shaders(&path, deep + 1)
            }
            _ => false,
        }
    })
}

// ---- .zshrc ----

/// The file zsh reads for every shell he types in.
fn rc() -> String {
    format!("{}/.zshrc", folder("ZDOTDIR", home()))
}

fn comment(line: &str) -> bool {
    line.trim_start().starts_with('#')
}

/// The words of a line of shell, without quotes, as paths from his home.
fn words(line: &str) -> impl Iterator<Item = String> {
    line.split(|c: char| c.is_whitespace() || "\"';()".contains(c)).map(|w| ["~/", "$HOME/", "${HOME}/"].iter().find_map(|h| w.strip_prefix(h)).map_or(w.into(), |r| format!("{}/{r}", home())))
}

/// The header of a section, as many a .zshrc has them: a title between two
/// lines of `#`, or of `# ----`.
struct Header {
    at: usize,
    title: String,
}

fn headers<S: AsRef<str>>(lines: &[S]) -> Vec<Header> {
    let rule = |l: &str| l.strip_prefix('#').map(str::trim).is_some_and(|r| r.len() >= 8 && "#=-*~".contains(|c| r.chars().all(|d| c == d)));
    let title = |l: &str| l.strip_prefix('#').map(str::trim).filter(|t| t.contains(char::is_alphanumeric) && !t.ends_with('#')).map(str::to_string);
    let l = |i: usize| lines[i].as_ref();
    (0..lines.len().saturating_sub(2)).filter(|&i| rule(l(i)) && l(i) == l(i + 2)).filter_map(|at| Some(Header { at, title: title(l(at + 1))? })).collect()
}

/// The statements of a script that stand on their own, as their first and last
/// line: a line, or an `if` to its `fi`. None if we cannot tell them apart.
fn statements(lines: &[&str]) -> Vec<(usize, usize)> {
    let (mut all, mut depth, mut goes_on) = (Vec::<(usize, usize)>::new(), 0, false);
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| !l.trim().is_empty() && !comment(l)) {
        match all.last_mut() {
            Some(last) if depth > 0 || goes_on => last.1 = i,
            _ => all.push((i, i)),
        }
        let words: Vec<&str> = l.split(|c: char| c.is_whitespace() || c == ';').filter(|w| !w.is_empty()).collect();
        let closed = words.iter().any(|w| matches!(*w, "fi" | "done" | "esac"));
        depth += (matches!(words.first(), Some(&("if" | "for" | "while" | "until" | "case" | "select"))) && !closed) as i32;
        depth += l.trim_end().ends_with(['{', '(']) as i32;
        depth -= (matches!(words.first(), Some(&("fi" | "done" | "esac"))) || l.trim_start().starts_with(['}', ')'])) as i32;
        goes_on = ["\\", "&&", "||", "|"].iter().any(|e| l.trim_end().ends_with(e));
    }
    if depth == 0 { all } else { Vec::new() }
}

/// Where a line goes in a .zshrc: before the line `at`, with a header or a
/// blank line round it.
struct Place {
    at: usize,
    before: Vec<String>,
    after: Vec<String>,
    said: String,
}

impl Place {
    fn end() -> Place {
        Place { at: usize::MAX, before: Vec::new(), after: Vec::new(), said: "to the end of".into() }
    }
}

/// Not after what may never return: a last line that starts tmux, or a last
/// section that does or is called "Wrap Up". In a file with sections our lines
/// have one of their own, whose header looks like the others.
fn place(text: &str, line: &str) -> Place {
    let lines: Vec<&str> = text.lines().collect();
    let heads = headers(&lines);
    // The colours go after powerlevel10k, whatever else there is.
    let p10k = lines.iter().rposition(|l| sources(line) && loads_p10k(l));
    let fits = |at: &usize| p10k.is_none_or(|p| p < *at);
    if let Some(h) = heads.iter().position(|h| h.title == SECTION) {
        let end = heads.get(h + 1).map_or(lines.len(), |n| n.at);
        let at = 1 + lines[..end].iter().rposition(|l| !l.trim().is_empty()).unwrap_or(0);
        if fits(&at) {
            return Place { at, before: vec![String::new()], after: Vec::new(), said: format!("to the section \"{SECTION}\" of") };
        }
    }
    let leaves = |s: &(usize, usize)| {
        let first = lines[s.0].trim_start();
        let later = first.contains("()") || first.starts_with("function ") || first.starts_with("alias ");
        !later && lines[s.0..=s.1].iter().any(|l| !comment(l) && (starts_tmux(l).is_some() || l.trim_start().starts_with("exec ") || l.contains("&& exec ")))
    };
    let all = statements(&lines);
    let last = heads.last().filter(|h| heads.len() > 1 && h.title != SECTION);
    let Some(last) = last else {
        // With the comment above it.
        let at = all.last().filter(|s| leaves(s)).map(|s| s.0 - lines[..s.0].iter().rev().take_while(|l| comment(l)).count()).filter(fits);
        return at.map_or(Place::end(), |at| Place { at, said: "before the line that starts tmux in".into(), ..Place::end() });
    };
    let title = lines[last.at + 1];
    let title = format!("{}{SECTION}", &title[..title.find(char::is_alphanumeric).unwrap_or(1)]);
    let mut before = vec![lines[last.at].to_string(), title, lines[last.at].to_string(), String::new()];
    let wraps = last.title.to_lowercase().replace([' ', '-'], "").contains("wrapup");
    if fits(&last.at) && (wraps || all.iter().any(|s| s.0 > last.at && leaves(s))) {
        return Place { at: last.at, before, after: vec![String::new()], said: format!("in a section of its own, \"{SECTION}\", before \"{}\" in", last.title) };
    }
    before.insert(0, String::new());
    Place { before, said: format!("in a section of its own, \"{SECTION}\", at the end of"), ..Place::end() }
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
    !comment(line) && words(&line.replace("${PH_DIR:-$HOME/.ph}", &client::dir())).any(|w| w == prompt)
}

/// The old line that loads the colours, by its number from 0, if the new one is there too.
fn doubled(text: &str) -> Option<usize> {
    let new = text.lines().any(|l| sources(l) && l.contains("${PH_DIR:-"));
    text.lines().position(|l| new && l.starts_with(OLD_SOURCE))
}

/// Take the old line out if it is ours, else switch it off, so that `--undo` can put it back.
fn retire(at: usize) -> Result<String, String> {
    let said = take(&rc(), OLD_SOURCE)?;
    if !said.is_empty() {
        return Ok(said);
    }
    let new = edit(&read(&rc())?, |lines| {
        lines[at].insert_str(0, "# ");
        lines.insert(at, RETIRED.into());
    });
    reaches_end(&new)?;
    let copy = change(&rc(), &new)?;
    Ok(format!("switched off in {}:\n\n  {RETIRED}\n  # {OLD_SOURCE}\n\n{copy}", told(&rc())))
}

fn undo_colours() -> Result<String, String> {
    let said = take(&rc(), SOURCE)? + &take(&rc(), OLD_SOURCE)?;
    let text = read(&rc())?;
    let new = text.replace(&format!("{RETIRED}\n# {OLD_SOURCE}"), OLD_SOURCE);
    if new == text {
        return Ok(said);
    }
    write(&rc(), &new)?;
    Ok(said + &format!("put back in {}:\n\n  {OLD_SOURCE}\n\n", told(&rc())))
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

// ---- what agents read ----

const BEGIN: &str = "<!-- Added by `ph setup --agents`. `ph setup --undo agents` takes it out again. -->";
const END: &str = "<!-- /ph -->";
/// A few lines that every session has from its start, and no copy of the skill:
/// that comes from the ph that runs, so it is never out of date. A skill in the
/// tools' own folders is not always looked at (Codex lists only its name).
const ABOUT: &str = "When the environment variable PH_PANE is set, you run in a pane of ph, a terminal multiplexer for agents. Use the `ph` command, and not tmux, to open panes or tabs, run something beside you, start other agents and wait for them, read or type into another pane, see which agent is blocked or done, or find and resume a past session. Run `ph skill` before the first of these: it prints every command and how to use them.";

/// The instructions that each agent he has reads in every project, whether they
/// are there or not. Codex reads one of two.
fn instructions() -> Vec<String> {
    let home = home();
    let dir = |var: &str, name: &str| Some(folder(var, format!("{home}/{name}"))).filter(|d| Path::new(d).is_dir());
    let codex = |d: String| {
        let over = format!("{d}/AGENTS.override.md");
        if fs::metadata(&over).is_ok_and(|m| m.len() > 0) { over } else { format!("{d}/AGENTS.md") }
    };
    let claude = dir("CLAUDE_CONFIG_DIR", ".claude").map(|d| format!("{d}/CLAUDE.md"));
    claude.into_iter().chain(dir("CODEX_HOME", ".codex").map(codex)).chain(dir("COPILOT_HOME", ".copilot").map(|d| format!("{d}/copilot-instructions.md"))).collect()
}

/// Where our lines are in a file of his, the two marks included.
fn section(text: &str) -> Option<(usize, usize)> {
    let lines: Vec<&str> = text.split('\n').map(|l| l.trim_end_matches('\r')).collect();
    let from = lines.iter().position(|l| *l == BEGIN)?;
    Some((from, from + lines[from..].iter().position(|l| *l == END)?))
}

/// Whether he has them there as this ph writes them. None: not at all.
fn knows(file: &str) -> Result<Option<bool>, String> {
    let text = read(file)?;
    match section(&text) {
        None if text.contains(BEGIN) => Err(format!("{} has the first line of what ph setup adds and not the last, {END}. Put that back, or take the rest out", told(file))),
        s => Ok(s.map(|(a, b)| text.split('\n').skip(a + 1).take(b - a - 1).eq([ABOUT]))),
    }
}

fn tell(file: &str) -> Result<String, String> {
    let new = [BEGIN, ABOUT, END].map(String::from);
    let had = knows(file)?;
    if had == Some(true) {
        return Ok(format!("already there, not changed: {}\n", told(file)));
    }
    let text = read(file)?;
    let copy = change(file, &edit(&text, |lines| match section(&text) {
        Some((a, b)) => drop(lines.splice(a..=b, new)),
        None => {
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.extend(new);
        }
    }))?;
    Ok(format!("{} {}:\n\n  {ABOUT}\n\n{copy}", if had.is_some() { "changed in" } else { "added to the end of" }, told(file)))
}

fn untell(file: &str) -> Result<String, String> {
    let text = read(file)?;
    let Some((a, b)) = section(&text) else { return Ok(String::new()) };
    let new = edit(&text, |lines| {
        // With the blank line that came with it.
        let a = a - (a > 0 && lines[a - 1].is_empty()) as usize;
        lines.drain(a..=b);
    });
    // One that has nothing else was made for it, unless a link of his leads there.
    if new.is_empty() && fs::symlink_metadata(file).is_ok_and(|m| m.is_file()) {
        return delete(file);
    }
    write(file, &new)?;
    Ok(format!("took ph's lines out of {}\n", told(file)))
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

/// Claude Code reports `working` while anything runs behind it, also when it has
/// ended its turn, and also of a subagent that waits for a permission. It says nothing of
/// a prompt of its sandbox. These events
/// tell ph (client.rs, `hook`). In the
/// background, so that a turn never waits for us; nothing outside a pane.
const TURNS: [&str; 4] = ["UserPromptSubmit", "Stop", "PermissionRequest", "Notification"];
const TELL: &str = r#"{"hooks": [{"type": "command", "command": "[ -z \"$PH_PANE\" ] || ph hook || true", "async": true, "timeout": 10}]}"#;

/// Claude Code's settings, if he has Claude Code and this is the real ph.
fn settings() -> Option<String> {
    let dir = folder("CLAUDE_CONFIG_DIR", format!("{}/.claude", home()));
    (!apart() && Path::new(&dir).is_dir()).then(|| format!("{dir}/settings.json"))
}

/// A member of an object or an array in a JSON text, and where it is.
struct Member {
    key: String,
    start: usize,
    value: usize,
    end: usize,
}

/// The members of the object or array that begins at `at`. His settings are
/// changed as text, since written anew they would lose how he laid them out.
/// The text has been parsed as JSON before.
fn members(t: &str, at: usize) -> Vec<Member> {
    let skip = |i: usize| i + t[i..].len() - t[i..].trim_start().len();
    let end_of = |i: usize| {
        let mut one = serde_json::Deserializer::from_str(&t[i..]).into_iter::<serde::de::IgnoredAny>();
        one.next();
        i + one.byte_offset()
    };
    let (mut all, mut i) = (Vec::new(), skip(at + 1));
    while !t[i..].starts_with(['}', ']']) {
        let start = i;
        let mut key = String::new();
        if t[at..].starts_with('{') {
            let end = end_of(i);
            key = serde_json::from_str(&t[i..end]).unwrap_or_default();
            i = skip(skip(end) + 1);
        }
        let end = end_of(i);
        all.push(Member { key, start, value: i, end });
        i = skip(end);
        i = if t[i..].starts_with(',') { skip(i + 1) } else { i };
    }
    all
}

/// Put `new` last in the object or array at `at`, laid out as its others are.
fn insert(t: &mut String, at: usize, new: &str) {
    let all = members(t, at);
    match (all.first(), all.last()) {
        (Some(first), Some(last)) => t.insert_str(last.end, &format!(",{}{new}", &t[at + 1..first.start])),
        _ => t.insert_str(at + 1, new),
    }
}

/// Take member `i` out, with its comma.
fn remove(t: &mut String, at: usize, i: usize) {
    let all = members(t, at);
    let from = if i > 0 { all[i - 1].end } else if all.len() > 1 { all[0].start } else { at + 1 };
    let to = if i == 0 && all.len() > 1 { all[1].start } else { all[i].end };
    t.replace_range(from..to, "");
}

/// Where the settings begin, once it is sure that they are what we can change.
fn root(file: &str, t: &str) -> Result<usize, String> {
    let v: Value = serde_json::from_str(t).map_err(|e| format!("{} is no JSON: {e}", told(file)))?;
    let odd = v.get("hooks").is_some_and(|h| !h.is_object() || TURNS.iter().any(|e| h.get(e).is_some_and(|g| !g.is_array())));
    if !v.is_object() || odd {
        return Err(format!("the hooks in {} are not laid out as Claude Code has them", told(file)));
    }
    Ok(t.len() - t.trim_start().len())
}

fn member(t: &str, at: usize, key: &str) -> Option<(usize, Member)> {
    members(t, at).into_iter().enumerate().find(|m| m.1.key == key)
}

/// The place of our hook among those of an event.
fn ours_in(t: &str, list: usize) -> Option<usize> {
    let is = |v: &Value| v["hooks"].as_array().is_some_and(|h| h.len() == 1 && h[0]["command"].as_str().is_some_and(|c| c.contains("ph hook")));
    members(t, list).iter().position(|m| serde_json::from_str(&t[m.value..m.end]).is_ok_and(|v| is(&v)))
}

/// The settings with our hooks, and with those that were missing in a list.
fn with_hooks(file: &str) -> Result<(String, Vec<&'static str>), String> {
    let mut t = read(file)?;
    if t.trim().is_empty() {
        t = "{}\n".into();
    }
    let top = root(file, &t)?;
    let mut new = Vec::new();
    for event in TURNS {
        if member(&t, top, "hooks").is_none() {
            insert(&mut t, top, "\"hooks\": {}");
        }
        let hooks = member(&t, top, "hooks").map_or(top, |m| m.1.value);
        match member(&t, hooks, event) {
            Some((_, m)) if ours_in(&t, m.value).is_some() => continue,
            Some((_, m)) => insert(&mut t, m.value, TELL),
            None => insert(&mut t, hooks, &format!("\"{event}\": [{TELL}]")),
        }
        new.push(event);
    }
    Ok((t, new))
}

/// What Claude Code does not tell ph yet: empty if nothing is missing.
fn untold() -> Result<String, String> {
    let Some(file) = settings() else { return Ok(String::new()) };
    let (_, new) = with_hooks(&file)?;
    let what = match new[..] {
        ["Notification"] => "that a prompt of Claude Code's sandbox waits for you",
        ["PermissionRequest", ..] => "which subagent of Claude Code waits for you",
        _ => "that Claude Code waits for you while something runs behind it",
    };
    Ok(if new.is_empty() { String::new() } else { format!("no hook of ph in {}, so ph cannot tell {what}", told(&file)) })
}

fn hear() -> Result<String, String> {
    let Some(file) = settings() else { return Ok(String::new()) };
    let (text, new) = with_hooks(&file)?;
    if new.is_empty() {
        return Ok(format!("already there, not changed: {}\n", told(&file)));
    }
    let copy = change(&file, &text)?;
    Ok(format!("added to the hooks {} in {}:\n\n  {TELL}\n\n{copy}", new.join(" and "), told(&file)))
}

fn unhear() -> Result<String, String> {
    let Some(file) = settings() else { return Ok(String::new()) };
    let was = read(&file)?;
    // What is no JSON has nothing of ours that we could find.
    let Ok(top) = root(&file, &was) else { return Ok(String::new()) };
    let mut t = was.clone();
    for event in TURNS {
        let Some((h, hooks)) = member(&t, top, "hooks") else { break };
        let Some((e, list)) = member(&t, hooks.value, event) else { continue };
        let Some(i) = ours_in(&t, list.value) else { continue };
        remove(&mut t, list.value, i);
        if members(&t, list.value).is_empty() {
            remove(&mut t, hooks.value, e);
        }
        if members(&t, hooks.value).is_empty() {
            remove(&mut t, top, h);
        }
    }
    if t == was {
        return Ok(String::new());
    }
    write(&file, &t)?;
    Ok(format!("took ph's hooks out of {}\n", told(&file)))
}

/// What shows him a notification when Claude Code waits or has finished.
#[derive(Default)]
struct Own {
    /// Shell scripts, where a line can stop it.
    scripts: Vec<String>,
    /// Anything else: a command in the settings itself, or another language.
    others: Vec<String>,
}

/// The hooks in Claude Code's settings for those two events, followed to their
/// scripts. A hook that does something else on them does not count.
fn own_hooks() -> Own {
    let shows = |t: &str| t.lines().any(|l| !comment(l) && ["terminal-notifier", "display notification", "notify-send", "alerter ", "growlnotify"].iter().any(|w| l.contains(w)));
    let file = format!("{}/settings.json", folder("CLAUDE_CONFIG_DIR", format!("{}/.claude", home())));
    let set: Value = fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut own = Own::default();
    for h in ["Notification", "Stop"].iter().flat_map(|e| list(&set["hooks"][e])).flat_map(|g| list(&g["hooks"])) {
        let command = h["command"].as_str().unwrap_or("");
        if shows(command) {
            own.others.push(command.into());
            continue;
        }
        for f in words(command).filter(|w| w.starts_with('/')) {
            let Some(text) = fs::read_to_string(&f).ok().filter(|t| t.len() < 256 << 10 && shows(t)) else { continue };
            let first = text.lines().next().unwrap_or("");
            let shell = if first.starts_with("#!") { first.split_whitespace().any(|w| w.trim_start_matches("#!").rsplit('/').next().is_some_and(|p| matches!(p, "sh" | "bash" | "zsh" | "dash"))) } else { f.ends_with("sh") };
            if shell { own.scripts.push(f) } else { own.others.push(f) }
        }
    }
    for l in [&mut own.scripts, &mut own.others] {
        l.sort();
        l.dedup();
    }
    own
}

impl Own {
    fn names(&self) -> String {
        self.scripts.iter().chain(&self.others).map(|f| short(f)).collect::<Vec<_>>().join(" and ")
    }

    /// Whether all of it says nothing in a pane of ph.
    fn silent(&self) -> bool {
        self.others.is_empty() && !self.scripts.is_empty() && self.scripts.iter().all(|f| guarded(f))
    }
}

fn guarded(script: &str) -> bool {
    read(script).is_ok_and(|t| t.lines().any(|l| !comment(l) && l.contains("PH_PANE") && l.contains("exit")))
}

fn hook_state() -> (State, String) {
    let (own, on, skip) = (own_hooks(), notify::cli::setting("mode") == "on", notify::cli::setting("hook") == "skip");
    let names = own.names();
    match (on, own.silent(), skip) {
        _ if names.is_empty() => (NotApplicable, "no hook of yours for Claude Code shows a notification".into()),
        (true, true, false) => (Done, format!("{names} says nothing in ph, so ph's notification is the only one")),
        (true, false, true) => (Done, format!("ph leaves Claude Code's questions and ends to {names} (ph notify hook=skip)")),
        (true, false, false) => (Missing, format!("{names} shows a notification too, so in ph you get two for one event")),
        (true, true, true) => (Differs, format!("{names} says nothing in ph, and ph leaves it to that script (ph notify hook=skip): nothing tells you that Claude Code waits")),
        (false, true, _) => (Differs, format!("{names} says nothing in ph, and ph's own notifications are not on: nothing tells you that Claude Code waits. Turn them on, ph notify mode=on, or take the line out")),
        (false, false, _) => (NotApplicable, format!("ph's notifications are not on, so {names} is the only one that tells you")),
    }
}

/// The two ways out, and exactly what each changes.
fn hook_plan(own: &Own) -> String {
    let line = match own.others.is_empty() {
        true => format!("near the top of {}, add\n\n    {COMMENT}\n    {GUARD}\n\n      In ph it then says nothing, and ph's notification comes, which leads to the pane. Elsewhere it stays as it is.\n      ph also has to hear when Claude Code ends a turn, so to the hooks {} in its settings, add\n\n    {TELL}\n", own.scripts.iter().map(|f| told(f)).collect::<Vec<_>>().join(" and "), TURNS.join(" and ")),
        false => format!("not possible here: {} is no shell script where a line could go\n", own.others[0]),
    };
    format!("one of the two has to stop, in one of two ways:\n\nline: {line}\nskip: ph notify hook=skip. No file changes. ph leaves those two to your hook, and still tells you of\n      errors, of logins and of other agents.\n")
}

fn hook(how: &How) -> Result<String, String> {
    let own = own_hooks();
    if own.names().is_empty() {
        return Ok(format!("nothing to do: {}\n", hook_state().1));
    }
    match how.hook.as_deref() {
        Some("line") => {
            if !own.others.is_empty() {
                return Err(format!("{} is no shell script where a line could go. ph setup --hook=skip is the other way", own.others[0]));
            }
            if notify::cli::setting("mode") != "on" {
                return Err(format!("not changed: ph's notifications are not on, so without {} nothing would tell you that Claude Code waits.\nFirst turn them on: ph notify mode=on, or ph setup --notify --notifications", own.names()));
            }
            let mut said = String::new();
            for f in &own.scripts {
                if guarded(f) {
                    said += &format!("already there, not changed: {}\n", told(f));
                    continue;
                }
                let new = edit(&read(f)?, |lines| {
                    let at = lines.iter().take_while(|l| l.starts_with('#')).count();
                    lines.splice(at..at, [COMMENT.into(), GUARD.into()]);
                });
                let copy = change(f, &new)?;
                said += &format!("added near the top of {}:\n\n  {COMMENT}\n  {GUARD}\n\n{copy}", told(f));
            }
            if notify::cli::setting("hook") == "skip" {
                notify::cli::change("hook=send")?;
                said += "set ph notify hook=send, so that ph tells you instead\n";
            }
            // With his script silent, ph has to hear all that it heard.
            said += &hear()?;
            Ok(said)
        }
        Some(_) => {
            // First ph, then the line: never both silent, not even if one fails.
            let was = notify::cli::setting("hook") == "skip";
            if !was {
                notify::cli::change("hook=skip")?;
            }
            let said = if was { "already there, not changed: ph notify hook=skip\n".into() } else { format!("set ph notify hook=skip: ph leaves Claude Code's questions and ends to {}\n", own.names()) };
            own.scripts.iter().try_fold(said, |said, f| Ok(said + &take(f, GUARD)?))
        }
        None => Ok(format!("{}\n{}\nOnly you can choose: ph setup --hook=line, or ph setup --hook=skip\n", hook_state().1, hook_plan(&own))),
    }
}

fn undo_hook() -> Result<String, String> {
    let mut said = own_hooks().scripts.iter().map(|f| take(f, GUARD)).collect::<Result<String, String>>()?;
    if notify::cli::setting("hook") == "skip" {
        notify::cli::change("hook=send")?;
        said += "set ph notify hook=send again\n";
    }
    // Those two belong to the app as well, while it is there.
    if !Path::new(&notify::cli::app()).exists() {
        said += &unhear()?;
    }
    Ok(said)
}

// ---- notifications ----

/// The identity to sign with, if he wants that. Names it first, and what will
/// happen: it is his keychain.
fn identity(how: &mut How) -> Option<notify::cli::Identity> {
    if how.sign == Some(false) {
        println!("The app stays signed ad hoc. {AD_HOC}");
        return None;
    }
    let id = match notify::cli::identity() {
        Ok(id) => id,
        Err(why) => {
            println!("The app stays signed ad hoc: {why}. {AD_HOC}");
            return None;
        }
    };
    println!("Your keychain has one identity to sign the app with:\n\n  {}\n\ncodesign puts that name into the copy of the app in {}. macOS may show a window,\n\"codesign wants to sign using key ... in your keychain\". That is this step: type the password\nof your Mac and click Always Allow, or Allow to be asked again the next time.", id.name, short(&client::dir()));
    if how.sign.is_none() {
        let yes = terminal() && choose("sign it with that? [y/N] ", &["yes", "no"], "no").as_deref() == Some("yes");
        if !yes {
            println!("Not signed with it{}. {AD_HOC}", if terminal() { "" } else { ": --sign does that" });
        }
        how.sign = Some(yes);
    }
    how.sign.filter(|y| *y).map(|_| id)
}

fn banners(how: &mut How) -> Result<String, String> {
    use notify::cli;
    let app = cli::app();
    // Asked to sign what nobody has signed: once more, if there is someone.
    let again = how.sign == Some(true) && cli::ad_hoc(&app) && cli::identity().is_ok();
    let mut said = if app_state().0 == Done && !again {
        format!("already there, not changed: {}\n", short(&app))
    } else {
        if cli::source().is_none() {
            if !cli::repository() {
                return Err(app_state().1);
            }
            println!("building the app: make helper");
            cli::build()?;
        }
        let from = cli::source().unwrap_or_default();
        cli::install(&from, identity(how).as_ref(), stopped)? + "\n"
    };
    said += &hear()?;
    if how.banners && cli::setting("mode") != "on" {
        cli::change("mode=on")?;
        said += "notifications are on (ph notify mode=on); ph notify mode=log only writes them down\n";
    }
    if how.banners {
        said += "The first time you click a notification, macOS asks once whether φactory may control Ghostty. Click Allow:\nthat is how the window with ph comes to the front. If you do not, Ghostty comes forward as it stands.\n";
    }
    Ok(said)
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

/// How the app that shows notifications stands.
fn app_state() -> (State, String) {
    let app = short(&notify::cli::app());
    match (notify::cli::installed(), notify::cli::setting("mode").as_str()) {
        (Some(false), _) => (Differs, format!("{app} is from another ph")),
        (Some(true), mode) => match (notify::cli::refused(), mode) {
            (Some(word), _) => (Differs, format!("{app} is there, but macOS says: {word}")),
            (_, "on") => (Done, app),
            _ => (Done, format!("{app}\nNotifications are only written down, not sent, until you say ph notify mode=on")),
        },
        _ if notify::cli::source().is_some() => (Missing, format!("not in {} yet", short(&client::dir()))),
        _ if notify::cli::repository() => (Missing, "not built yet".into()),
        _ => (Missing, "this ph came without its app. In ph's repository, make install puts it beside ph\n(make helper only builds it)".into()),
    }
}

/// How a piece stands, and what there is to know of it.
fn state(p: Piece) -> (State, String) {
    look(p).unwrap_or_else(|e| (Differs, e))
}

fn look(p: Piece) -> Result<(State, String), String> {
    let no_zsh = || !std::env::var("SHELL").unwrap_or_default().ends_with("zsh") && fs::symlink_metadata(rc()).is_err();
    Ok(match p {
        _ if kept_out(p) => (NotApplicable, format!("this ph lives in {} and sets up nothing outside it", short(&client::dir()))),
        Shader => {
            let conf = ours("ghostty.conf");
            match fs::read_to_string(&conf) {
                Err(_) => (Missing, format!("no {}", short(&conf))),
                Ok(t) if t == conf_text() && our_shaders().iter().all(|(f, text)| fs::read_to_string(f).is_ok_and(|t| t == *text)) => (Done, short(&our_shaders()[0].0)),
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
                _ if doubled(&text).is_some() => (Differs, format!("two lines of {} load the colours; the older one, line {}, can go", told(&rc()), doubled(&text).unwrap_or(0) + 1)),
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
        Agents => {
            let files = instructions();
            let has = files.iter().map(|f| knows(f)).collect::<Result<Vec<_>, _>>()?;
            let of = |is: Option<bool>| files.iter().zip(&has).filter(|f| *f.1 == is).map(|f| told(f.0)).collect::<Vec<_>>().join("\n");
            match () {
                _ if files.is_empty() => (NotApplicable, "you have no folder of Claude Code, Codex or Copilot".into()),
                _ if has.contains(&None) => (Missing, format!("nothing about ph in {}", of(None))),
                _ if has.contains(&Some(false)) => (Differs, format!("from another ph: {}", of(Some(false)))),
                _ => (Done, of(Some(true))),
            }
        }
        Notify => match (app_state(), untold()) {
            // A script of his own still tells him; what is to be done about that
            // is the next piece, and asks first.
            (app, _) if hook_state().0 == Missing => app,
            ((Done, _), Ok(what)) if !what.is_empty() => (Differs, what),
            ((Done, _), Err(e)) => (Differs, e),
            (app, _) => app,
        },
        Hook => hook_state(),
        Trust => match trusted() {
            _ if !on_path("claude") => (NotApplicable, "claude is not on your PATH".into()),
            Some(d) => (Done, format!("{} is trusted, and with it all below it", short(&d))),
            None => (Missing, format!("Claude Code will ask in every new folder in {}", short(&ours("tmp")))),
        },
    })
}

/// What `apply` would do, for the question.
fn plan(p: Piece) -> String {
    let add = |file: &str, line: &str| format!("add {} {}:\n\n  {COMMENT}\n  {line}\n", with_line(file, &read(file).unwrap_or_default(), line).1, told(file));
    match p {
        Shader => format!("write {}, {} and {}\n  {TAB_NOTE}", short(&our_shaders()[0].0), short(&our_shaders()[1].0), short(&ours("ghostty.conf"))),
        Ghostty => add(&config(), &config_line()),
        Prompt => format!("write {}", short(&ours("prompt.zsh"))),
        Colours if read(&rc()).is_ok_and(|t| doubled(&t).is_some()) => format!("take out of {}, or switch off if it is your own:\n\n  {OLD_SOURCE}\n", told(&rc())),
        Colours => add(&rc(), SOURCE) + "\n  After powerlevel10k, which sets its own colours when it is loaded.\n",
        Cdp => add(&rc(), CDP),
        Tmux => match read(&rc()).map(|t| attaches(&t)) {
            Ok(Attaches::Change(c)) => format!("change in {}:\n\n{}", told(&rc()), c.iter().map(|(i, l)| format!("  line {}, to: {}\n", i + 1, l.trim())).collect::<String>()),
            _ => String::new(),
        },
        Neovim => format!("write {}/after/plugin/ph.lua", short(&nvim())),
        Agents => format!("add to {}:\n\n  {BEGIN}\n  {ABOUT}\n  {END}\n", instructions().iter().filter(|f| knows(f) != Ok(Some(true))).map(|f| told(f)).collect::<Vec<_>>().join("\nand to ")),
        Notify => format!("{}copy it to {}, sign it, and start it once, so that macOS asks you whether it may send notifications{}", if notify::cli::source().is_none() { "build the app (make helper), " } else { "" }, short(&notify::cli::app()), settings().map(|f| format!(".\nAdd to the hooks {} in {}:\n\n  {TELL}\n", TURNS.join(" and "), told(&f))).unwrap_or_default()),
        Hook => hook_plan(&own_hooks()),
        Trust => format!("start claude once in {}, where you say yes to its question and leave with /exit", short(&client::dir())),
    }
}

/// Do a piece.
fn apply(p: Piece, how: &mut How) -> Result<String, String> {
    if p == Hook && !kept_out(p) {
        if how.hook.is_none() && terminal() && hook_state().0 != NotApplicable {
            println!("{}\n{}", hook_state().1, hook_plan(&own_hooks()));
            how.hook = which_hook();
            if how.hook.is_none() {
                return Ok("not changed\n".into());
            }
        }
        return hook(how);
    }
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
            let new = our_shaders();
            let mut said = put(&new[0].0, &new[0].1)? + &put(&new[1].0, &new[1].1)? + &put(&ours("ghostty.conf"), &conf_text())?;
            for old in shaders().iter().filter(|f| new.iter().all(|n| n.0 != **f)) {
                said += &delete(old)?;
            }
            Ok(if said.contains(&format!("wrote {}", short(&ours("ghostty.conf")))) { said + TAB_NOTE + "\n" } else { said })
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
        Colours => match (state, doubled(&read(&rc())?)) {
            (Done, _) => Ok(there(&rc())),
            (_, Some(at)) => retire(at),
            (Differs, _) => match take(&rc(), SOURCE)? + &take(&rc(), OLD_SOURCE)? {
                said if said.is_empty() => Err(format!("{about}. That line is your own: move it to the end")),
                said => append(&rc(), SOURCE).map(|a| said.clone() + &a).map_err(|e| said + &e),
            },
            _ => append(&rc(), SOURCE),
        },
        Cdp => match state {
            Done => Ok(there(&rc())),
            Differs if !how.replace => Ok(format!("not changed: {about}\nph setup asks whether ph's may take its place.\n")),
            _ => append(&rc(), CDP),
        },
        Tmux => {
            let text = read(&rc())?;
            let Attaches::Change(c) = attaches(&text) else { return if state == Done { Ok(there(&rc())) } else { Err(about) } };
            let new = |(i, l): (usize, &str)| c.iter().find(|c| c.0 == i).map_or(l.to_string(), |c| format!("{CHANGED}\n{}{}", c.1, if l.ends_with('\n') { "\n" } else { "" }));
            let changed = text.split_inclusive('\n').enumerate().map(new).collect::<String>();
            reaches_end(&changed)?;
            let copy = change(&rc(), &changed)?;
            Ok(format!("changed in {}:\n\n{}\n{copy}", told(&rc()), c.iter().map(|(_, l)| format!("  {CHANGED}\n  {}\n", l.trim())).collect::<String>()))
        }
        Neovim => {
            let file = format!("{}/after/plugin/ph.lua", nvim());
            match state {
                Done => Ok(format!("already there, not changed: {about}\n")),
                Differs if !read(&file)?.starts_with("-- Written by `ph setup") => Err(format!("{about}, so it stays as it is")),
                _ => put(&file, NVIM),
            }
        }
        Agents => instructions().iter().map(|f| tell(f)).collect(),
        Notify => banners(how),
        Hook => unreachable!("above"),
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
        _ if kept_out(p) => Ok(String::new()),
        Shader => shaders().into_iter().chain([ours("ghostty.conf"), ours("ghostty.told")]).map(|f| delete(&f)).collect(),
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
        Colours => undo_colours(),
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
        Agents => {
            // Codex may read the other one now.
            let other = instructions().iter().filter_map(|f| f.strip_suffix("AGENTS.override.md").map(|d| format!("{d}AGENTS.md"))).collect::<Vec<_>>();
            instructions().iter().chain(&other).map(|f| untell(f)).collect()
        }
        Notify => {
            // Without ph's notifications his own hook has to tell him again.
            let mut said = undo_hook()? + &unhear()?;
            let app = notify::cli::app();
            if Path::new(&app).exists() && notify::cli::setting("mode") == "on" {
                notify::cli::change("mode=log")?;
                said += "notifications are only written down again (ph notify mode=log)\n";
            }
            match fs::remove_dir_all(&app) {
                Ok(()) => Ok(said + &format!("deleted {}\n", short(&app))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(said),
                Err(e) => Err(format!("{said}cannot delete {}: {e}", short(&app))),
            }
        }
        Hook => undo_hook(),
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

/// Ask until the answer is one of `words`, or begins one. Enter is `default`.
fn choose(question: &str, words: &[&str], default: &str) -> Option<String> {
    loop {
        say(question);
        match answer() {
            None => {
                STOPPED.store(true, Ordering::Relaxed);
                return None;
            }
            Some(a) if a.is_empty() => return Some(default.into()),
            Some(a) => match words.iter().find(|w| w.starts_with(&a)) {
                Some(w) => return Some(w.to_string()),
                None if words.len() == 2 => println!("  y or n"),
                None => println!("  {}", words.join(", ")),
            },
        }
    }
}

fn which_hook() -> Option<String> {
    choose("  which one? [line/skip/NO] ", &["line", "skip", "no"], "no").filter(|w| w != "no")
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
    // For who has not chosen yet: each piece by itself, and the way that asks no keychain.
    let new = remembered().is_err();
    let ad_hoc = if new { " --ad-hoc" } else { "" };
    match (p, s) {
        (_, Done | NotApplicable) => None,
        (Cdp, Differs) => Some("ph setup (it asks whether ph's may take its place)".into()),
        (Tmux, Differs) => Some("by hand".into()),
        (Trust, _) => Some(format!("ph setup --trust, or {}", trust_step())),
        (Notify, _) if notify::cli::source().is_none() && !notify::cli::repository() => Some(format!("make install in ph's repository, then ph setup --notify{ad_hoc}")),
        (Hook, Differs) => Some("ph notify mode=on hook=send, or ph setup --undo hook to have it as it was".into()),
        (Notify, _) => Some(format!("ph setup --notify{ad_hoc}")),
        _ if new => Some(format!("ph setup --{}", p.name().replace(' ', "-"))),
        _ => Some(command(&[p])),
    }
}

/// Whether the official logos are there. Not a piece of the setup: each belongs
/// to its company, so ph does not ship them and never fetches them. It draws
/// its own marks for those that are missing.
fn logos() -> String {
    let dir = client::dir();
    let read = marks::Logos::read(&dir).found();
    let list = |l: &[&str]| l.join(", ");
    let (bad, missing): (Vec<&str>, Vec<&str>) = marks::TOOLS.into_iter().filter(|t| !read.contains(t)).partition(|t| Path::new(&marks::path(&dir, t)).exists());
    let mut out = format!("\nlogos: {}\n", if read.is_empty() { "none of the official ones, so ph draws marks of its own".into() } else { format!("official for {}", list(&read)) });
    if !bad.is_empty() {
        out += &format!("  cannot read that of {}\n", list(&bad));
    }
    if !(missing.is_empty() && bad.is_empty()) {
        let files: Vec<String> = [bad, missing].concat().iter().map(|t| format!("{t}.pam")).collect();
        out += &format!("  for the official ones put {} in {}/logos, then attach again.\n  PAM with transparency, square, 64 pixels or more; from a PNG: magick logo.png {}\n  They belong to their companies, so ph neither ships nor fetches them.\n", files.join(", "), short(&dir), files[0]);
    }
    out
}

/// `ph setup --check`: how every piece stands. Changes nothing.
fn check(json: bool) -> i32 {
    let word = |s| match s {
        Done => "done",
        Missing => "missing",
        Differs => "differs",
        NotApplicable => "not applicable",
    };
    if json {
        let one = |p: Piece| {
            let (s, about) = state(p);
            serde_json::json!({"piece": p.name(), "state": word(s), "about": about, "fix": fix(p, s)})
        };
        println!("{}", ALL.into_iter().map(one).collect::<Value>());
        return 0;
    }
    let (mut left, mut apply) = (Vec::new(), 0);
    // Who has not set up ph yet sees all that it would do.
    let new = remembered().is_err();
    for p in ALL {
        let (s, about) = state(p);
        apply += (s != NotApplicable) as usize;
        let word = word(s);
        println!("{:<14} {word:<15} {}", p.name(), under(&about, 31));
        if let Some(f) = fix(p, s) {
            let would = if new { plan(p) } else { String::new() };
            if !would.is_empty() {
                println!("{:31}{}{}", "", if p == Hook { "" } else { "would " }, under(&would, 31));
            }
            println!("{:31}-> {f}", "");
            left.push(p);
        }
    }
    println!("\n{}", if left.is_empty() { "everything is set up".into() } else { format!("{} of {apply} to do. ph setup asks for each, and says first what it would change.", left.len()) });
    if new {
        println!("Nothing was changed. A file of yours is copied first, to FILE.before-ph, and ph setup --undo gives it back.");
    }
    if let Ok(mine) = remembered() {
        println!("ph setup --again does what you chose before: {}", mine.join(" "));
    }
    print!("{}", logos());
    0
}

/// Do these pieces, and first what they need. Says each as it is done, and
/// goes on after one that fails. When he is asked for one, what it needs is
/// only said if it was missing, and nothing is named again.
fn run(pieces: &[Piece], asked: bool, how: &mut How) -> Vec<Piece> {
    let all = ALL.into_iter().filter(|p| pieces.iter().any(|q| q == p || q.needs() == Some(*p)));
    let mut failed = Vec::new();
    for p in all.filter(|p| !asked || pieces.contains(p) || state(*p).0 != Done) {
        let name = if asked { String::new() } else { format!("{}\n", p.name()) };
        if stopped() {
            failed.push(p);
            continue;
        }
        match apply(p, how) {
            Ok(said) => println!("{name}  {}\n", under(&said, 2)),
            Err(e) => {
                eprintln!("{name}  ph: {}\n", under(&e, 2));
                failed.push(p);
            }
        }
    }
    failed
}

/// The mandate, if there is none: with a profile and with the questions, not with a flag for one thing. It is no piece,
/// since it is his from its first line on: nothing here looks at it or writes it again.
fn mandate() {
    lead::mandate().map_or_else(|e| eprintln!("ph: {e}"), |said| print!("{}", said.replace(&client::dir(), &short(&client::dir()))));
}

/// What is left to do outside ph for these pieces to show.
fn next(done: &[Piece]) {
    if done.contains(&Shader) || done.contains(&Ghostty) {
        println!("{}", if client::staging() { "ph --dev opens a window with it." } else { RELOAD });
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
    println!("What ph needs outside itself, one by one. Nothing is changed before you say yes,\nand a file of yours is copied first, to FILE.before-ph.\nEnter takes the answer in capitals, Ctrl-C stops. Without questions: ph setup minimal, standard or full.\n");
    let mut how = How { replace: true, ..How::default() };
    let (mut done, mut skipped, mut failed) = (Vec::new(), Vec::new(), Vec::new());
    for p in ALL {
        let (s, about) = state(p);
        println!("{}: {}", p.name(), p.what());
        // A piece whose question makes no sense is only told.
        let hand = fix(p, s).filter(|_| (p, s) == (Tmux, Differs) || (p == Notify && notify::cli::source().is_none() && !notify::cli::repository()));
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
        println!("  {}{}", if p == Hook { "" } else { "would " }, under(&plan(p), 2));
        // Yes for files of our own; no for his, and for what asks him more.
        let yes = matches!(p, Shader | Prompt);
        let yes = if p == Hook {
            how.hook = which_hook();
            how.hook.is_some()
        } else {
            choose(if yes { "  do it? [Y/n] " } else { "  do it? [y/N] " }, &["yes", "no"], if yes { "yes" } else { "no" }).as_deref() == Some("yes")
        };
        println!();
        if stopped() {
            break;
        }
        if !yes {
            skipped.push(p);
            continue;
        }
        match run(&[p], true, &mut how) {
            f if f.is_empty() => done.push(p),
            f => failed.extend(f),
        }
        if p == Notify && !stopped() && !failed.contains(&p) && notify::cli::setting("mode") != "on" {
            how.banners = choose("  turn notifications on now? Until then ph only writes them down (ph notify log). [y/N] ", &["yes", "no"], "no").as_deref() == Some("yes");
            if how.banners {
                println!();
                failed.extend(run(&[p], true, &mut how));
            }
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
    if !done.is_empty() && !stopped() {
        mandate();
    }
    next(&done);
    let mine = chosen(&failed, &how);
    if !stopped() && !mine.is_empty() && remembered().ok().as_ref() != Some(&mine) {
        println!("\nThis is what you have chosen, as flags:\n\n  {}\n", mine.join(" "));
        if choose("remember it, so that ph setup --again does the same after an upgrade, without asking? [Y/n] ", &["yes", "no"], "yes").as_deref() == Some("yes") {
            remember(&mine);
        }
    }
    if !stopped() {
        print!("{}", logos());
    }
    if stopped() { 130 } else { !failed.is_empty() as i32 }
}

// ---- profiles ----

/// Everything as it stands now, and what he wanted and did not work, as flags.
fn chosen(failed: &[Piece], how: &How) -> Vec<String> {
    let mut flags = Vec::new();
    for p in ALL.into_iter().filter(|p| failed.contains(p) || state(*p).0 == Done) {
        let flag = format!("--{}", p.name().replace(' ', "-"));
        flags.push(if p == Hook { format!("{flag}={}", if own_hooks().silent() { "line" } else { "skip" }) } else { flag });
        if p == Notify {
            flags.push(if how.sign.unwrap_or_else(|| !notify::cli::ad_hoc(&notify::cli::app())) { "--sign" } else { "--ad-hoc" }.into());
            flags.extend((notify::cli::setting("mode") == "on").then(|| "--notifications".into()));
        }
    }
    flags
}

fn remember(words: &[String]) {
    let text = format!("# What `ph setup --again` does. Written by `ph setup`, and yours to change:\n# a flag of ph setup, or a profile (minimal, standard, full), on each line.\n{}\n", words.join("\n"));
    match write(&ours(MINE), &text) {
        Ok(()) => println!("remembered in {}: after an upgrade, ph setup --again does this once more", short(&ours(MINE))),
        Err(e) => eprintln!("ph: {e}"),
    }
}

fn remembered() -> Result<Vec<String>, String> {
    let words: Vec<String> = read(&ours(MINE))?.lines().filter(|l| !comment(l)).flat_map(str::split_whitespace).map(str::to_string).collect();
    if words.is_empty() { Err(format!("nothing is remembered in {}. ph setup asks, and remembers; or say ph setup minimal, standard or full\n", short(&ours(MINE)))) } else { Ok(words) }
}

const MINE: &str = "setup.conf";

fn profile(word: &str) -> Option<&'static str> {
    PROFILES.iter().find(|p| p.0 == word).map(|p| p.1)
}

fn undo_all(pieces: &[Piece]) -> i32 {
    // The line that needs a file goes before the file.
    let mut all: Vec<Piece> = ALL.into_iter().filter(|p| pieces.contains(p) || p.needs().is_some_and(|n| pieces.contains(&n))).collect();
    all.sort_by_key(|p| p.needs().is_none());
    let (mut said, mut code) = (false, 0);
    let whole = pieces.len() == ALL.len();
    let before: Vec<(String, String)> = his_files().into_iter().map(|f| (f.clone(), read(&f).unwrap_or_default())).collect();
    if whole {
        let gone = delete(&ours(MINE)).unwrap_or_else(|e| format!("ph: {e}\n")) + &lead::no_mandate();
        said = !gone.is_empty();
        say(&gone);
    }
    let undone = all.into_iter().map(undo).collect::<Vec<_>>();
    for done in undone.into_iter().chain(before.iter().map(|(f, was)| tidy(f, was, whole))) {
        match done {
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
    if whole && !apart() {
        println!("{LEFT}");
    }
    code
}

pub fn main(a: &[String]) -> i32 {
    let wrong = |e: &str| {
        eprintln!("ph: {e}{USAGE}");
        2
    };
    catch_stop();
    // By itself, and in none of the profiles: it changes nothing of his.
    let lead = match a.iter().map(|w| w.trim_start_matches("--")).collect::<Vec<_>>()[..] {
        ["phantom"] => Some(lead::setup()),
        ["undo", "phantom"] => Some(lead::undo()),
        _ => None,
    };
    if let Some(done) = lead {
        return done.map_or_else(
            |e| {
                eprintln!("ph: {e}");
                1
            },
            |t| {
                print!("{t}");
                0
            },
        );
    }
    match a.first().map(String::as_str) {
        None if terminal() => return walk(),
        None => return check(false),
        Some("--check" | "check") if a[1..].iter().all(|w| w == "--json") => return check(a.len() > 1),
        Some("--undo") => {
            let named: Vec<Vec<Piece>> = a[1..].iter().map(|w| Piece::named(w.trim_start_matches("--"))).collect();
            if let Some(i) = named.iter().position(Vec::is_empty) {
                return wrong(&format!("there is no piece {:?} to take out\n", a[i + 1]));
            }
            return undo_all(&if named.is_empty() { ALL.to_vec() } else { named.concat() });
        }
        _ => {}
    }
    // What he chose before, then the profiles, become the flags they stand for.
    let mut how = How::default();
    let mut words: Vec<String> = Vec::new();
    for w in a {
        match w.as_str() {
            "mine" | "--again" => match remembered() {
                Ok(mine) => {
                    how.replace = mine.iter().any(|w| w == "--zshrc-cdp");
                    words.extend(mine);
                }
                Err(e) => {
                    eprint!("ph: {e}");
                    return 1;
                }
            },
            _ => words.push(w.clone()),
        }
    }
    let flags: Vec<&str> = words.iter().flat_map(|w| profile(w).unwrap_or(w).split_whitespace()).collect();
    let mut pieces = Vec::new();
    for w in &flags {
        match *w {
            "--all" => pieces.extend(ALL),
            "--sign" | "--ad-hoc" | "--notifications" | "--banners" => {
                pieces.push(Notify);
                match *w {
                    // --banners is what a setup.conf from before 2026-12-23 may say.
                    "--notifications" | "--banners" => how.banners = true,
                    _ => how.sign = Some(*w == "--sign"),
                }
            }
            "--hook=line" | "--hook=skip" => {
                pieces.push(Hook);
                how.hook = Some(w[7..].into());
            }
            _ => match w.strip_prefix("--").map(Piece::named) {
                Some(p) if !p.is_empty() => pieces.extend(p),
                _ => return wrong(&format!("ph setup has no {w:?}\n")),
            },
        }
    }
    let short_words = a.iter().any(|w| !w.starts_with("--") || w == "--again");
    if short_words {
        println!("{} is: ph setup {}\n", a.join(" "), flags.join(" "));
    }
    let failed = run(&pieces, false, &mut how);
    if (short_words || flags.contains(&"--all")) && !stopped() {
        mandate();
    }
    next(&pieces);
    // The last profile he named is the one to repeat, but never in place of
    // answers of his own.
    if a.iter().any(|w| profile(w).is_some()) && !stopped() {
        match remembered() {
            Ok(old) if old == *a => {}
            Ok(old) if !old.iter().any(|w| profile(w).is_some()) => println!("ph setup --again still does what you chose before; delete {} to change that", short(&ours(MINE))),
            _ => remember(&words),
        }
    }
    if stopped() { 130 } else { !failed.is_empty() as i32 }
}

/// `ph notify install [APP]`, from before it was a part of `ph setup`. With
/// APP it installs that one.
pub fn notify_install(app: Option<&String>) -> i32 {
    println!("this is now ph setup --notify\n");
    catch_stop();
    let Some(app) = app.filter(|_| !client::staging()) else { return !run(&[Notify], false, &mut How::default()).is_empty() as i32 };
    match notify::cli::install(app, None, stopped) {
        Ok(said) => println!("{said}"),
        Err(e) => {
            eprintln!("ph: {e}");
            return 1;
        }
    }
    0
}

/// `ph shader-note`, in the popup that a window with the shader of another ph
/// gets when he attaches. It stays until that is closed.
pub fn shader_note() -> i32 {
    let text = if client::staging() {
        "   This window has the shader of the real ph, so the\n   staging copy draws plainly here.\n\n   ph --dev opens a window with the staging shader."
    } else {
        "   This window has the shader of another ph, most\n   often an older one, so ph draws plainly here.\n{first}\n   Reload Ghostty's config (cmd+shift+,), open a new\n   window (cmd+n) and run ph there."
    };
    let first = if look(Shader).is_ok_and(|s| s.0 == Done) { "" } else { "\n   Run ph setup first." };
    print!("\x1b[?25l\n{}\n   Your sessions keep running.\n\n   \x1b[2mAny key closes this.\x1b[0m", text.replace("{first}", first));
    let _ = std::io::Write::flush(&mut std::io::stdout());
    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
    0
}

/// A window whose Ghostty began with the shader of an older ph, after `ph setup`
/// has written ours: have that Ghostty read its config again, which gives every
/// window of it the new shader. On SIGUSR2 it does, from 1.2 on; to one before
/// that the signal would be the end. PH_SHADER of a window stays what it was, so
/// which Ghostty was told of which shader is written down, and is true for all of
/// its windows. Only the Ghostty that shows this very terminal, and only if it
/// loads our file.
pub fn renew_shader() {
    let id = fx::shader_id();
    if std::env::var("PH_SHADER").is_ok_and(|v| v.is_empty() || v == id) || std::env::var_os("PH_SHADER").is_none() {
        return;
    }
    let (ghostty, conf) = (proc::terminal(), ours("ghostty.conf"));
    let version: Vec<u32> = std::env::var("TERM_PROGRAM_VERSION").unwrap_or_default().split('.').map_while(|n| n.parse().ok()).collect();
    if proc::name(ghostty) != "ghostty" || version < vec![1, 2] || !look(Shader).is_ok_and(|s| s.0 == Done) {
        return;
    }
    if !proc::args(ghostty).contains(&format!("--config-file={conf}")) && (apart() || !loaded_by(&conf).is_ok_and(|f| f.is_some())) {
        return;
    }
    let (note, told) = (ours("ghostty.told"), format!("{ghostty} {} {id}\n", proc::start_time(ghostty).unwrap_or(0)));
    if fs::read_to_string(&note).ok().as_ref() != Some(&told) {
        // SAFETY: a signal to the Ghostty found above, which handles it.
        if unsafe { libc::kill(ghostty, libc::SIGUSR2) } != 0 || write(&note, &told).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(500)); // it compiles the shader, 0.4 s in a try
    }
    // SAFETY: nothing else runs yet.
    unsafe { std::env::set_var("PH_SHADER", id) };
}

/// What to tell him on the status line when he attaches: something ph has is
/// not set up, so that it does not stay unseen. `other`: this window has the
/// shader of another ph.
pub fn hint(other: bool) -> Option<(&'static str, &'static str)> {
    if other && client::staging() {
        return Some(("shader", "this window has that of the real ph; ph --dev opens one with the staging shader"));
    }
    if other && look(Shader).is_ok_and(|s| s.0 == Done) {
        return Some(("shader", "this window has an older one; reload Ghostty's config and open a new window"));
    }
    if other {
        return Some(("shader", "this window has that of another ph; run ph setup"));
    }
    (Path::new(&ours("prompt.zsh")).exists() && state(Colours).0 == Missing).then_some(("prompt", "your .zshrc does not load its colours; run ph setup"))
}
