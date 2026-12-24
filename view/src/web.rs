// HTML through the system's WebKit, with no window: a view that is never on a
// screen, asked for a picture of one part at a time, and by JavaScript for where
// its text and links are. WebKit starts processes of its own for this, which end
// with ours. Not here: anything that Markdown needs.
use crate::page::*;
use block2::RcBlock;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSImage};
use objc2_core_foundation::*;
use objc2_core_graphics::*;
use objc2_foundation::{NSError, NSNumber, NSString, NSURL};
use objc2_web_kit::*;
use serde::Deserialize;
use std::cell::RefCell;
use std::path::Path;
use std::ptr;
use std::rc::Rc;

type Answer = Rc<RefCell<Option<Result<String, String>>>>;
use std::time::{Duration, Instant};

pub struct Web {
    view: Retained<WKWebView>,
    pub map: Map,
    width: usize,
    u: f64,
    mtm: MainThreadMarker,
    /// The map that was asked for and has not come.
    asked: Option<Answer>,
    /// When to ask for it: a picture goes first, and the next key if he types.
    stale: Option<Instant>,
}

#[derive(Deserialize)]
struct Found {
    runs: Vec<FoundRun>,
    links: Vec<(f64, f64, f64, f64, String)>,
    anchors: Vec<(String, f64)>,
    headings: Vec<f64>,
    height: f64,
}

#[derive(Deserialize)]
struct FoundRun {
    y: f64,
    h: f64,
    text: String,
    xs: Vec<f64>,
    block: u32,
}

/// Let WebKit work until `done`, for at most this long.
fn wait(most: Duration, done: impl Fn() -> bool) -> bool {
    let until = Instant::now() + most;
    while !done() && Instant::now() < until {
        // SAFETY: the name of the mode is a constant of the system.
        CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, 0.02, true);
    }
    done()
}

const LONG: Duration = Duration::from_secs(10);

