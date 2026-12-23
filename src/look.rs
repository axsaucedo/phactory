// How ph looks: the few things the owner can set (`ph look`), and the colours
// that turn. The daemon keeps the settings in the layout file. Not here: how
// anything is drawn (draw.rs in cells, shader/phactory.glsl in Ghostty) and
// what the shader is told (fx.rs).
use std::collections::BTreeMap;

pub struct Setting {
    pub name: &'static str,
    what: &'static str,
    /// None for WIDTH, which is a number: then the default is that number.
    pub choices: &'static [&'static str],
    default: usize,
    /// C-a and this key goes through the choices, a capital back.
    pub key: Option<char>,
}

const fn set(name: &'static str, what: &'static str, choices: &'static [&'static str], default: usize, key: Option<char>) -> Setting {
    Setting { name, what, choices, default, key }
}

// The shader knows a choice by its place in the list, counted from 0.
pub const SHADER: usize = 0;
pub const GLOW: usize = 1;
pub const COLOURS: usize = 2;
pub const THEME: usize = 3;
pub const MOTION: usize = 4;
pub const PAD: usize = 5;
pub const SIDEBAR: usize = 6;
pub const WIDTH: usize = 7;
pub const DIRECT: usize = 8;
pub const LOGO: usize = 9;
pub const FLOW: usize = 10;
pub const CURSOR: usize = 11;
pub const TOOLS: usize = 12;
pub const SETTINGS: [Setting; 13] = [
    set("shader", "Ghostty's shader draws the lines and tabs, or plain cells do", &["off", "on"], 1, None),
    set("glow", "the light round a line", &["off", "low", "medium", "high"], 2, None),
    set("colours", "when they turn: always on mains power and while you are active on battery (auto), or one of the two, or never", &["off", "always", "active", "auto"], 3, None),
    set("theme", "the colours of what is in front", &["purple", "three", "ice"], 0, None),
    set("motion", "whether anything moves by itself", &["off", "on"], 1, None),
    set("pad", "blank cells between things: 0 none, 2 most (layout.rs)", &["0", "1", "2"], 0, None),
    set("sidebar", "every tab and pane at the left, who waits first (C-a g)", &["off", "on"], 0, None),
    set("width", "the columns the sidebar takes, at most half of the window", &[], 34, None),
    set("direct", "the keys without C-a, like ctrl+p (C-a ? lists them)", &["off", "on"], 1, None),
    set("logo", "the light and the ground of the name in the tab bar", &["plain", "neon", "plate", "drift"], 3, Some('o')),
    set("flow", "what moves at the right of the tab bar", &["off", "waves", "aurora", "reeds", "liquid"], 1, Some('e')),
    set("cursor", "a smear behind the cursor, a flare as you type, both, or more", &["plain", "smear", "glow", "blaze", "ripple", "sparks"], 5, Some('r')),
    set("tools", "an agent's state is the colour of its tool's logo; off, a mark of its own", &["off", "on"], 1, None),
];

/// The columns the sidebar can have. Under 20 no name of a tab fits, and the shader
/// has 6 bits for the width of what is in it.
pub const WIDTHS: std::ops::RangeInclusive<usize> = 20..=64;

/// How long anything takes to get from where it was to where it goes, in ms,
/// and how long the light of a copy takes to run through what was copied.
pub const MOVE: u32 = 200;
pub const COPY: u32 = 300;

pub type Rgb = (u8, u8, u8);

/// How far apart the colours are: one whole turn of them along any line, in the
/// width of a cell. At 56 blue, pink and purple
/// come several times over a line.
pub const SPAN: u32 = 56;

/// The three colours each theme turns through and back, in the order of its
/// choices. The first leads: what is selected, the caps, the logo, the line
/// round the pane in front in cells. They keep off amber, green and red, which
/// mean blocked, done and error.
const THEMES: [[Rgb; 3]; 3] = [
    [(168, 112, 255), (0, 176, 255), (255, 94, 135)], // purple, blue, hot pink: the stops of his glow shader, the purple a little deeper
    [(43, 183, 253), (255, 92, 143), (168, 128, 255)], // the owner's blue, pink and purple
    [(200, 225, 255), (120, 180, 255), (190, 180, 255)],
];

/// The settings, each as its place in its list of choices.
#[derive(Clone, Copy, PartialEq)]
pub struct Look([usize; SETTINGS.len()]);

impl Default for Look {
    fn default() -> Look {
        Look(std::array::from_fn(|i| SETTINGS[i].default))
    }
}

