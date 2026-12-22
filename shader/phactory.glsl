// phactory's chrome, drawn by stock Ghostty. `ph look install` writes this file to ~/.ph.
//
// The daemon writes numbers into the palette entries 16 to 255: the box of every pane now and before,
// its state, the tabs, the status line, the selection, and when each of them changed. Ghostty hands the
// live palette to shaders as iPalette. The entries are listed in docs/protocol.md section 10; src/fx.rs
// writes them. Nothing here looks for colours in the picture, so a theme, other shaders and what
// programs print cannot confuse it. Without the numbers, in any other window or when they do not fit
// this one, the picture passes through untouched. Dark backgrounds only.
//
// Motion is one language: everything goes from where it was to where it goes in MOVE, at once and then
// settling (`ease`); what leads arrives first and what trails catches up.
//
// TRIAL: tab styles, pane lines, marks and emblems are here to be compared. To prune one, delete its block and
// its line in the switch below it, then the setting in src/look.rs. docs/look.md says how.

#define VERSION 5
#define BASE 16
#define TABS 24
#define PANES 88
#define MAXPANES 20
#define SEGS 208
#define SEGS_OLD 218
#define NSEGS 10
#define PICK 232
#define POPUP 236
const float MOVE = 200.0, COPY = 300.0;     // ms, as in src/look.rs
const float TAU = 6.28318;

int W(int i) { vec3 c = floor(iPalette[BASE + i] * 255.0 + 0.5); return (int(c.r) << 16) | (int(c.g) << 8) | int(c.b); }
float hi12(int w) { return float((w >> 12) & 0xfff); }
float lo12(int w) { return float(w & 0xfff); }
vec4 rectOf(int a, int b) { return vec4(hi12(a), lo12(a), float((b >> 14) & 0x3ff), float((b >> 4) & 0x3ff)); }  // x y w h, in cells

float NOW, DRIFT;               // the daemon's clock, ms; where the colours are in their turn
vec2 CELL, ORG, GRID;           // pixels, pixels, cells
bool FOCUSED, STILL;            // the window has the focus; nothing may move by itself
vec3 PAPER, C1, C2, C3, C4, HAZE, QUIET;
int STYLE, WORK, BORDER, PAD, EMBLEM;
float SPAN;                     // how many pixels of a line one turn of the colours takes; a quarter in a tab or a name
float SHELF;                    // how far the tab bar reaches down into the first panes' title row
float LEVEL;                    // the light round what is in front: full while he is active, less at rest
float GLOW, REACH;              // how strong the light round a line is, and how far it goes
vec4 NAME; float NAMEAGE;       // the focused pane's name in its title, in pixels, and since when it is in front

// ms since a time stamped by the daemon; huge when it is over (0).
float age(int e16) { return e16 == 0 ? 1e6 : mod(NOW - float(e16 * 4), 262144.0); }
float ease(float a, float d) { float u = 1.0 - clamp(a / d, 0.0, 1.0); return 1.0 - u * u * u * u; }
float trail(float a, float d) { float u = 1.0 - clamp((a / d - 0.16) / 0.84, 0.0, 1.0); return 1.0 - u * u * u; }

// Cells to pixels: left, top, right, bottom.
vec4 px(vec4 r) { return vec4(ORG + r.xy * CELL, ORG + (r.xy + r.zw) * CELL); }
// The panes under the tab bar have their title and top line lower, in the blank row that padding puts under
// the title, so the tabs get room without a row of their own. It fades out within a row for a pane that moves.
float dropOf(vec4 e) {
    return PAD > 0 && e.w - e.y > CELL.y * 7.5 ? floor(CELL.y * 0.40 * clamp(1.0 - (e.y - ORG.y - CELL.y) / CELL.y, 0.0, 1.0)) : 0.0;
}
// The line of a box in its border cells. Without padding it stands nearer their outer side, so that the
// rest is margin for the text; with it there is room for the lines of neighbours to stand apart as well.
// At the top the title sits on it, so there it goes through the middle.
vec4 lineOf(vec4 e) { float x = PAD > 0 ? 0.5 : 0.3; return e + vec4(CELL * vec2(x, 0.5) + vec2(0.0, dropOf(e)), -CELL * vec2(x, PAD > 0 ? 0.45 : 0.35)); }
// Where a pane's text is: its box less border and padding, as layout::inner.
vec4 textOf(vec4 e) {
    vec2 n = (e.zw - e.xy) / CELL + 0.5;
    float side = PAD > 0 && n.x >= 20.0 ? 2.0 : 1.0, top = PAD > 0 && n.y >= 8.0 ? 2.0 : 1.0, bottom = PAD > 1 && n.y >= 8.0 ? 2.0 : 1.0;
    return e + vec4(CELL * vec2(side, top), -CELL * vec2(side, bottom));
}
bool inside(vec2 p, vec4 e) { return p.x >= e.x && p.y >= e.y && p.x < e.z && p.y < e.w; }
float sdRound(vec2 p, vec4 e, float r) {
    vec2 c = (e.xy + e.zw) * 0.5, h = max((e.zw - e.xy) * 0.5, vec2(0.0));
    r = min(r, min(h.x, h.y));
    vec2 d = abs(p - c) - h + r;
    return length(max(d, 0.0)) + min(max(d.x, d.y), 0.0) - r;
}
float sdSeg(vec2 p, vec2 a, vec2 b) { vec2 d = b - a; return length(p - a - d * clamp(dot(p - a, d) / max(dot(d, d), 1e-4), 0.0, 1.0)); }
// How far round the box the nearest point of its edge is, 0..1 clockwise from the top left.
float around(vec2 p, vec4 e) {
    vec2 s = max(e.zw - e.xy, vec2(1.0)), q = clamp(p - e.xy, vec2(0.0), s);
    float l = q.x, r = s.x - q.x, t = q.y, b = s.y - q.y, m = min(min(l, r), min(t, b)), a;
    if (m == t) a = q.x;
    else if (m == r) a = s.x + q.y;
    else if (m == b) a = s.x + s.y + (s.x - q.x);
    else a = 2.0 * s.x + s.y + (s.y - q.y);
    return a / (2.0 * (s.x + s.y));
}
float aa(float d, float w) { return 1.0 - smoothstep(w - 0.55, w + 0.55, d); }   // a stroke or an edge, one pixel soft
float fall(float d, float s) { return exp(-d / (s * REACH)) * GLOW; }            // light round a line

vec3 cycle(float k) {           // the four colours of the theme, as look::cycle
    k = fract(k) * 4.0;
    float u = smoothstep(0.0, 1.0, fract(k));
    return k < 1.0 ? mix(C1, C2, u) : k < 2.0 ? mix(C2, C3, u) : k < 3.0 ? mix(C3, C4, u) : mix(C4, C1, u);
}
vec3 turning(float x) { return mix(cycle(x / SPAN * 4.0 - DRIFT * 2.0), vec3(1.0), 0.15); }   // for letters
const vec3 BLUE = vec3(0.36, 0.66, 1.0);
vec3 stateColor(int s) { return s == 2 ? BLUE : s == 6 ? vec3(0.70, 0.55, 1.0) : vec3(0.54); }
// What needs the owner is alive too, but each only within its own range, so nobody has to look twice:
// amber between deep orange and gold, green between emerald and mint, red between crimson and coral. They
// turn with the colours, twice as fast. u: where along a line or a word, in turns.
vec3 stateHue(int s, float u) {
    float k = 0.5 + 0.5 * cos(TAU * (u - DRIFT * 2.0));
    if (s == 3) return mix(vec3(1.0, 0.44, 0.04), vec3(1.0, 0.86, 0.28), k);
    if (s == 4) return mix(vec3(0.04, 0.80, 0.42), vec3(0.42, 1.0, 0.62), k);
    if (s == 5) return mix(vec3(1.0, 0.16, 0.28), vec3(1.0, 0.42, 0.42), k);
    return stateColor(s);
}
bool isNews(int s) { return s >= 3 && s <= 5; }

vec3 shine(vec3 base, vec3 c, float a) { a = clamp(a, 0.0, 1.0); return base + c * a * (1.0 - base * 0.6); }
vec3 ink(vec3 base, vec3 c, float a) { return mix(base, c, clamp(a, 0.0, 1.0)); }
// A line in a state's colour and the light round it. The light keeps off the line: added on top it is too
// much for red and green, which are cut off at full, and every amber came out as the same yellow.
vec3 stroke(vec3 base, vec3 c, float line, float light) { return shine(ink(base, c, line), c, light * (1.0 - clamp(line, 0.0, 1.0))); }

