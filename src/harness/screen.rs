// What the lead's pane shows: at the left what was said and the line to type in, at the right
// who waits for the owner, the sessions under their projects, and the list. In a narrow pane
// one above the other. Only drawing: the state is Lead's (harness.rs).
use super::{Lead, Mode, fleet, known};
use crate::look::{Rgb, mix};
use crate::quick::Box as Field;
use crate::vt::{clusters, columns};
use crate::{draw, find};

const BRIGHT: Rgb = (236, 234, 244);
const PLAIN: Rgb = (168, 164, 184);
const FAINT: Rgb = (112, 108, 130);

type Line = Vec<(Rgb, bool, String)>;

/// A row, the pane that a click on it goes to, and whether that one is chosen.
#[derive(Default, Clone)]
pub struct Row {
    line: Line,
    pub pane: String,
    on: bool,
}

fn row(line: Line) -> Row {
    Row { line, ..Default::default() }
}

/// Text broken at blanks to a width, as the box for a prompt breaks it.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut f = Field::default();
    f.insert(text);
    f.rows(width + 8).iter().map(|r| f.text[r.0..r.1].trim_end().to_string()).collect()
}

fn cut(s: &str, width: usize) -> String {
    if columns(s) as usize <= width {
        return s.into();
    }
    let mut w = 1;
    clusters(s).iter().take_while(|c| {
        w += c.1 as usize;
        w <= width
    }).map(|c| c.0).collect::<String>() + "…"
}

/// A row cut and filled to a width, with its colours if there are any.
fn paint(r: &Row, width: usize, colour: bool) -> String {
    let (mut out, mut room) = (String::new(), width);
    let ground = if colour && r.on { let c = draw::PICKED; format!("\x1b[48;2;{};{};{}m", c.0, c.1, c.2) } else { String::new() };
    out += &ground;
    for (c, bold, t) in &r.line {
        let t = cut(t, room);
        room -= (columns(&t) as usize).min(room);
        if colour {
            out += &format!("\x1b[{};38;2;{};{};{}m", if *bold { 1 } else { 22 }, c.0, c.1, c.2);
        }
        out += &t;
    }
    out += &" ".repeat(room);
    out + if colour { "\x1b[0m" } else { "" }
}

