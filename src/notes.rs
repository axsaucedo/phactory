// What he wrote on a page of `ph view`, as a file that is a signal too: it is not there
// while the page is open, and it is there once that is closed, however it was. Meanwhile
// the reader adds to a draft of the same name in the folder `open` beside it, and the
// daemon ends that and moves it (`Core::end_notes`). Not here: what a note looks like,
// which is the reader's (view/).
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// All there is in the file if he closed the page and wrote nothing. Agents look for
/// this very line.
const NONE: &str = "no notes";
/// How long an answer is kept: long enough for an agent that is resumed weeks later.
const KEPT: Duration = Duration::from_secs(30 * 24 * 3600);

/// The file that the reader adds to.
pub fn draft(file: &Path) -> PathBuf {
    file.with_file_name("open").join(file.file_name().unwrap_or_default())
}

/// A name for the answer about `of` that no other opening has or had: `plan-1.txt`.
/// Its draft is made at once, which takes the name.
pub fn begin(dir: &str, of: &str) -> Result<PathBuf, String> {
    let dir = std::path::absolute(dir).map_err(|e| e.to_string())?.join("notes");
    fs::create_dir_all(dir.join("open")).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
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
}

/// The page is closed: by him, or `early`, for a reason that is said. The file comes
/// by a rename, so nobody reads half of it.
pub fn end(file: &Path, early: Option<&str>) {
    let from = draft(file);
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
        // A reader that wrote once more after the end: the answer was given.
        if file.exists() { forget(&file) } else { end(&file, Some("ph stopped")) }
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
