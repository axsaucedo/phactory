// What he types into the reader, in the bytes that terminals send for it: with the kitty
// keys that the reader asks for, and without. The owner, 2026-12-25: "when i hit
// alt+backspace it was bugging out and it was just closing the comment, when the
// expectation is that it would just delete the last word. Also when i was writing a long
// comment that was supposed to go multiline, the comment was just not visible".
mod hand;
use hand::Hand;

const PAGE: &str = "# Plan\n\nFirst we build it.\n\n- one thing\n- another thing\n\n[more](more.md)\n";
const CLICK: fn(u32, u32) -> String = |x, y| format!("\x1b[<0;{x};{y}M\x1b[<0;{x};{y}m");

fn open(name: &str) -> Hand {
    let mut h = Hand::open(name, PAGE, (100, 30));
    h.look();
    h
}

/// A page with a note open that says so much.
fn noting(name: &str, text: &str) -> Hand {
    let mut h = open(name);
    h.does("c");
    if !text.is_empty() {
        h.does(text);
    }
    h
}

/// Each key where the cursor is, and what it leaves. The note stays open.
#[test]
fn keys_that_edit_a_note() {
    let mut h = noting("edit", "");
    // Alt+backspace, as Ghostty sends it with and without kitty keys, ctrl+backspace, ctrl+w.
    for word in ["\x1b\x7f", "\x1b[127;3u", "\x1b[127;5u", "\x17", "\x1b[119;5u"] {
        h.does("too long, cut");
        h.does(word);
        assert_eq!(h.field(), ["too long,"], "{word:?}");
        h.does("\x15");
        assert_eq!(h.field(), [""], "{word:?}");
    }
    let edits: &[(&str, &str)] = &[
        ("\x01>", ">one two three"),
        ("\x1b[H>", ">one two three"),
        ("\x1b[97;5u>", ">one two three"),
        ("\x1b[1;9D>", ">one two three"), // cmd+left
        ("\x1bOH>\x1bOF<", ">one two three<"),
        ("\x01\x05<", "one two three<"),
        ("\x01\x1b[F<", "one two three<"),
        ("\x1b[D\x1b[D>", "one two thr>ee"),
        ("\x1b[D\x1b[D\x1b[C>", "one two thre>e"),
        ("\x1b[1;3D>", "one two >three"), // alt+left
        ("\x1bb\x1bb>", "one >two three"),
        ("\x1b\x1b[D>", "one two >three"),
        ("\x1b[1;5D\x1b[1;5D\x1b[1;5C>", "one two> three"),
        ("\x01\x1bf>", "one> two three"),
        ("\x01\x1b[102;3u>", "one> two three"),
        ("\x01\x1b[3~", "ne two three"),
        ("\x01\x1bd", " two three"),
        ("\x1bb\x0b", "one two "),
        ("\x1bb\x15", "three"),
        ("\x1b[1;3D\x1b\x7f", "one three"),
    ];
    for (keys, left) in edits {
        h.does("\x15\x0bone two three");
        h.does(keys);
        assert_eq!(h.field(), [left.trim()], "{keys:?}");
        h.does("\x05");
    }
    // What is one character to him goes as one: a flag, a family, an accent of its own.
    h.does("\x15a🇩🇪👨‍👩‍👧e\u{301}");
    h.does("\x7f\x7f");
    assert_eq!((h.field(), h.cursor), (vec!["a🇩🇪"], Some((29, 2 + 3))));
    // Keys with no meaning here do nothing, and type nothing.
    h.does("\x1b[15~\x1b[57358u\x1bx\x1b[1;5P\t.");
    assert_eq!(h.field(), ["a🇩🇪."]);
    h.does("\r");
    assert!(h.foot().contains("noted at line 1 in notes.txt"), "{}", h.foot());
    assert_eq!(h.notes(), "page.md:1: a🇩🇪.\n    > Plan\n");
}

