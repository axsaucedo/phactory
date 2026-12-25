"""The five treatments as they are built into ph: its own daemon, its cells drawn as pixels, its shader run over them.
  <the venv of make shader-check>/bin/python built.py          pictures and centring.md, in built/
  ... built.py quick                                            one crop, into tmp/keycaps"""
import os, sys
import numpy as np
from PIL import Image, ImageDraw
import window as W
sc = W.sc; CW, CH = W.CW, W.CH
KINDS = ('liquid', 'flat', 'neon', 'rise', 'glyph')
OUT = W.HERE / 'built'; TMP = W.ROOT / 'tmp/keycaps'

def scene(d, rows=26):
    """Five tabs, the first in front. By project: shop is pinned and open, infra pinned with nothing open, api open,
    web closed with one that waits, and something temporary."""
    sc.ROWS = rows
    c = W.Client(d); c.run(.4)
    for f in ('shop', 'infra', 'api', 'web'): (d.dir / f / '.git').mkdir(parents=True, exist_ok=True)
    d.agent('newtab', 'a', 'shop'); d.do('kill', pane='p1'); d.agent('split', 'b', pane='a', data='h')
    for n, f in (('t2', 'api'), ('t3', 'web'), ('t4', 'web'), ('t5', 'docs')): d.agent('newtab', n, f)
    d.do('focus', pane='a')
    d.do('look', text='', argv=[f'pin={d.dir / f}' for f in ('shop', 'infra')])
    d.look('sidebar=on width=34 colours=always'); c.run(.5)
    for p, s in (('a', 'the cart loses its discount'), ('b', 'work'), ('t2', 'finish'), ('t3', 'ask')): d.say(p, s)
    c.run(1)
    y = row(c, 'web'); c.type(b'\x1b[<0;10;%dM\x1b[<0;10;%dm' % (y + 1, y + 1)); c.run(7)
    return c
def row(c, what): return next(y for y in range(1, sc.ROWS) if W.text(c, y)[1:].startswith(' ' + what))

def main():
    d = W.Daemon(); quick = 'quick' in sys.argv
    try:
        c = scene(d); sh = sc.Shader(); TMP.mkdir(parents=True, exist_ok=True); OUT.mkdir(exist_ok=True); ims = []
        for k in ('off',) + KINDS:
            d.look(f'icons={k} group=projects'); c.run(.5); pal = list(c.pal); pal[34] = 0 << 8 | 255; a = sh.run(c.image(), pal); a.save((TMP if quick else OUT) / f'{k}.png')
            d.look('group=tabs'); c.run(.5); pal = list(c.pal); pal[34] = 0 << 8 | 255; b = sh.run(c.image(), pal)
            ims.append(np.hstack([np.asarray(a)[:, :36 * CW], np.asarray(b)[:, :36 * CW]]))
        n = 3 if quick else 1
        for i, im in enumerate(ims): Image.fromarray(im).save(TMP / f'q{i}.png')
        Image.fromarray(np.hstack([np.asarray(i)[:, :36 * CW] for i in ims])).save(TMP / 'all.png')
    finally: d.close()
if __name__ == '__main__': main()