impl Web {
    /// `source` is a whole page, or none to read the file itself.
    pub fn new(file: &Path, source: Option<&str>, width: usize, rows: usize, u: f64) -> Result<Web, String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        // Neither in the Dock nor ever in front.
        NSApplication::sharedApplication(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        let url = |p: &Path| NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()));
        let dir = file.parent().unwrap_or(Path::new("/"));
        // SAFETY: plain messages to objects made here, on the main thread.
        let view = unsafe {
            let conf = WKWebViewConfiguration::new(mtm);
            // Nothing is kept on the disk, and nothing of his browser is read.
            conf.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
            let ours = NSString::from_str(include_str!("page.js"));
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly(WKUserScript::alloc(mtm), &ours, WKUserScriptInjectionTime::AtDocumentStart, true);
            conf.userContentController().addUserScript(&script);
            let frame = CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: CGSize { width: width as f64, height: rows as f64 } };
            let view = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), frame, &conf);
            // With no window a point is a pixel, so the zoom makes it sharp.
            view.setPageZoom(u);
            match source {
                Some(s) => view.loadHTMLString_baseURL(&NSString::from_str(s), Some(&url(file))),
                None => view.loadFileURL_allowingReadAccessToURL(&url(file), &url(dir)),
            };
            view
        };
        // SAFETY: as above.
        if !wait(LONG, || unsafe { !view.isLoading() }) {
            return Err("WebKit did not load it in 10 s".into());
        }
        let mut w = Web { view, map: Map::default(), width, u, mtm, asked: None, stale: None };
        w.look()?;
        w.stale = Some(Instant::now());
        Ok(w)
    }

    /// The page may have changed: how high it is now. Where all is takes WebKit
    /// 0.2 s or so to say, so `looking` asks for that when there is time.
    fn look(&mut self) -> Result<(), String> {
        let high: f64 = self.js("String(document.documentElement.scrollHeight)")?.parse().unwrap_or(0.0);
        self.map.height = high * self.u;
        // As high as the page, so that any part of it can be asked for.
        self.view.setFrameSize(CGSize { width: self.width as f64, height: self.map.height });
        (self.asked, self.stale) = (None, Some(Instant::now() + Duration::from_millis(300)));
        Ok(())
    }

    fn ask(&self, code: &str) -> Answer {
        let got: Answer = Rc::default();
        let to = got.clone();
        let done = RcBlock::new(move |v: *mut AnyObject, e: *mut NSError| {
            // SAFETY: WebKit gives one of them, alive for the length of the call.
            let r = unsafe {
                match (v.as_ref(), e.as_ref()) {
                    (_, Some(e)) => Err(e.to_string()),
                    (Some(v), _) => Ok(v.downcast_ref::<NSString>().map(|s| s.to_string()).unwrap_or_default()),
                    _ => Ok(String::new()),
                }
            };
            *to.borrow_mut() = Some(r);
        });
        // SAFETY: WebKit copies the block and calls it once.
        unsafe { self.view.evaluateJavaScript_completionHandler(&NSString::from_str(code), Some(&done)) };
        got
    }

    pub fn js(&self, code: &str) -> Result<String, String> {
        let got = self.ask(code);
        wait(LONG, || got.borrow().is_some());
        got.borrow_mut().take().unwrap_or(Err("WebKit does not answer".into()))
    }

    /// Whether the map is still to come. Takes it if it is there.
    pub fn looking(&mut self) -> bool {
        if self.stale.is_some_and(|t| t > Instant::now()) {
            return true;
        }
        if self.stale.take().is_some() {
            self.asked = Some(self.ask(include_str!("map.js")));
        }
        let Some(asked) = &self.asked else { return false };
        wait(Duration::from_millis(3), || asked.borrow().is_some());
        let Some(got) = asked.borrow_mut().take() else { return true };
        self.asked = None;
        let Some(f) = got.ok().and_then(|t| serde_json::from_str::<Found>(&t).ok()) else { return false };
        let u = self.u;
        let run = |r: FoundRun| {
            let xs: Vec<f64> = r.xs.iter().map(|x| x * u).collect();
            let (x, end) = (xs[0], *xs.last().unwrap_or(&0.0));
            Run { at: Rect { x, y: r.y * u, w: end - x, h: r.h * u }, text: r.text.chars().collect(), xs, block: r.block, line: 0 }
        };
        self.map = Map {
            runs: f.runs.into_iter().map(run).collect(),
            links: f.links.into_iter().map(|l| (Rect { x: l.0 * u, y: l.1 * u, w: l.2 * u, h: l.3 * u }, l.4)).collect(),
            anchors: f.anchors.into_iter().map(|a| (a.0, a.1 * u)).collect(),
            headings: f.headings.into_iter().map(|h| h * u).collect(),
            height: f.height * u,
        };
        false
    }

    /// A click in the page, as its own scripts would see one. `edit` if there is
    /// a box to type in.
    pub fn click(&self, x: f64, y: f64) -> String {
        self.js(&format!("phClick({},{})", x / self.u, y / self.u)).unwrap_or_default()
    }

    /// A key for the box that has the keys.
    pub fn key(&self, k: &str) {
        let _ = self.js(&format!("phKey({})", serde_json::json!(k)));
    }

    /// After either: look at the page anew, and what it put on the clipboard.
    pub fn changed(&mut self) -> String {
        let _ = self.look();
        // The first picture after a change is still the one from before it.
        autoreleasepool(|_| self.picture(0.0, 1).is_some());
        self.js("phCopied()").unwrap_or_default()
    }

    /// What WebKit draws of the page there.
    fn picture(&self, top: f64, height: usize) -> Option<Retained<NSImage>> {
        let got: Rc<RefCell<Option<Option<Retained<NSImage>>>>> = Rc::default();
        let to = got.clone();
        // SAFETY: the picture is kept beyond the call by a count of its own.
        let done = RcBlock::new(move |i: *mut NSImage, _: *mut NSError| *to.borrow_mut() = Some(unsafe { Retained::retain(i) }));
        let size = CGSize { width: self.width as f64, height: height as f64 };
        // SAFETY: plain messages on the main thread.
        unsafe {
            let conf = WKSnapshotConfiguration::new(self.mtm);
            conf.setRect(CGRect { origin: CGPoint { x: 0.0, y: top }, size });
            conf.setSnapshotWidth(Some(&NSNumber::new_f64(size.width)));
            self.view.takeSnapshotWithConfiguration_completionHandler(Some(&conf), &done);
        }
        wait(LONG, || got.borrow().is_some());
        got.borrow_mut().take().flatten()
    }

    pub fn strip(&self, top: f64, height: usize) -> Vec<u8> {
        // The page can end inside of the strip.
        let mut px = [BG.0, BG.1, BG.2, 255].repeat(self.width * height);
        let height_seen = (self.map.height - top).clamp(1.0, height as f64).round();
        let size = CGSize { width: self.width as f64, height: height_seen };
        // Nobody else empties the pool: without one of our own every picture stays.
        // SAFETY: the context writes into `px`, which is that large and lives longer.
        autoreleasepool(|_| unsafe {
            let image = self.picture(top, height_seen as usize);
            let space = CGColorSpace::new_device_rgb();
            let c = CGBitmapContextCreate(px.as_mut_ptr().cast(), self.width, height, 8, self.width * 4, space.as_deref(), CGImageAlphaInfo::PremultipliedLast.0);
            if let Some(i) = image.and_then(|i| i.CGImageForProposedRect_context_hints(ptr::null_mut(), None, None)) {
                CGContext::draw_image(c.as_deref(), CGRect { origin: CGPoint { x: 0.0, y: height as f64 - height_seen }, size }, Some(&i));
            }
        });
        px
    }
}

/// Markdown for WebKit, to compare it with our own.
pub fn html(source: &str) -> String {
    use pulldown_cmark::{Options, Parser, html};
    let mut out = format!("<!doctype html><meta charset=utf-8><style>{}</style>", include_str!("style.css"));
    html::push_html(&mut out, Parser::new_ext(source, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS));
    out
}