/// Escape leaves the note, but not what is only the start of a key, however it is cut.
#[test]
fn escape_and_what_begins_like_it() {
    let mut h = noting("escape", "one two");
    h.send("\x1b");
    std::thread::sleep(std::time::Duration::from_millis(5));
    h.does("\x7f");
    assert_eq!(h.field(), ["one"]);
    h.send("\x1b[127");
    std::thread::sleep(std::time::Duration::from_millis(150));
    h.does(";3u");
    assert_eq!(h.field(), [""]);
    for escape in ["\x1b", "\x1b[27u"] {
        h.does("kept for him");
        h.does(escape);
        assert!(h.foot().contains("not noted: c on the same place has your text again"), "{}", h.foot());
        assert_eq!(h.notes(), "");
        // On another block there is nothing, and here all of it, with the cursor at its end.
        h.does("/another\rc");
        assert_eq!(h.field(), [""]);
        h.does("\x1b");
        assert!(h.foot().contains("q close"), "{}", h.foot());
        h.does("\x1bg");
        h.does("\x1b[27u");
        h.does("c");
        h.does("!");
        assert_eq!(h.field(), ["kept for him!"]);
        h.does("\x15");
    }
}

/// A paste is text, whatever is in it, also if it comes in pieces, and nowhere keys.
#[test]
fn a_paste() {
    let mut h = noting("paste", "");
    h.send("\x1b[200~first\r\nq\rthi");
    std::thread::sleep(std::time::Duration::from_millis(150));
    h.does("rd\x1b[3~\n\nlast\x1b[201~ and on");
    assert_eq!(h.field(), ["first", "q", "third[3~", "", "last and on"]);
    h.does("\r");
    assert_eq!(h.notes(), "page.md:1: first\n    q\n    third[3~\n    \n    last and on\n    > Plan\n");
    // Into a search as one line, and into the page not at all.
    h.does("/\x1b[200~another\nthing\x1b[201~\r");
    assert!(h.foot().contains("1 of 1"), "{}", h.foot());
    h.does("\x1b[200~q\x1b[201~");
    assert!(h.child.try_wait().unwrap().is_none(), "a pasted q closed the page");
}

/// A long note is in view as he types it: it goes on in the next row, and past six the
/// cursor's rows stay in view.
#[test]
fn a_long_note() {
    let mut h = noting("long", "");
    let words = |n: std::ops::Range<usize>| n.map(|i| format!("word{i:02} ")).collect::<String>();
    for i in 0..20 {
        h.send(&words(i..i + 1));
        h.take(20, 5);
    }
    h.look();
    let last = |h: &Hand| h.field().last().unwrap().to_string();
    assert_eq!(h.field(), [words(0..13).trim(), words(13..20).trim()]);
    assert_eq!(h.cursor, Some((29, 2 + 7 * 7)));
    h.does(&words(20..99));
    assert_eq!((h.field().len(), last(&h).ends_with("word98")), (6, true), "{:?}", h.field());
    // Up, and to the first row, which comes into view. Then down again.
    h.does(&"\x1b[A".repeat(20));
    assert_eq!((h.field()[0].starts_with("word00"), h.cursor), (true, Some((24, 2))));
    h.does(&"\x1b[B".repeat(20));
    assert!(last(&h).ends_with("word98"));
    // A word longer than a row is broken, and the cursor is never outside.
    h.does(&format!("\x15{}", "x".repeat(250)));
    assert_eq!(h.field().iter().map(|r| r.len()).collect::<Vec<_>>(), [96, 96, 58]);
    assert_eq!(h.cursor, Some((29, 2 + 58)));
    // Lines of his own: alt+Enter, shift+Enter and ctrl+j.
    h.does("\x15a\x1b\rb\x1b[13;2uc\nd");
    assert_eq!(h.field(), ["a", "b", "c", "d"]);
    h.does("\r");
    assert_eq!(h.notes(), "page.md:1: a\n    b\n    c\n    d\n    > Plan\n");
}

