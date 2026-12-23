#!/usr/bin/env python3
"""shots.py [window|tmux]   runs play.sh with its window in the background and captures that window, by its id, into tmp/shots.
shots.py sheet          makes the contact sheets from them: media/contact-sheet.png with our marks, and tmp/contact-sheet-official.png,
                        which has the companies' logos and so never goes into the repository."""
import base64, json, os, pathlib, signal, subprocess, sys, threading, time
HERE = pathlib.Path(__file__).resolve().parent; W = HERE.parents[5]; TMP = W / "tmp"; SHOTS = TMP / "shots"; SHOTS.mkdir(exist_ok=True)
SOCK = os.path.expanduser("~/.ph-logos2.sock"); CFG = TMP / "play/ghostty.config"
def sh(*a, **k): return subprocess.run(a, capture_output=True, text=True, **k).stdout.strip()
def do(op, **k):
    if "data" in k: k["data"] = base64.b64encode(k["data"].encode()).decode()
    return sh(str(W / "target/release/ph"), "do", SOCK, json.dumps({"op": op, **k}))
def look(s): do("look", text=s)

def run(how):
    fronts, over = [], threading.Event()
    def watch():
        while not over.wait(0.1):
            f = sh("/bin/sh", "-c", "lsappinfo info -only name $(lsappinfo front)")
            if not fronts or fronts[-1] != f: fronts.append(f)
    w = threading.Thread(target=watch); w.start(); time.sleep(0.3)
    p = subprocess.Popen([str(HERE / "play.sh"), how], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env={**os.environ, "PLAY_BACK": "1", "PLAY_COLS": "120", "PLAY_ROWS": "30"})
    try:
        while (l := p.stdout.readline()) and "close it all" not in l: pass
        gh = sh("pgrep", "-f", f"MacOS/ghostty.*{CFG}").split()[0]; time.sleep(2)
        wid = sh(str(TMP / "winid"), gh).split("\n")[0].split()[0]
        def shot(n, wait=0.9): time.sleep(wait); subprocess.run(["screencapture", "-x", "-o", "-l", wid, str(SHOTS / f"{how}-{n}.png")], check=True)
        do("input", data="\x1b[I"); time.sleep(6)
        for m in ("own", "official"):
            look(f"marks={m} shader=on"); do("input", data="\x1b[I"); shot(m)
            do("input", data="\x01w"); shot(m + "-over"); do("input", data="\x1b"); time.sleep(0.5)
            if how == "tmux": continue
            do("focus", pane="t3"); shot(m + "-tab3"); do("focus", pane="a")
            look("shader=off"); shot(m + "-cells"); do("input", data="\x01w"); shot(m + "-cells-over"); do("input", data="\x1b"); time.sleep(0.5)
        if how == "window":
            look("shader=on marks=own"); time.sleep(0.5)
            for size in (19, 10):         # the size of a cell changes while it is open
                CFG.write_text(CFG.read_text() + f"font-size = {size}\n"); os.kill(int(gh), signal.SIGUSR2); shot(f"own-font{size}", 2)
    finally:
        p.stdin.write("q\n"); p.stdin.close(); print(p.stdout.read(), p.wait(20)); over.set(); w.join(); print("in front meanwhile:", fronts)

def sheet():
    from PIL import Image, ImageDraw, ImageFont
    F = lambda n, b=0: ImageFont.truetype("/System/Library/Fonts/HelveticaNeue.ttc", n, index=b)
    places = [("", "With the shader: tab bar, sidebar, titles of the panes"), ("-over", "The overview, over panes out of focus"), ("-cells", "Without the shader, in cells: the line under the tabs goes on under a mark"), ("-cells-over", "The overview in cells: what is under it is dimmed, marks too")]
    for m, out, title in (("own", HERE / "media/contact-sheet.png", "Our own marks"), ("official", TMP / "contact-sheet-official.png", "The official logos. For your eyes only: not in the repository")):
        ims = [Image.open(SHOTS / f"window-{m}{s}.png").convert("RGB") for s, _ in places]; w, h = ims[0].size
        rows = [("window", 1)]; zw = 1240
        o = Image.new("RGB", (w + zw + 120, 110 + len(ims) * (h // 2 + 330)), (24, 24, 28)); d = ImageDraw.Draw(o); d.text((40, 30), title, font=F(44, 1), fill="white")
        y = 110
        for im, (s, what) in zip(ims, places):
            d.text((40, y), what, font=F(30), fill=(200, 200, 210)); top = im.crop((0, 0, w, h // 2 + 240)); o.paste(top, (40, y + 50))
            z = [im.crop((150, 0, 460, 36)), im.crop((460, 0, 770, 36)), im.crop((0, 90, 310, 170)), im.crop((0, 170, 310, 250))]; zy = y + 50
            for c in z: c = c.resize((c.width * 4, c.height * 4), 0); o.paste(c, (w + 80, zy)); zy += c.height + 12
            y += h // 2 + 330
        o.save(out); print(out, o.size)
sheet() if sys.argv[1:] == ["sheet"] else run(sys.argv[1] if len(sys.argv) > 1 else "window")
