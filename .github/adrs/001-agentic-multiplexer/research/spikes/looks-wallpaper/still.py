#!/usr/bin/env python3
One scene for all of them (3 panes with text), so treatments can be put side by side."""
import sys, pathlib
from preview import *
import re
KN = {*bright.KNOBS, "round", "iter"}
def quick(text, ctx):
    """The OpenGL driver takes minutes over long lists of constants (Ghostty's Metal does not), so off screen they are textures."""
    data = []
    def swap(m):
        v = np.array([int(x[:-1]) for x in m[2].split(",")], "u4"); n = len(data); t = ctx.texture((1024, -(-len(v) // 1024)), 1, np.append(v, np.zeros(-len(v) % 1024, "u4")).tobytes(), dtype="u4"); t.filter = (moderngl.NEAREST,) * 2; data.append((m[1], t))
        return f"uniform usampler2D {m[1]}_T;\n#define {m[1]}_(i) texelFetch({m[1]}_T, ivec2((i) % 1024, (i) / 1024), 0).r"
    s = Shader("uniform float iTime;\n" + re.sub(r"#define \w+_\(i\) .*\nconst uint (\w+)\[\d+\] = uint\[\d+\]\((.*?)\);", swap, text), ctx); s.keep = data
    if "iTime" in s.p: s.p["iTime"].value = 99.0
    for i, (name, t) in enumerate(data):
        t.use(i + 1)
        if name + "_T" in s.p: s.p[name + "_T"].value = i + 1
    return s
    return p
class Bench:
        sc.COLS, sc.ROWS = 169, 51; self.pic = Image.open(PICTURE).convert("RGB"); d = daemon()
        try:
            c = sc.Client(d); c.run(0.4); scene(d, panes); c.type(b"\x1b[I"); c.run(1.5)
            if full:
                wide = " ".join(w for w in TALK.split() if "\x1b" not in w)[:160].replace("'", ""); d.do("newtab", name="full", argv=["/bin/sh", "-c", f"for i in $(seq 47); do echo '{wide}'; done; exec cat"], cwd=str(d.dir)); c.run(1.0)
            self.pal = c.pal; self.frame, self.cov = frame(c, self.pic, 0.14)
        finally: d.close()
        self.top = Shader(CHROME.read_text()); self.made = {}
    def lit(self, knobs, **lv):
        k = tuple(sorted(knobs.items()))
        if k not in self.made: self.made[k] = quick(shader(knobs), self.top.c)
        for i, (_, t) in enumerate(self.made[k].keep): t.use(i + 1)
        return self.made[k].run(self.frame, levels(self.pal, **lv))
    def draw(self, knobs, **lv): return self.top.run(self.lit(knobs, **lv), levels(self.pal, **lv))
if __name__ == "__main__":
    out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True); a = [x.split("=") for x in sys.argv[2:]]; knobs = {k: v for k, v in a if k in KN}; b = Bench()
    for k, v in a:
        if k in KN: continue
        t, *n = v.split(":"); b.draw({**knobs, "treat": t}, **dict(zip(("tide", "energy", "amber", "x", "y", "green"), map(float, n)))).save(out / f"{k}.png")
