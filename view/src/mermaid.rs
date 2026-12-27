// A block of Mermaid as a picture in the page. The engine, micro-mermaid, gives shapes and words with
// their places. The words are set as all words of a page are, so they can be searched, selected and given
// a note. The shapes are drawn with each strip, and so are as sharp as the letters.
use super::*;
use micro_mermaid::{Drawing, Face as Weight, Look, Point, Role, Shape, Step, Stroke};
use std::cell::RefCell;

/// The size of the words in a diagram at its full size.
const LETTERS: f64 = 14.0;
/// The least share of its size that a diagram is drawn at: its words are 9 high then, and smaller ones
/// were hard to read in the trial. A wider one keeps this size and is moved sideways.
const LEAST: f64 = 0.65;

/// A diagram on the page, in pixels.
pub struct Diagram {
    pub drawing: Drawing,
    /// Its left top corner, and the part of the page that shows it.
    x: f64,
    at: Rect,
    /// Pixels in one of the engine's numbers.
    pub scale: f64,
    words: Vec<Draw>,
    /// Its lines of text in the map.
    runs: std::ops::Range<usize>,
    /// How far it can be moved to the left, and how far it is.
    room: f64,
    moved: f64,
}

fn style(face: Weight) -> Style {
    Style { bold: face == Weight::Bold, italic: face == Weight::Italic, ..Default::default() }
}

/// How large a line of words is, in the engine's numbers.
pub fn size(ruler: &mut Md, text: &str, face: Weight) -> Point {
    let u = ruler.u;
    let l = ruler.lines(&vec![(text.into(), style(face))], LETTERS * u, INK, 1e6, false);
    l.first().map_or((0.0, LETTERS), |l| (l.xs.last().unwrap_or(&0.0) / u, (l.up + l.down) / u))
}

/// What it is filled with, its line, its words: what the author asked for, or as the page has it.
fn colours(role: Role, look: Look) -> (Option<Rgb>, Rgb, Rgb) {
    const BORDER: Rgb = (107, 92, 150);
    let own = match role {
        Role::Node => (Some((27, 21, 48)), BORDER, INK),
        Role::Group => (Some((16, 13, 27)), BORDER, (255, 255, 255)),
        Role::Note => (Some(LINE), BORDER, INK),
        Role::Frame => (None, BORDER, (183, 178, 200)),
        Role::Edge => (Some(DIM), DIM, INK),
        Role::Life => (None, LINE, INK),
    };
    let line = look.line.unwrap_or(own.1);
    // A head and a dot are filled with the colour of their line.
    (if role == Role::Edge { Some(line) } else { look.fill.or(own.0) }, line, look.words.unwrap_or(own.2))
}

