"""The icons as they are built into ph: its own daemon, its cells drawn as pixels, its shader run over them.
  <the venv of make shader-check>/bin/python built.py          pictures of one window, and of what was not chosen, into built/"""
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
    c.run(1); y = next(y for y in range(1, sc.ROWS) if W.text(c, y)[1:].startswith(' web'))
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

# The tile at 30% of its brightness, and the colour in what is on it; and the tile of the gallery, in the theme's full colour.
TILE_DIM = ('    return mix(col, tileInk(c, v.y / S + 0.5, lit) * dim, ia(sdRound(v, vec4(-S, -S, S, S) * 0.5, S * 0.27), 0.0) * (1.0 - on));',
            '    return mix(mix(col, c * 0.30 * dim, ia(sdRound(v, vec4(-S, -S, S, S) * 0.5, S * 0.27), 0.0)), mix(c, vec3(1.0), 0.30) * dim, on);')
FOLDER_DIM = ('    return mix(col, c, ia(front * u, 0.0) * (1.0 - ia((hole * r - 0.95) * u, 0.0)));',
              '    if (ICONS == 1) return mix(mix(col, iconInk(p, lit) * 0.30 * dim, ia(front * u, 0.0)), mix(iconInk(p, lit), vec3(1.0), 0.30) * dim, max(ia((hole * r - 0.95) * u, 0.0), ia(abs(front + 0.6) * u, 0.6)));\n'
              '    return mix(col, c, ia(front * u, 0.0) * (1.0 - ia((hole * r - 0.95) * u, 0.0)));')
TILE_FULL = ('mix(0.62, 0.42, clamp(down, 0.0, 1.0)) * mix(0.35, 1.0, lit)', 'mix(0.30, 0.0, clamp(down, 0.0, 1.0)) * lit')
BESIDE = ('    return folder(col, p, vec2(left + 1.0, y), kind == 3, pin < 0 ? n : 0, lit);',
          '    if (pin < 0 && n > 0) col = icon(col, p, vec2(left + 1.0 + CELL.x * 1.75, y), n, lit);\n    return folder(col, p, vec2(left + 1.0, y), kind == 3, 0, lit);')
SHOWS = ('    if (kind == 1) return icon(', '    if (kind == 1 && n == 13) n = 12;\n    if (kind == 1) return icon(')
TAB_SHAPE = ('    if (g == 13 || g == 14) return', '    if (g == 14) return min(min(L(-1., .7, -.62, .7), L(-.62, .7, -.62, -.4)), min(min(L(-.62, -.4, -.35, -.7), L(-.35, -.7, .35, -.7)), min(L(.35, -.7, .62, -.4), min(L(.62, -.4, .62, .7), L(.62, .7, 1., .7)))));\n    if (g == 13) return')
NO_SWITCH = ('    int kind = (w >> 1) & 7, n = w >> 4, pin', '    if (((w >> 1) & 7) == 1 && ((w >> 4) == 13 || (w >> 4) == 14)) return col;\n    int kind = (w >> 1) & 7, n = w >> 4, pin')

def put(buf, y, x, s, fg):
    for i, ch in enumerate(s): buf[y][x + i] = buf[y][x + i]._replace(data=ch, fg=fg)
def apart(buf):
    """The names of the tabs two cells further right, for a number between them and the folder."""
    for y in range(7, 34):
        if buf[y][2].data.isdigit():
            for x in range(31, 5, -1): buf[y][x] = buf[y][x - 2]
            put(buf, y, 4, '  ', 'default')
def foot(buf): return next(y for y in range(1, sc.ROWS) if 'Settings' in ''.join(buf[y][x].data[:1] or ' ' for x in range(20))) - 1
def words(buf, g):
    y = foot(buf); put(buf, y, 1, ' ' * 20, 'default'); x = 2
    for w in ('tabs', '\u00b7', 'projects'): put(buf, y, x, w, 'e6e6e6' if w == g else '58585c'); x += len(w) + 1
def sign(buf, g): put(buf, foot(buf), 2, '/' if g == 'projects' else '^', 'a870ff')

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
        side = np.s_[:, :36 * CW]
        for i, k in enumerate(('off', 'frosted', 'glyph')):
            for g in ('projects', 'tabs'): Image.fromarray(shot(sh, f'icons={k} group={g}')).save(OUT / f'{i}-{k}-{g}.png')
        # What was not chosen. Each is ph's shader with a line or two changed, and its cells where the words are elsewhere.
        def two(name, rows, pad=8):                             # pictures in rows, a strip between them
            h = [np.hstack([np.pad(a, ((0, pad), (0, pad), (0, 0)), constant_values=60) for a in r]) for r in rows]
            Image.fromarray(np.vstack(h)).save(OUT / name)
        def crop(a, x0, y0, x1, y1): return a[y0 * CH:y1 * CH, x0 * CW:x1 * CW]
        dim = Other(TILE_DIM, FOLDER_DIM); full = Other(TILE_FULL); rows = []
        for turn in (22000, 60000):                              # the colours where the pink is on what is in front, and where it is on the row that failed
            rows.append([crop(shot(s, 'icons=frosted group=projects', turn), 0, 0, 36, 21) for s in (sh, dim, full)])
        two('frosted-colour.png', rows)
        beside = Other(BESIDE)
        two('tab-heading.png', [[crop(a, 0, 6, 36, 23) for a in (shot(sh, f'icons={k} group=tabs'), shot(beside, cells=apart))] for k in ('frosted', 'glyph')])
        shows, bare = Other(TAB_SHAPE, SHOWS), Other(NO_SWITCH); rows = []
        for k in ('frosted', 'glyph', 'off'):
            r = []
            for g in ('projects', 'tabs'):
                for s, cells in ((sh, None), (shows, (lambda b: sign(b, g)) if k == 'off' else None), (bare, lambda b: words(b, g))):
                    r.append(crop(shot(s, f'icons={k} group={g}', cells=cells), 0, 34, 24, 39))
            rows.append(r)
        two('switch.png', rows)
        d.look('width=22'); two('narrow.png', [[crop(shot(sh, f'icons={k} group={g}'), 0, 0, 23, 39) for k in ('off', 'frosted', 'glyph') for g in ('projects', 'tabs')]])
    finally: d.close()
if __name__ == '__main__': main()
