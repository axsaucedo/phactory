// Plugins: a folder in <PH_DIR>/plugins with a plugin.conf, lines of key = value, that says what
// `ph NAME` runs, what a key opens and which files it is for. The files are read each time and nothing
// is kept, so a change counts at once. To list plugins runs nothing of them. Not here: opening a
// view (core/popup.rs) and a file (view.rs).
use crate::{client, rows};
use std::path::{Path, PathBuf};

pub struct Plugin {
    pub name: String,
    dir: PathBuf,
    lines: Vec<(String, String)>,
}

fn names(ph_dir: &str) -> Vec<String> {
    let dirs = std::fs::read_dir(format!("{ph_dir}/plugins")).into_iter().flatten().flatten().filter(|e| e.path().is_dir());
    let mut names: Vec<String> = dirs.map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    names.sort();
    names
}

/// The plugins that can be used, by name: of two that want the same, the first has it.
pub fn all(ph_dir: &str) -> Vec<Plugin> {
    names(ph_dir).iter().filter_map(|n| read(ph_dir, n).ok()).collect()
}

/// The plugin of this name, or why there is none.
pub fn read(ph_dir: &str, name: &str) -> Result<Plugin, String> {
    if name.is_empty() || name.starts_with('-') || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b)) {
        return Err("its name is not made of letters, digits, - and _; rename the folder".into());
    }
    let dir = std::path::absolute(format!("{ph_dir}/plugins/{name}")).map_err(|e| e.to_string())?;
    let conf = dir.join("plugin.conf");
    if !conf.is_file() {
        return Err(format!("there is no file {}", conf.display())); // a pipe would hold us
    }
    let text = std::fs::read_to_string(&conf).map_err(|e| format!("cannot read {}: {e}", conf.display()))?;
    let lines = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'));
    Ok(Plugin { name: name.into(), dir, lines: lines.map(|l| l.split_once('=').unwrap_or((l, ""))).map(|(k, v)| (k.trim().into(), v.trim().into())).collect() })
}

/// Whether ph has a command of this name, which no plugin can take.
pub fn owned(name: &str) -> bool {
    rows::COMMANDS.iter().any(|c| c.name() == name) || rows::HIDDEN.contains(&name)
}

impl Plugin {
    pub fn get(&self, key: &str) -> &str {
        self.lines.iter().find(|l| l.0 == key).map_or("", |l| &l.1)
    }

    /// The words of a command, where `./` is the plugin's folder and no shell reads them. Its program is
    /// looked for here, or what is said of a missing one would not say where.
    pub fn argv(&self, key: &str) -> Result<Vec<String>, String> {
        let mut argv: Vec<String> = self.get(key).split_whitespace().map(|w| w.strip_prefix("./").map_or(w.into(), |f| self.dir.join(f).display().to_string())).collect();
        let Some(program) = argv.first_mut() else { return Err(format!("{}/plugin.conf has no line {key} = COMMAND", self.dir.display())) };
        use std::os::unix::fs::PermissionsExt;
        let runs = |p: &Path| p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if program.contains('/') {
            return if runs(Path::new(program)) { Ok(argv) } else { Err(format!("{program} is not there, or is not executable")) };
        }
        let path = std::env::var("PATH").unwrap_or_default();
        let found = std::env::split_paths(&path).map(|d| d.join(&*program)).find(|p| runs(p));
        *program = found.ok_or(format!("no program {program} on the PATH ({path})"))?.display().to_string();
        Ok(argv)
    }

    /// What its programs know beside the variables of any pane.
    pub fn env(&self) -> [(&'static str, String); 2] {
        [("PH_PLUGIN", self.name.clone()), ("PH_BIN", std::env::current_exe().unwrap_or_default().display().to_string())]
    }

    /// `ph NAME ARGS`: its program takes the place of this one. Only comes back with why not.
    pub fn run(&self, args: &[String]) -> String {
        use std::os::unix::process::CommandExt;
        let argv = match self.argv("run") {
            Ok(argv) => argv,
            Err(e) => return format!("{}: {e}", self.name),
        };
        let e = std::process::Command::new(&argv[0]).args(&argv[1..]).args(args).envs(self.env()).env("PH_DIR", client::dir()).env("PH_SOCK", client::sock()).exec();
        format!("{}: cannot run {}: {e}", self.name, argv[0])
    }

    /// Its line in `ph help`.
    pub fn help(&self) -> String {
        format!("  ph {:<26} {}", self.name, self.get("about"))
    }
}

/// What `ph help` says of them, or nothing without any.
pub fn help() -> String {
    let dir = client::dir();
    let lines: Vec<String> = all(&dir).iter().filter(|p| !owned(&p.name)).map(Plugin::help).collect();
    if lines.is_empty() { String::new() } else { format!("\n\nPlugins, from {dir}/plugins:\n{}", lines.join("\n")) }
}
