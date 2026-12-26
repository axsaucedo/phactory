// Places a flowchart, in layers (after Sugiyama). Every box gets a layer, and between two layers of
// boxes is one for the words of arrows. An arrow is a chain of points, one in each layer it passes,
// that keep their room beside the boxes and the words there, and it bends only between layers. So no
// arrow can go through a box or through words, whatever the diagram. A group is laid out by itself
// first and is then one large box.
//
// "Across" is along a layer and "down" from layer to layer. For LR the two are swapped at the end.
use crate::flow::{Chart, Kind};
use crate::{Drawing, HEAD, Label, Point, Role, Shape, Step, Stroke, Words, head, spread};

/// What is laid out: a box, or a group with all in it. Its places are from its top left corner.
struct Part {
    size: Point,
    shapes: Vec<Shape>,
    /// Every node in it: which, its top left corner and its size.
    nodes: Vec<(usize, Point, Point)>,
}

/// What stands in a layer: first all parts, then the points of arrows.
struct Item {
    across: f64,
    down: f64,
    label: Option<Label>,
    layer: usize,
    /// Its neighbours in the layer above and in the one below.
    links: [Vec<Link>; 2],
}

struct Link {
    to: usize,
    /// Where the arrow is at the other one and at this one, from the middle of each.
    there: f64,
    here: f64,
    /// How much it matters that it is straight.
    weight: f64,
}

/// An arrow that is part of this level, turned so that it runs down.
struct Run {
    edge: usize,
    /// The nodes at its ends, which may be deep in the parts.
    ends: [usize; 2],
    /// It was turned: its head is at the upper end.
    back: bool,
    /// The items it goes through, from part to part.
    items: Vec<usize>,
}

pub fn place(chart: &Chart, words: &Words) -> Drawing {
    let all = level(chart, None, words);
    Drawing { size: all.size, shapes: all.shapes }
}

fn part(chart: &Chart, n: usize, words: &Words) -> Part {
    let node = &chart.nodes[n];
    let label = words.label(&node.text);
    let mut shapes = Vec::new();
    if node.kind == Kind::Group {
        const PAD: f64 = 16.0;
        let inner = level(chart, Some(n), words);
        let top = if label.h > 0.0 { label.h + 18.0 } else { PAD };
        let size = (inner.size.0.max(label.w) + 2.0 * PAD, inner.size.1 + top + PAD);
        shapes.push(Shape::Rect { at: (0.0, 0.0), size, radius: 8.0, role: Role::Group, stroke: Stroke::Solid });
        label.put((PAD + label.w / 2.0, 10.0 + label.h / 2.0), Role::Group, &mut shapes);
        let by = ((size.0 - inner.size.0) / 2.0, top);
        shapes.extend(inner.shapes.into_iter().map(|s| moved(s, by)));
        let mut nodes = vec![(n, (0.0, 0.0), size)];
        nodes.extend(inner.nodes.into_iter().map(|(i, at, s)| (i, add(at, by), s)));
        return Part { size, shapes, nodes };
    }
    let (w, h) = ((label.w + 32.0).max(72.0), label.h + 22.0);
    let size = if node.kind == Kind::Diamond { (w * 1.25, h * 1.7) } else { (w, h) };
    let (x, y) = (size.0 / 2.0, size.1 / 2.0);
    shapes.push(match node.kind {
        Kind::Diamond => Shape::Polygon { points: vec![(x, 0.0), (size.0, y), (x, size.1), (0.0, y)], role: Role::Node },
        k => Shape::Rect { at: (0.0, 0.0), size, radius: if k == Kind::Round { y.min(18.0) } else { 6.0 }, role: Role::Node, stroke: Stroke::Solid },
    });
    label.put((x, y), Role::Node, &mut shapes);
    Part { size, shapes, nodes: vec![(n, (0.0, 0.0), size)] }
}