/// In a window of another size it is laid out again, and what he types while the reader
/// asks for that size is not lost. A window of few rows and columns has it too.
#[test]
fn a_note_in_a_window_that_changes() {
    let mut h = noting("resize", "a note of some more words than one row of the small window has");
    h.resize((30, 8));
    h.answer(", and");
    h.look();
    h.does(" more");
    let all = h.field().join(" ");
    assert_eq!(all, "a note of some more words than one row of the small window has, and more");
    assert_eq!((h.rows.len(), h.cursor.unwrap().0), (8, 7));
    assert!(h.rows.iter().all(|r| r.chars().count() <= 30), "{:?}", h.rows);
    h.resize((20, 3));
    h.answer("");
    h.look();
    h.does("!");
    assert_eq!(h.field(), ["has, and more!"]);
    // And the file is gone meanwhile, as when an agent moves it: the page stays.
    std::fs::remove_file(h.dir.join("page.md")).unwrap();
    h.resize((100, 30));
    h.answer("");
    h.look();
    h.does("\r");
    assert!(h.notes().starts_with("page.md:1: a note of") && h.notes().ends_with("more!\n    > Plan\n"), "{}", h.notes());
}

/// With the mouse while he writes: the note stays open and about what it was about.
#[test]
fn clicks_while_he_writes() {
    let mut h = noting("clicks", "about the title");
    for y in [120, 200, 300, 400, 900, 980] {
        h.does(&(CLICK(150, y) + "\x1b[<65;150;200M\x1b[<64;150;200M"));
    }
    h.does("\x1b[<0;100;120M\x1b[<32;300;200M\x1b[<0;300;200m!");
    assert_eq!(h.field(), ["about the title!"]);
    h.does("\r");
    assert_eq!(h.notes(), "page.md:1: about the title!\n    > Plan\n");
}

/// Ended from outside in the middle of a note: what he had typed is in the file.
#[test]
fn ended_in_the_middle() {
    let mut h = noting("ended", "done\r");
    h.does("/another\rcnot yet");
    assert_eq!(h.notes(), "page.md:1: done\n    > Plan\npage.md:6: (unfinished) not yet\n    > another thing\n");
    // SAFETY: a signal to a child of ours.
    unsafe { libc::kill(h.child.id() as i32, libc::SIGHUP) };
    h.take(1000, 200);
    assert_eq!(h.child.wait().unwrap().code(), Some(1));
    assert!(h.notes().ends_with("(unfinished) not yet\n    > another thing\n"));
}

/// The same keys in the search, which has one row: of a long one its end is in view.
#[test]
fn keys_that_edit_a_search() {
    let mut h = open("search");
    h.does("/another thingy");
    assert!(h.foot().contains("/ another thingy"));
    h.does("\x1b\x7f");
    assert!(h.foot().contains("/ another  "), "{}", h.foot());
    h.does("\x01x\x1b[3~\x1b[D\x1b[3~a");
    assert!(h.foot().contains("/ another  "), "{}", h.foot());
    h.does("\x1b[F\r");
    assert!(h.foot().contains("1 of 1"), "{}", h.foot());
    h.does(&format!("/{}end", "long ".repeat(40)));
    assert!(h.foot().contains("long end") && h.cursor.unwrap().1 < 99, "{}", h.foot());
    h.does("\x1b\rq\x1b[27u");
    assert!(h.foot().contains("q close"), "{}", h.foot());
}

/// What a drag takes: over lines that were broken to fit, blocks, and more of the page
/// than one picture has. Two clicks at two places are not two on a word.
#[test]
fn a_drag_and_clicks() {
    let long = "All of these words are in one long line that has to be broken to fit into the page. ".repeat(6);
    let mut h = Hand::open("drag", &format!("# Plan\n\n{long}\n\nThe *next* `block`.\n\nAnd one more.\n"), (100, 30));
    h.look();
    h.does(&format!("\x1b[<0;20;90M{}\x1b[<0;1500;700m", (1..15).map(|i| format!("\x1b[<32;{};{}M", 20 + i * 100, 90 + i * 43)).collect::<String>()));
    assert_eq!(h.copied, format!("Plan\n{}\nThe next block.\nAnd one more.", long.trim()));
    h.copied.clear();
    h.does(&(CLICK(300, 160) + &CLICK(700, 190)));
    assert_eq!(h.copied, "");
    h.does(&(CLICK(300, 160) + &CLICK(300, 160)));
    assert!(!h.copied.is_empty() && !h.copied.contains(' '), "{:?}", h.copied);
}

