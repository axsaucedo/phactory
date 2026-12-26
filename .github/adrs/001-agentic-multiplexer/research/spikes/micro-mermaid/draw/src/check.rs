// Faults a program can see in a drawing: words out of the picture, over words or over a border, and
// arrows through boxes or words that they do not belong to, such as the title of a group, words that
// stick out of their box, and a picture made too small to read. How often arrows cross, too.
use micro_mermaid::{Drawing, Face, Point, Role, Shape, Step};

type Area = (f64, f64, f64, f64);

/// Under this share of its size a picture counts as too small.
const SMALLEST: f64 = 0.65;

/// If words are inside of one of the shapes that hold words. In a diamond their corners have to be.
fn held(a: &Area, shapes: &[Shape]) -> bool {
    shapes.iter().any(|s| match s {
        Shape::Rect { at, size, .. } => a.0 >= at.0 && a.1 >= at.1 && a.2 <= at.0 + size.0 && a.3 <= at.1 + size.1,
        Shape::Polygon { points: p, role: Role::Node } if p.len() == 4 => {
            let (x, y, w, h) = (p[0].0, p[1].1, p[1].0 - p[0].0, p[2].1 - p[1].1);
            [a.0, a.2].iter().all(|c| [a.1, a.3].iter().all(|d| (c - x).abs() / w + (d - y).abs() / h <= 1.0))
        }
        // A cylinder, between its two curves.
        Shape::Polygon { points: p, role: Role::Node } => a.0 >= p[0].0 && a.2 <= p[24].0 && a.1 >= p[0].1 && a.3 <= p[p.len() - 1].1 + 7.0,
        _ => false,
    })
}

pub fn report(d: &Drawing, k: f64, measure: impl Fn(&str, Face) -> Point) -> String {
    let (mut boxes, mut words, mut lines, mut heads) = (Vec::<Area>::new(), Vec::<(String, Area, Role)>::new(), Vec::<Vec<Point>>::new(), 0);
    let mut round = Vec::new();
    for s in &d.shapes {
        match s {
            Shape::Rect { at, size, radius, role: Role::Node | Role::Note, .. } => {
                round.push((boxes.len(), *radius));
                boxes.push((at.0, at.1, at.0 + size.0, at.1 + size.1));
            }
            Shape::Polygon { points, role: Role::Node } if points.len() > 4 => {
                // A cylinder, without its curves.
                let (a, b) = (points[0], points[points.len() - 1]);
                boxes.push((a.0, a.1, points[24].0, b.1));
            }
            Shape::Polygon { points, role: Role::Node } => {
                // The part of a diamond that is a rectangle: at its corners is nothing.
                let (w, h) = ((points[1].0 - points[3].0) / 4.0, (points[2].1 - points[0].1) / 4.0);
                boxes.push((points[3].0 + w, points[0].1 + h, points[1].0 - w, points[2].1 - h));
            }
            Shape::Polygon { .. } => heads += 1,
            Shape::Text { middle, text, face, role } => {
                let (w, h) = measure(text, *face);
                words.push((text.clone(), (middle.0 - w / 2.0, middle.1 - h * 0.35, middle.0 + w / 2.0, middle.1 + h * 0.35), *role));
            }
            Shape::Path { from, steps, role: Role::Edge, .. } => {
                let (mut line, mut at) = (vec![*from], *from);
                for step in steps {
                    let (a, b, e) = match *step {
                        Step::Line(p) => (at, p, p),
                        Step::Curve(a, b, e) => (a, b, e),
                    };
                    for t in (1..=24).map(|t| t as f64 / 24.0) {
                        let s = 1.0 - t;
                        let on = |p: fn(Point) -> f64| s * s * s * p(at) + 3.0 * s * s * t * p(a) + 3.0 * s * t * t * p(b) + t * t * t * p(e);
                        line.push((on(|p| p.0), on(|p| p.1)));
                    }
                    at = e;
                }
                lines.push(line);
            }
            _ => {}
        }
    }
    let mut out = format!("{:.0} x {:.0}, drawn at {:.0}%, boxes {}, lines {}, heads {heads}, words {}", d.size.0, d.size.1, k * 100.0, boxes.len(), lines.len(), words.len());
    if k < SMALLEST {
        out += &format!("\n  FAULT too small: drawn at {:.0}%", k * 100.0);
    }
    let over = |a: &Area, b: &Area| a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3;
    for (i, (t, a, role)) in words.iter().enumerate() {
        if a.0 < 0.0 || a.1 < 0.0 || a.2 > d.size.0 || a.3 > d.size.1 {
            out += &format!("\n  FAULT cut off: {t}");
        }
        if *role != Role::Edge && !held(a, &d.shapes) {
            out += &format!("\n  FAULT words out of their box: {t}");
        }
        for o in words[i + 1..].iter().filter(|o| over(a, &o.1)) {
            out += &format!("\n  FAULT words over words: {t} / {}", o.0);
        }
        if *role != Role::Node && *role != Role::Note && boxes.iter().any(|b| over(a, b)) {
            out += &format!("\n  FAULT words over a box: {t}");
        }
        if lines.iter().flatten().any(|p| p.0 > a.0 && p.0 < a.2 && p.1 > a.1 && p.1 < a.3) {
            out += &format!("\n  FAULT an arrow through the words: {t}");
        }
    }
    for (i, a) in boxes.iter().enumerate() {
        if boxes[i + 1..].iter().any(|b| over(a, b)) {
            out += "\n  FAULT a box over a box";
        }
        // In the corner that a round border leaves free an arrow is outside.
        let r = round.iter().find(|r| r.0 == i).map_or(0.0, |r| r.1);
        let off = |p: f64, from: f64, to: f64| (from + r - p).max(p - to + r).max(0.0);
        let inside = |p: &Point| p.0 > a.0 + 2.0 && p.0 < a.2 - 2.0 && p.1 > a.1 + 2.0 && p.1 < a.3 - 2.0 && off(p.0, a.0, a.2).hypot(off(p.1, a.1, a.3)) <= (r - 0.5).max(0.0);
        let through = lines.iter().filter(|l| l.iter().any(inside)).count();
        if through > 0 {
            out += &format!("\n  FAULT {through} arrows through the box at {:.0}, {:.0}", a.0, a.1);
        }
    }
    let side = |a: Point, b: Point, c: Point| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let mut crossings = 0;
    for (i, a) in lines.iter().enumerate() {
        for b in &lines[i + 1..] {
            for p in a.windows(2) {
                crossings += b.windows(2).filter(|q| side(p[0], p[1], q[0]) * side(p[0], p[1], q[1]) < 0.0 && side(q[0], q[1], p[0]) * side(q[0], q[1], p[1]) < 0.0).count();
            }
        }
    }
    out + &format!("\n  crossings of arrows: {crossings}")
}
