#!/usr/bin/env python3
"""Writes the SVGs, PNGs and contact sheets of branding/. Run: python3 branding/build.py

Every path here is drawn by hand. The script only stamps each drawing into its
treatments, so that a change of one line in a ghost reaches all of its files.
Needs rsvg-convert and magick.
"""
import math
import pathlib
import subprocess

HERE = pathlib.Path(__file__).parent
PURPLE, PINK, BLUE = "#a870ff", "#ff5e87", "#00b0ff"  # src/look.rs, the theme `purple`
INK, NIGHT, PAPER = "#22182f", "#0e0a16", "#ffffff"


def oval(cx, cy, rx, ry, a=0):
    dx, dy = ry * math.sin(math.radians(a)), ry * math.cos(math.radians(a))
    p, q = f"{cx + dx:.1f} {cy - dy:.1f}", f"{cx - dx:.1f} {cy + dy:.1f}"
    return f"M{p}A{rx} {ry} {a} 1 1 {q}A{rx} {ry} {a} 1 1 {p}Z"


# Drawn on 512 x 512. `turn` is the tilt in degrees, below 0 to the left.
GHOSTS = {
    "a": dict(  # the glider, to the right
        turn=12,
        body="M272 60C352 60 404 120 404 202C404 268 394 324 386 370C381 398 368 414 348 414C322 414 324 382 298 382C272 382 270 418 242 418C214 418 212 386 184 386C158 386 140 414 108 408C86 403 84 386 100 372C130 344 140 280 140 202C140 120 192 60 272 60Z",
        eyes=[(270, 204, 23, 40), (348, 204, 23, 40)],
    ),
    "b": dict(  # the swoop, to the left
        turn=-4,
        body="M196 82C108 82 54 142 54 220C54 282 88 334 128 368C150 387 172 384 186 366C200 348 218 350 230 368C246 392 270 396 288 376C304 358 324 360 342 372C380 398 432 394 464 356C478 339 466 320 448 324C392 334 348 290 330 212C310 132 268 82 196 82Z",
        eyes=[(122, 218, 24, 32, -6), (212, 212, 24, 32, -6)],
    ),
    "c": dict(  # the waver, to the left
        turn=-9,
        body="M256 60C186 60 138 114 138 186L138 212C138 232 122 234 108 218C92 200 66 200 56 220C44 248 92 294 134 300C136 330 132 360 128 388C126 412 138 426 154 426C176 426 176 398 198 398C220 398 220 428 242 428C264 428 264 398 286 398C308 398 308 426 330 426C352 426 350 398 372 396C392 394 398 412 416 406C432 400 430 384 420 374C394 350 380 324 376 298C412 304 452 290 452 262C452 240 426 236 408 242C390 248 374 242 374 222L374 186C374 114 326 60 256 60Z",
        eyes=[(196, 186, 18, 31), (276, 186, 18, 31)],
        smile="M214 244Q236 264 258 244",
    ),
    "d": dict(  # the puff, to the right
        turn=9,
        body="M290 98C388 98 448 162 448 250C448 292 440 324 432 354C424 384 412 398 392 398C364 398 366 364 338 364C310 364 310 402 280 402C250 402 252 366 224 366C198 366 196 396 170 394C138 391 134 330 134 258C132 162 192 98 290 98Z",
        eyes=[(304, 236, 31, 40), (388, 236, 31, 40)],
        bits=[(94, 376, 19), (48, 358, 11)],
    ),
}


