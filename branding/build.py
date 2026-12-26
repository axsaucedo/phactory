#!/usr/bin/env python3
"""Writes every picture of branding/. Run: python3 branding/build.py
The first round, candidates A to D: python3 branding/build.py candidates

Every path here is drawn by hand. The script only stamps each drawing into its
colours and sizes. Needs rsvg-convert and magick, and iconutil for the .icns.
"""
import math
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).parent.resolve()
TMP = HERE.parent / "tmp"
PURPLE, PINK, BLUE = "#a870ff", "#ff5e87", "#00b0ff"  # src/look.rs, the theme `purple`
INK, NIGHT, PAPER, SNOW = "#22182f", "#0e0a16", "#ffffff", "#f4efff"
STATES = {"idle": "#8a8a8a", "working": "#4fa3ff", "waiting": "#ffd648", "done": "#6cff9e", "failed": "#ff5c5c"}  # draw::state_hue
SIZES = (16, 32, 64, 128, 256, 512, 1024)


def run(*cmd):
    subprocess.run([str(c) for c in cmd], check=True)


def svg(name, inside, w=512, h=512, box=None):
    f = HERE / f"{name}.svg"
    f.parent.mkdir(parents=True, exist_ok=True)
    f.write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box or f"0 0 {w} {h}"}">{inside}</svg>\n')


def png(name, wide, to=None, ground=None):
    out = HERE / f"{to or name}.png"
    out.parent.mkdir(parents=True, exist_ok=True)
    run("rsvg-convert", "-w", wide, HERE / f"{name}.svg", "-o", out, *(["-b", ground] if ground else []))
    return out


def shot(name, wide, ground=None, grow=1):
    """A picture for a sheet only, in tmp. With `grow` the same pixels, larger."""
    out = TMP / f"{name.replace('/', '-')}-{wide}-{'l' if ground == PAPER else 'd'}.png"
    run("rsvg-convert", "-w", wide, HERE / f"{name}.svg", "-o", out, *(["-b", ground] if ground else []))
    if grow > 1:
        run("magick", out, "-filter", "point", "-resize", f"{grow * 100}%", out)
    return out


def sheet(name, files, across, ground, gap=24):
    (HERE / "sheets").mkdir(exist_ok=True)
    run("magick", "montage", *files, "-tile", f"{across}x", "-geometry", f"+{gap}+{gap}", "-background", ground, HERE / "sheets" / f"{name}.png")


# ph's headings run purple, blue, pink (`rainbow` in view/src/md.rs). On a surface
# the way from blue to pink is grey, so here purple stands between the two.
def rainbow(name="rainbow", x1=110, y1=90, x2=420, y2=400, drift=0):
    s = "".join(f'<stop offset="{at}" stop-color="{c}"/>' for at, c in ((0, BLUE), (0.5, PURPLE), (1, PINK)))
    return (f'<defs><linearGradient id="{name}" gradientUnits="userSpaceOnUse" spreadMethod="reflect" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" '
            f'gradientTransform="translate({drift:.1f} 0)">{s}</linearGradient></defs>')


RAINBOW = "url(#rainbow)"


def tile(colour):
    return f'<rect width="512" height="512" rx="104" fill="{colour}"/>'


# The ghost, drawn upright on 512 x 512 and then tilted: it glides to the right.
TURN = 12
BODY = "M272 60C352 60 404 120 404 202C404 268 394 324 386 370C381 398 368 414 348 414C322 414 324 382 298 382C272 382 270 418 242 418C214 418 212 386 184 386C158 386 140 414 108 408C86 403 84 386 100 372C130 344 140 280 140 202C140 120 192 60 272 60Z"
CROP = "53 59 376 376"  # the drawing without its margin


def oval(cx, cy, rx, ry):
    return f"M{cx} {cy - ry}A{rx} {ry} 0 1 1 {cx} {cy + ry}A{rx} {ry} 0 1 1 {cx} {cy - ry}Z"


def eyes(k=1):
    """The two eyes and the light in them, `k` times as wide for small sizes."""
    dark = "".join(oval(x, 204, round(27 * k), round(44 * k)) for x in (270, 350))
    light = "".join(oval(x + 8, 184, round(10 * k * k), round(13 * k * k)) for x in (270, 350))
    return dark, light