float breathe(float a) {        // 6 s of slow breaths, then steady
    float env = 1.0 - smoothstep(4500.0, 6000.0, a);
    return 1.0 - 0.6 * env * (0.5 + 0.5 * cos(a / 1000.0 * TAU / 1.5 + 3.1416));
}
float blink(float a) { return a < 600.0 ? 0.5 + 0.5 * cos(a / 600.0 * 12.566) : 1.0; }   // twice, hard

vec3 src(vec2 p) { return texture(iChannel0, p / iResolution.xy).rgb; }
float inkOf(vec3 c) { return max(c.r, max(c.g, c.b)); }
// How much letter is in a pixel. The daemon draws the letters we colour at full brightness, so how bright
// a pixel is says it, and the letters keep their shape. Anything dimmer is a picture behind the text.
const float FAINT = 0.16;
float letter(vec3 c) { float k = inkOf(c - PAPER); return clamp(k / max(1.0 - inkOf(PAPER), 0.1), 0.0, 1.0) * smoothstep(FAINT * 0.6, FAINT * 1.3, k); }
vec3 behind(vec3 c) { return mix(c, PAPER, smoothstep(FAINT * 0.6, FAINT * 1.3, inkOf(c - PAPER))); }

// ---- the selection ------------------------------------------------------------------------------------
// Letters in the turning colours on a dim wash of the theme's, in one shape with soft corners. Copied, a
// light runs back through it from where the drag ended and takes the wash along.
vec3 selection(vec3 raw, vec2 s) {
    int how = W(PICK + 3), mode = how & 3;
    if (mode == 0) return raw;
    vec2 a = vec2(hi12(W(PICK)), lo12(W(PICK))), b = vec2(hi12(W(PICK + 1)), lo12(W(PICK + 1))), lr = vec2(hi12(W(PICK + 2)), lo12(W(PICK + 2)) + 1.0);
    if (s.y < ORG.y + a.y * CELL.y - 24.0 || s.y > ORG.y + (b.y + 1.0) * CELL.y + 24.0 || !inside(s, vec4(ORG.x + lr.x * CELL.x, 0.0, ORG.x + lr.y * CELL.x, 1e5))) return raw;
    float sd;
    if (a.y == b.y) sd = sdRound(s, px(vec4(a, b.x + 1.0 - a.x, 1.0)), 5.0);
    else {
        sd = min(sdRound(s, px(vec4(a.x, a.y, lr.y - a.x, 1.0)), 5.0), sdRound(s, px(vec4(lr.x, b.y, b.x + 1.0 - lr.x, 1.0)), 5.0));
        if (b.y - a.y > 1.0) sd = min(sd, sdRound(s, px(vec4(lr.x, a.y + 1.0, lr.y - lr.x, b.y - a.y - 1.0)), 5.0));
    }
    if (sd > 24.0) return raw;
    float t = age(how >> 8), on = mode == 1 ? ease(t, MOVE) : mode == 3 ? 1.0 - ease(t, MOVE) : 1.0, light = 0.0;
    if (mode == 2) {
        // where this pixel is in reading order, in cells from where the drag ended
        float wide = lr.y - lr.x, row = clamp(floor((s.y - ORG.y) / CELL.y), a.y, b.y), x = (s.x - ORG.x) / CELL.x;
        float first = a.x, last = (b.y - a.y) * wide + b.x + 1.0, i = clamp((row - a.y) * wide + x, first, last);
        float band = max((last - first) / 6.0, 5.0), to = (how & 16) != 0 ? i - first : last - i;
        float ahead = to - ease(t, COPY) * (last - first + band);
        on = smoothstep(-0.5, 0.5, ahead);
        light = (1.0 - on) * clamp(1.0 + ahead / band, 0.0, 1.0);
    }
    vec3 washed = mix(ink(behind(raw), C1, 0.30), mix(cycle((s.x + s.y * 2.0) / (CELL.x * 40.0) - DRIFT * 2.0), vec3(1.0), 0.35), letter(raw));
    vec3 col = mix(raw, washed, aa(sd, 0.0) * on);
    if (a.y == b.y) col = ink(col, C1, aa(abs(sd), 0.6) * 0.6 * on);
    col = shine(col, C1, fall(max(sd, 0.0), 4.0) * step(0.0, sd) * 0.30 * on);
    return shine(col, mix(C1, vec3(1.0), 0.45), light * light * (aa(sd, 0.0) * 0.85 + fall(max(sd, 0.0), 6.0) * step(0.0, sd) * 0.6));
}

// A pixel of a pane: the picture, the name in front in the turning colours, and the selection.
vec3 pane(vec2 s) {
    vec3 c = src(s);
    if (inside(s, NAME)) {
        float on = smoothstep(0.0, 60.0, ease(NAMEAGE, MOVE) * (NAME.z - NAME.x + 60.0) - (s.x - NAME.x));   // it lights up from the left
        return mix(behind(c), mix(vec3(0.72), turning(s.x - NAME.x), on), letter(c));
    }
    return selection(c, s);
}

// ---- state marks (TRIAL) --------------------------------------------------------------------------------
// marks=dots: one dot for all, told apart by colour and by how it moves.
vec3 markDot(vec3 col, vec3 c, float l, float r, int st, float sa) {
    float b = STILL ? 1.0 : 0.5 - 0.5 * cos(NOW / 1700.0 * TAU);
    if (st == 1 || st == 0) return ink(col, c, aa(l, r * 0.34));
    if (st == 2) return shine(ink(col, c, aa(l, r * (0.42 + 0.22 * b)) * (0.55 + 0.45 * b)), c, exp(-max(l - r * 0.5, 0.0) / 3.0) * 0.45 * b);
    if (st == 3 && sa < 6000.0) { float h = fract(sa / 1500.0); col = ink(col, c, aa(abs(l - r * (0.6 + 1.1 * h)), 0.9) * (1.0 - h)); }
    return shine(ink(col, c, aa(l, r * 0.66)), c, exp(-max(l - r * 0.66, 0.0) / 2.5) * 0.35);
}
// A working agent's ring with a light going round it. Also the tab's mark with marks=light.
vec3 markRing(vec3 col, vec3 c, vec2 p, vec2 mid, float r) {
    vec2 v = p - mid;
    float turn = STILL ? 0.0 : NOW / 1300.0, t = fract(atan(v.y, v.x) / TAU - turn);
    col = ink(col, c, aa(abs(length(v) - r), 1.3) * (0.16 + 0.84 * t * t));
    vec2 h = mid + r * vec2(cos(turn * TAU), sin(turn * TAU));
    return shine(ink(col, mix(c, vec3(1.0), 0.35), aa(length(p - h), 1.5)), c, exp(-length(p - h) / 3.0) * 0.5);
}
// marks=ring: the ring, a triangle, a disc with a tick, an empty ring, a cross.
vec3 mark(vec3 col, vec2 p, vec2 mid, float r, int st, float sa) {
    vec2 v = p - mid;
    float l = length(v);
    vec3 c = stateHue(st, v.y / r * 0.25);
    if (WORK == 1) return markDot(col, c, l, r, st, sa);
    if (st == 2) return markRing(col, c, p, mid, r);
    float pop = 1.0 + 0.7 * exp(-sa / 65.0) * cos(sa / 30.0);         // it lands with a small bounce
    v /= pop; l /= pop;
    if (st == 3) {
        vec2 q = vec2(abs(v.x), v.y + r * 0.10);
        float d = max(dot(q, vec2(0.866, -0.5)), q.y) - r * 0.36;     // a triangle, its corners rounded
        col = ink(col, c, aa(d, r * 0.16 + 0.6));
        col = ink(col, vec3(0.10, 0.06, 0.0), aa(sdSeg(v, vec2(0.0, -r * 0.42), vec2(0.0, r * 0.02)), 0.75) + aa(length(v - vec2(0.0, r * 0.32)), 0.85));
        return shine(col, c, exp(-max(d - r * 0.3, 0.0) / 3.5) * 0.35 * breathe(sa));
    }
    if (st == 4) {
        col = ink(col, c, aa(l, r * 1.02));
        return ink(col, vec3(0.0, 0.12, 0.05), aa(min(sdSeg(v, vec2(-0.42, 0.04) * r, vec2(-0.10, 0.36) * r), sdSeg(v, vec2(-0.10, 0.36) * r, vec2(0.46, -0.32) * r)), 0.85));
    }
    if (st == 5) { vec2 q = abs(v); return ink(col, c, aa(sdSeg(q, vec2(0.0), vec2(r * 0.68)), 1.3)); }
    if (st == 1) return ink(col, c, aa(abs(l - r * 0.72), 0.8));
    return ink(ink(col, c, aa(abs(l - r * 0.9), 0.8)), c, aa(l, 1.4));
}
// marks=badge: a soft badge round the mark and the word in a title, with a sheen across it while it works.
vec3 badge(vec3 col, vec2 s, vec2 at, int st, float sa, int i) {
    float word = st == 1 || st == 4 ? 4.0 : st == 5 ? 5.0 : 7.0;
    vec4 e = vec4(at + vec2(8.35, 0.0) * CELL + vec2(0.0, 3.0), at + vec2(11.6 + word, 1.0) * CELL - vec2(0.0, 3.0));
    float sd = sdRound(s, e, 40.0), cv = inkOf(col);
    if (sd >= 1.0) return col;
    vec3 sc = stateHue(st, s.x / (CELL.x * 14.0)), bg = ink(PAPER, sc * (st == 3 ? 0.30 * breathe(sa) + 0.05 : st == 1 ? 0.14 : 0.24), aa(sd, 0.0));
    if (st == 2 && !STILL) { float h = fract(NOW / 2300.0 + float(i) * 0.21) * 2.2 - 0.6, x = (s.x - e.x) / (e.z - e.x) + (s.y - e.y) * 0.006; bg = shine(bg, sc, aa(sd, 0.0) * exp(-(x - h) * (x - h) * 24.0) * 0.42); }
    return mix(bg, col / max(cv, 0.05), cv);
}
// The state in a pane's title, where the set draws it. c: which cell of the pane; at: the pane's corner.
vec3 titleMark(vec3 col, vec2 s, vec2 at, vec2 c, int st, float sa, int i) {
    if ((WORK == 1 || WORK == 2) && c.x >= 8.0 && c.x < 11.0) return mark(c.x == 9.0 ? PAPER : col, s, at + vec2(9.5, 0.5) * CELL, CELL.x * 0.44, st, sa);
    if (WORK == 3 && c.x >= 8.0) return badge(col, s, at, st, sa, i);
    return col;
}
// What a working agent's line does: a light going round it, or it breathes with the dot.
vec3 workLine(vec3 col, float d, float per, float mine, float free, float w, int i) {
    if (WORK == 0) {            // marks=light
        float h = STILL ? 0.06 : fract(NOW / 5200.0 - per + float(i) * 0.37), t = exp(-h * 9.0) * (STILL ? 1.0 : smoothstep(0.0, 0.012, h));
        col = ink(col, BLUE, aa(d, 1.1) * t * mine * free * w);
        return shine(col, BLUE, t * exp(-d / 4.5) * 0.75 * free * w);
    }
    if (WORK == 1) {            // marks=dots
        float b = STILL ? 1.0 : 0.5 - 0.5 * cos(NOW / 3400.0 * TAU);
        col = ink(col, BLUE, aa(d, 1.0) * (0.10 + 0.70 * b) * mine * free * w);
        return shine(col, BLUE, fall(d, 6.0) * 0.24 * b * free * w);
    }
    return col;
}