/// A heading is selected from its first letter, whatever its level, with a number and without,
/// from the letter or the margin, and from its end backwards. The owner, 2026-12-26: "why can't
/// i select the whole title '2. how...' i can only select from 'w..'".
#[test]
fn a_heading_from_its_first_letter() {
    for level in 1..=6 {
        for words in ["2. How it fits together", "How `it` fits *together*"] {
            let mut h = Hand::open(&format!("heading{level}{}", words.len()), &format!("{} {words}\n\nThe text under it.\n", "#".repeat(level)), (100, 30));
            h.look();
            for (from, to) in [(62, 1500), (10, 1500), (1500, 62)] {
                h.copied.clear();
                h.does(&format!("\x1b[<0;{from};95M\x1b[<32;400;95M\x1b[<32;{to};95M\x1b[<0;{to};95m"));
                assert_eq!(h.copied, words.replace(['`', '*'], ""), "level {level}, from {from}");
            }
        }
    }
}

/// A drag that begins past the end of a block, or ends before the start of one, has nothing of
/// it: the note is about the words that are selected, on their line, and is one row. The owner,
/// 2026-12-26: "now my writing comment is duplicated across two lines". The quote began with an
/// empty line, which was drawn as one.
#[test]
fn a_note_on_what_begins_after_a_heading() {
    let mut h = open("after");
    // The heading ends at 141 and the text is from 177 on.
    h.does("\x1b[<0;1200;100M\x1b[<32;800;180M\x1b[<32;1200;190M\x1b[<0;1200;190mc");
    assert!(h.rows[28].starts_with(" note on \"First we build it.\":"), "{:?}", h.rows);
    h.does("why\r");
    assert_eq!(h.notes(), "page.md:3: why\n    > First we build it.\n");
    // Upwards, to the left of the text's first letter: only the heading.
    h.does("\x1b[<0;10;190M\x1b[<32;60;150M\x1b[<32;10;100M\x1b[<0;10;100m");
    assert_eq!(h.copied, "Plan");
}

/// No key ends the page while a note is open, and none leaves it but Escape and ctrl+c: what is
/// typed next is still the note, a q too. On the reader before 2026-12-25 alt+backspace left the
/// note, and the q of the next word closed the page.
#[test]
fn no_key_in_a_note_ends_the_page() {
    let mut h = noting("stays", "some words");
    for k in ["\x7f", "\x08", "\x1b\x7f", "\x1b\x08", "\x1b[127;3u", "\x1b[127;5u", "\x1b[127;9u", "\x17", "\x15", "\x0b", "\x04", "\x1a", "\x1c", "\x1bq", "\x1b[113;3u", "\x1b[113;5u", "\x1b[113;9u", "\x1b[3~", "\x1b[3;3~", "\x1bd", "\x1b[1;3D", "\x1b[1;3A", "\x1b\x1b[D", "\x1b[Z", "\x1bOP", "\x1b[5~"] {
        h.does(&format!("{k}q"));
        assert!(h.child.try_wait().unwrap().is_none(), "{k:?} and q ended it");
        assert!(h.field().concat().contains('q'), "{k:?} left the note: {:?}", h.rows);
    }
    for leave in ["\x03", "\x1b[99;5u", "\x1b", "\x1b[27u"] {
        h.does(leave);
        assert!(h.foot().contains("not noted: c on the same place has your text again"), "{leave:?}: {}", h.foot());
        h.does("c");
    }
}

