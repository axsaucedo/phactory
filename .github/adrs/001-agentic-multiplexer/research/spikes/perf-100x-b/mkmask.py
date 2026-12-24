#!/usr/bin/env python3
"""Writes shaders/mask.glsl from shader/phactory.glsl: the same shader with a gate at its top.

The gate asks one thing of a pixel: does the daemon say that its column and its row of cells hold nothing but
plain text? Then it is handed on at once. The daemon says so in 14 numbers: a bit for each of 192 columns and
72 rows, and 72 more for the second file, set when nothing of ours is in it and nothing moves (`quiet` below is what the daemon would do; here
the timing writes it into the entries of panes 13 to 19, which the test scenes leave free). It needs no check
of the numbers, because all the gate can do is show the picture as it is; all bits 0 is today's shader.
Kept as a script so that the scratch shader follows the real one.
"""
import pathlib
HERE = pathlib.Path(__file__).resolve().parent
t = (HERE.parents[5] / "shader/phactory.glsl").read_text()
GATE = """    {   // ---- the gate: plain text while all is calm leaves here, at the cost of an empty shader ----
        int h_ = W(2);
        vec2 cell_ = vec2(float((h_ >> 16) & 0xff), float((h_ >> 8) & 0xff));
        vec2 spare_ = max(iResolution.xy - vec2(hi12(W(22)), lo12(W(22))) * cell_, vec2(0.0));
        vec2 org_ = vec2(floor(spare_.x * 0.5), floor(min(spare_.y * 0.5, cell_.x * 0.5)));
        if (abs(iCurrentCursor.z - cell_.x) < 1.5 && abs(iCurrentCursor.w - cell_.y) < 1.5) {
            vec2 c = vec2(iCurrentCursor.x, iCurrentCursor.y - iCurrentCursor.w);
            vec2 o = c - vec2(hi12(W(19)), lo12(W(19))) * cell_;
            org_ = o.x >= -0.5 && o.y >= -0.5 && o.x <= spare_.x + 0.5 && o.y <= spare_.y + 0.5 ? o : c - floor((c - org_) / cell_ + 0.5) * cell_;
        }
        ivec2 qc = ivec2(floor((fragCoord - org_) / max(cell_, vec2(1.0))));
#if PART == 2
        if (qc.y >= 0 && qc.y < 72 && ((W(MASKY2 + qc.y / 24) >> (qc.y % 24)) & 1) != 0) return;
#else
        if (qc.x >= 0 && qc.x < 192 && qc.y >= 0 && qc.y < 72 && ((W(MASKX + qc.x / 24) >> (qc.x % 24)) & (W(MASKY + qc.y / 24) >> (qc.y % 24)) & 1) != 0) return;
#endif
    }
"""
MASKX, MASKY = 160, 168

def quiet(pal):
    """The 14 numbers for a palette, as the daemon would make them (`quiet` in src/fx.rs of this branch is the same):
    192 columns and 72 rows for the first file, 72 rows for the second, which draws the bars and the cursor's light."""
    w = lambda i: pal[16 + i]
    hdr, n, rows = w(2), w(4) >> 16 & 0xff, w(3) & 0xfff
    x, y, y2 = [True] * 192, [True] * 72, [True] * 72
    for r in (0, 1, rows - 1, rows): y[min(r, 71)] = y2[min(r, 71)] = False   # the tab bar and what hangs from it, the status line and the 3 pixels under it
    bits = lambda b: [sum(1 << k for k in range(24) if b[j * 24 + k]) for j in range(len(b) // 24)]
    out = [0] * 14
    calm = not (hdr & 8 or w(236 + 2) >> 7 or w(232 + 3) & 3 or w(17) >> 8 or w(7) >> 8)
    if calm and n <= 12:
        pad = 2 if w(15) >> 4 & 0xf else 1
        for i in range(n):
            o = 88 + i * 6
            bx, by, bw, bh = w(o) >> 12, w(o) & 0xfff, w(o + 1) >> 14 & 0x3ff, w(o + 1) >> 4 & 0x3ff
            for k in range(pad):
                for c in (bx + k, bx + bw - 1 - k): x[max(0, min(c, 191))] = False
                for r in (by + k, by + bh - 1 - k): y[max(0, min(r, 71))] = False
            if (w(o + 4) >> 4 & 0xf) == 3 and w(o + 5) >> 8:              # a pane just blocked ripples
                for r in range(by, by + bh): y[min(r, 71)] = False
        for r in range(72):                                               # neon, and the row above and below, where its light reaches
            if w(202 + r // 24) >> (r % 24) & 1:
                for k in (r - 1, r, r + 1): y[max(0, min(k, 71))] = False
        if w(88 + 1) & 2:                                                 # the sidebar's lit row
            lit = w(23); top, h = (lit >> 12) / 16, (lit >> 5 & 127) / 16
            for r in range(int(top - 0.2), int(top + h + 0.2) + 1): y[max(0, min(r, 71))] = False
        out[:11] = bits(x) + bits(y)
    if not hdr & 48: out[11:] = bits(y2)                                  # the cursor's light: the real thing would clear only its rows
    return out

k = "    if (W(0) != (0x504800 | VERSION)) return;\n"
assert k in t
(HERE / "shaders").mkdir(exist_ok=True)
if __name__ == "__main__": (HERE / "shaders/mask.glsl").write_text(t.replace(k, GATE + k, 1).replace("#define POPUP 236", "#define POPUP 236\n#define MASKX 160\n#define MASKY 168\n#define MASKY2 171", 1))
