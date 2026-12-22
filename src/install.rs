// `ph look install` and `ph look uninstall`: the shader for Ghostty, the
// colours for a zsh prompt, and the lines in the owner's Ghostty config and
// .zshrc that load them. Those files are his, so only that line and the comment
// above it are ever added or taken out, .zshrc is touched only when asked to
// (--zshrc), and every change is said. Not here: what the shader is told (fx.rs).
use crate::client;
use crate::fx;
use std::fs;
use std::path::Path;

const COMMENT: &str = "# Added by `ph look install`. `ph look uninstall` takes it out again.";

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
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

/// The config files Ghostty reads, in its order (`loadDefaultFiles` in its
/// Config.zig, 1.4.0). It skips one that is missing or empty.
fn configs() -> (String, Vec<String>) {
    let home = home();
    let xdg = std::env::var("XDG_CONFIG_HOME").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| format!("{home}/.config"));
    let first = format!("{xdg}/ghostty/config");
    let app = format!("{home}/Library/Application Support/com.mitchellh.ghostty/config");
    let all = [first.clone(), format!("{first}.ghostty"), app.clone(), format!("{app}.ghostty")];
    (first, all.into_iter().filter(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)).collect())
}

/// Whether a line of a config loads our file, however it is written.
fn loads(line: &str, conf: &str) -> bool {
    let Some((key, value)) = line.split_once('=') else { return false };
    let value = value.trim().trim_matches('"');
    let value = value.strip_prefix('?').unwrap_or(value).trim_matches('"');
    key.trim() == "config-file" && (value == conf || value == short(conf))
}

fn read(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", short(path)))
}

/// Write a config whole or not at all, through a symlink to the file it
/// leads to, with the permissions it had.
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

/// The shaders in our folder that `install` wrote, now or in an older ph.
fn shaders(dir: &str) -> Vec<String> {
    let ours = |n: &str| n == "phactory.glsl" || n.strip_prefix("phactory-").and_then(|n| n.strip_suffix(".glsl")).is_some_and(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    let mut found: Vec<String> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| ours(n)).map(|n| format!("{dir}/{n}")).collect();
    found.sort();
    found
}

/// The shader, the file that loads it, and the line that loads that file,
/// after everything else in the config so ours runs after his own shaders.
/// PH_SHADER comes with the shader into every window that loads it: by that a
/// client knows (client.rs), and by its value, which one. The same value is in
/// the shader's name: Ghostty means to load its shaders again on a reload only
/// when their names changed. 1.4 loads them always, because it compares where
/// the names are in memory, and we should not depend on that.
pub fn install(edit: bool, zshrc: bool) -> Result<String, String> {
    let dir = client::dir();
    let id = fx::shader_id();
    let (shader, conf, prompt) = (format!("{dir}/phactory-{id}.glsl"), format!("{dir}/ghostty.conf"), format!("{dir}/prompt.zsh"));
    let text = format!("# Written by `ph look install`, and written over by the next one.\ncustom-shader = {shader}\nenv = PH_SHADER={id}\n");
    fs::create_dir_all(&dir)
        .and_then(|_| fs::write(&shader, fx::SHADER))
        .and_then(|_| fs::write(&conf, text))
        .and_then(|_| fs::write(&prompt, include_str!("../shell/prompt.zsh")))
        .map_err(|e| format!("cannot write to {dir}: {e}"))?;
    let mut said = format!("wrote {}\nwrote {}\nwrote {}\n", short(&shader), short(&conf), short(&prompt));
    for old in shaders(&dir).iter().filter(|f| **f != shader) {
        fs::remove_file(old).map_err(|e| format!("{said}cannot delete {}: {e}", short(old)))?;
        said += &format!("deleted {}\n", short(old));
    }
    said.push('\n');
    let line = format!("config-file = ?{}", short(&conf));
    if edit {
        let by_hand = |e| format!("{e}\nThe two files are written. Add this line to your Ghostty config yourself:\n\n  {line}");
        said += &add(&conf, &line).map_err(by_hand)?;
    } else {
        said += &format!("Your Ghostty config is not changed. Add this line to it, once, at the end:\n\n  {line}\n");
    }
    let line = source_line(&prompt);
    if zshrc {
        said += &format!("\n{}", add_prompt(&prompt, &line)?);
    } else if !fs::read_to_string(rc()).is_ok_and(|t| t.lines().any(|l| sources(l, &prompt))) {
        said += &format!("\nFor a powerlevel10k prompt in the same colours, add this line to the end of your\n.zshrc, or run ph look install --zshrc:\n\n  {line}\n");
    }
    said += "\nNow reload Ghostty's config (cmd+shift+,), open a new window and run ph in it.\nWindows that are open already do not know that they have the shader. After an\nupgrade of ph, run this again and reload.";
    Ok(said)
}