def ghost(k, paint, outline=False, eyes=None, line=20, **more):
    """One ghost as a group. The eyes are holes, or `eyes` if given."""
    g = {**GHOSTS[k], **more}
    holes = "".join(oval(*e) for e in g["eyes"])
    smile = g.get("smile", "")
    if outline:
        s = f'<path d="{g["body"]}" fill="none" stroke="{paint}" stroke-width="{line}" stroke-linejoin="round"/>'
        s += f'<path d="{holes}" fill="{paint}"/>' if eyes is None else eyes
        if smile:
            s += f'<path d="{smile}" fill="none" stroke="{paint}" stroke-width="11" stroke-linecap="round"/>'
        s += "".join(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{paint}"/>' for x, y, r in g.get("bits", []))
    else:
        # The smile is a hole too: a mask, since a line cannot be one in a path.
        mask = f' mask="url(#m{k})"' if smile else ""
        s = f'<mask id="m{k}"><path fill="#fff" d="M0 0H512V512H0Z"/><path d="{smile}" fill="none" stroke="#000" stroke-width="12" stroke-linecap="round"/></mask>' if smile else ""
        s += f'<path fill="{paint}" fill-rule="evenodd" d="{g["body"]}{holes if eyes is None else ""}"{mask}/>' + (eyes or "")
        s += "".join(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{paint}"/>' for x, y, r in g.get("bits", []))
    return f'<g transform="rotate({g["turn"]} 256 256)">{s}</g>'


# The headings' purple to pink, from the head down to the hem.
FADE = f'<defs><linearGradient id="fade" gradientUnits="userSpaceOnUse" x1="256" y1="70" x2="256" y2="430"><stop offset=".15" stop-color="{PURPLE}"/><stop offset="1" stop-color="{PINK}"/></linearGradient></defs>'
TILE = f'<rect width="512" height="512" rx="104" fill="{NIGHT}"/>'


def svg(name, inside, w=512, h=512):
    (HERE / f"{name}.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}">{inside}</svg>\n')


def png(name, wide, to=None, ground=None):
    out = HERE / "png" / f"{to or name}.png"
    cmd = ["rsvg-convert", "-w", str(wide), str(HERE / f"{name}.svg"), "-o", str(out)]
    subprocess.run(cmd + (["-b", ground] if ground else []), check=True)
    return str(out)


def sheet(name, files, across, ground, gap=24):
    subprocess.run(["magick", "montage", *files, "-tile", f"{across}x", "-geometry", f"+{gap}+{gap}", "-background", ground, str(HERE / "sheets" / f"{name}.png")], check=True)


def mascots():
    for k in GHOSTS:
        svg(f"phantom-{k}", ghost(k, PURPLE))
        svg(f"phantom-{k}-outline", ghost(k, PURPLE, True))
        svg(f"phantom-{k}-dark", FADE + TILE + ghost(k, "url(#fade)"))
        svg(f"phantom-{k}-outline-dark", FADE + TILE + ghost(k, "url(#fade)", True))
    for ground, tail in ((PAPER, ""), (NIGHT, "-dark")):
        sheet("mascots" + (tail or "-light"), [png(f"phantom-{k}{t}{tail}", 360) for t in ("", "-outline") for k in GHOSTS], 4, ground)


# Small sizes, on their own grids: fewer waves, and eyes on whole pixels.
SMALL = {
    "a": ("M9 1C12.6 1 15 3.6 15 7.2C15 10 14.6 12 14.2 13.6C13.8 15.2 12 15.4 11.2 14C10.7 13.1 9.7 13.1 9.2 14C8.4 15.4 6.8 15.4 6 14C5.5 13.2 4.7 13.3 4 13.9C2.8 14.9 .8 14.6 .8 13.2C.8 12.2 3 11.6 3 7.2C3 3.6 5.4 1 9 1Z", (7, 11), 5, 4),
    "b": ("M6 1.5C3 1.5 1 4 1 7.2C1 9.8 2 12 3.2 13.6C4.2 14.9 5.8 14.6 6.4 13.4C6.9 12.5 7.9 12.5 8.4 13.4C9.3 15 13 15 15 13C15.8 12 15.2 11 14.2 11.1C11.6 11.2 10.7 8.6 10.3 6.4C9.8 3.6 8.4 1.5 6 1.5Z", (2, 6), 5, 4),
}
BOX = {"a": "53 59 376 376", "b": "46 18 436 436"}  # the full drawing without its margin
STATES = {"idle": "#8a8a8a", "working": "#4fa3ff", "waiting": "#ffd648", "done": "#6cff9e", "failed": "#ff5c5c"}  # draw::state_hue


def eye(x, y, w, h, r):
    return f"M{x + r} {y}H{x + w - r}A{r} {r} 0 0 1 {x + w} {y + r}V{y + h - r}A{r} {r} 0 0 1 {x + w - r} {y + h}H{x + r}A{r} {r} 0 0 1 {x} {y + h - r}V{y + r}A{r} {r} 0 0 1 {x + r} {y}Z"


def small(k, paint, r=1):
    d, xs, y, h = SMALL[k]
    return f'<path fill="{paint}" fill-rule="evenodd" d="{d}{"".join(eye(x, y, 2, h, r) for x in xs)}"/>'


def boxed(name, box, inside):
    (HERE / f"{name}.svg").write_text(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{box}">{inside}</svg>\n')


def smalls():
    for k in SMALL:
        big = [(x, y, rx * 1.15, ry * 1.1, *a) for x, y, rx, ry, *a in GHOSTS[k]["eyes"]]
        for tail, paint in (("", PURPLE), ("-mono", "currentColor")):
            boxed(f"phantom-{k}-16{tail}", "0 0 16 16", small(k, paint, 0.6))
            boxed(f"phantom-{k}-32{tail}", "0 0 16 16", small(k, paint))
            boxed(f"phantom-{k}-64{tail}", BOX[k], resized(k, paint, big))
        for state, paint in STATES.items():
            boxed(f"phantom-{k}-16-{state}", "0 0 16 16", small(k, paint, 0.6))
    for ground, tail in ((PAPER, "light"), (NIGHT, "dark")):
        true, large = [], []
        for k in SMALL:
            for n in (16, 32, 64):
                f = png(f"phantom-{k}-{n}", n)
                true.append(f)
                large.append(grown(f, 256))
        sheet(f"small-true-{tail}", true, 6, ground, 12)
        sheet(f"small-enlarged-{tail}", large, 6, ground, 12)
        sheet(f"states-{tail}", [grown(png(f"phantom-{k}-16-{s}", 16), 96) for k in SMALL for s in STATES], 5, ground, 12)


def resized(k, paint, eyes):
    g = GHOSTS[k]
    return f'<path transform="rotate({g["turn"]} 256 256)" fill="{paint}" fill-rule="evenodd" d="{g["body"]}{"".join(oval(*e) for e in eyes)}"/>'


def grown(file, wide):
    """The same pixels, larger, to see what the small size really shows."""
    out = file.replace(".png", "-enlarged.png")
    subprocess.run(["magick", file, "-filter", "point", "-resize", f"{wide}x{wide}", out], check=True)
    return out


# The mermaid, about 100 units high, looks to the left.
SKIN, HAIR, TAIL, SCALE = "#ffd9bd", "#ff9f2e", "#16c79a", "#0b9a78"


def mermaid(place, arms, mouth="M41 33Q46 38 51 33"):
    s = f'<path fill="{HAIR}" d="M46 6C68 0 78 18 73 36C70 48 82 56 76 70C62 72 54 60 54 46Z"/>'
    s += f'<path fill="{TAIL}" d="M37 61H61C69 90 48 110 22 100L20 90C35 94 41 82 37 61Z"/>'
    s += f'<path fill="{TAIL}" d="M26 97C15 108 2 107 -6 97C4 95 7 88 4 79C15 79 23 86 26 97Z"/>'
    s += f'<path fill="{SKIN}" d="M43 36H55C56 48 61 54 61 64H37C37 54 42 48 43 36Z"/>'
    s += f'<path d="{arms}" fill="none" stroke="{SKIN}" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/>'
    s += f'<circle cx="43" cy="49" r="5.5" fill="{PINK}"/><circle cx="54" cy="49" r="5.5" fill="{PINK}"/>'
    s += f'<circle cx="47" cy="23" r="16" fill="{SKIN}"/><path fill="{HAIR}" d="M30 21C30 2 64 0 65 25C55 23 46 18 42 11C40 16 36 20 30 21Z"/>'
    s += f'<g fill="{INK}"><circle cx="40" cy="26" r="2.8"/><circle cx="51" cy="26" r="2.8"/></g><path d="{mouth}" fill="none" stroke="{INK}" stroke-width="2.4" stroke-linecap="round"/>'
    return f'<g transform="{place}">{s}</g>'


def looking(eyes, dx, dy, r):
    """Light eyes with a pupil that looks somewhere."""
    return "".join(f'<path fill="#fff" d="{oval(*e)}"/><circle cx="{e[0] + dx}" cy="{e[1] + dy}" r="{r}" fill="{INK}"/>' for e in eyes)


def peers(paint):  # a: she sits on its hand
    g = ghost("a", paint, eyes=looking([(276, 206, 31, 44), (352, 210, 31, 44)], 12, 22, 14), turn=14)
    arm = f'<path d="M300 330C350 352 400 356 440 338" fill="none" stroke="{paint}" stroke-width="42" stroke-linecap="round"/>'
    return f'<g transform="translate(-52 0)">{g}</g>{arm}' + mermaid("translate(396 244) scale(.82)", "M42 44L27 34L20 22M56 45L66 60")


def tows(paint):  # b: she pulls all of it
    happy = f'<path d="M94 226Q122 186 150 226M184 220Q212 180 240 220" fill="none" stroke="#fff" stroke-width="15" stroke-linecap="round"/><path d="M150 262Q172 282 192 260" fill="none" stroke="#fff" stroke-width="11" stroke-linecap="round"/>'
    g = f'<g transform="translate(118 20) scale(.8)">{ghost("b", paint, eyes=happy)}</g>'
    rope = f'<path d="M92 372Q140 366 186 296Q262 356 392 238" fill="none" stroke="{HAIR}" stroke-width="8" stroke-linecap="round"/>'
    puff = f'<path d="M30 330L16 322M44 308L36 294" stroke="{BLUE}" stroke-width="6" stroke-linecap="round"/>'
    return g + rope + mermaid("translate(24 402) rotate(-58) scale(.8)", "M42 44L30 54L44 62M56 45L62 58L48 64", "M42 34H50") + puff


def dresses(paint):  # c: it came as a mermaid, she is not amused
    tail = f'<path fill="{TAIL}" d="M146 412C108 438 62 428 42 392C72 392 86 376 82 346C120 348 146 374 152 404Z"/><path fill="{TAIL}" d="M149 276C200 300 326 300 371 276C382 372 314 442 218 442C176 442 148 430 128 416L142 382C196 402 214 382 198 352C178 328 156 308 149 276Z"/>'
    tail += f'<path d="M206 322q17 20 34 0q17 20 34 0q17 20 34 0q17 20 34 0M232 356q17 20 34 0q17 20 34 0q17 20 34 0M232 392q17 20 34 0q17 20 34 0" fill="none" stroke="{SCALE}" stroke-width="7" stroke-linecap="round"/>'
    body = f'<path fill="{paint}" d="M262 44C338 44 384 100 384 176C384 230 376 262 370 290H150C142 262 140 230 140 176C140 100 188 44 262 44Z"/>'
    shells = "".join(f'<path fill="{HAIR}" d="M{x} 262C{x - 34} 258 {x - 38} 222 {x} 218C{x + 38} 222 {x + 34} 258 {x} 262Z"/><path d="M{x} 254V228M{x - 9} 252L{x - 17} 233M{x + 9} 252L{x + 17} 233" stroke="{NIGHT}" stroke-opacity=".35" stroke-width="4" stroke-linecap="round"/>' for x in (226, 310))
    face = looking([(262, 142, 26, 38), (332, 142, 26, 38)], 9, 18, 13) + '<path d="M282 194Q300 206 318 192" fill="none" stroke="#fff" stroke-width="9" stroke-linecap="round"/>'
    return f'<g transform="translate(-14 6) rotate(5 256 256)">{body}{tail}{shells}{face}</g>' + mermaid("translate(400 366) scale(.86)", "M42 44L30 54L40 62M56 45L70 54L60 62", "M42 35H50")


def mermaids():
    for k, draw in (("a", peers), ("b", tows), ("c", dresses)):
        svg(f"micro-mermaid-{k}", draw(PURPLE))
        svg(f"micro-mermaid-{k}-dark", FADE + TILE + draw("url(#fade)"))
    for ground, tail in ((PAPER, ""), (NIGHT, "-dark")):
        names = [f"micro-mermaid-{k}{tail}" for k in "abc"]
        sheet("micro-mermaid" + (tail or "-light"), [png(n, 480) for n in names], 3, ground)
        sheet("micro-mermaid-small" + (tail or "-light"), [png(n, 64, f"{n}-64") for n in names], 3, ground, 12)


if __name__ == "__main__":
    for d in ("png", "sheets"):
        (HERE / d).mkdir(exist_ok=True)
    mascots()
    smalls()
    mermaids()