def ghost(paint, k=1, body=BODY, turn=TURN, on="", mono=False):
    """`mono`: the eyes are holes, so that one colour is enough on any ground."""
    dark, light = eyes(k)
    if mono:
        s = f'<path fill="{paint}" fill-rule="evenodd" d="{body}{dark}{light}"/>'
    else:
        s = f'<path fill="{paint}" d="{body}"/><path fill="{INK}" d="{dark}"/><path fill="#fff" d="{light}"/>'
    return f'<g transform="rotate({turn} 256 256)">{s}{on}</g>'


# At 16 pixels it is a drawing of its own: one long corner behind, one foot in
# front, and square eyes on whole pixels, the front one lower: that is the lean.
TINY = "M10.4 .6C13.7 .6 15.7 3 15.5 6.2C15.3 9.4 14.1 12 13.1 14.3C12.5 15.7 10.8 15.6 10.2 14.3C9.7 13.1 8.7 12.7 7.8 13.3C6 14.6 2.4 14.5 .9 12.7C0 11.5 .6 10.4 1.8 10.1C4.2 9.4 4.9 7.6 5.3 5.6C5.9 2.6 7.6 .6 10.4 .6Z"


def tiny(paint, mono=False):
    dark = "".join(f"M{x} {y}h2v4h-2Z" for x, y in ((8, 4), (12, 5)))
    light = "".join(f"M{x} {y}h1v1h-1Z" for x, y in ((9, 4), (13, 5)))
    if mono:
        return f'<path fill="{paint}" fill-rule="evenodd" d="{TINY}{dark}{light}"/>'
    return f'<path fill="{paint}" d="{TINY}"/><path fill="{INK}" d="{dark}"/><path fill="#fff" d="{light}"/>'


# φ in lines: the bowl and the stem, round its middle.
def phi(paint, line, place="", rx=62, ry=50, up=98, down=98):
    return f'<g transform="{place}" fill="none" stroke="{paint}" stroke-width="{line}" stroke-linecap="round"><path d="{oval(0, 0, rx, ry)}"/><path d="M0 {-up}V{down}"/></g>'


def phantom():
    d = "phantom/phantom"
    svg(d, rainbow() + ghost(RAINBOW))
    svg(d + "-dark", rainbow() + tile(NIGHT) + ghost(RAINBOW))
    svg(d + "-light", rainbow() + tile(PAPER) + ghost(RAINBOW))
    svg(d + "-mono", ghost("currentColor", mono=True))
    svg(d + "-small", rainbow() + ghost(RAINBOW, 1.2), box=CROP)
    svg(d + "-small-mono", ghost("currentColor", 1.2, mono=True), box=CROP)
    svg(d + "-16", rainbow("tiny", 3, 2, 14, 14) + tiny("url(#tiny)"), 16, 16)
    svg(d + "-16-mono", tiny("currentColor", True), 16, 16)
    for state, paint in STATES.items():
        svg(f"{d}-16-{state}", tiny(paint), 16, 16)
    for n in SIZES:
        png(d + ("-16" if n == 16 else "-small" if n < 128 else ""), n, f"{d}-{n}")
    for ground, tail in ((PAPER, "light"), (NIGHT, "dark")):
        names = [f"{d}-16", *(f"{d}-16-{s}" for s in STATES)]
        sheet(f"small-{tail}", [shot(n, 16, ground, g) for g in (1, 2, 9) for n in names], 6, ground, 8)
        sheet(f"sizes-{tail}", [shot(d + "-16", 16, ground, 12), shot(d + "-small", 32, ground, 6), shot(d + "-small", 64, ground, 3), shot(d, 192, ground)], 4, ground)