// ---- the line round a pane --------------------------------------------------------------------------------
// The two places where the line gives way: to the title, and to the note on the right.
vec2 gapOf(vec4 r, int label) { return vec2(r.x + 2.0 * CELL.x, min(r.x + (2.0 + float(label & 0xff)) * CELL.x, r.z - 2.0 * CELL.x)); }
float noteCells(int i, int g) {   // the note opens and closes from its right end
    float n = float(g & 0xf) * 2.0;
    return (W(230) & 0xff) == i ? mix(float(W(231)) * 2.0, n, ease(age(W(230) >> 8), MOVE)) : n;
}
vec2 noteOf(vec4 r, float cells) { return vec2(r.z - (2.0 + cells) * CELL.x, r.z - 2.0 * CELL.x); }

// TRIAL, line=tab: the line climbs over the title, which sits in a tab of its own.
float edgeTab(vec2 q, vec4 r, vec4 L, vec2 gap, float d, inout float free) {
    float b = smoothstep(gap.x - 8.0, gap.x + 8.0, q.x) * (1.0 - smoothstep(gap.y - 8.0, gap.y + 8.0, q.x));
    float b2 = smoothstep(gap.x - 8.0, gap.x + 8.0, q.x + 1.0) * (1.0 - smoothstep(gap.y - 8.0, gap.y + 8.0, q.x + 1.0));
    float up = CELL.y * 0.5 - 2.0, y = L.y - b * up, slope = (b2 - b) * up;
    if (b <= 0.0 || q.y >= r.y + CELL.y * 2.0) return d;
    free = q.y > y + 5.0 && q.y < r.y + CELL.y ? 1.0 - smoothstep(0.0, 3.0, q.y - y - 5.0) * b : 1.0;
    return min(abs(q.y - y) / sqrt(1.0 + slope * slope), min(abs(L.w - q.y), min(abs(q.x - L.x), abs(L.z - q.x))));
}
// TRIAL, line=corners: how far along from the nearest one.
float edgeCorners(vec2 q, vec4 L, float sd) {
    vec2 k = min(abs(q - L.xy), abs(q - L.zw));
    if (max(k.x, k.y) < CELL.x * 0.8) return abs(sd);
    vec2 far = max(k - CELL.x * 1.5, vec2(0.0));
    return min(length(vec2(k.x, far.y)), length(vec2(far.x, k.y)));
}
// TRIAL, line=top
float edgeTop(vec2 q, vec4 L) { return length(vec2(max(max(L.x - q.x, q.x - L.z), 0.0), q.y - L.y)); }

// Distance from q to the pane's line. `free` is 1 where its light may fall: never on the pane's text, in
// the row of a title, nor past the pane. A title is a gap in the line, not a dimmer piece of it: the line ends in two round
// points, and the light falls off from those.
float edge(vec2 q, vec4 r, vec4 L, vec2 gap, vec2 gap2, out float free) {
    vec4 T = textOf(r); r.y += dropOf(r);
    float sd = sdRound(q, L, CELL.x * 0.8), d = abs(sd);
    bool row = q.y < r.y + CELL.y;
    free = sd > 0.0 ? 1.0 - smoothstep(CELL.x * 0.05, CELL.x * 0.25, sd) : smoothstep(0.0, CELL.x * 0.5, max(max(T.x - q.x, q.x - T.z), max(T.y - q.y, q.y - T.w)));
    if (BORDER == 1) d = edgeCorners(q, L, sd);
    if (BORDER == 2) d = edgeTop(q, L);
    if (BORDER == 3) { d = edgeTab(q, r, L, gap, d, free); gap = vec2(0.0); }
    for (int i = 0; i < 2; i++) {
        vec2 g = i == 0 ? gap : gap2;
        if (g.y <= g.x || q.x <= g.x || q.x >= g.y) continue;
        if (abs(q.y - L.y) <= d + 0.5) d = max(d, min(length(q - vec2(g.x, L.y)), length(q - vec2(g.y, L.y))));
        if (row) free *= 1.0 - smoothstep(0.0, CELL.x * 0.8, min(q.x - g.x, g.y - q.x));
    }
    return d;
}

// What a pane's state adds to its line. w: how much of it, as one state fades into the next.
vec3 stateLine(vec3 col, int st, float sa, float w, float d, float sd, float per, float free, bool act, int i) {
    vec3 c = stateHue(st, per * 2.0);
    float mine = act ? 0.0 : 1.0, calm = act ? 0.2 : 1.0;    // in front, the ring has the line; the title says the state
    if (st == 3) {                                           // blocked: amber, breathing, leaning in
        float b = breathe(sa), hit = 1.0 - ease(sa, 700.0);
        col = stroke(col, c, aa(d, 1.2) * b * mine * free * w, (fall(d, 5.0) * 0.30 + fall(d, 18.0) * 0.10) * b * free * calm * w);
        return shine(col, c, exp(-abs(sd + (1.0 - hit) * 46.0) / 5.0) * hit * 0.45 * (sd < 0.0 ? 1.0 : free) * w);   // one ripple inward on arrival
    }
    if (st == 4) {                                           // done: a green light runs the edge once
        float u = clamp(sa / 1200.0, 0.0, 1.0), head = u * u * (3.0 - 2.0 * u);
        float lit = sa < 1600.0 ? smoothstep(0.0, 0.02, head - per) * (1.0 - smoothstep(1200.0, 1600.0, sa) * 0.30) : 0.70;
        col = stroke(col, c, aa(d, 1.05) * lit * mine * free * w, (fall(d, 5.0) * 0.38 + fall(d, 16.0) * 0.10) * lit * free * calm * w);
        if (sa < 1300.0) { float h = abs(fract(per - head + 0.5) - 0.5); col = shine(col, c, exp(-h * 60.0) * exp(-d / 8.0) * 1.2 * (1.0 - u * u * u) * free * w); }
        return col;
    }
    if (st == 5) {                                           // error: red, two hard blinks
        float k = blink(sa);
        return stroke(col, c, aa(d, 1.2) * k * mine * free * w, (fall(d, 5.0) * 0.36 + fall(d, 16.0) * 0.10) * k * free * calm * w);
    }
    return st == 2 ? workLine(col, d, per, mine, free, w, i) : col;
}

