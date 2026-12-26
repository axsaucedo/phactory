// Reads a state diagram as a chart: its states are round boxes, and `[*]` is a dot where it starts
// and a ring where it ends. A note hangs on its state by a dashed line, under it and not beside it.
// States in states and forks are errors.
use crate::flow::{Chart, Edge, Kind, to_right};
use crate::{Error, Look, Stroke, plain, wrong};

pub fn read(n: usize, lines: &[(usize, &str)]) -> Result<Chart, Error> {
    let mut c = Chart::default();
    let mut lines = lines.iter();
    while let Some(&(n, l)) = lines.next() {
        let l = l.trim_end_matches(';').trim_end();
        if let Some(who) = l.strip_prefix("note right of ").or(l.strip_prefix("note left of ")) {
            let (who, text) = match who.split_once(':') {
                Some((who, text)) => (who, text.to_string()),
                None => {
                    let text: Vec<&str> = lines.by_ref().map(|l| l.1).take_while(|l| *l != "end note").collect();
                    (who, text.join("\n"))
                }
            };
            let (from, to) = (state(&mut c, who, Kind::Round, n)?, c.node(&format!("note {n}"), None));
            (c.nodes[to].kind, c.nodes[to].text) = (Kind::Note, plain(&text, n)?);
            c.edges.push(Edge { from, to, text: String::new(), stroke: Stroke::Dashed, heads: [false; 2], seen: true, look: Look::default(), long: 0, line: n });
            continue;
        }
        let (what, text) = l.split_once(':').unwrap_or((l, ""));
        if let Some((from, to)) = what.split_once("-->") {
            let (from, to) = (state(&mut c, from, Kind::Start, n)?, state(&mut c, to, Kind::End, n)?);
            c.edges.push(Edge { from, to, text: plain(text, n)?, stroke: Stroke::Solid, heads: [false, true], seen: true, look: Look::default(), long: 0, line: n });
        } else if let Some(way) = l.strip_prefix("direction ") {
            c.right = to_right(way, n)?;
        } else {
            let named = l.strip_prefix("state \"").and_then(|r| r.split_once("\" as "));
            let (text, id) = named.unwrap_or((text, what.strip_prefix("state ").unwrap_or(what)));
            let i = state(&mut c, id, Kind::Round, n)?;
            if !text.is_empty() {
                c.nodes[i].text = plain(text, n)?;
            }
        }
    }
    c.checked(n)
}

/// The state of this name. `[*]` is not the same one where it starts and where it ends.
fn state(c: &mut Chart, id: &str, dot: Kind, n: usize) -> Result<usize, Error> {
    let id = id.trim();
    if id == "[*]" && dot != Kind::Round {
        let i = c.node(if dot == Kind::Start { "[*] start" } else { "[*] end" }, None);
        (c.nodes[i].kind, c.nodes[i].text) = (dot, String::new());
        return Ok(i);
    }
    if id.is_empty() || id.contains(|c: char| !c.is_alphanumeric() && !"_-.".contains(c)) {
        return wrong(n, format!("\"{id}\" is not a state that is drawn: a --> b: words, state \"words\" as a, a: words and [*] are"));
    }
    let i = c.node(id, None);
    c.nodes[i].kind = Kind::Round;
    Ok(i)
}