# The φ on the ghost, tried in four places. The logo has none of them.
def places():
    d = "phi/on-ghost-"
    hand = f'<path d="M356 302C416 314 452 308 474 288" fill="none" stroke="{RAINBOW}" stroke-width="42" stroke-linecap="round"/>'
    ways = {
        "1-belly": ghost(RAINBOW, on=phi("#fff", 24, "translate(246 322) scale(.42)").replace("<g ", '<g opacity=".6" ', 1)),
        "2-eyes": f'<g transform="rotate({TURN} 256 256)"><path fill="{RAINBOW}" d="{BODY}"/>' + "".join(phi("#fff", 26, f"translate({x} 204) scale(.5)", 46, 60, 104, 104) for x in (268, 352)) + "</g>",
        "3-stem": f'<g transform="rotate({TURN} 256 256)"><path d="M272 24V476" stroke="{RAINBOW}" stroke-width="34" stroke-linecap="round"/></g>' + ghost(RAINBOW),
        "4-hand": f'<g transform="translate(-52 0)">{ghost(RAINBOW, on=hand)}</g>' + phi("url(#letter)", 34, "translate(446 222) rotate(12) scale(.66)"),
    }
    for way, s in ways.items():
        svg(d + way, rainbow() + rainbow("letter", -60, -80, 60, 80) + s)
    for ground, tail in ((PAPER, "light"), (NIGHT, "dark")):
        sheet(f"phi-on-ghost-{tail}", [shot(d + w, n, ground) for n in (300, 48) for w in ways], 4, ground, 12)


# The letters are lines with round ends, so that no font is needed. Each has its
# path, from the baseline up, and its width.
LETTERS = {
    "p": ("M0 -100V48M0 -50A50 50 0 1 1 100 -50A50 50 0 1 1 0 -50", 100),
    "h": ("M0 -148V0M0 -54A43 46 0 0 1 86 -54V0", 86),
    "a": ("M100 -100V0M0 -50A50 50 0 1 1 100 -50A50 50 0 1 1 0 -50", 100),
    "c": ("M85 -85A50 50 0 1 0 85 -15", 85),
    "d": ("M100 -148V0M0 -50A50 50 0 1 1 100 -50A50 50 0 1 1 0 -50", 100),
    "e": ("M2 -50H98A49 50 0 1 0 84 -14", 98),
    "i": ("M0 -100V0M0 -142V-141", 0),
    "t": ("M22 -136V-36A36 36 0 0 0 58 0H62M0 -100H62", 62),
    "o": ("M0 -50A50 50 0 1 1 100 -50A50 50 0 1 1 0 -50", 100),
    "r": ("M0 -100V0M0 -54A46 46 0 0 1 46 -100H52", 52),
    "s": ("M66 -84C58 -96 46 -100 34 -100C14 -100 2 -90 2 -76C2 -44 70 -60 70 -27C70 -10 54 0 35 0C18 0 6 -6 0 -18", 70),
    "u": ("M0 -100V-46A43 46 0 0 0 86 -46M86 -100V0", 86),
    "y": ("M0 -100V-46A43 46 0 0 0 86 -46M86 -100V4A44 44 0 0 1 42 48H16", 86),
    "n": ("M0 -100V0M0 -54A43 46 0 0 1 86 -54V0", 86),
    "m": ("M0 -100V0M0 -62A37 38 0 0 1 74 -62V0M74 -62A37 38 0 0 1 148 -62V0", 148),
    "P": ("M0 0V-142H44A40 40 0 0 1 44 -62H0", 84),
    "F": ("M0 0V-142H78M0 -74H64", 78),
    "R": ("M0 0V-142H44A40 40 0 0 1 44 -62H0M42 -62L84 0", 84),
    "φ": ("M0 -50A62 50 0 1 1 124 -50A62 50 0 1 1 0 -50M62 -148V48", 134),
    "-": ("M0 -52H46", 46),
    " ": ("", 24),
}


def wide(text, size, gap=48):
    return sum(LETTERS[c][1] + gap for c in text) * size - gap * size


def words(text, x, y, size, line, paint, gap=48):
    s = ""
    for c in text:
        d, w = LETTERS[c]
        s += f'<path transform="translate({x:.1f} {y}) scale({size})" d="{d}" stroke="{"url(#letter)" if c == "φ" else paint}"/>' if d else ""
        x += (w + gap) * size
    return f'<g fill="none" stroke-width="{line}" stroke-linecap="round" stroke-linejoin="round">{s}</g>'