// ---- the tabs: folders on one line ------------------------------------------------------------------------
// One line runs under all tabs and rises over the one in front. Fill and line follow the same shape, so
// they fly together. How high it stands at x over a tab's box, 0 to 1; the slopes stay off the name.
float bump(float x, vec4 a) {
    float l = max(a.x - 15.0, ORG.x), r = a.z + 15.0;
    return smoothstep(l, max(a.x + 5.0, l + 13.0), x) * (1.0 - smoothstep(a.z - 5.0, r, x));
}
// TRIAL: what fills a folder. v: 0 at its top to 1 at the line; lead: it is the one in front, in the
// turning colours; news: one that needs the owner, in its state's colour; otherwise a quiet one.
vec3 fillWave(vec3 col, vec3 c, float v, float k, bool lead, bool news) {           // tabs=wave: hardly any
    return lead ? shine(col, c, mix(0.22, 0.04, v) * k) : news ? shine(col, c, mix(0.02, 0.14, v) * k) : col;
}
vec3 fillSoft(vec3 col, vec3 c, float v, float k, bool lead, bool news) {           // tabs=wave-soft: a wash of light
    return shine(col, c, (lead ? mix(0.50, 0.20, v) : news ? mix(0.20, 0.10, v) : 0.06) * k);
}
vec3 fillSolid(vec3 col, vec3 c, float v, float k, bool lead, bool news) {          // tabs=wave-solid: deep colour, white letters
    return ink(col, c * (lead ? mix(0.62, 0.50, v) : news ? 0.30 : 0.11), k);
}
vec3 fill(vec3 col, vec3 c, float v, float k, bool lead, bool news) {
    if (STYLE == 0) return fillWave(col, c, v, k, lead, news);
    if (STYLE == 2) return fillSolid(col, c, v, k, lead, news);
    return fillSoft(col, c, v, k, lead, news);
}
// Letters go towards white as the ground under them gets stronger.
vec3 onFill(vec3 text, bool lead) { return mix(text, vec3(1.0), STYLE == 0 ? 0.0 : STYLE == 2 ? (lead ? 0.75 : 0.30) : lead ? 0.35 : 0.0); }

// ---- the logo and the emblem --------------------------------------------------------------------------------
vec3 deep() { return C1 * vec3(0.74, 0.62, 0.92); }              // the theme's leading colour, deeper
// TRIAL, the emblem: a small thing at the right end of the tab bar, deep purple. Its own movement goes with
// the colours and rests with them (DRIFT); only what shows working agents goes on, slowly (NOW).
// v: from its middle, in pixels; h: half a row; busy, asks: how many agents work and are blocked.
const float EMBLEMS = 8.0;      // its cells, as in src/draw.rs
vec3 glowing(vec3 col, vec3 c, float sd, float light) { return stroke(col, c, aa(sd, 0.0), exp(-max(sd, 0.0) / (4.0 * REACH)) * GLOW * light); }
float slow(int busy, float ms) { return STILL ? 0.0 : busy > 0 ? NOW / ms : DRIFT * 9000.0 / ms; }

// emblem=phi: a status light. Its ring has a light that turns, and breathes while agents work.
vec3 emblemPhi(vec3 col, vec2 v, float h, int busy, int asks) {
    float r = h * 0.56, turn = DRIFT * TAU, b = busy > 0 && !STILL ? 0.5 - 0.5 * cos(NOW / 3400.0 * TAU) : 0.4;
    vec3 c = asks > 0 ? stateHue(3, atan(v.y, v.x) / TAU) : mix(deep(), C1, 0.4 * b);
    float t = fract(atan(v.y, v.x) / TAU - DRIFT), ring = abs(length(v) - r) - 1.5;
    col = glowing(col, c * (0.45 + 0.55 * t * t + 0.25 * b), ring, 0.18 + 0.50 * b);
    col = glowing(col, deep(), sdSeg(v, vec2(0.0, -h * 0.94), vec2(0.0, h * 0.94)) - 1.3, 0.22);
    return shine(col, mix(c, vec3(1.0), 0.5), exp(-length(v - r * vec2(cos(turn), sin(turn))) / 2.4) * 0.9);
}
// emblem=conveyor: a belt with a spark on it for every working agent; a blocked one stands still, in amber.
vec3 emblemConveyor(vec3 col, vec2 v, float h, int busy, int asks) {
    float w = CELL.x * 3.4, y = h * 0.30, x = v.x / w * 0.5 + 0.5;
    float roll = fract((v.x - slow(busy, 6000.0) * 2.0 * w) / (CELL.x * 0.8)), belt = max(abs(v.y - y) - 1.0, abs(v.x) - w);
    col = glowing(col, deep() * (0.55 + 0.45 * smoothstep(0.55, 0.6, roll)), belt, 0.14);
    for (int i = 0; i < 6; i++) {
        if (i >= busy) break;
        float at = fract(slow(busy, 6000.0) + float(i) / float(min(busy, 6)));
        vec2 q = vec2((x - at) * 2.0 * w, v.y - y + h * 0.32);
        float ends = smoothstep(0.0, 0.08, at) * smoothstep(1.0, 0.92, at), tail = q.x < 0.0 ? exp(q.x / 7.0) * exp(-abs(q.y) / 1.3) : 0.0;
        col = shine(ink(col, mix(C1, vec3(1.0), 0.35), aa(length(q), 2.2) * ends), C1, (exp(-length(q) / 4.0) + tail * 0.6) * ends * 0.8);
    }
    for (int i = 0; i < 4; i++) {
        if (i >= asks) break;
        float l = length(vec2(v.x - w + 5.0 + float(i) * 9.0, v.y - y + h * 0.32));
        col = shine(ink(col, stateHue(3, 0.0), aa(l, 2.6)), stateHue(3, 0.0), exp(-l / 4.0) * 0.6);
    }
    return col;
}
// emblem=assemble: the letter takes itself apart, its halves turn round each other, and it closes again.
vec3 emblemAssemble(vec3 col, vec2 v, float h, int busy, int asks) {
    float u = fract(slow(busy, 9000.0)), o = smoothstep(0.05, 0.22, u) * (1.0 - smoothstep(0.42, 0.62, u)), a = smoothstep(0.05, 0.62, u) * TAU * 0.5;
    float r = h * 0.52, side = v.x < 0.0 ? -1.0 : 1.0;
    vec2 q = vec2(v.x - side * o * CELL.x * 1.7, v.y), s = vec2(cos(a) * v.x + sin(a) * v.y, cos(a) * v.y - sin(a) * v.x);
    float ring = max(abs(length(q) - r) - 1.5, -side * q.x), stem = sdSeg(s, vec2(0.0, -h * 0.92), vec2(0.0, h * 0.92)) - 1.4;
    vec3 c = asks > 0 ? stateHue(3, 0.0) : mix(deep(), cycle(DRIFT + side * 0.12), 0.25 + 0.55 * o);
    return glowing(glowing(col, c, ring, 0.26 + 0.3 * o), mix(deep(), C1, o), stem, 0.24 + 0.3 * o);
}
// emblem=phantom: a small ghost that drifts, and blinks now and then.
vec3 emblemPhantom(vec3 col, vec2 v, float h, int busy, int asks) {
    float t = slow(busy, 9000.0) * TAU;
    v -= vec2(sin(t) * CELL.x * 1.8, sin(t * 2.0) * h * 0.10 - h * 0.08);
    float r = h * 0.50, hem = r * 0.95 + sin(v.x / r * 7.0 + t * 6.0) * r * 0.16;
    float body = min(length(v + vec2(0.0, r * 0.35)) - r, max(abs(v.x) - r, max(-v.y - r * 0.35, v.y - hem)));
    col = mix(col, PAPER, aa(body, 0.0) * 0.6);
    col = glowing(col, mix(deep(), C1, 0.35 - v.y / h * 0.5), body, 0.30);
    float shut = fract(t / TAU * 3.0) > 0.94 ? 0.15 : 1.0, look = cos(t) * r * 0.16;
    vec2 e = vec2(abs(v.x - look) - r * 0.36, (v.y + r * 0.35) / shut);
    return ink(col, asks > 0 ? stateHue(3, 0.0) : vec3(0.04, 0.0, 0.08), aa(length(e * vec2(1.0, 0.75)), r * 0.20));
}
// emblem=gears: two cogs, faster with more agents at work.
float sdCog(vec2 v, float r, float teeth, float turn) {
    float k = cos(atan(v.y, v.x) * teeth + turn * TAU * teeth), l = length(v);
    return max(l - r - smoothstep(-0.35, 0.35, k) * r * 0.30, r * 0.42 - l);
}
vec3 emblemGears(vec3 col, vec2 v, float h, int busy, int asks) {
    float t = slow(busy, 9000.0 / float(clamp(busy, 1, 4))), a = h * 0.62;
    float one = sdCog(v - vec2(-a * 0.62, h * 0.02), a, 9.0, t), two = sdCog(v - vec2(a * 1.02, -h * 0.20), a * 0.56, 5.0, -t * 1.8 + 0.1);
    vec3 c = asks > 0 ? stateHue(3, v.x / 60.0) : C1;
    return glowing(glowing(col, deep(), one, 0.22), mix(deep(), c, asks > 0 ? 1.0 : 0.6), two, 0.22);
}
// emblem=factory: its chimney smokes, a bright puff for every agent at work and a dim one when there is
// none, and a window lights up in amber for each blocked one.
vec3 emblemFactory(vec3 col, vec2 v, float h, int busy, int asks) {
    float w = CELL.x * 1.7, foot = h * 0.86, x = v.x + CELL.x * 0.9, u = (x + w) / (2.0 * w);
    for (int i = 0; i < 5; i++) {
        if (i >= max(busy, 1)) break;
        float k = fract(slow(busy, 4600.0) + float(i) / float(clamp(busy, 1, 5)));
        vec2 at = vec2(-w + 3.5 + k * CELL.x * 5.6, -h * 0.62 - sin(k * 2.6) * h * 0.22);
        col = shine(col, busy > 0 ? cycle(DRIFT + k) : deep() * 0.6, exp(-pow(length(vec2(x, v.y) - at) / (2.4 + 5.0 * k), 2.0)) * (1.0 - k) * smoothstep(0.0, 0.1, k) * 0.9);
    }
    float roof = foot - h * 0.62 - fract(u * 3.0) * h * 0.34 * step(0.0, u) * step(u, 1.0);
    float body = max(abs(x) - w, max(roof - v.y, v.y - foot)), stack = max(abs(x + w - 3.5) - 2.5, max(-h * 0.52 - v.y, v.y - foot));
    col = glowing(col, deep() * mix(1.15, 0.6, clamp((v.y + h) / (2.0 * h), 0.0, 1.0)), min(body, stack), 0.20);
    vec2 q = vec2(abs(fract(u * 3.0) - 0.5) * w * 0.667, abs(v.y - foot + h * 0.28));
    float pane_ = u > 0.0 && u < 1.0 ? aa(max(q.x - 1.8, q.y - 2.2), 0.0) : 0.0;
    bool lit = int(u * 3.0) >= 3 - asks;
    return ink(col, lit ? stateHue(3, 0.0) : busy > 0 ? mix(C1, vec3(1.0), 0.45) : vec3(0.05, 0.0, 0.09), pane_);
}
vec3 emblem(vec3 col, vec2 p, vec2 mid, int nTabs) {
    int busy = 0, asks = 0;
    for (int i = 0; i < 16; i++) {
        if (i >= nTabs) break;
        for (int m = W(TABS + i * 4 + 3); m != 0; m >>= 3) { busy += (m & 7) == 2 ? 1 : 0; asks += (m & 7) == 3 ? 1 : 0; }
    }
    vec2 v = p - mid; float h = CELL.y * 0.46;
    if (EMBLEM == 1) return emblemPhi(col, v, h, busy, asks);
    if (EMBLEM == 2) return emblemConveyor(col, v, h, busy, asks);
    if (EMBLEM == 3) return emblemAssemble(col, v, h, busy, asks);
    if (EMBLEM == 4) return emblemPhantom(col, v, h, busy, asks);
    if (EMBLEM == 5) return emblemGears(col, v, h, busy, asks);
    if (EMBLEM == 6) return emblemFactory(col, v, h, busy, asks);
    return col;
}

