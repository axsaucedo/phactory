// Reads a state diagram as a chart: its states are round boxes, and `[*]` is a dot where it starts
// and a ring where it ends. States in states, notes and forks are errors.
use crate::flow::{Chart, Edge, Kind, to_right};
use crate::{Error, Look, Stroke, plain, wrong};

pub fn read(n: usize, lines: &[(usize, &str)]) -> Result<Chart, Error> {
    let mut c = Chart::default();
    for &(n, l) in lines {
        let l = l.trim_end_matches(';').trim_end();
        let (what, text) = l.split_once(':').unwrap_or((l, ""));
        if let Some((from, to)) = what.split_once("-->") {
            let (from, to) = (state(&mut c, from, Kind::Start, n)?, state(&mut c, to, Kind::End, n)?);
            c.edges.push(Edge { from, to, text: plain(text, n)?, stroke: Stroke::Solid, heads: [false, true], seen: true, look: Look::default(), line: n });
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
