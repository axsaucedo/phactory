"""Every icon but the switch, of ph's own shader on a blank ground, and how far its glyph is from the middle of its cap.
  <the venv of make shader-check>/bin/python sheet.py          writes built/sheet.png and built/centring.md"""
import sys
import numpy as np
from PIL import Image
import window as W
sc = W.sc
KINDS = ('liquid', 'flat', 'neon', 'rise', 'glyph')
NAMES = [*'123456789', 'new', 'automations', 'projects', None, None, 'settings', 'keys', 'folder, closed', 'folder, open', 'tab, closed', 'tab, open', 'pin']
CELLS = {23: (16, 33), 15: (11, 22)}

def main_of(kind, cell, lit):
    """A mainImage that draws glyph after glyph, 48 pixels (at 23) from one to the next."""
    return f'''void mainImage(out vec4 o, in vec2 p) {{
    CELL = vec2({cell[0]}.0, {cell[1]}.0); GLOW = 1.0; REACH = 1.0; LEVEL = 1.0; DRIFT = 0.0; SPAN = TURN * CELL.x; PAPER = vec3(0.0); ICONS = {kind};
    C1 = vec3(168., 112., 255.) / 255.; C2 = vec3(0., 176., 255.) / 255.; C3 = vec3(255., 94., 135.) / 255.;
    float step_ = CELL.x * 2.0 + 6.0; int g = int(p.x / step_) + 1;
    if (g == 13 || g == 14) o = vec4(0.0, 0.0, 0.0, 1.0); else o = vec4(icon(vec3(0.0), p, vec2(float(g - 1) * step_ + 6.0, 6.0), g, {lit}.0), 1.0); }}'''
class Sheet(sc.Shader):
    def __init__(self, main, glyph=True):
        real = W.ROOT / 'shader/phactory.glsl'; t = real.read_text(); keep = sc.ROOT; t = t[:t.index('void mainImage')] + main
        if not glyph: t = t.replace('ia(d, 0.0));\n}', '0.0);\n}'); assert '0.0);\n}' in t
        sc.ROOT = W.ROOT / 'tmp/keycaps/sheet'; (sc.ROOT / 'shader').mkdir(parents=True, exist_ok=True); (sc.ROOT / 'shader/phactory.glsl').write_text(t)
        try: super().__init__()
        finally: sc.ROOT = keep
        self.parts = self.parts[:1]
def draw(kind, S, lit, glyph=True):
    w, h = CELLS[S]; size = ((w * 2 + 6) * len(NAMES) + 6, S + 12)
    im = Sheet(main_of(kind, (w, h), lit), glyph).run(Image.new('RGB', size), [0] * 256)
    return np.asarray(im).astype(float)
def box(a):
    """The left, top, right and bottom edge of what is covered: a row half covered moves its edge by half a pixel."""
    out = []
    for v in (a.max(axis=0), a.max(axis=1)):
        i = np.nonzero(v > .08)[0]; out.append((i[0] + 1 - v[i[0]], i[-1] + v[i[-1]]))
    return out[0][0], out[1][0], out[0][1], out[1][1]
def off(kind, S):
    """For each glyph how far the middle of its box is right of and under the middle of the cap."""
    a, b = draw(kind, S, 1), draw(kind, S, 1, False); w = CELLS[S][0] * 2 + 6; out = {}
    for i, n in enumerate(NAMES):
        if not n: continue
        cut = np.s_[6:6 + S, i * w + 6:i * w + 6 + S]; d = np.abs(a[cut] - b[cut]).max(axis=2)
        x0, y0, x1, y1 = box(d / max(d.max(), 1)); out[n] = ((x0 + x1) / 2 - S / 2, (y0 + y1) / 2 - S / 2, x1 - x0, y1 - y0)
    return out
if __name__ == '__main__':
    OUT = W.HERE / 'built'; OUT.mkdir(exist_ok=True)
    rows = [draw(k, S, lit) for S in (23, 15) for k in range(1, 6) for lit in (1, 0)]
    wide = max(r.shape[1] for r in rows); im = np.vstack([np.pad(r, ((0, 0), (0, wide - r.shape[1]), (0, 0))) for r in rows]).astype('uint8')
    im = Image.fromarray(im); im.resize((im.width * 2, im.height * 2), 0).save(OUT / 'sheet.png')
    md = ['How far the middle of each glyph is from the middle of its cap, in pixels, right and down, as the shader draws it (`sheet.py`). A glyph covers part of a pixel at its edges, which counts as that part.', '', '| Glyph | ' + ' | '.join(f'{k} {S}' for S in (23, 15) for k in KINDS) + ' |', '|---|' + '---|' * 10]
    all_ = [off(k, S) for S in (23, 15) for k in range(1, 6)]
    for n in filter(None, NAMES): md.append(f'| {n} | ' + ' | '.join('{:+.1f}, {:+.1f}'.format(*[v + 0.0 for v in np.round(o[n][:2], 1)]) for o in all_) + ' |')
    worst = max((abs(v), n, i) for i, o in enumerate(all_) for n in o for v in o[n][:2]); md += ['', f'The furthest is {worst[0]:.2f} pixels ({worst[1]}).']
    (OUT / 'centring.md').write_text('\n'.join(md) + '\n'); print('\n'.join(md))