vec3 tabBar(vec3 raw, vec2 p, int nTabs) {
    float top = ORG.y, bot = ORG.y + CELL.y;
    // What the window has to spare above is used for the folder's top.
    float base = bot - 1.5 + SHELF, ridge = top + 1.5 - min(ORG.y, 4.0), high = base - ridge;
    int front = W(10) & 0xff;                                        // 255: past the ones we know, cells draw it
    vec4 a = vec4(ORG.x + hi12(W(8)) * CELL.x, top, 0.0, bot), b = vec4(ORG.x + hi12(W(9)) * CELL.x, top, 0.0, bot);
    a.z = a.x + lo12(W(8)) * CELL.x; b.z = b.x + lo12(W(9)) * CELL.x;
    float ta = age(W(10) >> 8), sm = 0.0;
    if (ta < MOVE) {            // the leading edge gets there first, the trailing one catches up
        float f = ease(ta, MOVE * 0.7), l = trail(ta, MOVE);
        a.x = mix(b.x, a.x, a.x < b.x ? f : l); a.z = mix(b.z, a.z, a.z > b.z ? f : l);
        sm = 1.0 - l;
    }
    float ga = age(W(16) >> 8), gu = ease(ga, MOVE);
    vec3 col = PAPER, text = vec3(0.0), newsC = vec3(0.0);
    float cov = 0.0, newsW = 0.0, last = 0.0;
    vec4 markAt = vec4(0.0); float markAge = 1e6;
    // which tab is here, and the light of every tab that is not in front
    for (int i = 0; i < 16; i++) {
        if (i >= nTabs) break;
        int nw = W(TABS + i * 4), ow = W(TABS + i * 4 + 1), s = W(TABS + i * 4 + 2), marks = W(TABS + i * 4 + 3), st = (s >> 4) & 0xf, was = s & 0xf;
        vec2 n = vec2(hi12(nw), lo12(nw)), r = ga < MOVE ? mix(vec2(hi12(ow), lo12(ow)), n, gu) : n;
        if (n.y < 1.0 || n.x + n.y > GRID.x + 0.5) return raw;                    // not a tab of this window
        vec4 t = vec4(ORG.x + r.x * CELL.x, top, ORG.x + (r.x + r.y) * CELL.x, bot);
        last = max(last, t.z);
        float sa = age(s >> 8), k = st == 3 ? breathe(sa) : st == 5 ? blink(sa) : 0.8;
        bool news = isNews(st);
        if (p.x < t.x - 24.0 || p.x > t.z + 24.0) continue;
        if (i != front) {       // a folder behind the one in front: a little lower, and only its line has light
            float h = bump(p.x, t), y = base - h * (high - 3.0), in_ = aa(y - p.y, 0.0) * step(p.y, base), v = (p.y - ridge) / high, g = ease(sa, MOVE), u = (p.x - t.x) / (t.z - t.x);
            bool old = isNews(was) && was != st && sa < MOVE;
            if (!news || g < 1.0) col = fill(col, old ? stateHue(was, u * 0.8) : HAZE, v, in_ * (news ? 1.0 - g : 1.0), false, old);
            if (news) {
                col = fill(col, stateHue(st, u * 0.8), v, in_ * g * (st == 4 ? 1.0 : k), false, true);
                if (sa < 900.0) col = shine(col, stateHue(st, 0.0), in_ * exp(-sa / 220.0) * 0.45);   // one flash
            }
            float w = h * (news ? k * g : old ? 0.8 * (1.0 - g) : 0.0);
            newsW += w; newsC += stateHue(news ? st : was, u * 0.8) * w;
        }
        if (!inside(p, t)) continue;
        vec2 q = vec2(p.x - t.x + ORG.x + n.x * CELL.x, p.y);         // this tab's letters, moving with it
        vec3 c = src(q);
        cov = clamp(inkOf(c - PAPER) * 1.12, 0.0, 1.0);
        text = c / max(inkOf(c), 0.05) * min(inkOf(c) * 1.4, 1.0);
        float x = (q.x - ORG.x) / CELL.x;
        bool faint = inkOf(c - PAPER) < FAINT;                        // a picture behind the text keeps its colours
        if (faint) {}
        else if (i == front && x >= hi12(W(21)) && x < lo12(W(21))) {
            text = turning(q.x - ORG.x - hi12(W(21)) * CELL.x);
        } else if (WORK == 4 && st == 2 && !STILL) {                  // marks=tab: a sheen over its name
            float h = fract(NOW / 2100.0) * 2.0 - 0.5, y = (p.x - t.x) / (t.z - t.x);
            text = mix(text, vec3(0.75, 0.90, 1.0), exp(-(y - h) * (y - h) * 22.0));
        }
        float from = n.x + n.y - 2.0 - floor(x);                      // cells from the last mark
        int m = from >= 0.0 && from < 8.0 ? (marks >> (3 * int(from))) & 7 : 0;
        if (faint) {}
        else if (isNews(m)) text = stateHue(m, 0.0);
        else if (news && i != front && m == 0) text = stateHue(st, (x - n.x) / 14.0);
        if (!faint && m == 0 && (i == front || news)) text = onFill(text, i == front);
        if (m != 0 && (WORK == 1 || WORK == 2 || (WORK == 0 && m == 2))) {
            cov = 0.0;
            markAt = vec4(t.x + (floor(x) + 0.5 - n.x) * CELL.x, (top + bot) * 0.5, float(m), 0.0); markAge = m == st ? sa : 1e6;
        }
    }
    float logo = ORG.x + float(W(16) & 0xff) * CELL.x, badgeAt = ORG.x + (GRID.x - EMBLEMS) * CELL.x;
    bool sign_ = EMBLEM > 0 && p.x >= badgeAt;
    if (nTabs == 16 && p.x >= last && !sign_) return raw;             // the tabs past the 16th
    if (p.x < logo) { cov = letter(raw); text = p.x < ORG.x + 2.0 * CELL.x ? mix(C1, vec3(1.0), 0.22) : deep(); }
    int gw = W(20);
    if (gw != 0) {              // a tab that closed: its light goes out while the others move up
        vec4 t = vec4(ORG.x + hi12(gw) * CELL.x, top, 0.0, bot); t.z = t.x + lo12(gw) * CELL.x * (1.0 - gu);
        col = shine(col, mix(vec3(0.6), cycle(DRIFT), 0.6), aa(sdRound(p, t + vec4(2.0, 3.0, -2.0, -3.0), 7.0), 0.0) * (1.0 - gu) * 0.5);
    }
    GLOW *= LEVEL;
    float on = front == 255 ? 0.0 : FOCUSED ? 1.0 : 0.45, flat_ = front == 255 ? 0.0 : 1.0 - sm * 0.25;
    float h = bump(p.x, a) * flat_, slope = (bump(p.x + 1.0, a) * flat_ - h) * high, y = base - h * high, d = abs(p.y - y) / sqrt(1.0 + slope * slope);
    vec3 c = cycle(DRIFT + (p.x - a.x) / SPAN * 4.0);
    float in_ = aa(y - p.y, 0.0) * step(p.y, base) * smoothstep(0.0, 0.25, h);
    if (in_ > 0.0) col = fill(mix(col, PAPER, in_), c, clamp((p.y - y) / high, 0.0, 1.0), in_ * mix(0.6, 1.0, on), true, false);
    // The line: quiet, brighter near the tab in front, in a state's colour under a tab with news.
    float near = exp(-max(abs(p.x - (a.x + a.z) * 0.5) - (a.z - a.x) * 0.5, 0.0) / 46.0) * on, nw = clamp(newsW, 0.0, 1.0) * (1.0 - h);
    vec3 lc = mix(mix(QUIET, c, near), newsC / max(newsW, 0.01), nw);
    float light = (fall(d, 3.0) * 0.40 + fall(d, 9.0) * 0.12) * max(near, nw);
    col = mix(shine(ink(col, lc, aa(d, 1.1)), lc, light), stroke(col, lc, aa(d, 1.1), light), nw);
    if (p.x < logo) {           // the letter of the logo has a light of its own, which breathes with the colours
        float l = length(p - ORG - vec2(1.5, 0.60) * CELL) - CELL.x * 0.42;
        col = shine(col, C1, exp(-max(l, 0.0) / (4.5 * REACH)) * GLOW * (0.34 + 0.10 * cos(DRIFT * TAU)));
    }
    if (sign_) col = emblem(col, p, vec2(badgeAt + EMBLEMS * 0.5 * CELL.x, (top + bot) * 0.5 - 1.0), nTabs);
    col = mix(col, text, cov);
    if (markAt.z > 0.0) {
        int m = int(markAt.z);
        col = WORK == 0 ? markRing(col, BLUE, p, markAt.xy, CELL.x * 0.34) : mark(col, p, markAt.xy, CELL.x * 0.34, m, markAge);
    }
    return col;
}