LETTER = rainbow("letter", 4, -130, 120, 30)
SOFT = {NIGHT: "#a79bbd", PAPER: "#6b5f7d"}


def at(x, y, side, inside, crop=CROP):
    """A drawing without its margin, `side` large, its corner at x, y."""
    a, b, w, _ = map(int, crop.split())
    return f'<g transform="translate({x} {y}) scale({side / w:.4f}) translate({-a} {-b})">{inside}</g>'


def glyph(kind, x, y, size, line):
    """The φ of variants 2 and 3, drawn as a letter on the baseline."""
    if kind == "stands":  # the ghost is the bowl, the stem runs through behind it
        g = f'<g transform="rotate({TURN} 256 256)"><path d="M272 -40V540" stroke="{RAINBOW}" stroke-width="44" stroke-linecap="round"/></g>' + ghost(RAINBOW, 1.15)
        return at(x - 34 * size, y - 138 * size, 176 * size, g), 132
    # the φ itself has the two eyes of the ghost where a φ has its two holes
    s = f'<path d="M66 -148V-60M66 -40V22C66 44 52 52 30 48" fill="none" stroke="url(#letter)" stroke-width="{line}" stroke-linecap="round"/>'
    s += f'<path fill="url(#letter)" d="{oval(66, -50, 80, 66)}"/><path fill="{INK}" d="{oval(42, -50, 15, 27)}{oval(94, -50, 15, 27)}"/><path fill="#fff" d="{oval(47, -62, 6, 8)}{oval(99, -62, 6, 8)}"/>'
    return f'<g transform="translate({x} {y}) scale({size})">{s}</g>', 140


def wordmark(kind, rest, under, ground, clear=False):
    ink, size, y = (SNOW if ground == NIGHT else INK), 0.86, 196 if under else 208
    x, s = 40, ""
    if kind == "beside":
        s += at(30, 30, 300, ghost(RAINBOW))
        x = 392
        s += words("φ" + rest, x, y, size, 26, ink)
        end = x + wide("φ" + rest, size)
    else:
        x = 64
        g, w = glyph(kind, x, y, size, 30)
        s += g + words(rest, x + (w + 48) * size, y, size, 26, ink)
        end = x + (w + 48) * size + wide(rest, size)
    if under:
        s += words(under, x + 2 + (150 if kind == "stands" else 0) * size, 312, 0.3, 24, SOFT[ground], 52)
    w = round(end + 52)
    return rainbow() + LETTER + ("" if clear else f'<rect width="{w}" height="360" fill="{ground}"/>') + s, w


WAYS = ("beside", "stands", "is")


