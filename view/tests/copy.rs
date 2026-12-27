// What a drag copies is the text and not how it was broken to fit. The host user, 27 December 2026: "every time i copy
// from this in ph view it's buggy, because it adds a space after each line. fix this", of a path that came out as
// `/Users/somebody/Programming/ agentic/phantom-board/.github/adrs/001- the-board/research/look/index.html`.
mod hand;
use hand::Hand;

const PATH: &str = "/Users/somebody/Programming/agentic/phantom-board/.github/adrs/001-the-board/research/look/index.html";

/// All of a page of so many columns by a drag over it, which is what comes between its first and its last letter.
fn copied(name: &str, page: &str, cols: u16) -> String {
    let mut h = Hand::open(name, page, (cols, 40));
    h.says("", "space b");
    let end = cols as u32 * 16 - 4;
    h.says(&format!("\x1b[<0;4;4M\x1b[<32;{end};1200M\x1b[<0;{end};1200m"), "copied ");
    h.until(|h| !h.copied.is_empty());
    h.copied.clone()
}

/// In a pane as wide as this it is broken more than once, after a slash and after a dash. Each width breaks it elsewhere.
#[test]
fn a_path_and_a_command() {
    for cols in [48, 55, 60, 73] {
        assert_eq!(copied("path", &format!("Open {PATH} now.\n"), cols), format!("Open {PATH} now."), "{cols}");
        let command = format!("open {PATH} --with \"Some Program\" --and-an-option");
        assert_eq!(copied("span", &format!("Then `{command}` in a shell of your own, and look at it.\n"), cols), format!("Then {command} in a shell of your own, and look at it."), "{cols}");
    }
}

/// Lines of a paragraph are one in the page, and only what the source ends ends a line: a hard break, an item, a paragraph.
#[test]
fn words_and_lists() {
    let page = "Some words that go on for so long that they have to break at a blank more than once,\nalso where the source has a new line.\n\n- first a long item that has to break as well, somewhere in the middle of it\n- second\n\nOne  \ntwo\n";
    let text = "Some words that go on for so long that they have to break at a blank more than once, also where the source has a new line.\nfirst a long item that has to break as well, somewhere in the middle of it\nsecond\nOne\ntwo";
    assert_eq!(copied("words", page, 50), text);
}

/// As in the source: its blanks, its tabs, its empty lines, and a long line in one piece.
#[test]
fn a_block_of_code() {
    let code = format!("if true; then\n\topen {PATH}\n\n    echo  \"two  blanks\"\nfi");
    for cols in [48, 60, 100] {
        assert_eq!(copied("code", &format!("```sh\n{code}\n```\n"), cols), code, "{cols}");
    }
}

/// A cell that is broken is one piece, and the cells of a row are apart by a tab.
#[test]
fn a_cell_of_a_table() {
    let page = format!("| What | Where |\n|---|---|\n| the page | {PATH} |\n");
    assert_eq!(copied("cell", &page, 60), format!("What\tWhere\nthe page\t{PATH}"));
}

/// Two clicks take a whole path and three the whole line, also where they were broken.
#[test]
fn clicks_on_what_is_broken() {
    let mut h = Hand::open("clicks", &format!("Open {PATH} now.\n"), (48, 40));
    h.says("", "space b");
    let click = "\x1b[<0;200;60M\x1b[<0;200;60m";
    h.does(&click.repeat(2));
    h.until(|h| h.copied == PATH);
    std::thread::sleep(std::time::Duration::from_millis(500));
    h.does(&click.repeat(3));
    h.until(|h| h.copied == format!("Open {PATH} now."));
}
