import re,sys
def sub(f,*prs):
    s=open(f).read()
    for a,b in prs:
        assert s.count(a)>=1,(f,a); s=s.replace(a,b,1)
    open(f,'w').write(s)
open('src/tool.rs','w').write(r'''// SPIKE agent-logos: a mark per agent tool, in five ways. PH_MARKS names a folder; its file `mode` says which.
use crate::draw::{fg, rgb};
use crate::look::Rgb;
use crate::vt::Style;

pub fn mode() -> String {
    std::env::var("PH_MARKS").ok().and_then(|d| std::fs::read_to_string(format!("{d}/mode")).ok()).map(|s| s.trim().to_string()).unwrap_or_default()
}
/// The pictures as kitty commands, made by marks.py.
pub fn upload() -> Vec<u8> {
    std::env::var("PH_MARKS").ok().and_then(|d| std::fs::read(format!("{d}/upload")).ok()).unwrap_or_default()
}
pub fn of(prog: &str) -> usize {
    match prog {
        "claude" => 1,
        "codex" => 2,
        "copilot" => 3,
        "zsh" | "bash" | "fish" | "sh" => 4,
        _ => 0,
    }
}
const COLOUR: [Rgb; 5] = [(0, 0, 0), (232, 128, 84), (226, 228, 236), (142, 128, 255), (138, 138, 150)];
/// Four rows of four dots; the block form takes rows 0, 1 and 3.
const DOTS: [[&str; 4]; 5] = [["", "", "", ""], ["#..#", ".##.", ".##.", "#..#"], [".##.", "#..#", "#..#", ".##."], [".##.", "####", "#..#", "####"], ["#...", ".#..", ".#..", "#.##"]];

fn dot(t: usize, x: usize, y: usize) -> u32 {
    (DOTS[t][y].as_bytes()[x] == b'#') as u32
}
fn sextant(b: u32) -> char {
    match b {
        0 => ' ',
        21 => '▌',
        42 => '▐',
        63 => '█',
        _ => char::from_u32(0x1fb00 + b - 1 - (b > 21) as u32 - (b > 42) as u32).unwrap_or(' '),
    }
}
/// The two cells of a mark, and how they are drawn. Nothing for no mark.
pub fn mark(t: usize, front: bool, shader: bool) -> Option<(String, Style)> {
    let mode = mode();
    if t == 0 || mode.is_empty() || mode == "none" {
        return None;
    }
    let own = fg(if front { COLOUR[t] } else { crate::look::mix((0, 0, 0), COLOUR[t], 0.62) });

    Some(match mode.as_str() {
        "font" => ([" ", "✻", "\u{f02d9}", "\u{f4b8}", "\u{f489}"][t].to_string() + " ", own),
        "blocks" => ((0..2).map(|c| sextant([0, 1, 3].iter().enumerate().map(|(r, y)| dot(t, c * 2, *y) << (2 * r) | dot(t, c * 2 + 1, *y) << (2 * r + 1)).sum())).collect(), own),
        "image" | "real" | "big" => {
            let set = match mode.as_str() { "image" => 0, "real" => 1, _ => 2 };
            ("\u{10EEEE}\u{305}\u{305}\u{10EEEE}\u{305}\u{30D}".into(), fg((80, 72, (set * 16 + t * 2 + front as usize) as u8)))
        }
        "shader" if shader => {
            let on = |b: usize| if t & b != 0 { 48 } else { 0 };
            ("  ".into(), Style { bg_color: rgb((on(1), on(2), on(4))), ..Default::default() })
        }
        _ => ((0..2).map(|c| char::from_u32(0x2800 + [(0, 0, 1), (0, 1, 2), (0, 2, 4), (1, 0, 8), (1, 1, 16), (1, 2, 32), (0, 3, 64), (1, 3, 128)].iter().map(|(x, y, b)| dot(t, c * 2 + x, *y) * b).sum::<u32>()).unwrap_or(' ')).collect(), own),
    })
}
''')
sub('src/main.rs',('mod draw;','mod draw;\nmod tool;'))
sub('src/agents.rs',('"codex" => Some("codex"),','"codex" => Some("codex"),\n        "copilot" => Some("copilot"),'))
sub('src/draw.rs',
 ('pub struct TabView {','pub struct TabView {\n    pub tool: usize,'),
 ('columns(&format!(" {} {}  ", i + 1, tab_name(t)))','3 * crate::tool::mark(t.tool, false, true).is_some() as i32 + columns(&format!(" {} {}  ", i + 1, tab_name(t)))'),
 ('        x = put(g, x, 0, &tab_name(t), of(NAME), w);\n        if t.active {\n            b.colour(g, n0, x, 0);\n        }',
  '''        let m = crate::tool::mark(t.tool, t.active, b.shader);
        let m0 = x;
        x += 3 * m.is_some() as i32;
        x = put(g, x, 0, &tab_name(t), of(NAME), w);
        if t.active {
            b.colour(g, n0, x, 0);
        }
        if let Some((s, st)) = m {
            put(g, m0, 0, &s, st, w);
        }'''),
 ('    let n0 = x;\n    let name: Vec<&str>','''    if let Some((s, st)) = crate::tool::mark(crate::tool::of(p.prog.split(' ').next().unwrap_or("")), p.focused, brush.shader).filter(|_| x + 3 < end) {
        x = put(g, x, b.y, &s, st, end);
        x = put(g, x, b.y, " ", text, end);
    }
    let n0 = x;
    let name: Vec<&str>'''))