fn add(conf: &str, line: &str) -> Result<String, String> {
    let (first, files) = configs();
    for f in &files {
        if read(f)?.lines().any(|l| loads(l, conf)) {
            return Ok(format!("already there, not changed: {}\n", told(f)));
        }
    }
    let file = files.last().unwrap_or(&first);
    append(file, if files.is_empty() { String::new() } else { read(file)? }, line)?;
    let why = if files.len() > 1 { "\nGhostty reads more than one config file; this is the last it reads.\n" } else { "" };
    Ok(format!("added to the end of {}:\n\n  {COMMENT}\n  {line}\n{why}", told(file)))
}

/// Our comment and `line` at the end of a file of his that holds `text`.
fn append(file: &str, mut text: String, line: &str) -> Result<(), String> {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    write(file, &format!("{text}{COMMENT}\n{line}\n"))
}

/// The file zsh reads for every shell he types in.
fn rc() -> String {
    format!("{}/.zshrc", std::env::var("ZDOTDIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(home))
}

/// `||`, not `&&`: as the last line of a .zshrc that would leave a failure
/// behind in every other terminal, and his prompt shows those.
fn source_line(prompt: &str) -> String {
    format!("[[ -z $PH_PANE ]] || source {}", short(prompt))
}

/// Whether a line of a .zshrc sources our file, however it is written.
fn sources(line: &str, prompt: &str) -> bool {
    !line.trim_start().starts_with('#') && line.split(|c: char| c.is_whitespace() || "\"';".contains(c)).any(|w| w == prompt || w == short(prompt) || w.strip_prefix("$HOME").is_some_and(|r| Some(r) == prompt.strip_prefix(&home())))
}

fn add_prompt(prompt: &str, line: &str) -> Result<String, String> {
    let file = rc();
    let text = if fs::symlink_metadata(&file).is_ok() { read(&file)? } else { String::new() };
    if text.lines().any(|l| sources(l, prompt)) {
        return Ok(format!("already there, not changed: {}\n", told(&file)));
    }
    append(&file, text, line)?;
    Ok(format!("added to the end of {}:\n\n  {COMMENT}\n  {line}\n", told(&file)))
}

/// Take out what `install` put in, wherever Ghostty or zsh reads it, and nothing else.
pub fn uninstall() -> Result<String, String> {
    let dir = client::dir();
    let (conf, prompt) = (format!("{dir}/ghostty.conf"), format!("{dir}/prompt.zsh"));
    let mut said = String::new();
    for f in configs().1.into_iter().chain(Some(rc()).filter(|f| fs::metadata(f).is_ok())) {
        let text = read(&f)?;
        // In a .zshrc only the line as we write it: another may do more than load our file.
        let ours = |l: &str| l.trim() == COMMENT || loads(l, &conf) || l.trim() == source_line(&prompt);
        if text.lines().any(ours) {
            write(&f, &text.split_inclusive('\n').filter(|l| !ours(l)).collect::<String>())?;
            said += &format!("took out of {}:\n\n", told(&f));
            text.lines().filter(|l| ours(l)).for_each(|l| said += &format!("  {l}\n"));
            said.push('\n');
        }
        if text.lines().any(|l| sources(l, &prompt) && !ours(l)) {
            said += &format!("{} still loads {}, in a line of your own: take that out too\n\n", told(&f), short(&prompt));
        }
    }
    for f in shaders(&dir).into_iter().chain([conf, prompt]) {
        match fs::remove_file(&f) {
            Ok(()) => said += &format!("deleted {}\n", short(&f)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{said}cannot delete {}: {e}", short(&f))),
        }
    }
    if said.is_empty() {
        return Ok("nothing to take out: the look is not installed".into());
    }
    Ok(said + "\nReload Ghostty's config (cmd+shift+,) and ph draws with cells in new windows.")
}