/// To another page and back, by its link: a note is about the page it was written on.
#[test]
fn a_link_and_back() {
    let mut h = open("link");
    std::fs::write(h.dir.join("more.md"), "# More\n\nOther words.\n").unwrap();
    // Its row is found by trying: a click on a link says where it led.
    for y in (300..700).step_by(30) {
        h.does(&CLICK(90, y));
        if h.foot().contains("more.md  Backspace goes back") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    assert!(h.foot().contains("more.md  Backspace goes back"), "{}", h.foot());
    h.does("cthere\r");
    h.does("\x7f");
    h.does("chere\r");
    assert_eq!(h.notes().matches("more.md:1: there\n    > More\n").count(), 1, "{}", h.notes());
    assert!(h.notes().contains("page.md:") && h.notes().contains(": here\n"), "{}", h.notes());
}

/// A page with nothing on it has nothing to note, and everything else does nothing.
#[test]
fn an_empty_page() {
    let mut h = Hand::open("empty", "", (100, 30));
    h.look();
    h.does("c");
    assert!(h.foot().contains("nothing here to leave a note on"), "{}", h.foot());
    h.does(&format!("Gg][ bndyN/word\r\x1b[<0;20;90M\x1b[<32;900;400M\x1b[<0;900;400m{}y", CLICK(400, 300)));
    assert!(h.child.try_wait().unwrap().is_none(), "it ended");
}

/// All of it in any order, 3000 pieces, cut anywhere: it never ends, and never draws the
/// cursor outside of the window. Always the same order, so a failure comes again.
#[test]
fn anything_in_any_order() {
    let mut h = Hand::open("any", &format!("{PAGE}\n{}\n\n```\nlet x = 1;\n```\n\n```mermaid\nflowchart LR\na --> b[A wide diagram] --> c[with a word] --> d[in each box] --> e[so that it moves] --> f[to both sides]\n```\n\n| a | b |\n|---|---|\n| 日本語 | 🇩🇪 |\n", "Many words. ".repeat(200)), (60, 14));
    h.look();
    let pool = [
        "c", "c", "/", "\r", "\x1b[27u", "\x1b", "a", "word ", "日本語", "👨‍👩‍👧", "e\u{301}", "\x7f", "\x1b\x7f", "\x1b[127;3u", "\x17", "\x15", "\x0b", "\x01", "\x05", "\x1b[A", "\x1b[B", "\x1b[C",
        "\x1b[D", "\x1bb", "\x1bf", "\x1b[3~", "\x1bd", "\x1b\r", "\x1b[200~two\nlines q\x1b[201~", "\x1b[<0;200;90M", "\x1b[<32;700;300M", "\x1b[<0;700;300m", "\x1b[<65;300;200M", "\x1b[<64;300;200M", "G", "g", " ", "b", "h", "l", "]", "n", "y",
        "a rather long piece of text that he has written without a stop ",
    ];
    let mut seed = 20261225u64;
    let mut any = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let mut held = Vec::new();
    for _ in 0..3000 {
        held.extend(pool[any(pool.len())].bytes());
        // Not after a lone ESC, or the next piece makes another key of it.
        if held.last() != Some(&0x1b) && any(3) == 0 {
            let cut = any(held.len());
            let (a, b) = held.split_at(cut);
            h.send_bytes(a);
            h.take(1, 0);
            h.send_bytes(b);
            held.clear();
            h.take(3, 1);
        }
    }
    // It may still be drawing what came of the last hundred.
    h.take(5000, 1000);
    assert!(h.child.try_wait().unwrap().is_none(), "it ended");
    h.does("\x1b[27u");
    h.does("\x1b[27u");
    h.does("/another\r");
    h.until(|h| h.foot().contains("1 of 1"));
    h.does("cstill here");
    h.until(|h| h.rows.last().unwrap().trim().ends_with("still here"));
    assert!(h.field().last().unwrap().ends_with("still here"), "{:?}", h.rows);
    let (y, x) = h.cursor.unwrap();
    assert!(y < 14 && x < 60, "the cursor is at {y}, {x}");
}

const LINKS: &str = "# Tasks\n\n- [one](tasks/one.md)\n- [two](TWO)\n\n[gone](gone.md)\n";

/// From link to link with the arrows, in with Enter and back with Backspace, to the same place and
/// link. By a path from the page and by a whole one. The host user, 27 December 2026: "the ability to move
/// up and down and click links with keyboard shortcuts".
#[test]
fn links_by_the_keyboard() {
    let mut h = open("links");
    std::fs::create_dir(h.dir.join("tasks")).unwrap();
    std::fs::write(h.dir.join("tasks/one.md"), "# One\n\n[the overview](../page.md)\n").unwrap();
    std::fs::write(h.dir.join("two.md"), "# Two\n").unwrap();
    let more = LINKS.replace("TWO", &h.dir.join("two.md").display().to_string());
    std::fs::write(h.dir.join("more.md"), more).unwrap();
    // Enter with no link chosen is nothing.
    h.does("\r");
    assert!(h.foot().contains("q close"), "{}", h.foot());
    h.does("\x1b[B");
    assert!(h.foot().contains("more.md  Enter opens"), "{}", h.foot());
    h.does("\r");
    assert!(h.foot().contains("more.md  Backspace goes back"), "{}", h.foot());
    h.does("\x1b[B");
    assert!(h.foot().contains("tasks/one.md  Enter opens"), "{}", h.foot());
    h.does("\r");
    assert!(h.foot().contains("one.md  Backspace goes back"), "{}", h.foot());
    h.does("\x7f");
    // Back at the same link: the next one is the one after it.
    h.does("\x1b[B");
    assert!(h.foot().contains("two.md  Enter opens"), "{}", h.foot());
    h.does("\r");
    assert!(h.foot().contains("two.md  Backspace goes back"), "{}", h.foot());
    h.does("\x7f");
    h.does("\x1b[B");
    h.does("\r");
    assert!(h.foot().contains("gone.md: No such file"), "{}", h.foot());
    h.does("\x1b[A");
    assert!(h.foot().contains("two.md  Enter opens"), "{}", h.foot());
    // The page that began it all, by a way round: it is the same file, and named so in a note.
    h.does("\x1b[A\r");
    h.does("\x1b[B\r");
    assert!(h.foot().contains("page.md  Backspace goes back"), "{}", h.foot());
    h.does("cround\r");
    assert!(h.notes().contains("page.md:1: round\n") && !h.notes().contains(".."), "{}", h.notes());
}

/// Tab runs the other view in place of the page, with the terminal as any program expects it, and the page is back
/// where it was when that ends. The host user, 27 December 2026: "we can make it tab to switch instead of m".
#[test]
fn tab_shows_the_other_view() {
    let command = "stty -a | grep -o ' icanon'; echo here; read x; echo \"$x\" > said; [ \"$x\" != bad ]";
    let mut h = Hand::open_with("tab", PAGE, (100, 30), &["--tab", command]);
    h.look();
    assert!(h.foot().contains("Tab switches"), "{}", h.foot());
    h.does("/another\r");
    for (word, foot) in [("good", "Tab switches"), ("bad", "the second view ended with exit status: 1")] {
        h.send("\t");
        h.take(5000, 300);
        let out = String::from_utf8_lossy(&std::mem::take(&mut h.out)).into_owned();
        assert!(out.contains("\x1b[?1049l") && out.contains(" icanon\r\nhere"), "{out:?}");
        h.send(&format!("{word}\n"));
        h.answer("");
        h.look();
        assert_eq!(std::fs::read_to_string(h.dir.join("said")).unwrap(), format!("{word}\n"));
        assert!(h.foot().contains(foot), "{}", h.foot());
    }
    // The search is still where it was, and in a note Tab is no switch.
    h.does("n");
    assert!(h.foot().contains("1 of 1"), "{}", h.foot());
    h.does("c\tthis\r");
    assert!(h.notes().contains(": this\n    > another thing"), "{}", h.notes());
}

#[test]
fn tab_without_another_view() {
    let mut h = open("no-tab");
    h.does("\t");
    assert!(h.foot().contains("Tab has no second view"), "{}", h.foot());
}