impl Look {
    pub fn get(&self, i: usize) -> usize {
        self.0[i]
    }

    /// The choice of a setting that has some.
    pub fn choice(&self, i: usize) -> &'static str {
        SETTINGS[i].choices.get(self.0[i]).copied().unwrap_or_default()
    }

    /// Its value, as he would type it.
    fn value(&self, i: usize) -> String {
        if SETTINGS[i].choices.is_empty() { self.0[i].to_string() } else { self.choice(i).into() }
    }

    pub fn set_width(&mut self, columns: usize) {
        self.0[WIDTH] = columns.clamp(*WIDTHS.start(), *WIDTHS.end());
    }

    pub fn on(&self, i: usize) -> bool {
        self.0[i] > 0
    }

    pub fn theme(&self) -> [Rgb; 3] {
        THEMES[self.0[THEME]]
    }

    /// `glow=high pad=2`: all of it, or nothing and what is wrong.
    pub fn change(&mut self, words: &str) -> Result<(), String> {
        let mut new = *self;
        for w in words.split_whitespace() {
            let (k, v) = w.split_once('=').ok_or_else(|| format!("{w:?} is not a setting; say for example glow=high"))?;
            let i = SETTINGS.iter().position(|s| s.name == k).ok_or_else(|| format!("no setting {k:?}; there are {}", SETTINGS.map(|s| s.name).join(", ")))?;
            let c = SETTINGS[i].choices;
            if c.is_empty() {
                new.0[i] = v.parse().ok().filter(|n| WIDTHS.contains(n)).ok_or_else(|| format!("{k} is a number from {} to {}", WIDTHS.start(), WIDTHS.end()))?;
                continue;
            }
            new.0[i] = c.iter().position(|c| *c == v).ok_or_else(|| format!("{k} is one of {}", c.join(", ")))?;
        }
        *self = new;
        Ok(())
    }

    /// The next choice of a setting, or the one before.
    pub fn step(&mut self, i: usize, back: bool) {
        let n = SETTINGS[i].choices.len();
        self.0[i] = (self.0[i] + if back { n - 1 } else { 1 }) % n;
    }

    /// What `ph look` prints: every setting, its value, its choices.
    pub fn list(&self, mains: bool) -> String {
        let mut out = String::new();
        for (i, s) in SETTINGS.iter().enumerate() {
            let key = s.key.map(|k| format!(" (C-a {k})")).unwrap_or_default();
            out.push_str(&format!("{:<8} {:<10} {}{key}\n{:20}{}\n", s.name, self.value(i), s.what, "", if s.choices.is_empty() { format!("{} to {}", WIDTHS.start(), WIDTHS.end()) } else { s.choices.join(" ") }));
            if i == COLOURS && self.choice(i) == "auto" {
                out.push_str(&format!("{:20}auto: on {}\n", "", if mains { "mains power, so colours keep turning" } else { "battery, so colours rest when you are idle" }));
            }
        }
        out
    }

    pub fn saved(&self) -> BTreeMap<String, String> {
        SETTINGS.iter().enumerate().map(|(i, s)| (s.name.into(), self.value(i))).collect()
    }

    /// From a layout file. A setting or a choice this build does not have (it
    /// was pruned) is the default again.
    pub fn restored(saved: &BTreeMap<String, String>) -> Look {
        let mut l = Look::default();
        for (k, v) in saved {
            let _ = l.change(&format!("{k}={v}"));
        }
        l
    }
}

/// The turning colours at `k` turns, as `cycle` in the shader.
pub fn cycle(c: [Rgb; 3], k: f32) -> Rgb {
    let k = k.rem_euclid(1.0) * 3.0;
    let (i, u) = (k as usize % 3, k.fract());
    mix(c[i], c[(i + 1) % 3], u * u * (3.0 - 2.0 * u))
}

pub fn mix(a: Rgb, b: Rgb, u: f32) -> Rgb {
    let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * u).round() as u8;
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// How far something has moved after `u` of its time: at once, then settling.
/// The one curve of everything that moves, here and in the shader.
pub fn ease(u: f64) -> f64 {
    1.0 - (1.0 - u.clamp(0.0, 1.0)).powi(4)
}

/// At full brightness: the shader reads the shape of a letter from how bright
/// its pixels are.
pub fn bright(c: Rgb) -> Rgb {
    let top = c.0.max(c.1).max(c.2).max(1) as f32;
    let v = |x: u8| (x as f32 / top * 255.0) as u8;
    (v(c.0), v(c.1), v(c.2))
}
