// What he wrote on a page of `ph view`, as a file that is a signal too: it is not there
// while the page is open, and it is there once that is closed, however it was. Meanwhile
// the editor keeps a draft of the same name in the folder `open` beside it, whole at every
// letter, and the daemon ends that and moves it (`Core::end_notes`). Not here: what a note
// looks like, which is the editor's.
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// All there is in the file if he closed the page and wrote nothing. Agents look for
/// this very line.
const NONE: &str = "no notes";
/// How long an answer is kept: long enough for an agent that is resumed weeks later.
const KEPT: Duration = Duration::from_secs(30 * 24 * 3600);

/// The file that the editor keeps.
pub fn draft(file: &Path) -> PathBuf {
    file.with_file_name("open").join(file.file_name().unwrap_or_default())
}

/// Where the changes stand that a page of `ph view --diff` shows. It goes with the page.
pub fn diff(file: &Path) -> PathBuf {
    file.with_file_name("diff").join(file.file_name().unwrap_or_default()).with_extension("diff")
}

/// Whose the comments are, for as long as that session has not had them.
pub fn owed(file: &Path) -> PathBuf {
    file.with_file_name("owed").join(file.file_name().unwrap_or_default()).with_extension("json")
}

/// All that is owed after a stop of ph, each with the file of its comments. Without that file nothing was opened.
pub fn left_owed(dir: &str) -> Vec<(PathBuf, Vec<u8>)> {
    let dir = Path::new(dir).join("notes");
    let all = fs::read_dir(dir.join("owed")).into_iter().flatten().flatten().map(|e| (dir.join(e.file_name()).with_extension("txt"), e.path()));
    all.filter(|(file, owed)| file.exists() || fs::remove_file(owed).is_err()).filter_map(|(file, owed)| Some((file, fs::read(owed).ok()?))).collect()
}

/// The file and line that begin a comment, and what follows: `plan.md:12: `. The lines that ph writes have none.
fn begins(line: &str) -> Option<&str> {
    line.match_indices(':').find_map(|(i, _)| line[i + 1..].split_once(": ").filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map(|l| l.1))
}

/// Whether he had not ended the comment that this line begins.
pub fn unfinished(line: &str) -> bool {
    begins(line).is_some_and(|says| says.starts_with("(unfinished) "))
}

/// How many comments are in an answer, how many that he had not ended, and why it was closed early, or nothing.
pub fn count(file: &Path) -> (usize, usize, String) {
    let text = fs::read_to_string(file).unwrap_or_default();
    let (open, done): (Vec<&str>, Vec<&str>) = text.lines().filter(|l| !l.starts_with(' ') && begins(l).is_some()).partition(|l| unfinished(l));
    (done.len(), open.len(), text.lines().last().and_then(|l| l.strip_prefix("closed early: ")).unwrap_or("").into())
}

/// A name for the answer about `of` that no other opening has or had: `plan-1.txt`.
/// Its draft is made at once, which takes the name.
pub fn begin(dir: &str, of: &str) -> Result<PathBuf, String> {
    let dir = std::path::absolute(dir).map_err(|e| e.to_string())?.join("notes");
    ["open", "diff", "owed"].iter().try_for_each(|d| fs::create_dir_all(dir.join(d))).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    // It goes into commands, so nothing that needs quotes.
    let stem = Path::new(of).file_stem().unwrap_or_default().to_string_lossy();
    let stem: String = stem.chars().take(40).map(|c| if c.is_alphanumeric() || c == '_' || c == '.' { c } else { '-' }).collect();
    let stem = stem.trim_start_matches(['-', '.']);
    let mut n = 0;
    loop {
        n += 1;
        let file = dir.join(format!("{}-{n}.txt", if stem.is_empty() { "page" } else { stem }));
        match fs::File::create_new(draft(&file)) {
            Ok(_) if file.exists() => forget(&file),
            Ok(_) => return Ok(file),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("cannot make {}: {e}", draft(&file).display())),
        }
    }
}

/// Nothing was opened, so there will be no answer.
pub fn forget(file: &Path) {
    let _ = fs::remove_file(draft(file));
    let _ = fs::remove_file(diff(file));
}

/// The page is closed: by him, or `early`, for a reason that is said. The file comes
/// by a rename, so nobody reads half of it.
pub fn end(file: &Path, early: Option<&str>) {
    let from = draft(file);
    let _ = fs::remove_file(diff(file));
    let line = match early {
        Some(why) => format!("closed early: {why}\n"),
        None if fs::metadata(&from).is_ok_and(|m| m.len() > 0) => String::new(),
        None => format!("{NONE}\n"),
    };
    let done = fs::File::options().create(true).append(true).open(&from).and_then(|mut f| f.write_all(line.as_bytes())).and_then(|_| fs::rename(&from, file));
    if let Err(e) = done {
        eprintln!("ph: cannot write {}: {e}", file.display());
    }
}

/// The pages that were open when the last daemon died: nobody else ends them.
pub fn end_left(dir: &str) {
    let dir = Path::new(dir).join("notes");
    for e in fs::read_dir(dir.join("open")).into_iter().flatten().flatten() {
        let file = dir.join(e.file_name());
        // One that wrote once more after the end: the answer was given. And what a killed editor left of a save.
        if file.exists() || e.file_name().to_string_lossy().starts_with('.') { forget(&file) } else { end(&file, Some("ph stopped")) }
    }
}

/// Delete the answers that are older than `KEPT`.
pub fn sweep(dir: &str) {
    for e in fs::read_dir(Path::new(dir).join("notes")).into_iter().flatten().flatten() {
        let old = e.metadata().is_ok_and(|m| m.is_file() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|a| a > KEPT)));
        if old {
            let _ = fs::remove_file(e.path());
        }
    }
}