def wordmarks():
    for name, rest, under in (("phactory", "actory", "Phantom Factory"), ("phantom", "antom", "")):
        for i, way in enumerate(WAYS, 1):
            for ground, tail in ((NIGHT, "dark"), (PAPER, "light")):
                s, w = wordmark(way, rest, under, ground, clear=way == "beside")
                svg(f"wordmark/{name}-{tail}" if way == "beside" else f"phi/word-{i}-{name}-{tail}", s, w, 360)
    for ground, tail in ((NIGHT, "dark"), (PAPER, "light")):
        files = []
        for i, way in enumerate(WAYS, 1):
            for name in ("phactory", "phantom"):
                n = f"wordmark/{name}-{tail}" if way == "beside" else f"phi/word-{i}-{name}-{tail}"
                w = int(re.search(r'viewBox="0 0 (\d+)', (HERE / f"{n}.svg").read_text())[1])
                files.append(shot(n, w // 2, ground))
        sheet(f"phi-in-words-{tail}", files, 2, ground, 12)


# The mermaid, about 120 wide and 110 high, sits and looks to the left. Her tail
# comes up behind her, so that its fin stands free and says what she is.
SKIN, HAIR, TAIL, SCALE = "#ffd9bd", "#ff9f2e", "#16c79a", "#0b9a78"
FISH = "M27 60C24 92 44 111 70 110C95 109 107 92 106 70L95 68C95 82 86 90 74 90C62 90 56 78 55 60Z"
FIN = "M101 74C84 68 74 54 76 36C88 39 97 46 101 56C105 46 114 38 127 36C129 54 118 68 101 74Z"
LOCKS = "M40 4C62 0 70 18 65 34C62 46 72 54 66 68C54 70 46 58 46 44Z"
CHEST = "M35 36H47C48 48 54 53 55 63H28C28 53 34 48 35 36Z"
FRINGE = "M22 21C22 0 57 0 58 25C48 23 39 18 35 11C33 16 29 20 22 21Z"


def mermaid(place, small=False):
    s = f'<path fill="{HAIR}" d="{LOCKS}"/><path fill="{TAIL}" d="{FISH}{FIN}"/>'
    if not small:
        s += f'<path d="M40 74q7 8 14 0M46 88q7 8 14 0M62 98q7 7 13 -2M101 70V52M92 62L85 47M110 62L117 47" fill="none" stroke="{SCALE}" stroke-width="3" stroke-linecap="round"/>'
    s += f'<path fill="{SKIN}" d="{CHEST}"/>'
    s += f'<path d="M34 45L18 36L12 20M49 45L59 56L50 64" fill="none" stroke="{SKIN}" stroke-width="{9 if small else 7}" stroke-linecap="round" stroke-linejoin="round"/>'
    s += f'<circle cx="35" cy="49" r="5.5" fill="{PINK}"/><circle cx="46" cy="49" r="5.5" fill="{PINK}"/>'
    s += f'<circle cx="39" cy="23" r="16" fill="{SKIN}"/><path fill="{HAIR}" d="{FRINGE}"/>'
    r = 3.6 if small else 2.8
    s += f'<g fill="{INK}"><circle cx="32" cy="26" r="{r}"/><circle cx="43" cy="26" r="{r}"/></g>'
    if not small:
        s += f'<path d="M33 33Q38 38 43 33" fill="none" stroke="{INK}" stroke-width="2.4" stroke-linecap="round"/>'
    return f'<g transform="{place}">{s}</g>'


def visit(paint, small=False):
    """The ghost holds her on its hand and cannot believe it."""
    wide = [(272, 202, 36, 50), (356, 206, 36, 50)] if small else [(274, 204, 32, 46), (352, 208, 32, 46)]
    face = "".join(f'<path fill="#fff" d="{oval(*e)}"/><circle cx="{e[0] + 9}" cy="{e[1] + 18}" r="{e[2] * 0.56:.0f}" fill="{INK}"/>' for e in wide)
    face += "" if small else f'<ellipse cx="318" cy="288" rx="11" ry="14" fill="{INK}"/>'
    arm = f'<path d="M340 322C410 344 470 344 520 318" fill="none" stroke="{paint}" stroke-width="{50 if small else 44}" stroke-linecap="round" transform="rotate(14 256 256)"/>'
    g = arm + f'<g transform="rotate(14 256 256)"><path fill="{paint}" d="{BODY}"/>{face}</g>'
    if small:
        return f'<g transform="translate(-46 40) scale(.84)">{g}</g>' + mermaid("translate(286 158) scale(1.72)", True)
    return f'<g transform="translate(-44 18) scale(.94)">{g}</g>' + mermaid("translate(352 240) scale(1.12)")


def micro():
    d = "micro-mermaid/micro-mermaid"
    svg(d, rainbow() + visit(RAINBOW))
    svg(d + "-dark", rainbow() + tile(NIGHT) + visit(RAINBOW))
    svg(d + "-light", rainbow() + tile(PAPER) + visit(RAINBOW))
    svg(d + "-small", rainbow() + visit(RAINBOW, True))
    for ground, tail in ((PAPER, "light"), (NIGHT, "dark")):
        sheet(f"micro-mermaid-{tail}", [shot(d, 420, ground), shot(d + "-small", 64, ground, 5), shot(d + "-small", 32, ground, 8), shot(d + "-small", 64, ground), shot(d + "-small", 32, ground)], 5, ground)


def main():
    if sys.argv[1:] == ["candidates"]:
        run(sys.executable, HERE / "candidates" / "build.py")
        return
    TMP.mkdir(exist_ok=True)
    phantom()
    places()
    wordmarks()
    micro()


if __name__ == "__main__":
    main()