/// All that is directly in a group, or in the chart.
fn level(chart: &Chart, of: Option<usize>, words: &Words) -> Part {
    let turn = |p: Point| if chart.right { (p.1, p.0) } else { p };
    let ids: Vec<usize> = (0..chart.nodes.len()).filter(|i| chart.nodes[*i].parent == of).collect();
    let parts: Vec<Part> = ids.iter().map(|n| part(chart, *n, words)).collect();
    // Where a node is in its part, across and down.
    let inside = |i: usize, n: usize| parts[i].nodes.iter().find(|x| x.0 == n).map(|x| (turn(x.1), turn(x.2))).unwrap_or_default();

    let mut runs = Vec::new();
    for (e, edge) in chart.edges.iter().enumerate() {
        let find = |n| chart.child(of, n).and_then(|c| ids.iter().position(|i| *i == c));
        if let (Some(a), Some(b)) = (find(edge.from), find(edge.to)) && a != b {
            runs.push(Run { edge: e, ends: [edge.from, edge.to], back: false, items: vec![a, b] });
        }
    }
    let layers = layers(ids.len(), &mut runs);
    let mut items: Vec<Item> = parts.iter().zip(&layers).map(|(p, l)| {
        let (across, down) = turn(p.size);
        Item { across, down, label: None, layer: l * 2, links: Default::default() }
    }).collect();
    let deep = items.iter().map(|i| i.layer + 1).max().unwrap_or(0);

    // The points of the arrows, the short arrows first. The words of a long one go where there are
    // fewest others, and then near its middle.
    let mut used = vec![0.0; deep];
    let mut by_length: Vec<usize> = (0..runs.len()).collect();
    by_length.sort_by_key(|r| layers[runs[*r].items[1]] - layers[runs[*r].items[0]]);
    for r in by_length {
        let run = &mut runs[r];
        let edge = &chart.edges[run.edge];
        let (a, b) = (run.items[0], run.items[1]);
        let (from, to) = (items[a].layer, items[b].layer);
        let label = words.label(&edge.text);
        let (across, down) = turn((label.w + 8.0, label.h + 4.0));
        let at = (from + 1..to).step_by(2).min_by(|x, y| {
            let far = |l: usize| (l as f64 - (from + to) as f64 / 2.0).abs();
            (used[*x], far(*x)).partial_cmp(&(used[*y], far(*y))).unwrap()
        });
        let mut chain = vec![a];
        for layer in from + 1..to {
            let mut item = Item { across: 0.0, down: 0.0, label: None, layer, links: Default::default() };
            if Some(layer) == at && label.w > 0.0 {
                used[layer] += across;
                item = Item { across, down, label: Some(label.clone()), ..item };
            }
            items.push(item);
            chain.push(items.len() - 1);
        }
        chain.push(b);
        // From the middle of a part to the middle of the node in it.
        let off = |i: usize, n: usize| {
            let (at, size) = inside(i, n);
            at.0 + size.0 / 2.0 - turn(parts[i].size).0 / 2.0
        };
        let last = chain.len() - 2;
        for k in 0..=last {
            let (up, low) = (chain[k], chain[k + 1]);
            let here = if k == 0 { off(a, run.ends[0]) } else { 0.0 };
            let there = if k == last { off(b, run.ends[1]) } else { 0.0 };
            // One that comes back is led round, and does not pull its boxes to the side.
            let weight = if k > 0 && k < last { 6.0 } else if run.back { 0.2 } else { 1.0 };
            items[up].links[1].push(Link { to: low, there, here, weight });
            items[low].links[0].push(Link { to: up, there: here, here: there, weight });
        }
        run.items = chain;
    }

    let rows = order(&items, deep);
    let mut x = across(&items, &rows);
    straighten(&items, &rows, &runs, &mut x);

    // Where each arrow leaves and enters its boxes: towards its next point, in the order of these.
    let mut ports = vec![[0.0; 2]; runs.len()];
    let mut ends: Vec<(usize, usize, f64, usize)> = Vec::new();
    for (r, run) in runs.iter().enumerate() {
        ends.push((run.ends[0], 1, x[run.items[1]], r));
        ends.push((run.ends[1], 0, x[run.items[run.items.len() - 2]], r));
    }
    ends.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)).then(a.2.total_cmp(&b.2)));
    for same in ends.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
        let (n, side, _, r) = same[0];
        let i = if side == 1 { runs[r].items[0] } else { runs[r].items[runs[r].items.len() - 1] };
        let (at, size) = inside(i, n);
        let middle = x[i] - items[i].across / 2.0 + at.0 + size.0 / 2.0;
        let most = if chart.nodes[n].kind == Kind::Diamond { 0.2 } else { 0.5 } * size.0 - if chart.nodes[n].kind == Kind::Diamond { 0.0 } else { 12.0 };
        let want: Vec<Point> = same.iter().map(|e| {
            let by = e.2 - middle;
            // Straight if that can be, and else not at the corner.
            (middle + if by.abs() <= most { by } else { by.signum() * most.min(size.0 * 0.32) }, 1.0)
        }).collect();
        let room = (2.0 * most / (same.len() as f64 - 1.0).max(1.0)).min(16.0);
        let mut at = spread(&want, &vec![room; same.len() - 1]);
        let left = (middle - most - at[0]).max(0.0) - (at[at.len() - 1] - middle - most).max(0.0);
        at.iter_mut().for_each(|a| *a += left);
        for (e, a) in same.iter().zip(at) {
            ports[e.3][1 - side] = a;
        }
    }

    // The layers, one under the other, further apart where an arrow goes far to the side.
    let high: Vec<f64> = rows.iter().map(|r| r.iter().map(|i| items[*i].down).fold(0.0, f64::max)).collect();
    let point = |r: usize, k: usize| match k {
        0 => ports[r][0],
        k if k == runs[r].items.len() - 1 => ports[r][1],
        k => x[runs[r].items[k]],
    };
    let mut side = vec![0.0_f64; deep];
    for (r, run) in runs.iter().enumerate() {
        for k in 1..run.items.len() {
            let layer = items[run.items[k]].layer;
            side[layer] = side[layer].max((point(r, k) - point(r, k - 1)).abs());
        }
    }
    let mut top = vec![0.0; deep];
    for l in 1..deep {
        top[l] = top[l - 1] + high[l - 1] + 20.0 + (side[l] * 0.1).min(20.0);
    }

    let left = (0..items.len()).map(|i| x[i] - items[i].across / 2.0).fold(f64::MAX, f64::min);
    let right = (0..items.len()).map(|i| x[i] + items[i].across / 2.0).fold(f64::MIN, f64::max);
    let size = turn(((right - left).max(0.0), top.last().map_or(0.0, |t| t + high[deep - 1])));
    let real = |x: f64, y: f64| turn((x - left, y));

    let mut out = Part { size, shapes: Vec::new(), nodes: Vec::new() };
    let corner = |i: usize| (x[i] - items[i].across / 2.0, top[items[i].layer] + (high[items[i].layer] - items[i].down) / 2.0);
    for (i, p) in parts.iter().enumerate() {
        let c = corner(i);
        let by = real(c.0, c.1);
        out.shapes.extend(p.shapes.iter().map(|s| moved(s.clone(), by)));
        out.nodes.extend(p.nodes.iter().map(|(n, at, s)| (*n, add(*at, by), *s)));
    }
    for (r, run) in runs.iter().enumerate() {
        let edge = &chart.edges[run.edge];
        let last = run.items.len() - 1;
        // The border of the box at an end, where the arrow touches it.
        let border = |e: usize| {
            let i = run.items[e * last];
            let (at, size) = inside(i, run.ends[e]);
            let (c, half) = (corner(i), (size.0 / 2.0, size.1 / 2.0));
            let slope = if chart.nodes[run.ends[e]].kind == Kind::Diamond { (ports[r][e] - c.0 - at.0 - half.0).abs() / half.0 * half.1 } else { 0.0 };
            c.1 + at.1 + if e == 0 { size.1 - slope } else { slope }
        };
        let heads = [edge.head && run.back, edge.head && !run.back];
        let (start, end) = (border(0), border(1));
        let mut line = Pen { from: (ports[r][0], start + if heads[0] { HEAD - 1.0 } else { 0.0 }), steps: Vec::new(), now: (0.0, 0.0) };
        line.now = line.from;
        line.down(top[items[run.items[0]].layer] + high[items[run.items[0]].layer] + if heads[0] { HEAD } else { 0.0 });
        let done = |line: Pen, out: &mut Vec<Shape>| {
            let step = |s: Step| match s {
                Step::Line(p) => Step::Line(real(p.0, p.1)),
                Step::Curve(a, b, c) => Step::Curve(real(a.0, a.1), real(b.0, b.1), real(c.0, c.1)),
            };
            out.push(Shape::Path { from: real(line.from.0, line.from.1), steps: line.steps.into_iter().map(step).collect(), role: Role::Edge, stroke: edge.stroke });
        };
        for &i in &run.items[1..last] {
            let l = items[i].layer;
            if let Some(label) = &items[i].label {
                let c = corner(i);
                line.bend(x[i], top[l]);
                line.down(c.1);
                done(line, &mut out.shapes);
                label.put(real(x[i], c.1 + items[i].down / 2.0), Role::Edge, &mut out.shapes);
                let from = (x[i], c.1 + items[i].down);
                line = Pen { from, steps: Vec::new(), now: from };
                line.down(top[l] + high[l]);
            } else if high[l] > 0.0 {
                line.bend(x[i], top[l]);
                line.down(top[l] + high[l]);
            }
        }
        line.bend(ports[r][1], top[items[run.items[last]].layer] - if heads[1] { HEAD } else { 0.0 });
        line.down(end - if heads[1] { HEAD - 1.0 } else { 0.0 });
        done(line, &mut out.shapes);
        for (e, y) in [(0, start), (1, end)] {
            if heads[e] {
                out.shapes.push(head(real(ports[r][e], y), turn((0.0, if e == 0 { -1.0 } else { 1.0 }))));
            }
        }
    }
    out
}