s=open('src/draw.rs').read()
s=re.sub(r'\n(type Rgb|use crate::look::)',r'\n\1',s)
open('src/draw.rs','w').write(s)
sub('src/core/list.rs',
 ('if !same(&self.side) {','if !same(&self.side) || !crate::tool::mode().is_empty() {'),
 ('            text: vec![(format!("  {mark} "), state), (r.program.clone(), name), (folder, plain(draw::DIM))],',
  '''            text: match crate::tool::mark(crate::tool::of(&r.program), r.front || r.waits || r.pane == at, b.shader) {
                Some((s, st)) => vec![(format!("  {mark} "), state), (s, st), (format!(" {}", r.program), name), (folder, plain(draw::DIM))],
                None => vec![(format!("  {mark} "), state), (r.program.clone(), name), (folder, plain(draw::DIM))],
            },'''))
sub('src/core/render.rs',
 ('tabs.push(draw::TabView { name','let tool = |id: &PaneId| self.panes.get(id).and_then(|p| p.fg.as_ref()).map_or(0, |f| crate::tool::of(&f.prog));\n            let tool = Some(tool(&t.active)).filter(|t| (1..4).contains(t)).or(ids.iter().map(tool).find(|t| (1..4).contains(t))).unwrap_or(tool(&t.active));\n            tabs.push(draw::TabView { tool, name'),
 ('focus: self.term_focus, prefix','focus: self.term_focus || !crate::tool::mode().is_empty(), prefix'),
 ('scene.tabs.push(fx::TabAt { id','scene.tabs.push(fx::TabAt { tool: crate::tool::mark(v.tool, true, true).is_some(), id'),
 ('            let cells = !bytes.is_empty();','            let cells = !bytes.is_empty();\n            if cl.prev.is_empty() {\n                bytes = [crate::tool::upload(), bytes].concat();\n            }'),
 ('let end = if cells { bytes.split_off(SYNC.len()) }','let end = if cells { bytes.clone() }'))
sub('src/fx.rs',('pub struct TabAt {','pub struct TabAt {\n    pub tool: bool,'),
 ('t.state << 4 | t.was;','t.state << 4 | t.was | (q.tool as u32) << 3;'))