// ---- the status line ------------------------------------------------------------------------------------------
vec3 segColor(int kind, float u) { return kind == 6 ? cycle(DRIFT) : kind == 1 ? HAZE : stateHue(kind, u); }
vec3 statusBar(vec3 raw, vec2 p, float top) {
    // The capsules reach out of the row below, into what the window has to spare.
    float bot = top + CELL.y, under_ = min(iResolution.y - bot, 3.0) - 1.0, u = ease(age(W(228) >> 8), MOVE), cov = p.y < top ? 0.0 : clamp(inkOf(raw - PAPER) * 1.1, 0.0, 1.0);
    vec3 under = PAPER, letters = raw / max(cov, 0.05);
    for (int i = 0; i < NSEGS; i++) {
        int n = W(SEGS + i), o = W(SEGS_OLD + i), kn = n & 0xf, ko = o & 0xf;
        if (kn == 0 && (ko == 0 || u >= 1.0)) continue;
        vec2 to = vec2(float((n >> 14) & 0x3ff), float((n >> 4) & 0x3ff)), from = vec2(float((o >> 14) & 0x3ff), float((o >> 4) & 0x3ff));
        if (kn == 0) to = vec2(from.x + from.y * 0.5, 0.0);           // it closes
        if (ko == 0) from = vec2(to.x + to.y * 0.5, 0.0);             // it opens
        vec2 at = mix(from, to, u);
        int kind = kn == 0 ? ko : kn;
        float x = ORG.x + at.x * CELL.x, w = at.y * CELL.x, k = kn == 0 ? 1.0 - u : ko == 0 ? u : 1.0;
        if (p.x < x - 14.0 || p.x > x + w + 14.0) continue;
        vec4 e = vec4(x + 1.0, top + 1.0, x + w - 1.0, bot + under_);
        float sd = sdRound(p, e, kind == 1 ? 7.0 : 40.0);
        if (kind == 1) {        // a key cap: lit from above, a lip below
            under = shine(under, HAZE, aa(sd, 0.0) * mix(0.24, 0.13, clamp((p.y - top) / CELL.y, 0.0, 1.0)) * k);
            under = ink(under, vec3(0.03, 0.02, 0.05), aa(abs(sd), 0.7) * smoothstep(e.w - 5.0, e.w - 1.0, p.y) * 0.9 * k);
        } else {
            float along = (p.x - x) / (CELL.x * 14.0);
            vec3 c = mix(segColor(ko == 0 ? kind : ko, along), segColor(kind, along), u);
            if (kind <= 5 && cov > FAINT && inside(p, e)) letters = c;
            under = ink(under, c * 0.26, aa(sd, 0.0) * k);
            under = ink(under, c, aa(abs(sd), 0.7) * 0.55 * k);
            under = shine(under, c, fall(max(sd, 0.0), 3.0) * step(0.0, sd) * 0.25 * k);
        }
    }
    return mix(under, letters, cov * mix(0.6, 1.0, u));
}

