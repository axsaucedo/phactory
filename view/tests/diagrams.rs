// A block of Mermaid in the reader: its words can be found, selected and given a note as other words are,
// and one that is too wide is moved sideways, with its words. The owner, 2026-12-26: "needs to be mermaid
// always". What it looks like is in golden/; this is what a click and a key do on it.
mod hand;
use hand::Hand;

/// Boxes in a row, which is wider than the window also when it is drawn as small as a diagram gets.
fn wide() -> String {
    let steps: Vec<String> = (1..=14).map(|i| format!("s{i}[step{i}]")).collect();
    format!("# Plan\n\n```mermaid\nflowchart LR\n    {}\n```\n\nUnder it.\n", steps.join(" --> "))
}

/// A note on what is at this place of the window, and what it says it is about.
fn about(h: &mut Hand, x: u32, y: u32) -> String {
    let had = h.notes().len();
    h.does(&format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m"));
    h.does("cx\r");
    h.notes()[had..].into()
}

#[test]
fn a_wide_diagram_moves_sideways_with_its_words() {
    let mut h = Hand::open("wide", &wide(), (100, 30));
    h.look();
    // The middle of the first box. The line is that of the fence.
    let (x, y) = (130, 200);
    assert_eq!(about(&mut h, x, y), "page.md:3: x\n    > step1\n");
    h.does("\x1b[C\x1b[C\x1b[Cl");
    assert_eq!(about(&mut h, x, y), "page.md:3: x\n    > step5\n");
    h.does("\x1b[D\x1b[D\x1b[D\x1b[D\x1b[D");
    assert_eq!(about(&mut h, x, y), "page.md:3: x\n    > step1\n", "no further than where it began");
    // A word that is off the page comes into it when it is found, and the last box is the end.
    h.does("/step14\r");
    assert!(h.foot().contains("1 of 1"), "{}", h.foot());
    let found = about(&mut h, 1500, y);
    assert_eq!(found, "page.md:3: x\n    > step14\n");
    h.does(&"l".repeat(40));
    assert_eq!(about(&mut h, 1500, y), found);
    h.does("q");
}

#[test]
fn words_of_a_diagram_are_words_of_the_page() {
    let page = "# Plan\n\n```mermaid\nflowchart TD\n    a[Some words that are so many that they stand in more lines] --> b[Second]\n    a --> c[Third]\n```\n\n```mermaid\npie\n    \"x\" : 1\n```\n\nUnder it.\n";
    let mut h = Hand::open("words", page, (100, 40));
    h.look();
    h.does("/lines\rcx\r");
    assert_eq!(h.notes(), "page.md:3: x\n    > Some words that are so many that they stand in more lines\n");
    // From the page's first line to its last: the labels come as one reads them.
    h.does("g");
    h.does("\x1b[<0;60;60M\x1b[<32;900;900M\x1b[<32;1590;1200M\x1b[<0;1590;1200m");
    assert!(h.copied.starts_with("Plan\nSome words that are so many that they stand in more lines\nSecond\tThird\nnot drawn: line 10: \"pie\" is not a kind that is drawn"), "{}", h.copied);
    assert!(h.copied.ends_with("Under it."), "{}", h.copied);
    // Nothing to move, and nothing breaks.
    h.does("\x1b[C\x1b[D");
    h.does("q");
}
