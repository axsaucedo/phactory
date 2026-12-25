"""The icons as they are built into ph: its own daemon, its cells drawn as pixels, its shader run over them.
  <the venv of make shader-check>/bin/python built.py          pictures of one window, into built/
What was tried on the way and not chosen (frosted-colour, tab-heading, switch, narrow) was drawn by this file as it was in d8d067f."""
import numpy as np
from PIL import Image
import window as W
sc = W.sc; CW, CH = W.CW, W.CH
OUT = W.HERE / 'built'; TURN = 0

def scene(d):
    """Twelve tabs, the first in front. By project: shop is pinned and open, infra pinned with nothing open, api open,
    web closed with one that waits, docs with one that failed."""
    sc.ROWS = 40; c = W.Client(d); c.run(.4)
    for f in ('shop', 'infra', 'api', 'web', 'docs'): (d.dir / f / '.git').mkdir(parents=True, exist_ok=True)
    d.agent('newtab', 'a', 'shop'); d.do('kill', pane='p1'); d.agent('split', 'b', pane='a', data='h')
    for n, f in (('t2', 'api'), ('t3', 'web'), ('t4', 'web'), ('t5', 'docs')): d.agent('newtab', n, f)
    d.do('focus', pane='a'); d.do('look', text='', argv=[f'pin={d.dir / f}' for f in ('shop', 'infra')])
    d.look('sidebar=on width=34 colours=always'); c.run(.5)
    for p, s in (('a', 'the cart loses its discount'), ('b', 'work'), ('t2', 'finish'), ('t3', 'ask'), ('t5', 'fail')): d.say(p, s)
    c.run(1); y = next(y for y in range(1, sc.ROWS) if W.text(c, y)[1:].lstrip(' \u25b8\u25be').startswith('web'))
    c.type(b'\x1b[<0;10;%dM\x1b[<0;10;%dm' % (y + 1, y + 1)); c.run(7)                       # past the breaths of the one that waits
    return c

class Other(sc.Shader):
    """ph's shader with something in it another way."""
    def __init__(self, *changes):
        t = (W.ROOT / 'shader/phactory.glsl').read_text(); keep = sc.ROOT
        for a, b in changes: assert t.count(a) == 1, a; t = t.replace(a, b)
        sc.ROOT = W.ROOT / 'tmp/keycaps/other'; (sc.ROOT / 'shader').mkdir(parents=True, exist_ok=True); (sc.ROOT / 'shader/phactory.glsl').write_text(t)
        try: super().__init__()
        finally: sc.ROOT = keep
    def run(self, *a, **k): self.c.__enter__(); return super().run(*a, **k)

def main():
    d = W.Daemon()
    try:
        c = scene(d); OUT.mkdir(exist_ok=True); sh = Other()
        def shot(sh, look=None, turn=0, cells=None):
            if look: d.look(look); c.run(.6)
            pal = list(c.pal); pal[34] = turn << 8 | 255; buf = c.screen.buffer; was = {y: dict(buf[y]) for y in range(sc.ROWS)}
            if cells: cells(buf)
            a = np.asarray(sh.run(c.image(), pal))
            for y, r in was.items(): buf[y].update(r)
            return a
        for g in ('projects', 'tabs'):
            for i, k in enumerate(('off', 'on')): Image.fromarray(shot(sh, f'icons={k} group={g}')).save(OUT / f'{i}-{k}-{g}.png')
    finally: d.close()
if __name__ == '__main__': main()
