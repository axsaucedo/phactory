// The trial: Mermaid blocks through micro-mermaid, drawn by ph-view's own code. Not part of ph.
//   micro-mermaid-draw draw OUT FILE...   every .mmd file as OUT/<name>.png, with what is in it and its faults.
//                                         Built with `check` it fails if a picture has a fault, and a refusal is none
//   micro-mermaid-draw time FILE...       read and place, then draw each 10 times, the median
// Without the feature `engine` it draws each block as ph-view does today, as code: that build is what
// the size of the other is compared with.
#![allow(dead_code)]

// ph-view's source as it is, not a copy, as in the trial of merman.
#[path = "../../../../../../../../view/src/code.rs"]
mod code;
#[path = "../../../../../../../../view/src/page.rs"]
mod page;
mod md {
    include!("../../../../../../../../view/src/md.rs");
    include!("png.rs");
    #[cfg(feature = "engine")]
    include!("mermaid.rs");
}
#[cfg(feature = "check")]
mod check;

use page::Theme;
use std::path::{Path, PathBuf};

const THEME: Theme = Theme { lead: [(176, 112, 255), (0, 176, 255), (255, 94, 135)] };
/// The page of the viewer's golden pictures, at the two pixels a number of a Retina display.
const WIDE: usize = 760;
const U: f64 = 2.0;

fn blocks(files: &[String]) -> Vec<(String, String)> {
    files.iter().map(|f| (Path::new(f).file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(f).unwrap())).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("draw") => draw(&PathBuf::from(&args[1]), &blocks(&args[2..])),
        #[cfg(feature = "engine")]
        Some("time") => time(&blocks(&args[1..])),
        _ => println!("draw or time"),
    }
}

fn save(md: &md::Md, to: &Path) {
    let high = md.map.height.ceil() as usize;
    let px = md.strip(0.0, high, true);
    std::fs::write(to, md::png(px, (WIDE as f64 * U) as usize, high).unwrap()).unwrap();
}

#[cfg(not(feature = "engine"))]
fn draw(out: &Path, blocks: &[(String, String)]) {
    for (name, source) in blocks {
        let md = md::Md::new(&format!("```mermaid\n{source}\n```"), Path::new("."), (WIDE as f64 * U) as usize, U, THEME).unwrap();
        save(&md, &out.join(format!("{name}.png")));
    }
}

#[cfg(feature = "engine")]
fn empty() -> md::Md {
    md::Md::new("", Path::new("."), (WIDE as f64 * U) as usize, U, THEME).unwrap()
}

#[cfg(feature = "engine")]
fn draw(out: &Path, blocks: &[(String, String)]) {
    #[allow(unused_mut)]
    let mut faults = 0;
    for (name, source) in blocks {
        let page = match md::read(source, WIDE as f64 - 62.0, U) {
            Ok(d) => {
                let mut md = empty();
                let _k = md.diagram(&d);
                #[cfg(feature = "check")]
                {
                    let says = check::report(&d, _k, md::size);
                    faults += says.matches("FAULT").count();
                    println!("== {name}: {says}");
                }
                md
            }
            Err(e) => {
                println!("== {name}: not drawn: {e}");
                md::failed(&e, source, (WIDE as f64 * U) as usize, U, THEME)
            }
        };
        save(&page, &out.join(format!("{name}.png")));
    }
    if faults > 0 {
        println!("{faults} faults");
        std::process::exit(1);
    }
}

#[cfg(feature = "engine")]
fn time(blocks: &[(String, String)]) {
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        (v[4] + v[5]) / 2.0
    };
    for (name, source) in blocks {
        let (mut lay, mut put, mut px) = (Vec::new(), Vec::new(), Vec::new());
        for _ in 0..10 {
            let mut md = empty();
            let mut t = std::time::Instant::now();
            let mut lap = |v: &mut Vec<f64>| {
                v.push(t.elapsed().as_secs_f64() * 1e3);
                t = std::time::Instant::now();
            };
            let d = md::read(source, WIDE as f64 - 62.0, U).unwrap();
            lap(&mut lay);
            md.diagram(&d);
            lap(&mut put);
            std::hint::black_box(md.strip(0.0, md.map.height.ceil() as usize, true));
            lap(&mut px);
        }
        let (a, b, c) = (median(lay), median(put), median(px));
        println!("{name}: read and place {a:.2} ms, shapes and words {b:.2} ms, into the page {c:.2} ms, all {:.2} ms", a + b + c);
    }
}