struct Pen {
    from: Point,
    steps: Vec<Step>,
    now: Point,
}

impl Pen {
    fn down(&mut self, y: f64) {
        if y > self.now.1 {
            self.now.1 = y;
            self.steps.push(Step::Line(self.now));
        }
    }

    fn bend(&mut self, x: f64, y: f64) {
        if (x - self.now.0).abs() < 0.5 {
            self.now.0 = x;
            return self.down(y);
        }
        let half = (y - self.now.1) / 2.0;
        self.steps.push(Step::Curve((self.now.0, self.now.1 + half), (x, y - half), (x, y)));
        self.now = (x, y);
    }
}

/// A layer for each part: under all that point to it. An arrow that would close a circle is turned.
fn layers(count: usize, runs: &mut [Run]) -> Vec<usize> {
    // How many arrows away from the first one written each part is. In a circle, an arrow that does
    // not lead away from there is the one to turn: so it reads from the top as it is written.
    let mut steps = vec![usize::MAX; count];
    for r in 0..runs.len() {
        let mut next = vec![runs[r].items[0]];
        next.retain(|n| steps[*n] == usize::MAX);
        next.iter().for_each(|n| steps[*n] = 0);
        while !next.is_empty() {
            let now = std::mem::take(&mut next);
            for run in runs.iter().filter(|r| now.contains(&r.items[0])) {
                let (a, b) = (run.items[0], run.items[1]);
                if steps[b] == usize::MAX {
                    steps[b] = steps[a] + 1;
                    next.push(b);
                }
            }
        }
    }
    let mut leaves = vec![Vec::new(); count];
    let (away, other): (Vec<usize>, Vec<usize>) = (0..runs.len()).partition(|r| steps[runs[*r].items[1]] > steps[runs[*r].items[0]]);
    for r in away.into_iter().chain(other) {
        let (a, b) = (runs[r].items[0], runs[r].items[1]);
        let (mut seen, mut todo) = (vec![false; count], vec![b]);
        while let Some(n) = todo.pop() {
            if !std::mem::replace(&mut seen[n], true) {
                todo.extend(&leaves[n]);
            }
        }
        runs[r].back = seen[a];
        if seen[a] { leaves[b].push(a) } else { leaves[a].push(b) }
    }
    for r in runs.iter_mut().filter(|r| r.back) {
        r.items.reverse();
        r.ends.reverse();
    }
    let mut layer = vec![0; count];
    loop {
        let mut same = true;
        for r in runs.iter() {
            let least = layer[r.items[0]] + 1;
            if layer[r.items[1]] < least {
                layer[r.items[1]] = least;
                same = false;
            }
        }
        if same {
            break;
        }
    }
    // What nothing points to stands just above what it points to.
    for i in 0..count {
        if !runs.iter().any(|r| r.items[1] == i) && let Some(l) = runs.iter().filter(|r| r.items[0] == i).map(|r| layer[r.items[1]]).min() {
            layer[i] = l - 1;
        }
    }
    layer
}