// ---- the popup: it lifts off what is under it ----------------------------------------------------------------
// box: its cells in pixels; open: or closing; lift: 0 to 1 on the one curve. The picture holds the popup's
// cells from its first frame on, and none of them any more when it closes.
// What is under it goes out of focus: 12 samples on a spiral, none of them from the popup nor out of the
// part of the pane that this pixel is in (its title, or its text).
vec3 soft(vec2 s, vec4 e, vec4 box, bool open, float lift) {
    vec4 lim = s.y < e.y + CELL.y ? vec4(e.xy, e.z, e.y + CELL.y) : e + vec4(CELL, -CELL);
    vec3 sum = vec3(0.0); float n = 0.0;
    for (int k = 0; k < 12; k++) {
        float a = float(k) * 2.39996, r = sqrt((float(k) + 0.5) / 12.0) * 5.0 * lift;
        vec2 q = clamp(s + r * vec2(cos(a), sin(a)), lim.xy + 0.5, lim.zw - 0.5);
        if (open && inside(q, box)) continue;
        sum += src(q); n += 1.0;
    }
    return n > 0.0 ? sum / n : PAPER;
}
vec3 popup(vec3 col, vec2 p, vec4 box, bool open, float lift, int label, float note) {
    vec4 full = box + vec4(CELL * 0.5, -CELL * 0.5);
    vec2 mid = (full.xy + full.zw) * 0.5, rise = vec2(0.0, floor((1.0 - lift) * CELL.y * 1.2 + 0.5)), s = p - rise;   // whole pixels, so letters stay sharp
    vec4 e = vec4(mix(mid, full.xy, 0.86 + 0.14 * lift), mix(mid, full.zw, 0.86 + 0.14 * lift)) + rise.xyxy;
    float sd = sdRound(p, e, CELL.x * 0.8), d = abs(sd);
    col = mix(col, PAPER, (0.50 + 0.30 * exp(-max(sdRound(p - vec2(0.0, CELL.y * 0.6), e, CELL.x), 0.0) / (CELL.y * 0.9))) * lift);   // dimmed, and its shadow
    vec2 c = floor((s - box.xy) / CELL), n = floor((box.zw - box.xy) / CELL + 0.5);
    bool lab = open && c.y == 0.0 && c.x < n.x - 2.0 && ((c.x >= 2.0 && c.x < 2.0 + float(label)) || c.x >= n.x - 2.0 - note);
    if (lab) col = mix(PAPER, pane(s), smoothstep(0.80, 1.0, lift));            // its title and note come last, when the line is there
    else if (sd < 0.0) col = mix(col, open && c.x >= 1.0 && c.y >= 1.0 && c.x < n.x - 1.0 && c.y < n.y - 1.0 ? pane(s) : PAPER, open ? smoothstep(0.0, 0.6, lift) : lift * 0.8);
    else if (open && inside(p, box)) col = PAPER;                               // what it covers is not in the picture
    if (lab) d = max(d, smoothstep(0.80, 1.0, lift) * (c.x < 2.0 + float(label) ? min(s.x - box.x - 2.0 * CELL.x, box.x + (2.0 + float(label)) * CELL.x - s.x) : min(s.x - box.z + (2.0 + note) * CELL.x, box.z - 2.0 * CELL.x - s.x)));
    vec3 pc = cycle(DRIFT + 0.33 + (p.x + p.y) / SPAN);
    col = ink(col, pc, aa(d, 1.2) * lift);
    return shine(col, pc, (fall(d, 5.0) * 0.40 * (sd < 0.0 ? 1.0 - smoothstep(0.0, CELL.x * 0.5, d) : 1.0) + fall(max(sd, 0.0), 26.0) * step(0.0, sd) * 0.22) * lift);
}

