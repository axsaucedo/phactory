#!/usr/bin/env python3
"""check.py contrast | smooth | cost     Off screen, no window.
contrast: letters against what is behind them (preview.py, contrast), plain and lit.
smooth: the most any place changes from one picture to the next (33 ms) while agents start, ask, get their answer, finish
        and stop, with the numbers a real daemon sends. The first iteration beside it.   cost: GPU time of one frame."""
from still import *
def say(name, plain, lit): print(f"{name:44s} {np.percentile(plain, 1):6.2f} / {np.median(plain):5.2f}   {np.percentile(lit, 1):6.2f} / {np.median(lit):5.2f}", flush=True)
def contrasts():
    print(f"{'worst 1% / median':44s} {'plain':>14s} {'lit':>15s}")
    for what, b in (("3 panes", Bench()), ("a pane full of letters", Bench(full=True))):
        plain = contrast(b.frame, b.cov)
        for name, k, lv in (("light along the lines", dict(treat=3, eyes=1), {}), ("the same, amber", dict(treat=3), dict(amber=1.0, x=0.3, y=0.4)), ("the same, green", dict(treat=3), dict(green=1.0)), ("the same, glow=high", dict(treat=3, lift=1.5), {}), ("no room for letters", dict(treat=3, guard=0), {}), ("breath", dict(treat=1), {}), ("embers", dict(treat=2), {}), ("characters", dict(treat=4), {}), ("dots", dict(treat=5), {})):
            say(f"{what}: {name}", plain, np.minimum.reduce([contrast(b.lit(k, tide=t, energy=1.0, **lv), b.cov) for t in (0.03, 0.2, 0.7)]))     # the worst of three moments
def smooth():
    b = Bench(); d = daemon(); pals = []
    try:
        c = sc.Client(d); c.run(0.4); scene(d); d.look("colours=always"); c.type(b"\x1b[I"); c.run(3)
        for secs, does in ((1, ()), (3, (("a", "work"),)), (3, (("b", "work"),)), (4, (("c", "ask"),)), (4, (("c", "y"),)), (4, (("t2", "work"), ("t2", "finish"))), (4, (("a", "finish"), ("b", "finish"), ("c", "finish")))):
            for s in does: d.say(*s)
            end = time.time() + secs
            while time.time() < end: c.run(0.033); pals.append((time.time(), str(does), list(c.pal)))
    finally: d.close()
    for name, k in (("iteration 1", dict(iter=1)), ("light along the lines", dict(treat=3, eyes=1)), ("breath", dict(treat=1)), ("embers", dict(treat=2)), ("characters", dict(treat=4)), ("dots", dict(treat=5))):
        s = quick(shader(k), b.top.c); last = None; most = {}; before = 0
        for t, what, pal in pals:
            for i, (_, x) in enumerate(s.keep): x.use(i + 1)
            now = np.asarray(s.run(b.frame, pal).reduce(4)).astype(float).max(2)
            if last is not None: most[what] = max(most.get(what, 0), float(np.abs(now - last).max()) * min(1.0, 0.033 / (t - before)))     # a busy machine leaves longer gaps
            last, before = now, t
        print(f"{name:24s}", "  ".join(f"{v:5.1f}" for v in most.values()), flush=True)
    print(f"{'after':24s}", " | ".join(most))
def cost():
    b = Bench(); ctx = b.top.c; pal = levels(b.pal, energy=1.0, amber=0.5); f = b.frame; t = ctx.texture(f.size, 3, f.tobytes(), alignment=1); fb = ctx.simple_framebuffer(f.size, 4)
    for name, s in [("copies the frame", Shader("void mainImage(out vec4 o, in vec2 p) { o = texture(iChannel0, p / iResolution.xy); }", ctx)), ("phactory.glsl", b.top)] + [(n, quick(shader(k), ctx)) for n, k in (("iteration 1", dict(iter=1)), ("light along the lines", dict(treat=3, eyes=1)), ("  no room for letters", dict(treat=3, guard=0)), ("characters", dict(treat=4)), ("dots", dict(treat=5)))]:
        for i, (_, x) in enumerate(getattr(s, "keep", [])): x.use(i + 1)
        t.use(0); fb.use(); best = []
        for k, v in dict(iResolution=(*f.size, 1.0), iPalette=[((v >> 16) / 255, (v >> 8 & 255) / 255, (v & 255) / 255) for v in pal]).items():
            if k in s.p: s.p[k].value = v
        for _ in range(8):
            t1 = time.perf_counter()
            for _ in range(20): s.v.render()
            ctx.finish(); best.append((time.perf_counter() - t1) / 20)
        print(f"{name:26s} {1000 * min(best):5.2f} ms a frame", flush=True)
if __name__ == "__main__": dict(contrast=contrasts, smooth=smooth, cost=cost)[sys.argv[1]]()