const STARTS: usize = 12;

/// The items of each layer from left to right, so that few arrows cross: sort each layer by the mean
/// place of its neighbours in the last one, down and up in turn, and swap two neighbours where that
/// helps. Tried from the order in which it is written, from its reverse, and from some mixed ones.
fn order(items: &[Item], deep: usize) -> Vec<Vec<usize>> {
    let mut best: Option<(usize, Vec<Vec<usize>>)> = None;
    let mut dice = 1_u32;
    for start in 0..STARTS {
        if best.as_ref().is_some_and(|b| b.0 == 0) {
            break;
        }
        let mut rows: Vec<Vec<usize>> = (0..deep).map(|l| (0..items.len()).filter(|i| items[*i].layer == l).collect()).collect();
        for row in rows.iter_mut().filter(|_| start > 0) {
            row.reverse();
            for i in (1..row.len()).filter(|_| start > 1) {
                // The same numbers each time, so the same picture.
                dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                row.swap(i, (dice >> 16) as usize % (i + 1));
            }
        }
        let mut place = vec![0.0; items.len()];
        let note = |row: &[usize], place: &mut [f64]| row.iter().enumerate().for_each(|(p, i)| place[*i] = p as f64);
        rows.iter().for_each(|r| note(r, &mut place));
        // Where an arrow is at a neighbour: in a group it is at the box in it.
        let at = |l: &Link, place: &[f64]| place[l.to] + l.there / items[l.to].across.max(1.0);
        for round in 0..16 {
            for k in 0..deep {
                let (l, side) = if round % 2 == 0 { (k, 0) } else { (deep - 1 - k, 1) };
                let mean = |i: usize| {
                    let to = &items[i].links[side];
                    if to.is_empty() { place[i] } else { to.iter().map(|l| at(l, &place)).sum::<f64>() / to.len() as f64 }
                };
                let mut row: Vec<(f64, usize)> = rows[l].iter().map(|i| (mean(*i), *i)).collect();
                row.sort_by(|a, b| a.0.total_cmp(&b.0));
                rows[l] = row.into_iter().map(|r| r.1).collect();
                note(&rows[l], &mut place);
            }
            for row in &mut rows {
                for p in 1..row.len() {
                    // How often the arrows of the left one cross those of the right one.
                    let cross = |a: usize, b: usize| -> usize {
                        (0..2).map(|s| items[a].links[s].iter().map(|x| items[b].links[s].iter().filter(|y| at(x, &place) > at(y, &place)).count()).sum::<usize>()).sum()
                    };
                    if cross(row[p], row[p - 1]) < cross(row[p - 1], row[p]) {
                        row.swap(p - 1, p);
                        note(row, &mut place);
                    }
                }
            }
            let mut count = 0;
            for row in &rows {
                let lines: Vec<Point> = row.iter().flat_map(|i| items[*i].links[1].iter().map(|l| (place[*i] + l.here / items[*i].across.max(1.0), at(l, &place)))).collect();
                count += lines.iter().enumerate().map(|(i, a)| lines[i + 1..].iter().filter(|b| (a.0 - b.0) * (a.1 - b.1) < 0.0).count()).sum::<usize>();
            }
            if best.as_ref().is_none_or(|b| count < b.0) {
                best = Some((count, rows.clone()));
            }
        }
    }
    best.map(|b| b.1).unwrap_or_default()
}