impl Md {
    /// Put a diagram on the page. If it cannot be drawn, why, and nothing was put.
    pub(super) fn diagram(&mut self, source: &str, x: f64, right: f64) -> Result<(), String> {
        let u = self.u;
        // The line of the page, and not of the block.
        let fence = self.line;
        let says = |e: &micro_mermaid::Error| format!("line {}: {}", fence as usize + e.line, e.text);
        let ruler = RefCell::new(&mut *self);
        let measure = |text: &str, face| size(&mut ruler.borrow_mut(), text, face);
        // A fault in the engine costs this block, and not the page: a file that has one could never be read.
        // It is not printed either, since that would go over the page.
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| micro_mermaid::draw(source, (right - x) / u - 2.0, &measure)));
        std::panic::set_hook(hook);
        let drawing = drawn.map_err(|_| "a fault in what draws diagrams".to_string())?.map_err(|e| says(&e))?;
        // A line on the border is half outside.
        let (w, h) = (drawing.size.0 + 2.0, drawing.size.1 + 2.0);
        let fits = ((right - x) / (w * u)).min(1.0);
        let scale = u * fits.max(LEAST);
        let wide = fits < LEAST;
        if wide && !self.moves {
            return Err(format!("it is too wide for this page, and at {:.0}% of its size it could not be read", fits * 100.0));
        }
        let left = if wide { x } else { (x + (right - x - w * scale) / 2.0).round() };
        let page = self.width as f64;
        let at = Rect { x: if wide { 0.0 } else { left }, y: self.y.round(), w: if wide { page } else { w * scale }, h: h * scale };
        // The words of a label are one block, as those of a paragraph are, and the labels come in the order in
        // which one reads, so that a selection over several is what it looks like.
        let mut look = Look::default();
        let mut labels: Vec<Vec<(Point, Style, &String)>> = Vec::new();
        for shape in &drawing.shapes {
            match shape {
                Shape::Look(l) => look = *l,
                Shape::Text { middle, text, face, role } => {
                    let line = (*middle, Style { ink: Some(colours(*role, look).2), ..style(*face) }, text);
                    match labels.last_mut().filter(|l| l.last().is_some_and(|l| (l.0.0 - middle.0).abs() < 0.1 && (0.0..LETTERS * 1.5).contains(&(middle.1 - l.0.1)))) {
                        Some(label) => label.push(line),
                        None => labels.push(vec![line]),
                    }
                }
                _ => {}
            }
        }
        labels.sort_by(|a, b| a[0].0.1.total_cmp(&b[0].0.1).then(a[0].0.0.total_cmp(&b[0].0.0)));
        let (first, from) = (self.draws.len(), self.map.runs.len());
        for label in labels {
            self.block += 1;
            let lines = label.len();
            for (n, (middle, style, text)) in label.into_iter().enumerate() {
                for l in self.lines(&vec![(text.clone(), style)], LETTERS * scale, INK, 1e6, false) {
                    let height = l.up + l.down;
                    let x = left + (middle.0 + 1.0) * scale - l.xs.last().unwrap_or(&0.0) / 2.0;
                    self.set(vec![l], x, at.y + (middle.1 + 1.0) * scale - height / 2.0, height, false);
                }
                // The engine drops the blank that a label is broken at, and only there does it break.
                if let Some(r) = self.map.runs.last_mut().filter(|_| n + 1 < lines) {
                    r.text.push(' ');
                    r.xs.push(*r.xs.last().unwrap_or(&0.0));
                }
            }
        }
        let words = self.draws.drain(first..).map(|d| d.2).collect();
        self.y = at.y + at.h + 6.0 * u;
        // Said in one line: what is the same for several lines once.
        let mut left_out: Vec<(String, String)> = Vec::new();
        for e in &drawing.left_out {
            let line = (fence as usize + e.line).to_string();
            match left_out.iter_mut().find(|l| l.0 == e.text) {
                Some(l) => l.1 += &format!(", {line}"),
                None => left_out.push((e.text.clone(), line)),
            }
        }
        let mut under: Vec<String> = left_out.iter().take(3).map(|(text, line)| format!("line{} {line}: {text}", if line.contains(',') { "s" } else { "" }))
