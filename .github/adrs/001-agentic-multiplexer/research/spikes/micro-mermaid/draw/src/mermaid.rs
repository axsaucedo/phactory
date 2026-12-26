// What a view/src/mermaid.rs would be with an engine of our own: the engine places the parts, and
// this draws them. Included into the viewer's `md` module, so its fonts, lines and map are used.
use micro_mermaid::{Drawing, Error, Look, Role, Shape, Step, Stroke};

const LETTERS: f64 = 14.0;

fn style(face: micro_mermaid::Face) -> Style {
    Style { bold: face == micro_mermaid::Face::Bold, italic: face == micro_mermaid::Face::Italic, ..Default::default() }
}

/// Read a block and place its parts, measured with the very code that draws them.
pub fn read(source: &str, width: f64, u: f64) -> Result<Drawing, Error> {
    let ruler = std::cell::RefCell::new(Md::new("", Path::new("."), 100, u, Theme { lead: [INK; 3] }).unwrap());
    micro_mermaid::draw(source, width, &|text, face| {
        let l = ruler.borrow_mut().lines(&vec![(text.into(), style(face))], LETTERS * u, INK, 1e6, false);
        l.first().map_or((0.0, LETTERS), |l| (l.xs.last().unwrap_or(&0.0) / u, (l.up + l.down) / u))
    })
}

fn colours(role: Role, look: Look) -> (Option<Rgb>, Rgb, Rgb) {
    // What it is filled with, its border, its words.
    let own = match role {
        Role::Node => (Some((27, 21, 48)), (107, 92, 150), INK),
        Role::Group => (Some((16, 13, 27)), (107, 92, 150), (255, 255, 255)),
        Role::Note => (Some((42, 35, 64)), (107, 92, 150), INK),
        Role::Frame => (None, (107, 92, 150), (183, 178, 200)),
        Role::Edge => (Some((143, 138, 163)), (143, 138, 163), INK),
        Role::Life => (None, LINE, INK),
    };
    let line = look.line.unwrap_or(own.1);
    // A head and a dot are filled with the colour of their line.
    (if role == Role::Edge { Some(line) } else { look.fill.or(own.0) }, line, look.words.unwrap_or(own.2))
}

impl Md {
    /// Put a diagram on the page. How much smaller it had to be made to fit.
    pub fn diagram(&mut self, d: &Drawing) -> f64 {
        let (left, room) = (30.0 * self.u, self.width as f64 - 60.0 * self.u);
        // A line on the border is half outside.
        let (w, h) = (d.size.0 + 2.0, d.size.1 + 2.0);
        let k = (room / (w * self.u)).min(1.0);
        let s = self.u * k;
        let at = Rect { x: (left + (room - w * s) / 2.0).round(), y: self.y.round(), w: (w * s).ceil(), h: (h * s).ceil() };
        if let Some(i) = self.shapes(d, at.w as usize, at.h as usize, s) {
            self.draws.push((at.y, at.y + at.h, Draw::Image(i, at)));
        }
        let mut look = Look::default();
        for shape in &d.shapes {
            if let Shape::Look(l) = shape {
                look = *l;
            }
            let Shape::Text { middle, text, face, role } = shape else { continue };
            self.block += 1;
            let style = Style { ink: Some(colours(*role, look).2), ..style(*face) };
            for l in self.lines(&vec![(text.clone(), style)], LETTERS * s, INK, 1e6, false) {
                let height = l.up + l.down;
                let x = at.x + (middle.0 + 1.0) * s - l.xs.last().unwrap_or(&0.0) / 2.0;
                self.set(vec![l], x, at.y + (middle.1 + 1.0) * s - height / 2.0, height, false);
            }
        }
        self.y = at.y + at.h + 14.0 * self.u;
        if !d.left_out.is_empty() {
            let what: Vec<String> = d.left_out.iter().map(|e| e.to_string()).collect();
            let says = format!("Not all is drawn as its author asked: {}.", what.join("; "));
            self.paragraph(&mut vec![(says, Style { dim: true, ..Default::default() })], left, left + room, &mut None, 0.0);
        }
        self.map.height = self.y + 24.0 * self.u;
        k
    }

    /// All but the words, as a picture with nothing behind it.
    fn shapes(&self, d: &Drawing, w: usize, h: usize, s: f64) -> Option<CFRetained<CGImage>> {
        // SAFETY: with no memory of ours the context has its own.
        let ctx = unsafe { CGBitmapContextCreate(ptr::null_mut(), w, h, 8, w * 4, Some(&self.space), CGImageAlphaInfo::PremultipliedLast.0) }?;
        let c = Some(&*ctx);
        CGContext::translate_ctm(c, 0.0, h as f64);
        CGContext::scale_ctm(c, s, -s);
        CGContext::translate_ctm(c, 1.0, 1.0);
        let mut look = Look::default();
        for shape in &d.shapes {
            let (role, stroke) = match shape {
                Shape::Look(l) => {
                    look = *l;
                    continue;
                }
                Shape::Rect { at, size, radius, role, stroke } => {
                    self.path(&ctx, CGRect { origin: CGPoint { x: at.0, y: at.1 }, size: CGSize { width: size.0, height: size.1 } }, *radius);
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
                Shape::Text { .. } => continue,
            };
            let part = |c: Rgb| (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0);
            let (fill, line, _) = colours(role, look);
            let fill = fill.filter(|_| !matches!(shape, Shape::Path { .. }));
            if let Some(f) = fill {
                let (r, g, b) = part(f);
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
        CGBitmapContextCreateImage(c)
    }
}

/// The page when a block is not drawn: a line that says why, and the source.
pub fn failed(e: &Error, source: &str, width: usize, u: f64, theme: Theme) -> Md {
    let mut m = Md::new("", Path::new("."), width, u, theme).unwrap();
    let (left, right) = (30.0 * u, width as f64 - 30.0 * u);
    let says = format!("This diagram is not drawn, line {}: {}", e.line, e.text);
    m.paragraph(&mut vec![(says, Style { ink: Some((255, 190, 120)), ..Default::default() })], left, right, &mut None, 0.6);
    m.code("mermaid", source, left, right);
    m.map.height = m.y + 24.0 * u;
    m
}

#[cfg(feature = "check")]
pub fn size(text: &str, face: micro_mermaid::Face) -> (f64, f64) {
    let mut ruler = Md::new("", Path::new("."), 100, 2.0, Theme { lead: [INK; 3] }).unwrap();
    ruler.lines(&vec![(text.into(), style(face))], LETTERS * 2.0, INK, 1e6, false).first().map_or((0.0, 0.0), |l| (*l.xs.last().unwrap_or(&0.0) / 2.0, (l.up + l.down) / 2.0))
}