/// How far apart the middles of two neighbours in a layer are at least.
fn gap(items: &[Item], a: usize, b: usize) -> f64 {
    let part = |i: usize| items[i].across > 0.0 && items[i].label.is_none();
    (items[a].across + items[b].across) / 2.0 + if part(a) && part(b) { 28.0 } else { 16.0 }
}

/// Long arrows without small bends: as many points in a row as can be are put at one place across.
fn straighten(items: &[Item], rows: &[Vec<usize>], runs: &[Run], x: &mut [f64]) {
    for run in runs.iter().filter(|r| r.items.len() > 3) {
        let chain = &run.items[1..run.items.len() - 1];
        let mut from = 0;
        while from < chain.len() {
            // The room that all points from this one on have.
            let (mut low, mut high, mut to) = (f64::MIN, f64::MAX, from);
            while let Some(&i) = chain.get(to) {
                let row = &rows[items[i].layer];
                let p = row.iter().position(|r| *r == i).unwrap();
                let a = if p > 0 { x[row[p - 1]] + gap(items, row[p - 1], i) } else { f64::MIN };
                let b = row.get(p + 1).map_or(f64::MAX, |n| x[*n] - gap(items, i, *n));
                if low.max(a) > high.min(b) + 0.01 {
                    break;
                }
                (low, high, to) = (low.max(a), high.min(b), to + 1);
            }
            let to = to.max(from + 1);
            let part = &chain[from..to];
            let mean = part.iter().map(|i| x[*i]).sum::<f64>() / part.len() as f64;
            part.iter().for_each(|i| x[*i] = mean.min(high).max(low));
            from = to;
        }
    }
}