impl Lead {
    /// Who waits, the sessions under their projects, and the list.
    fn fleet_rows(&self, width: usize) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        let amber = draw::state_color("blocked");
        let head = |t: &str, c: Rgb| row(vec![(c, true, t.to_string())]);
        let chosen = self.chosen();
        let of = |line: Line, pane: &str| Row { line, pane: pane.into(), on: chosen.as_deref() == Some(pane) };
        let waits: Vec<_> = self.fleet.sessions().filter(|p| matches!(p.shown.as_str(), "blocked" | "error")).collect();
        // What it noted for him, but for the sessions that say it themselves.
        let mut noted = known::tasks(&self.tasks, "Waits for you");
        noted.retain(|t| !waits.iter().any(|p| t.starts_with(&p.title)));
        if !waits.is_empty() || !noted.is_empty() || self.need.is_some() {
            out.push(head("waits for you", amber));
            for t in self.need.iter().flat_map(|n| wrap(n, width.saturating_sub(4))) {
                out.push(row(vec![(amber, false, "  ".into()), (BRIGHT, false, t)]));
            }
            for p in &waits {
                let c = draw::state_color(&p.shown);
                out.push(of(vec![(c, true, format!("  {} ", draw::mark(&p.shown, false))), (BRIGHT, true, p.title.clone()), (FAINT, false, format!("  {}", p.age))], &p.name));
                for t in wrap(&p.why(), width.saturating_sub(4)).into_iter().take(3).filter(|t| !t.is_empty()) {
                    out.push(of(vec![(c, false, format!("    {t}"))], &p.name));
                }
            }
            out.extend(noted.iter().take(6).map(|t| row(vec![(BRIGHT, false, format!("  {}", cut(t, width.saturating_sub(3))))])));
            out.push(row(vec![]));
        }
        let now = known::tasks(&self.tasks, "Now");
        let mut projects: Vec<&str> = Vec::new();
        for p in self.fleet.sessions() {
            if !projects.contains(&p.project.as_str()) {
                projects.push(&p.project);
            }
        }
        for project in projects {
            out.push(head(project, self.colours[0]));
            for p in self.fleet.sessions().filter(|p| p.project == project) {
                let dead = !self.login && p.shown == "working";
                let state = if dead { "no login" } else { fleet::says(&p.shown) };
                let c = if dead { FAINT } else { draw::state_color(&p.shown) };
                let kids = if p.kids.is_empty() { String::new() } else { format!(" +{}", p.kids.len()) };
                let right = format!("{state} {}{kids}", p.age);
                let left = cut(&p.title, width.saturating_sub(right.chars().count() + 6));
                let gap = width.saturating_sub(columns(&left) as usize + right.chars().count() + 5);
                out.push(of(vec![(c, true, format!("  {} ", draw::mark(&p.shown, false))), (BRIGHT, false, left), (PLAIN, false, " ".repeat(gap)), (if p.shown == "idle" { FAINT } else { c }, false, right)], &p.name));
                // What ph has of it, or the line in tasks.md of a session that this lead started.
                let mine = format!("({}): ", p.name);
                let about = if p.about.is_empty() { now.iter().find_map(|l| l.split_once(&mine)).map_or("", |l| l.1) } else { &p.about };
                if !about.is_empty() {
                    out.push(of(vec![(PLAIN, false, format!("    {about}"))], &p.name));
                }
                if self.open.contains(&p.name) {
                    for [name, state, question] in &p.kids {
                        out.push(of(vec![(draw::state_color(state), false, format!("      {} ", draw::mark(state, false))), (PLAIN, false, format!("{name}  {question}"))], &p.name));
                    }
                }
            }
        }
        if self.fleet.sessions().next().is_none() {
            out.push(row(vec![(FAINT, false, "no sessions yet".into())]));
        }
        let next = known::tasks(&self.tasks, "Next");
        if !next.is_empty() {
            out.push(row(vec![]));
            out.push(head("next", self.colours[0]));
            out.extend(next.iter().take(6).map(|t| row(vec![(PLAIN, false, format!("  {}", cut(t, width.saturating_sub(3))))])));
            if next.len() > 6 {
                out.push(row(vec![(FAINT, false, format!("  and {} more", next.len() - 6))]));
            }
        }
        out
    }

    /// What was said, the latest last.
    fn said_rows(&self, width: usize) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        let mut last = "";
        for (who, text) in &self.said {
            if who != "ph" || last != "ph" {
                out.push(row(vec![]));
            }
            last = who;
            let (mark, c, ink) = match who.as_str() {
                "you" => ("› ", self.colours[2], PLAIN),
                "lead" => ("φ ", draw::NEON, BRIGHT),
                _ => ("· ", FAINT, FAINT),
            };
            // What it did takes one row each: the talk is what he reads.
            let rows = if who == "ph" { vec![cut(text, width.saturating_sub(3))] } else { wrap(text, width.saturating_sub(3)) };
            for (i, t) in rows.into_iter().map(|t| t.replace("**", "")).enumerate() {
                out.push(row(vec![(c, true, if i == 0 { mark } else { "  " }.into()), (ink, false, t)]));
            }
        }
        out
    }

    fn head(&self) -> Row {
        let f = &self.fleet;
        let mut line: Line = vec![(draw::NEON, true, " φ lead".into()), (FAINT, false, "   ".into())];
        for state in ["blocked", "error", "done", "working"] {
            let n = f.count(state);
            if n > 0 {
                line.push((draw::state_color(state), false, format!("{} {n} {}   ", draw::mark(state, false), fleet::says(state))));
            }
        }
        if self.thinking.is_some() {
            line.push((self.colours[1], false, "thinking   ".into()));
        }
        if !self.login {
            line.push((draw::state_color("error"), true, "no login   ".into()));
        }
        if self.mode == Mode::On || (self.mode == Mode::Working && f.count("working") > 0) {
            line.push((FAINT, false, "awake   ".into()));
        }
        line.push((FAINT, false, format!("load {:.0}", self.load)));
        row(line)
    }

    /// The picture. Notes which pane is where, for the clicks.
    pub fn draw(&mut self, (width, height): (usize, usize)) -> String {
        let colour = std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
        let edge = mix((30, 28, 40), self.colours[0], 0.35);
        let field = self.input.rows(width.min(400));
        let (y, x) = self.input.place(&field);
        let deep = field.len().clamp(1, 6).min(height / 3 + 1);
        let top = (y + 1).saturating_sub(deep);
        let room = height.saturating_sub(deep + 4);
        let wide = width >= 100;
        let (left, right) = if wide { (width * 11 / 20 - 2, width - width * 11 / 20 - 1) } else { (width - 2, width - 2) };
        let mut fleet = self.fleet_rows(right.saturating_sub(1));
        let part = if wide { room } else { fleet.len().min(room / 2) };
        // The chosen one is always to be seen.
        let on = fleet.iter().rposition(|r| r.on).unwrap_or(0);
        fleet.drain(..(on + 1).saturating_sub(part));
        fleet.resize(part, Row::default());
        let said = self.said_rows(left);
        let part = if wide { room } else { room.saturating_sub(part + 1) };
        self.back = self.back.min(said.len().saturating_sub(part));
        let end = said.len() - self.back;
        let mut talk: Vec<Row> = said[end.saturating_sub(part)..end].to_vec();
        talk.resize(part, Row::default()); // from the top, so that a short talk begins there

        self.targets.clear();
        let mut lines = vec![paint(&self.head(), width, colour), String::new()];
        let rule = |n: usize| paint(&row(vec![(edge, false, "─".repeat(n))]), n, colour);
        if wide {
            let bar = paint(&row(vec![(edge, false, "│".into())]), 1, colour);
            for (i, (a, b)) in talk.iter().zip(&fleet).enumerate() {
                lines.push(format!(" {} {bar} {}", paint(a, left, colour), paint(b, right - 1, colour)));
                self.targets.push((i + 2, left + 2, b.pane.clone()));
            }
        } else {
            for (i, b) in fleet.iter().enumerate() {
                lines.push(format!(" {}", paint(b, right, colour)));
                self.targets.push((i + 2, 0, b.pane.clone()));
            }
            lines.push(rule(width));
            lines.extend(talk.iter().map(|a| format!(" {}", paint(a, left, colour))));
        }
        lines.push(rule(width));
        for i in 0..deep {
            let text = field.get(top + i).map_or("", |r| self.input.text[r.0..r.1].trim_end_matches('\n'));
            let (c, t) = if self.input.text.is_empty() { (FAINT, "say what you want, or ask what runs") } else { (BRIGHT, text) };
            lines.push(paint(&row(vec![(self.colours[0], true, if top + i == 0 { "   › " } else { "     " }.into()), (c, false, t.into())]), width, colour));
        }
        let keys: &[(&str, &str)] = if self.chosen().is_some() { &[("enter", " go there  "), ("→", " its workers  "), ("↑↓", " choose  "), ("esc", " back to typing")] } else if self.thinking.is_some() { &[("enter", " send, read after this  "), ("esc", " break off  "), ("↑↓", " choose a session  "), ("wheel", " scroll")] } else { &[("enter", " send  "), ("shift-enter", " new line  "), ("↑↓", " choose a session  "), ("wheel", " scroll")] };
        lines.push(paint(&row(std::iter::once((FAINT, false, "   ".into())).chain(keys.iter().flat_map(|k| [(self.colours[2], true, k.0.to_string()), (FAINT, false, k.1.to_string())])).collect()), width, colour));
        let body: String = lines.iter().take(height).enumerate().map(|(i, l)| format!("\x1b[{};1H{l}\x1b[K", i + 1)).collect();
        let cursor = if self.chosen().is_some() { String::new() } else { format!("\x1b[{};{}H\x1b[6 q\x1b[?25h", room + 4 + y - top, 6 + x) };
        format!("\x1b[?2026h\x1b[?25l{body}\x1b[J{cursor}\x1b[?2026l")
    }

    pub fn theme() -> [Rgb; 3] {
        let mut l = crate::look::Look::default();
        let _ = l.change(&format!("theme={}", find::theme()));
        l.theme()
    }
}