sub('shader/phactory.glsl',
 ('float grain(vec2 p)','''// ---- SPIKE: the mark of an agent tool -----------------------------------------------------------------------------
// The daemon fills the two cells of a mark with a dark key colour: which of red, green and blue are on is the tool.
int toolKey(vec2 s) {
    vec2 at = ORG + floor((s - ORG) / CELL) * CELL;
    int k = 0;
    for (int i = 0; i < 2; i++) {
        vec3 c = src(at + (i == 0 ? vec2(1.5) : CELL - 1.5)) - PAPER;
        float m = inkOf(c);
        if (m < 0.10 || m > 0.30) return 0;
        int b = int(c.r > 0.6 * m) + 2 * int(c.g > 0.6 * m) + 4 * int(c.b > 0.6 * m);
        if (b == 7 || (i == 1 && b != k)) return 0;
        k = b;
    }
    return k;
}
float sdPill(vec2 v, vec2 h) { vec2 d = abs(v) - h + min(h.x, h.y); return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - min(h.x, h.y); }
vec3 toolMark(vec3 col, vec2 v, int t, float k) {
    float r = CELL.y * 0.345, w = max(CELL.y * 0.034, 0.8), d;
    vec3 c;
    if (t == 1) {                                                 // a starburst: nine rays, thinner to the middle
        float a = atan(v.x, -v.y), s = TAU / 9.0; a = mod(a + s * 0.5, s) - s * 0.5;
        vec2 q = length(v) * vec2(sin(a), cos(a));
        d = sdSeg(q, vec2(0.0, r * 0.22), vec2(0.0, r * 0.98)) - mix(0.7, 1.55, clamp(q.y / r, 0.0, 1.0)) * CELL.y / 33.0;
        c = mix(vec3(1.0, 0.62, 0.38), vec3(0.87, 0.42, 0.26), clamp(0.5 + v.y / r * 0.5, 0.0, 1.0)); w = 0.0;
    } else if (t == 2) {                                          // a knot: three links, a sixth of a turn apart
        d = 1e3;
        for (int i = 0; i < 3; i++) { float a = float(i) * 1.0472 + 0.5236; vec2 q = vec2(v.x * cos(a) + v.y * sin(a), v.y * cos(a) - v.x * sin(a)); d = min(d, abs(sdPill(q, r * vec2(1.02, 0.52)))); }
        c = vec3(0.92, 0.93, 0.97);
    } else if (t == 3) {                                          // goggles: two glasses under a strap
        vec2 q = vec2(abs(v.x), v.y - r * 0.16);
        d = min(abs(sdRound(q, r * vec4(0.13, -0.42, 1.12, 0.50), r * 0.36)), sdSeg(q, vec2(0.0), vec2(r * 0.13, 0.0)));
        d = min(d, sdArc(v - vec2(0.0, -0.10) * r, 0.92 * r, vec2(0.0, -1.0), 1.10));
        float eye = sdSeg(q, r * vec2(0.60, -0.10), r * vec2(0.60, 0.16));
        d = min(d, eye);
        c = mix(vec3(0.42, 0.66, 1.0), vec3(0.76, 0.48, 1.0), clamp(0.5 + v.x / r * 0.5, 0.0, 1.0));
    } else {                                                      // a prompt
        d = min(min(sdSeg(v, r * vec2(-0.72, -0.62), r * vec2(-0.05, 0.0)), sdSeg(v, r * vec2(-0.05, 0.0), r * vec2(-0.72, 0.62))), sdSeg(v, r * vec2(0.16, 0.66), r * vec2(0.86, 0.66)));
        c = vec3(0.62, 0.62, 0.68);
    }
    return ink(col, c, aa(d, w) * k);
}
// The mark of the cell that s is in, or col. A mark's second cell has the same key at its left.
vec3 toolHere(vec3 col, vec2 s, float k) {
    int t = toolKey(s);
    if (t == 0) return col;
    vec2 at = ORG + floor((s - ORG) / CELL) * CELL;
    if (toolKey(at - vec2(CELL.x * 0.5, -CELL.y * 0.5)) == t) at.x -= CELL.x;
    return toolMark(PAPER, s - at - floor(vec2(CELL.x, CELL.y * MARKY)), t, k);
}

float grain(vec2 p)'''),
 ('st = (s >> 4) & 0xf, was = s & 0xf;','st = (s >> 4) & 0xf, was = s & 0x7;'),
 ('        if (faint) {}\n','''        bool mine = (s & 8) != 0 && x - n.x >= 3.0 && x - n.x < 5.0;     // of a tool: no letters, so none of what is done to those
        if (mine) { tool = toolKey(q); toolV = q - ORG - vec2((n.x + 4.0) * CELL.x, floor(CELL.y * MARKY)); toolK = i == front ? 1.0 : 0.72; if (tool > 0) cov = 0.0; else { pic = c; cov = 0.0; } }
        else if (faint) {}
'''),
 ('    vec2 sign_ = vec2(0.0); int at = 0; ','    int tool = 0; vec2 toolV = vec2(0.0); float toolK = 0.0; vec3 pic = vec3(0.0);\n    vec2 sign_ = vec2(0.0); int at = 0; '),
 ('    col = mix(col, text, cov);\n    if (at == 2)','    col = mix(col, text, cov);\n    if (tool > 0) col = toolMark(col, toolV, tool, toolK);\n    col = col * (1.0 - smoothstep(0.0, 0.5, inkOf(pic))) + pic;\n    if (at == 2)'),
 ('else if (lift > 0.0) col = neon(','else if (lab && toolKey(s) > 0) col = toolHere(PAPER, s, lift > 0.0 ? 0.4 : hit == actI ? 1.0 : 0.72);\n            else if (lift > 0.0) col = neon('),
 ('col = litRow(col, s, textOf(fin), false);','col = litRow(toolHere(col, s, 0.95), s, textOf(fin), false);'),
 ('litRow(pane(s, true, float(FOCUSED)), s','litRow((W(23) & 1) != 0 ? toolHere(pane(s, true, float(FOCUSED)), s, 0.95) : pane(s, true, float(FOCUSED)), s'),
)