/// The middle of each item across: as near to its neighbours above and below as the others in its
/// layer allow, layer after layer until it settles.
fn across(items: &[Item], rows: &[Vec<usize>]) -> Vec<f64> {
    let mut x = vec![0.0; items.len()];
    let gap = |a, b| gap(items, a, b);
    let rooms: Vec<Vec<f64>> = rows.iter().map(|r| r.windows(2).map(|w| gap(w[0], w[1])).collect()).collect();
    for (row, room) in rows.iter().zip(&rooms) {
        let mut at = -room.iter().sum::<f64>() / 2.0;
        for (k, i) in row.iter().enumerate() {
            x[*i] = at;
            at += room.get(k).unwrap_or(&0.0);
        }
    }
    for round in 0..60 {
        for k in 0..rows.len() {
            let l = if round % 2 == 0 { k } else { rows.len() - 1 - k };
            let want: Vec<Point> = rows[l].iter().map(|&i| {
                // First from one side only, which moves whole trees, and then from both.
                let sides = if round >= 8 { 0..2 } else { round % 2..round % 2 + 1 };
                let (mut sum, mut weight) = (x[i] * 0.01, 0.01);
                for n in sides.flat_map(|s| &items[i].links[s]) {
                    sum += (x[n.to] + n.there - n.here) * n.weight;
                    weight += n.weight;
                }
                (sum / weight, weight)
            }).collect();
            for (i, at) in rows[l].iter().zip(spread(&want, &rooms[l])) {
                x[*i] = at;
            }
        }
    }
    x
}

fn add(a: Point, b: Point) -> Point {
    (a.0 + b.0, a.1 + b.1)
}

pub fn moved(s: Shape, by: Point) -> Shape {
    let go = |p: Point| add(p, by);
    match s {
        Shape::Rect { at, size, radius, role, stroke } => Shape::Rect { at: go(at), size, radius, role, stroke },
        Shape::Polygon { points, role } => Shape::Polygon { points: points.into_iter().map(go).collect(), role },
        Shape::Text { middle, text, role } => Shape::Text { middle: go(middle), text, role },
        Shape::Path { from, steps, role, stroke } => {
            let steps = steps.into_iter().map(|s| match s {
                Step::Line(p) => Step::Line(go(p)),
                Step::Curve(a, b, c) => Step::Curve(go(a), go(b), go(c)),
            });
            Shape::Path { from: go(from), steps: steps.collect(), role, stroke }
        }
    }
}
