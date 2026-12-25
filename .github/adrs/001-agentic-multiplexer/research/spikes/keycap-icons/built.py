"""The five treatments as they are built into ph: its own daemon, its cells drawn as pixels, its shader run over them.
  <the venv of make shader-check>/bin/python built.py          pictures of one window in each, into built/"""
import numpy as np
from PIL import Image
import window as W
sc = W.sc; CW, CH = W.CW, W.CH
KINDS = ('off', 'liquid', 'flat', 'neon', 'rise', 'glyph')
OUT = W.HERE / 'built'

def scene(d):
    """Five tabs, the first in front. By project: shop is pinned and open, infra pinned with nothing open, api open,
    web closed with one that waits, docs open."""
    sc.ROWS = 26; c = W.Client(d); c.run(.4)
    for f in ('shop', 'infra', 'api', 'web', 'docs'): (d.dir / f / '.git').mkdir(parents=True, exist_ok=True)
    d.agent('newtab', 'a', 'shop'); d.do('kill', pane='p1'); d.agent('split', 'b', pane='a', data='h')
    for n, f in (('t2', 'api'), ('t3', 'web'), ('t4', 'web'), ('t5', 'docs')): d.agent('newtab', n, f)
    d.do('focus', pane='a'); d.do('look', text='', argv=[f'pin={d.dir / f}' for f in ('shop', 'infra')])
    d.look('sidebar=on width=34 colours=always'); c.run(.5)
    for p, s in (('a', 'the cart loses its discount'), ('b', 'work'), ('t2', 'finish'), ('t3', 'ask')): d.say(p, s)
    c.run(1); y = next(y for y in range(1, sc.ROWS) if W.text(c, y)[1:].startswith(' web'))
    c.type(b'\x1b[<0;10;%dM\x1b[<0;10;%dm' % (y + 1, y + 1)); c.run(7)                       # past the breaths of the one that waits
    return c

class Left(sc.Shader):
    """The other way for a heading: a folder of 19 pixels, all there is room for, before the name, and the open and
    closed mark stays."""
    def __init__(self):
        t = (W.ROOT / 'shader/phactory.glsl').read_text(); keep = sc.ROOT
        for a, b in (('float capSize() { return ', 'float SMALL = 0.0;\nfloat capSize() { return SMALL > 0.0 ? SMALL : '),
                     ('    else if (b > 0 && p.x >= end && p.x < end + CELL.x) col = src(vec2(text.z - CELL.x * 0.5, p.y));\n', ''),
                     ('return b > 0 ? icon(col, p, vec2(end + left, y), 16 + b, lit) : col;', 'SMALL = 19.0; return b > 0 ? icon(col, p, vec2(text.x - 6.0, y + 2.0), 16 + b, lit) : col;')):
            assert t.count(a) == 1, a; t = t.replace(a, b)
        sc.ROOT = W.ROOT / 'tmp/keycaps/left'; (sc.ROOT / 'shader').mkdir(parents=True, exist_ok=True); (sc.ROOT / 'shader/phactory.glsl').write_text(t)
        try: super().__init__()
        finally: sc.ROOT = keep

def main():
    d = W.Daemon()
    try:
        c = scene(d); sh = sc.Shader(); OUT.mkdir(exist_ok=True); tabs, both = [], {}
        def shot(sh, look): d.look(look); c.run(.5); pal = list(c.pal); pal[34] = 255; return np.asarray(sh.run(c.image(), pal))
        side = np.s_[:, :36 * CW]
        for i, k in enumerate(KINDS):
            a = shot(sh, f'icons={k} group=projects'); Image.fromarray(a).save(OUT / f'{i}-{k}.png')
            if k in ('liquid', 'neon', 'glyph'): both[k] = [a[side]]
            tabs.append(shot(sh, 'group=tabs')[side])
        left = Left()                                        # only now: the last one made is the one that draws
        for k in both: both[k].append(shot(left, f'icons={k} group=projects')[side])
        Image.fromarray(np.hstack(tabs)).save(OUT / 'by-tab.png')
        Image.fromarray(np.hstack(sum(both.values(), []))).save(OUT / 'folder-right-or-left.png')
    finally: d.close()
if __name__ == '__main__': main()
