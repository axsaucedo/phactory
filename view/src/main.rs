// ph-view: Markdown as a page with real type, in a terminal that shows pictures.
mod code;
mod field;
#[cfg(test)]
mod golden;
mod md;
mod page;
mod pager;
mod print;
mod term;

use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;

const HELP: &str = "ph-view [--watch] [--line N] [--notes FILE] FILE    read it: space and b a page, ctrl+d and ctrl+u half
                                         of one, j and k two rows, down and up from link to link, Enter opens it,
                                         Backspace goes back, / search, ] and [ headings, drag to copy, q
ph-view --print [--all] [FILE]           print it into the output, as cat does; also from a pipe
  --watch          draw the page again when its file changes: the place, a search and a note that he writes stay
  --tab COMMAND    Tab runs this in place of the page, which is back as it was when that ends
  --line N         start at this line of the file
  --notes FILE     c leaves a note on a block; each is added to FILE, with its line and the text it is about, also one
                   that he has not finished when the page is closed, which says so
  --all            print all of a long page, and not its first 240 rows
  --theme A,B,C    three colours, as rrggbb
It needs a terminal that shows pictures placed by characters (Ghostty, kitty, or ph in one of them). In another
one --print prints the Markdown itself, and without it ph-view ends with 3. PH_VIEW_OPEN is what opens a link, for open.";

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut file, mut line, mut notes, mut watch, mut other, mut print, mut all) = (None, 0, None, false, None, false, false);
    let mut theme = page::Theme { lead: [(176, 112, 255), (0, 176, 255), (255, 94, 135)] };
    while let Some(a) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| fail(&format!("{a} needs a value"), 1));
        match a.as_str() {
            "--line" => line = value().parse().unwrap_or_else(|_| fail("--line is a number", 1)),
            "--notes" => notes = Some(PathBuf::from(value())),
            "--theme" => {
                for (c, h) in theme.lead.iter_mut().zip(value().split(',')) {
                    let v = u32::from_str_radix(h, 16).unwrap_or_else(|_| fail("a colour is rrggbb", 1));
                    *c = ((v >> 16) as u8, (v >> 8) as u8, v as u8);
                }
            }
            "--watch" => watch = true,
            "--tab" => other = Some(value()),
            "--print" => print = true,
            "--all" => all = true,
            "--help" | "-h" => return println!("{HELP}"),
            "-" => file = None,
            _ if a.starts_with("--") => fail(&format!("no option {a}"), 1),
            _ => file = Some(PathBuf::from(a)),
        }
    }
    let source = match &file {
        Some(f) => md::source(f).unwrap_or_else(|e| fail(&e, 1)),
        None if std::io::stdin().is_terminal() => fail("which file?", 1),
        None => {
            let mut b = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut b);
            String::from_utf8_lossy(&b).into_owned()
        }
    };
    // Into a file or another program: what it was.
    if print && !std::io::stdout().is_terminal() {
        let _ = std::io::stdout().write_all(source.as_bytes());
        return;
    }
    let path = file.as_ref().map(|f| std::fs::canonicalize(f).unwrap_or(f.clone())).unwrap_or("page.md".into());
    let Ok(mut tty) = term::Tty::open() else { fail("no terminal", 1) };
    let (size, pictures) = tty.ask();
    let done = if print {
        drop(tty);
        let dir = path.parent().unwrap_or(std::path::Path::new("."));
        if pictures {
            print::pictures(&source, dir, theme, size, all)
        } else {
            print::text(&source, theme);
            Ok(())
        }
    } else if pictures {
        pager::read(tty, &path, source, pager::How { line, notes, watch, other }, theme, size)
    } else {
        drop(tty);
        fail("this terminal shows no pictures", 3)
    };
    if let Err(e) = done {
        fail(&e, 1);
    }
}

fn fail(what: &str, code: i32) -> ! {
    eprintln!("ph-view: {what}");
    std::process::exit(code)
}
