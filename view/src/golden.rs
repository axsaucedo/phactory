// What a page looks like, pinned as pictures in golden/. These are tests of one
// part by itself, which the repository otherwise does without: how a page is laid
// out and drawn is a decision, and no workflow can see it, since to a terminal a
// page is bytes. They are few on purpose, and a letter may differ a little, as it
// does between versions of macOS. To accept a new look:
//   GOLDEN=write make test      and look at the pictures in the diff
use crate::md::{Md, pixels};
use crate::page::{Theme, chosen, tint};
use std::path::Path;

fn same(name: &str) {
    drawn(name, name, 760, 0.0, None);
}

/// The page `name`, so wide, with its wide diagrams moved to the left by so much and one of its links chosen, as the picture `file`.
fn drawn(name: &str, file: &str, width: usize, by: f64, link: Option<usize>) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("golden");
    let source = std::fs::read_to_string(dir.join(format!("{name}.md"))).unwrap();
    let theme = Theme { lead: [(176, 112, 255), (0, 176, 255), (255, 94, 135)] };
    let mut md = Md::new(&source, &dir, width, 1.0, theme, true).unwrap();
    md.slide(0.0, f64::MAX, by, None);
    let high = md.map.height.ceil() as usize;
    // In strips, as it is shown: none may cut a letter that the next lacks.
    let mut now: Vec<u8> = (0..high.div_ceil(64)).flat_map(|n| md.strip(n as f64 * 64.0, 64, true)).take(width * high * 4).collect();
    for (r, c, a) in link.iter().flat_map(|i| &md.map.links[*i].at).flat_map(|r| chosen(*r, &theme)) {
        tint(&mut now, width, 0.0, &r, c, a);
    }
    let file = dir.join(format!("{file}.png"));
    if std::env::var_os("GOLDEN").is_some() {
        std::fs::write(&file, crate::print::png(now, width, high).unwrap()).unwrap();
        return;
    }
    let (was, wide, tall) = pixels(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!((wide, tall), (width, high), "{file:?}: the page has another size");
    let far = was.chunks(4).zip(now.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 60)).count();
    assert!(far * 500 < width * high, "{file:?}: {far} pixels look different");
}

#[test]
fn words() {
    same("words");
}

/// The link that Enter opens, of two in one paragraph, and one that is broken over two lines.
#[test]
fn links() {
    drawn("links", "links", 760, 0.0, Some(1));
}

#[test]
fn tables() {
    same("tables");
}

/// More than fits, in panes of 73, 60 and 40 columns of 8 pixels: all of it is still there.
#[test]
fn tables_wide() {
    for cols in [73, 60, 40] {
        drawn("tables-wide", &format!("tables-wide-{cols}"), cols * 8, 0.0, None);
    }
}

#[test]
fn headings() {
    same("headings");
}

#[test]
fn flowchart() {
    same("flowchart");
}

#[test]
fn sequence() {
    same("sequence");
}

#[test]
fn state() {
    same("state");
}

#[test]
fn refused() {
    same("refused");
}

#[test]
fn wide() {
    same("wide");
    drawn("wide", "wide-moved", 760, 130.0, None);

}

