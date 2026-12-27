// `--watch`: the page follows its file. The host user, 27 December 2026: "Main thing to check is if ph view is
// dynamic and refreshse in real time, or whether we need a --watch or such." What is on the page is seen
// by a search that stands open, and where it is by what a note would be about.
mod hand;
use hand::Hand;
use std::time::{Duration, Instant};

fn page(parts: std::ops::Range<i32>, more: &str) -> String {
    format!("# Plan\n\n{more}{}", parts.map(|i| format!("Words of part {i}.\n\n")).collect::<String>())
}

fn open(name: &str, more: &[&str]) -> Hand {
    let mut h = Hand::open_with(name, &page(1..100, ""), (100, 30), more);
    h.look();
    h
}

/// The same keys until this holds: the page follows its file when it comes to it.
fn again(h: &mut Hand, keys: &str, holds: impl Fn(&Hand) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !holds(h) {
        assert!(Instant::now() < end, "not after 20 s either: {:?}", h.rows);
        h.does(keys);
    }
}

/// How far down the page he is, in percent.
fn part(h: &Hand) -> u32 {
    h.foot().trim().trim_end_matches('%').rsplit(' ').next().unwrap().parse().unwrap_or(0)
}

fn write(h: &Hand, text: &str) {
    std::fs::write(h.dir.join("page.md"), text).unwrap();
}

/// What a note would be about now: the first block in view.
fn at(h: &mut Hand) -> String {
    h.does("c");
    h.until(|h| h.rows.iter().any(|r| r.contains("note on")));
    let about = h.rows.iter().find(|r| r.contains("note on")).expect("a note is open").split('"').nth(1).unwrap().to_string();
    h.does("\x1b");
    h.until(|h| !h.rows.iter().any(|r| r.contains("note on")));
    about
}

/// The same part, or the one beside it: a page moves by whole rows, and new lines above are rarely that high.
fn close(a: &str, b: &str) {
    let n = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>().parse::<i32>().unwrap();
    assert!(n(a).abs_diff(n(b)) < 2, "{a:?} and {b:?}");
}

/// Written over, replaced by a new file, gone for a while, and empty for a while. The search goes on.
#[test]
fn it_follows_its_file() {
    let mut h = open("follows", &["--watch"]);
    h.says("/fresh\r", "not found");
    h.says("/part 7.\r", "1 of 1");
    write(&h, &page(1..100, "Of part 7.\n\n"));
    h.until(|h| h.foot().contains("of 2 "));
    let new = h.dir.join(".page.md.swp");
    std::fs::write(&new, page(1..100, "Of part 7. Of part 7.\n\n")).unwrap();
    std::fs::rename(&new, h.dir.join("page.md")).unwrap();
    h.until(|h| h.foot().contains("of 3 "));
    std::fs::remove_file(h.dir.join("page.md")).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    h.says("n", "of 3 ");
    write(&h, "");
    std::thread::sleep(Duration::from_millis(1500));
    h.says("n", "of 3 ");
    write(&h, &page(1..100, ""));
    h.until(|h| h.foot().contains("1 of 1"));
    // One that he is still typing. That the page is new shows in how far down it he is, half and then an eighth.
    h.says("/part 50.\r", "1 of 1");
    h.says("/fresh", "/ fresh");
    assert!(part(&h) > 40, "{}", h.foot());
    write(&h, &page(1..400, "Some fresh words.\n\n"));
    h.until(|h| part(h) < 20);
    assert!(h.foot().contains("/ fresh"), "{}", h.foot());
    h.says("\r", "1 of 1");
}

/// Lines come above, lines go, one moves away: he reads on where he was. And a note that he writes meanwhile
/// is about the same words, by their new line.
#[test]
fn the_place_and_a_note_stay() {
    let mut h = open("place", &["--watch"]);
    h.does("  ");
    h.until(|h| part(h) > 0);
    let was = at(&mut h);
    assert!(was.starts_with("Words of part "), "{was}");
    let n: i32 = was.trim_matches(|c: char| !c.is_ascii_digit()).parse().unwrap();
    h.does("c");
    h.does("why");
    let text = page(1..100, &"New.\n\n".repeat(20)).replace(&format!("Words of part {}.\n\n", n + 1), "") + &format!("Words of part {}.\n", n + 1);
    write(&h, &text);
    let line = text.lines().position(|l| l == was).unwrap() + 1;
    // Each letter brings what is in the file up to date, so that says when the page is new.
    again(&mut h, "x\x7f", |h| h.notes().starts_with(&format!("page.md:{line}: (unfinished) why")));
    h.does(" so");
    h.until(|h| h.field() == ["why so"]);
    h.does("\r");
    assert!(h.foot().contains(&format!("noted at line {line} ")), "{}", h.foot());
    assert_eq!(h.notes(), format!("page.md:{line}: why so\n    > {was}\n"));
    close(&at(&mut h), &was);
}

/// A page behind a link is watched as well, and the way back leads to where he was, though the page has changed.
#[test]
fn behind_a_link_and_back() {
    let mut h = Hand::open_with("behind", &page(1..100, "").replace("part 50.", "part 50, [more](more.md)."), (100, 30), &["--watch"]);
    std::fs::write(h.dir.join("more.md"), "# More\n").unwrap();
    h.look();
    h.says("/part 50\r", "1 of 1");
    h.does("\x1b");
    let was = at(&mut h);
    h.does("\x1b[B");
    h.says("\r", "more.md  Backspace goes back");
    write(&h, &page(1..100, &"New.\n\n".repeat(9)).replace("part 50.", "part 50, [more](more.md)."));
    h.says("/fresh\r", "not found");
    std::fs::write(h.dir.join("more.md"), "# More\n\nSome fresh words.\n").unwrap();
    again(&mut h, "/fresh\r", |h| h.foot().contains("1 of 1"));
    h.does("\x7f");
    close(&at(&mut h), &was);
    h.says("\r", "more.md  Backspace goes back");
}

/// Without `--watch` he reads what he opened.
#[test]
fn only_when_asked() {
    let mut h = open("asked", &[]);
    write(&h, "# Fresh\n");
    std::thread::sleep(Duration::from_millis(1500));
    h.says("/fresh\r", "not found");
}
