// Draws blocks of Mermaid into PNG files as ph-view shows them: its source as it is, not a copy.
//   micro-mermaid-draw draw OUT FILE...   every .mmd file as OUT/<name>.png, with what is in it and its faults.
//                                         It fails if a picture has a fault, and a refusal is none
//   micro-mermaid-draw time FILE...       a page of each, laid out and drawn 10 times, the median
#![allow(dead_code)]

#[path = "../../../view/src/code.rs"]
mod code;
#[path = "../../../view/src/page.rs"]
mod page;
#[path = "../../../view/src/print.rs"]
mod print;
#[path = "../../../view/src/term.rs"]
mod term;
mod check;
mod md {
    include!("../../../view/src/md.rs");

    /// The diagram on a page, and its share of its size.
    pub fn diagram(m: &Md) -> Option<(&micro_mermaid::Drawing, f64)> {
        m.draws.iter().find_map(|d| if let Draw::Diagram(d) = &d.2 { Some((&d.drawing, d.scale / m.u)) } else { None })
    }

    pub fn size(text: &str, face: micro_mermaid::Face) -> (f64, f64) {
        let mut ruler = Md::new("", Path::new("."), 100, 2.0, Theme { lead: [INK; 3] }, true).unwrap();
        mermaid::size(&mut ruler, text, face)
    }
}

use page::Theme;
use std::path::Path;
use std::time::Instant;

const THEME: Theme = Theme { lead: [(176, 112, 255), (0, 176, 255), (255, 94, 135)] };
/// The page of the viewer's golden pictures, at the two pixels a number of a Retina display.
const WIDE: usize = 1520;

fn page(source: &str) -> md::Md {
    md::Md::new(&format!("```mermaid\n{source}\n```"), Path::new("."), WIDE, 2.0, THEME, true).unwrap()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (what, out, files) = match &args[..] {
        [w, out, files @ ..] if w == "draw" => (draw as fn(&Path, &str, &str) -> usize, Path::new(out), files),
        [w, files @ ..] if w == "time" => (time as _, Path::new(""), files),
        _ => return println!("draw OUT FILE... or time FILE..."),
    };
    let faults: usize = files.iter().map(|f| what(out, &Path::new(f).file_stem().unwrap().to_string_lossy(), &std::fs::read_to_string(f).unwrap())).sum();
    if faults > 0 {
        println!("{faults} faults");
        std::process::exit(1);
    }
}

fn draw(out: &Path, name: &str, source: &str) -> usize {
    let md = page(source);
    let high = md.map.height.ceil() as usize;
    std::fs::write(out.join(format!("{name}.png")), print::png(md.strip(0.0, high, true), WIDE, high).unwrap()).unwrap();
    let says = match md::diagram(&md) {
        Some((d, k)) => check::report(d, k, md::size),
        None => md.map.runs[0].text.iter().collect(),
    };
    println!("== {name}: {says}");
    says.matches("FAULT").count()
}

fn time(_: &Path, name: &str, source: &str) -> usize {
    let mut all: Vec<(f64, f64)> = (0..10).map(|_| {
        let t = Instant::now();
        let md = page(source);
        let laid = t.elapsed().as_secs_f64() * 1e3;
        std::hint::black_box(md.strip(0.0, md.map.height.ceil() as usize, true));
        (laid, t.elapsed().as_secs_f64() * 1e3 - laid)
    }).collect();
    all.sort_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
    println!("{name}: laid out {:.2} ms, drawn {:.2} ms", all[5].0, all[5].1);
    0
}