.collect();
        if left_out.len() > 3 {
            under.push(format!("and {} more", left_out.len() - 3));
        }
        if wide {
            under.insert(0, "wider than the page: the left and right arrow keys move it".into());
        }
        let runs = from..self.map.runs.len();
        let room = if wide { left + w * scale - right } else { 0.0 };
        self.draws.push((at.y, at.y + at.h, Draw::Diagram(Diagram { drawing, x: left, at, scale, words, runs, room, moved: 0.0 })));
        if !under.is_empty() {
            self.small(&under.join("; "), DIM, x, right);
        }
        self.y += 8.0 * u;
        Ok(())
    }

    /// Move the wide diagrams between two heights of the page sideways, and by how much each went, or
    /// so that a run of the map is in view. The parts of the page that look different now.
    pub fn slide(&mut self, from: f64, to: f64, by: f64, show: Option<usize>) -> Vec<Rect> {
        let page = self.width as f64;
        let mut changed = Vec::new();
        for (_, _, d) in &mut self.draws {
            let Draw::Diagram(d) = d else { continue };
            if d.room <= 0.0 || d.at.y >= to || d.at.y + d.at.h <= from {
                continue;
            }
            let by = match show {
                Some(i) if !d.runs.contains(&i) => continue,
                Some(i) => {
                    let r = &self.map.runs[i].at;
                    if r.x >= 0.0 && r.x + r.w <= page { 0.0 } else { r.x + r.w / 2.0 - page / 2.0 }
                }
                None => by,
            };
            let by = (d.moved + by).clamp(0.0, d.room) - d.moved;
            if by == 0.0 {
                continue;
            }
            d.moved += by;
            for r in &mut self.map.runs[d.runs.clone()] {
                r.at.x -= by;
                r.xs.iter_mut().for_each(|x| *x -= by);
            }
            changed.push(d.at);
        }
        changed
    }

    /// Draw it into a strip that begins at `top` and is `h` high.
    pub(super) fn draw_diagram(&self, ctx: &CGContext, d: &Diagram, top: f64, h: f64) {
        let c = Some(ctx);
        CGContext::save_g_state(c);
        CGContext::translate_ctm(c, -d.moved, 0.0);
        CGContext::save_g_state(c);
        // The engine counts from the top.
        CGContext::translate_ctm(c, d.x + d.scale, h - (d.at.y - top) - d.scale);
        CGContext::scale_ctm(c, d.scale, -d.scale);
        let mut look = Look::default();
        for shape in &d.drawing.shapes {
            let (role, stroke) = match shape {
                Shape::Text { .. } => continue,
                Shape::Look(l) => {
                    look = *l;
                    continue;
                }
                Shape::Rect { at, size, radius, role, stroke } => {
                    self.path(ctx, CGRect { origin: CGPoint { x: at.0, y: at.1 }, size: CGSize { width: size.0, height: size.1 } }, *radius);
                    (*role, *stroke)
                }
                Shape::Polygon { points, role } => {
                    CGContext::move_to_point(c, points[0].0, points[0].1);
                    points[1..].iter().for_each(|p| CGContext::add_line_to_point(c, p.0, p.1));
                    CGContext::close_path(c);
                    (*role, Stroke::Solid)
                }
                Shape::Path { from, steps, role, stroke } => {
                    CGContext::move_to_point(c, from.0, from.1);
                    for step in steps {
                        match *step {
                            Step::Line(p) => CGContext::add_line_to_point(c, p.0, p.1),
                            Step::Curve(a, b, e) => CGContext::add_curve_to_point(c, a.0, a.1, b.0, b.1, e.0, e.1),
                        }
                    }
                    (*role, *stroke)
                }
            };
            let part = |c: Rgb| (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0);
            let (fill, line, _) = colours(role, look);
            let fill = fill.filter(|_| !matches!(shape, Shape::Path { .. })).map(part);
            if let Some((r, g, b)) = fill {
                CGContext::set_rgb_fill_color(c, r, g, b, 1.0);
            }
            let (r, g, b) = part(line);
            CGContext::set_rgb_stroke_color(c, r, g, b, 1.0);
            CGContext::set_line_width(c, if stroke == Stroke::Thick { 2.5 } else if look.wide { 2.0 } else if role == Role::Edge { 1.25 } else { 1.0 });
            let dash = [4.0, 3.0];
            // SAFETY: two numbers, or none.
            unsafe { CGContext::set_line_dash(c, 0.0, dash.as_ptr(), if stroke == Stroke::Dashed { 2 } else { 0 }) };
            CGContext::draw_path(c, if fill.is_some() { CGPathDrawingMode::FillStroke } else { CGPathDrawingMode::Stroke });
        }
        CGContext::restore_g_state(c);
        d.words.iter().for_each(|w| self.paint(ctx, w, top, h));
        CGContext::restore_g_state(c);
    }
}