void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec4 rawA = texture(iChannel0, fragCoord / iResolution.xy);
    fragColor = rawA;
    if (W(0) != (0x504800 | VERSION)) return;

    // Numbers that are not all here yet, or do not fit this window (a font just changed), show the plain
    // picture: hiding a pane behind a wrong guess once painted a whole window black.
    vec2 p = fragCoord;
    int hdr = W(2), styles = W(15), counts = W(4);
    if (W(239) != (W(0) ^ hdr ^ W(3) ^ counts ^ styles ^ W(22))) return;
    CELL = vec2(float((hdr >> 16) & 0xff), float((hdr >> 8) & 0xff));
    GRID = vec2(hi12(W(3)), lo12(W(3)));
    vec2 win = vec2(hi12(W(22)), lo12(W(22)));
    int nPanes = (counts >> 16) & 0xff, nTabs = (counts >> 8) & 0xff, actI = counts & 0xff;
    vec2 spare = iResolution.xy - win * CELL;
    if (CELL.x < 4.0 || CELL.y < 4.0 || nPanes < 1 || nPanes > MAXPANES || nTabs < 1 || nTabs > 16) return;
    if (spare.x < -0.4 * iResolution.x || spare.y < -0.4 * iResolution.y || spare.x > 200.0 + CELL.x || spare.y > 200.0 + CELL.y) return;
    spare = max(spare, vec2(0.0));   // a window just made smaller still shows the old layout, cut off, until ph draws again

    STILL = (hdr & 1) != 0; FOCUSED = (hdr & 2) != 0;
    bool moving = (hdr & 8) != 0;
    NOW = float(W(1));
    DRIFT = float(W(18) >> 8) / 65535.0; LEVEL = mix(0.55, 1.0, float(W(18) & 0xff) / 255.0);
    EMBLEM = (styles >> 20) & 0xf; PAD = (styles >> 16) & 0xf; STYLE = (styles >> 12) & 0xf; WORK = (styles >> 8) & 0xf; BORDER = (styles >> 4) & 0xf;
    int gl = styles & 0xf;
    GLOW = gl == 0 ? 0.0 : gl == 1 ? 0.5 : gl == 2 ? 1.0 : 1.8; REACH = gl == 1 ? 0.7 : gl == 3 ? 1.7 : 1.0;
    C1 = iPalette[BASE + 11]; C2 = iPalette[BASE + 12]; C3 = iPalette[BASE + 13]; C4 = iPalette[BASE + 23];
    SPAN = max(float(W(229) & 0xff), 8.0) * CELL.x;
    HAZE = mix(vec3(0.8, 0.85, 1.0), C1, 0.45); QUIET = mix(vec3(0.19, 0.19, 0.23), C1, 0.16);
    float pu = ease(age(W(229) >> 8), MOVE), prefix = (hdr & 4) != 0 ? pu : 1.0 - pu;   // C-a pressed: the ring wakes up
    // Where cell 0,0 starts: the window's spare pixels, exact from the cursor when it is a full cell.
    ORG = vec2(floor(spare.x * 0.5), floor(min(spare.y * 0.5, CELL.x * 0.5)));
    if (abs(iCurrentCursor.z - CELL.x) < 1.5 && abs(iCurrentCursor.w - CELL.y) < 1.5) {
        vec2 c = vec2(iCurrentCursor.x, iCurrentCursor.y - iCurrentCursor.w);
        vec2 o = c - vec2(hi12(W(19)), lo12(W(19))) * CELL;           // the daemon says which cell it is in
        ORG = o.x >= -0.5 && o.y >= -0.5 && o.x <= spare.x + 0.5 && o.y <= spare.y + 0.5 ? o : c - floor((c - ORG) / CELL + 0.5) * CELL;
    }
    PAPER = iBackgroundColor;

    vec3 col = rawA.rgb;
    SHELF = PAD > 0 ? floor(CELL.y * 0.12) : 0.0;
    float bodyTop = ORG.y + CELL.y + SHELF, foot = ORG.y + CELL.y * (GRID.y - 1.0);
    bool wide = p.x >= ORG.x && p.x < ORG.x + GRID.x * CELL.x, body = p.y >= bodyTop && p.y < foot && wide;
    NAME = vec4(0.0); NAMEAGE = 1e6;
    if (actI < nPanes && FOCUSED && lo12(W(14)) > hi12(W(14))) {
        float y = ORG.y + lo12(W(PANES + actI * 6)) * CELL.y;
        NAME = vec4(ORG.x + hi12(W(14)) * CELL.x, y, ORG.x + lo12(W(14)) * CELL.x, y + CELL.y);
        NAMEAGE = age(W(7) >> 8);
    }

    int popAt = W(POPUP), popBox = W(POPUP + 1), popSince = W(POPUP + 2);
    vec4 pop = rectOf(popAt, popBox);
    bool popOpen = (popSince & 128) != 0;
    float lift = pop.z < 3.0 || pop.w < 3.0 || pop.x + pop.z > GRID.x || pop.y < 1.0 || pop.y + pop.w > GRID.y - 1.0 ? 0.0 : ease(age(popSince >> 8), MOVE);
    if (lift > 0.0 && !popOpen) lift = 1.0 - lift;
    pop = px(pop);

    // ---- which pane is here, and which pixel of it ---------------------------------------------
    if (body) {
        int sw = W(17);
        float swA = age(sw >> 8);
        vec2 slide = vec2(0.0);
        float fade = 1.0;
        if (swA < MOVE) {       // a tab switch: the new tab's panes glide in from its side
            float u = ease(swA, MOVE);
            slide.x = floor((1.0 - u) * 5.0 * CELL.x) * ((sw & 0xff) == 2 ? 1.0 : -1.0);
            fade = mix(0.15, 1.0, u);
        }
        // The sidebar, the first box if there is one, is of no tab and stays.
        bool side = (W(PANES + 1) & 3) == 2;
        float sideEnd = ORG.x + float((W(PANES) >> 12) + ((W(PANES + 1) >> 14) & 0x3ff)) * CELL.x;
        if (side && p.x < sideEnd) {
            slide = vec2(0.0); fade = 1.0;
            if (pop.x >= sideEnd - 0.5) lift = 0.0;                   // what floats beside it leaves it clear: a zoomed pane does for hours
        }
        vec2 q = p - slide;
        int hit = -1;
        bool ghost = false, known = false;
        vec4 now = vec4(0.0), fin = vec4(0.0);
        ivec2 qc = ivec2(floor((q - ORG) / CELL));
        for (int i = 0; i < MAXPANES; i++) {
            if (i >= nPanes) break;
            int o = PANES + i * 6, at = W(o);
            if (i == 0 && side && slide.x != 0.0) { known = true; continue; }
            if (!moving && (qc.x < (at >> 12) || qc.y < (at & 0xfff))) continue;   // most panes stop here
            int wh = W(o + 1);
            vec4 cells = rectOf(at, wh), n = px(cells), r = n;
            if (cells.x + cells.z > GRID.x + 0.5 || cells.y + cells.w > GRID.y + 0.5) return;   // not a pane of this window
            known = known || inside(q, n);
            float a = moving ? age(W(o + 4) >> 8) : 1e6;
            if (a < MOVE) r = floor(mix(px(rectOf(W(o + 2), W(o + 3))), n, ease(a, MOVE)) + 0.5);
            if (inside(q, r)) { hit = i; now = r; fin = n; ghost = (wh & 1) != 0; break; }
        }
        if (hit < 0) {
            // Uncovered for a moment while panes move. A place that no pane will have is one we were not told of.
            if (known) col = PAPER;
        } else {
            int o = PANES + hit * 6, sb = W(o + 4), sv = W(o + 5), st = (sb >> 4) & 0xf;
            vec2 s = q - now.xy + fin.xy;                             // same pixel of the settled pane
            float low = dropOf(now);
            if (s.y < fin.y + CELL.y + low) s.y -= low;               // the title comes down with its line
            bool shown = inside(s, fin) && !ghost;
            float label = float(sv & 0xff), note = noteCells(hit, sb);
            vec2 at = (s - fin.xy) / CELL, c = floor(at), n = floor((fin.zw - fin.xy) / CELL + 0.5);
            bool top = c.y < 0.5, rim = top || c.y > n.y - 1.5 || c.x < 0.5 || c.x > n.x - 1.5;
            bool lab = top && c.x < n.x - 2.0 && ((c.x >= 2.0 && c.x < 2.0 + label) || at.x >= n.x - 2.0 - note);
            if (!shown || (rim && !lab)) col = PAPER;                 // the cell-drawn line gives way to ours
            else col = lift > 0.0 ? soft(s, fin, pop, popOpen, lift) : pane(s);
            if (shown && lab && st >= 1 && st <= 5 && label > 16.0) {
                float sa = age(sv >> 8);
                if (sa < MOVE && c.x >= 2.0 && c.x < 18.0) col = mix(mix(behind(col), vec3(1.0), letter(col)), col, ease(sa, MOVE));   // a new state flares up
                float word = st == 4 ? 15.0 : st == 5 ? 16.0 : 18.0;  // face, mark and word, in the state's own hues
                if (isNews(st) && c.x >= 3.0 && c.x < word) col = mix(behind(col), stateHue(st, at.x / 14.0), letter(col));
                col = titleMark(col, s, fin.xy, c, st, sa, hit);
            }
            col = mix(PAPER, col, fade);
        }

        // ---- lines -----------------------------------------------------------------------------
        // Well inside a pane that stands still only its own light can reach, and deeper than 60
        // pixels none does. Most of the screen stops here, whatever the number of panes.
        vec2 into = hit >= 0 ? min(q - now.xy, now.zw - q) : vec2(0.0);
        float deep = min(into.x, into.y), free;
        if (hit >= 0 && deep <= 60.0 + CELL.y) {                      // light stays in its own pane
            int o = PANES + hit * 6, g = W(o + 4), sv = W(o + 5);
            float a = moving ? age(g >> 8) : 1e6;
            vec4 r = px(rectOf(W(o), W(o + 1)));
            if (a < MOVE) r = mix(px(rectOf(W(o + 2), W(o + 3))), r, ease(a, MOVE));
            vec4 L = lineOf(r);
            float d = edge(q, r, L, gapOf(r, sv), noteOf(r, noteCells(hit, g)), free), sd = sdRound(q, L, CELL.x * 0.8);
            if (ghost) {                                              // a closing pane: its light goes out
                float u = 1.0 - ease(a, MOVE);
                col = shine(col, mix(vec3(0.5, 0.5, 0.62), cycle(DRIFT), 0.5), u * u * ((sd < 0.0 ? 0.10 : 0.0) + exp(-d / 6.0) * 0.6));
            } else if (d <= 60.0) {
                bool act = hit == actI && FOCUSED;
                int st = (g >> 4) & 0xf, was = W(o + 3) & 0xf;
                float sa = age(sv >> 8), u = ease(sa, MOVE), per = around(q, L);
                if (!act && BORDER != 4) col = ink(col, QUIET, aa(d, 0.95) * free * fade);   // the quiet line
                if (u < 1.0 && was != st) col = stateLine(col, was, 1e6, 1.0 - u, d, sd, per, free, act, hit);
                col = stateLine(col, st, sa, 1.0, d, sd, per, free, act, hit);
            }
        }

        // ---- the ring round the pane in front, flying from the last one ---------------------------
        float ra = age(W(7) >> 8);
        if (actI < nPanes && FOCUSED && (moving || ra < MOVE || (hit == actI && deep < 60.0 + CELL.y))) {
            int o = PANES + actI * 6;
            vec4 to = px(rectOf(W(o), W(o + 1))), r;
            float a = age(W(o + 4) >> 8), smear = 0.0;
            if (a < MOVE) to = mix(px(rectOf(W(o + 2), W(o + 3))), to, ease(a, MOVE));
            r = to;
            if (ra < MOVE) {    // edges that lead get there fast, edges that trail catch up: that stretch is the smear
                vec4 from = px(rectOf(W(5), W(6)));
                float f = ease(ra, MOVE * 0.7), l = trail(ra, MOVE);
                r = mix(from, to, vec4(to.x < from.x ? f : l, to.y < from.y ? f : l, to.z > from.z ? f : l, to.w > from.w ? f : l));
                smear = 1.0 - l;
            }
            vec4 L = lineOf(r);
            float d = edge(q, r, L, gapOf(to, W(o + 5)), noteOf(to, noteCells(actI, W(o + 4))), free);
            // while it flies over other panes, their titles stay clear too
            if (hit >= 0 && hit != actI && q.y < now.y + dropOf(now) + CELL.y) { vec2 g = gapOf(now, W(PANES + hit * 6 + 5)); free *= 1.0 - smoothstep(0.0, CELL.x * 0.8, min(q.x - g.x, g.y - q.x)); }
            vec3 rc = cycle(DRIFT + (q.x + q.y) / SPAN);                // by place, not by how far round it is: no seam, and the same on every size
            float up = 1.0 + 0.6 * prefix, thick = BORDER == 1 || BORDER == 2 ? 1.5 : 1.2;
            col = ink(col, rc, aa(d, thick * up) * free);
            col = shine(col, rc, (fall(d, 4.0) * 0.38 + fall(d, 13.0) * 0.13 * up) * free * LEVEL);
            if (inside(q, L)) col = shine(col, cycle(DRIFT + (q.x + q.y) / 2600.0), smear * 0.10);   // the travelling pane of light
        }
        if (lift > 0.0) {
            NAME = vec4(0.0);
            if (popOpen && FOCUSED) { NAME = vec4(ORG.x + hi12(W(14)) * CELL.x, pop.y, ORG.x + lo12(W(14)) * CELL.x, pop.y + CELL.y); NAMEAGE = 1e6; }
            col = popup(col, p, pop, popOpen, lift, popSince & 127, float(popBox & 0xf) * 2.0);
        }
    } else if (wide && p.y < bodyTop) col = tabBar(col, p, nTabs);
    else if (wide && p.y >= foot && p.y < foot + CELL.y + 3.0) {
        col = statusBar(col, p, foot);
        if (prefix > 0.0) col = shine(col, cycle(DRIFT + p.x / iResolution.x), exp(-abs(p.y - foot + 5.0) / 4.0) * 0.5 * prefix);   // a light under the prefix
    }
    fragColor = vec4(col, rawA.a);
}
