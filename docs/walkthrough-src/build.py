#!/usr/bin/env python3
"""Build docs/walkthrough.html from docs/walkthrough-src/.

    make walkthrough

The page is one self-contained file: no network, works from file://. Every
code excerpt is read from the source at build time. It is addressed by names
and text in the code, never by line numbers, so code may move within its file.
The build FAILS and says which when a name, a range or a noted line is gone or
could mean 2 lines. Captures come from captures.json, written by capture.py.

Directives inside chunks/*.html:
  {{code PATH NAME}}                             a whole item with its doc comment
  {{code PATH NAME | first ... last}}            part of it, by how the lines start
  {{code PATH NAME .. NAME}}                     from one item to the end of another
  {{diff COMMIT PATH}}                           one file's diff in a past commit
  {{cap NAME}}                                   a captured text, with its command
  {{screen NAME}}                                a captured screen, drawn in its colours
  {{here part,part}}                             the small "you are here" diagram
  {{lines PATH}} or {{files GLOB}}               a count, so no number goes stale
  {{modgraph}} and {{uses MODULE}}               who uses whom, from the graph in
                                                 adrs/README.md (make modgraph)
  [[term]] or [[term|shown text]]                a link into the glossary
NAME is a function or type (Core::open where the type is needed), or an impl
line without its brace. Without a NAME the texts are looked up in the whole
file, which is how files that are not Rust are shown. Either text may be left
out. The first line must be the only one that starts so; the last is the next one
that does. When the last line opens a block, the excerpt runs to the block's end.
Under a code or diff directive, each line "@ line starts with | note" puts the
note inside the excerpt, above that line, where a comment would be. It covers the
lines down to the next note. The text must fit exactly 1 line between the note
before it and the end of the excerpt.
Hover cards: a [[term]] opens its glossary entry (with its diagram from
minis.html). A function or type of ours, in <code> or at its first use in an
excerpt, opens a card with its signature and doc comment, read from src/.
idents.txt describes the ones whose source has no doc comment. A name with
neither, or with more than one meaning, gets no card.
A chunk starts with lines "<!-- title: ... -->", "<!-- intent: ... -->",
"<!-- here: ... -->" (and the file name gives its number and anchor).
"""
import glob, html, json, os, re, subprocess, sys, unicodedata

SRC = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(SRC))
OUT = os.path.join(ROOT, "docs", "walkthrough.html")
errors = []
warnings = []  # printed, never fatal: places where code and words drift apart
MAX_BARE = 25  # lines of code in a row without a note
MAX_SENTENCES = 5


def fail(msg):
    errors.append(msg)


def esc(s):
    return html.escape(s, quote=True)


# ---- syntax colouring, light on purpose ----

KW = {
    "rs": "as break const continue crate else enum extern fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait type unsafe use where while dyn true false Some None Ok Err",
    "c": "int vec2 vec3 vec4 void const struct typedef enum union return if else for while sizeof static bool true false NULL",
    "sh": "if then else fi for in do done case esac set export cd echo",
    "mk": "ifeq endif export",
    "wf": "",
}
TOKEN = {
    "rs": r"(?P<c>//[^\n]*)|(?P<s>b?\"(?:\\.|[^\"\\])*\")|(?P<ch>b?'(?:\\.|[^\\'])')|(?P<n>\b\d[\d_]*(?:\.\d+)?\b)|(?P<w>[A-Za-z_][A-Za-z0-9_]*!?)",
    "c": r"(?P<c>//[^\n]*|/\*.*?\*/|^\s*\*[^\n]*)|(?P<s>\"(?:\\.|[^\"\\])*\")|(?P<n>\b\d+\b)|(?P<w>[A-Za-z_][A-Za-z0-9_]*)",
    "sh": r"(?P<c>#[^\n]*)|(?P<s>\"(?:\\.|[^\"\\])*\"|'[^']*')|(?P<n>\b\d+\b)|(?P<w>[A-Za-z_][A-Za-z0-9_]*)",
    "mk": r"(?P<c>#[^\n]*)|(?P<s>\"(?:\\.|[^\"\\])*\"|'[^']*')|(?P<n>\b\d+\b)|(?P<w>[A-Za-z_][A-Za-z0-9_]*)",
    "wf": r"(?P<c>#[^\n]*)|(?P<s>\"(?:\\.|[^\"\\])*\")|(?P<w>^\s*[a-z@0-9]+)",
    "toml": r"(?P<c>#[^\n]*)|(?P<s>\"(?:\\.|[^\"\\])*\")|(?P<n>\b\d+\b)|(?P<w>[A-Za-z_][A-Za-z0-9_-]*)",
    "md": r"(?P<s>`[^`\n]*`)|(?P<w>^#+[^\n]*)",
}


def lang_of(path):
    ext = os.path.splitext(path)[1]
    name = os.path.basename(path)
    if name == "Makefile":
        return "mk"
    return {".rs": "rs", ".h": "c", ".sh": "sh", ".wf": "wf", ".glsl": "c", ".toml": "toml", ".md": "md", ".conf": "sh"}.get(ext, "txt")


# ---- hover cards for our own functions and types ----

DEF = re.compile(r'^(\s*)(?:pub(?:\([^)]*\))? )?(?:unsafe )?(?:extern "C" )?(fn|struct|enum|trait|const|static|type) (\w+)')
IDENTS = {}
with open(os.path.join(SRC, "idents.txt"), encoding="utf-8") as f:
    for line in f:
        if line.strip() and not line.startswith("#"):
            name, text = line.split(": ", 1)
            IDENTS[name.strip()] = text.strip()
defs = {}  # name, Type::name or module::name -> [definition]
STD = set("push get take send find next clear close start run split remove first contains set size name args new key len at end row text index drag kind".split())
SHARED = {"open", "wait", "mode", "resize"}  # ours on self or a terminal, the standard library's elsewhere
OTHER = set("args bytes cols cwd done enter focus format get here key len mark mode name pane pending prev raw redraw rows scroll send set spawn style take title top track wait x y".split())  # in prose, mostly not the function
WORDS = {  # words in code that open a glossary entry
    "Arc": "Arc", "Mutex": "Mutex", "Condvar": "Condvar", "Rc": "Rc and RefCell", "RefCell": "Rc and RefCell", "Box": "Box", "mpsc": "mpsc channel",
    "sync_channel": "mpsc channel", "PhantomData": "PhantomData", "catch_unwind": "catch_unwind", "unsafe": "unsafe", "setsid": "session leader",
    "pre_exec": "fork and exec", "poll": "poll", "AtomicUsize": "atomic", "Ordering": "atomic", "Serialize": "serde", "Deserialize": "serde", "dyn": "trait",
    "SIGWINCH": "SIGWINCH", "SIGHUP": "SIGHUP", "SIGKILL": "SIGKILL", "FD_CLOEXEC": "CLOEXEC", "TIOCSCTTY": "controlling terminal", "openpty": "pty",
}


def block_end(lines, i):
    """The last line of the block that line i opens, or i when it opens none."""
    depth = lambda l: len(l) - len(l.lstrip())
    first = depth(lines[i])
    if lines[i].endswith(" ="):  # a constant whose value is on the next lines
        while not lines[i].endswith(";"):
            i += 1
    while i + 1 < len(lines) and lines[i].rstrip().endswith(("{", "(", "[")):
        i += 1
        while i + 1 < len(lines) and (not lines[i].strip() or depth(lines[i]) > first):
            i += 1
    return i


def items(lines):
    """Every function, type and impl block of a Rust file."""
    owner = None
    for i, line in enumerate(lines):
        if line.startswith("#[cfg(test)]"):
            break
        if m := re.match(r"impl(?:<[^>]*>)? (?:[\w:]+(?:<[^>]*>)? for )?(\w+)", line):
            owner = m.group(1)
            yield dict(name=line.rstrip(" {"), kind="impl", owner=None, start=i, line=i, doc=[])
        elif line.startswith("}"):
            owner = None
        m = DEF.match(line)
        if not m or len(m.group(1)) > (4 if owner else 0):
            continue
        j = i
        while j and lines[j - 1].strip().startswith(("#[", "///")):
            j -= 1
        doc = [l.strip()[3:].strip() for l in lines[j:i] if l.strip().startswith("///")]
        yield dict(name=m.group(3), kind=m.group(2), owner=owner, start=j, line=i, doc=doc)


def scan_defs():
    for path in sorted(glob.glob(os.path.join(ROOT, "src", "**", "*.rs"), recursive=True)):
        rel, mod = os.path.relpath(path, ROOT), os.path.basename(path)[:-3]
        if rel == "src/vt/ffi.rs":
            continue
        with open(path, encoding="utf-8") as f:
            lines = f.read().split("\n")
        for d in items(lines):
            if d["kind"] == "impl":
                continue
            owner = d["owner"]
            d.update(mod=mod, path=rel, line=d["line"] + 1, doc=" ".join(d["doc"]), sig=lines[d["line"]].strip().rstrip("{").strip())
            d["full"] = f"{owner}::{d['name']}" if owner else d["name"]
            d["id"] = f"i-{mod}-{d['full'].replace('::', '-')}"
            for key in {d["name"], d["full"], f"{mod}::{d['name']}"}:
                defs.setdefault(key, []).append(d)


scan_defs()
used_cards = {}


def card_for(key, path=None):
    """The one definition a name can mean here, or None when it is unclear."""
    ds = defs.get(key, [])
    if len(ds) > 1 and path:
        ds = [d for d in ds if d["path"] == path] or ds
    return ds[0] if len(ds) == 1 and (ds[0]["doc"] or ds[0]["full"] in IDENTS) else None


def code_card(line, m, path):
    """The card for word m in a line of an excerpt: ours, or a glossary term."""
    w, before, after = m.group(0), line[:m.start()], line[m.end():]
    if re.search(r"(fn|struct|enum|trait|type|const|static|mod|let|mut) $", before):
        return None
    if w in WORDS:
        return gid(WORDS[w])
    q = re.search(r"(\w+)::$", before)
    if w[:1].isupper():
        d = card_for(w, path) if w not in ("Result", "Key") else None
        return d and d["kind"] != "fn" and d["id"]
    if not after.startswith("("):
        return None
    if q:
        d = card_for(f"{q.group(1)}::{w}", path)
    else:
        d = card_for(w, path)
        method = before.endswith(".")
        if d and (bool(d["owner"]) != method or (method and w in STD) or (method and w in SHARED and not re.search(r"\b(self|term|t)\.$", before)) or (not method and d["path"] != path)):
            d = None
    return d and d["id"]


def prose_cards(text):
    """Give <code>names</code> in prose their card."""
    def one(m):
        d = card_for(m.group(1))
        if not d or m.group(1) in OTHER:
            return m.group(0)
        used_cards[d["id"]] = d
        return f'<code class="id" tabindex="0" data-card="{d["id"]}">{m.group(1)}</code>'
    return re.sub(r"<code>([A-Za-z_][\w:]*)</code>", one, text)


def ident_cards():
    out = []
    for key, d in sorted(used_cards.items()):
        shown = [f'<a href="#{x}">chapter {n}</a>' for n, x, a, b in refs.get(d["path"], []) if a <= d["line"] <= b]
        doc = IDENTS.get(d["full"]) or re.sub(r"`([^`]+)`", r"<code>\1</code>", esc(d["doc"]))
        out.append(
            f'<template id="{key}"><h6>{esc(d["full"])}</h6><p class="where">{d["kind"]} in {esc(d["path"])}, line {d["line"]}</p>'
            f'<pre class="code">{colour(d["sig"], "rs")}</pre>' + f"<p>{doc}</p>"
            + (f'<p class="where">Shown in {", ".join(dict.fromkeys(shown))}</p>' if shown else "") + "</template>")
    return "".join(out)


def ident_check():
    known = {d["full"] for ds in defs.values() for d in ds}
    for name in IDENTS:
        if name not in known:
            fail(f"idents.txt: {name} is not defined in src/")


def colour(line, lang, path=None, seen=None):
    if lang not in TOKEN:
        return esc(line)
    kws = set(KW.get(lang, "").split())
    out, at = [], 0
    for m in re.finditer(TOKEN[lang], line, re.S):
        out.append(esc(line[at:m.start()]))
        t = m.group(0)
        k = m.lastgroup
        if k == "w":
            if lang == "wf":
                cls = "k"
            elif t in kws:
                cls = "k"
            elif t.endswith("!") or (t[:1].isupper() and lang == "rs"):
                cls = "t"
            else:
                cls = None
        else:
            cls = {"c": "cm", "s": "sg", "ch": "sg", "n": "nu"}[k]
        card = code_card(line, m, path) if seen is not None and k == "w" and lang == "rs" else None
        if card and card not in seen:  # only its first use in an excerpt, to keep the code calm
            seen.add(card)
            if card.startswith("i-"):
                used_cards[card] = next(d for ds in defs.values() for d in ds if d["id"] == card)
            out.append(f'<span class="{cls + " " if cls else ""}id" tabindex="0" data-card="{card}">{esc(t)}</span>')
        else:
            out.append(f'<span class="{cls}">{esc(t)}</span>' if cls else esc(t))
        at = m.end()
    out.append(esc(line[at:]))
    return "".join(out)


# ---- excerpts ----

refs = {}  # path -> [(chunk number, anchor, a, b)]
counter = [0]
current = {"num": 0, "title": ""}


def read_lines(path):
    full = os.path.join(ROOT, path)
    if not os.path.exists(full):
        fail(f"{path}: missing (for deps/ files run `make setup`)")
        return None
    with open(full, encoding="utf-8") as f:
        return f.read().split("\n")


def find(texts, a, b, expect, what, first=False):
    """The one line in texts[a:b] that starts with the expected text, or the first."""
    expect = expect.strip()
    same = [i for i in range(a, b) if texts[i].strip() == expect]
    hits = same or [i for i in range(a, b) if texts[i].strip().startswith(expect)]
    if not hits:
        fail(f"{what}: no line starts with {expect!r}")
    elif len(hits) > 1 and not first:
        fail(f"{what}: {expect!r} fits {len(hits)} lines ({', '.join(repr(texts[i].strip()[:60]) for i in hits[:3])}); write more of it, or pick another line")
    return hits[0] if hits else None


def locate(lines, name, texts, what):
    """The first and last line of an excerpt, from 0, or None."""
    a, b = 0, len(lines) - 1
    if name:
        spans = []
        for part in name.split(" .. "):
            ds = [d for d in items(lines) if part in (d["name"], f"{d['owner']}::{d['name']}")]
            if len(ds) != 1:
                fail(f"{what}: {part} is defined {len(ds)} times in this file" if ds else f"{what}: there is no {part} in this file")
                return None
            spans.append((ds[0]["start"], block_end(lines, ds[0]["line"])))
        a, b = spans[0][0], spans[-1][1]
    first, _, last = (" " + texts + " ").partition(" ... ") if texts else ("", "", "")
    if first.strip():
        a = find(lines, a, b + 1, first, what)
    if a is not None and last.strip():
        b = find(lines, a, b + 1, last, what, first=True)
        b = b if b is None else block_end(lines, b)
    return None if a is None or b is None else (a, b)


def noted(rows, texts, first, notes, what, numbered):
    """The excerpt's lines (rows: html, texts: source) with notes between them."""
    last = first + len(rows) - 1
    cuts = []
    for line in notes.strip().split("\n") if notes.strip() else []:
        expect, bar, text = line[1:].partition(" | ")
        if not bar:
            fail(f"{what}: a note is not '@ line starts with | note': {line[:60]!r}")
            continue
        at = find(texts, cuts[-1][0] - first + 1 if cuts else 0, len(texts), expect, what + ", a note")
        if at is not None:
            cuts.append((first + at, text))
    out = []
    for i, (n, text) in enumerate([(first, None)] + cuts):
        end = cuts[i][0] - 1 if i < len(cuts) else last
        if end - n + 1 > MAX_BARE:
            warnings.append(f"{what}: {end - n + 1} lines without a note, from {n}")
        if text is not None:
            while end > n and not texts[end - first].strip():
                end -= 1
            label = f'<span class="at">{n}-{end}</span> ' if end > n else f'<span class="at">{n}</span> '
            out.append(f'<div class="cnote"><p>{label if numbered else ""}{text}</p></div>')
        stop = cuts[i][0] if i < len(cuts) else last + 1
        if stop > n:
            out.append('<pre class="code">' + "\n".join(rows[n - first:stop - first]) + "</pre>")
    return "".join(out)


def code_block(path, name, texts, notes=""):
    lines = read_lines(path)
    if lines is None:
        return ""
    what = f"chapter {current['num']}, {path} {name}".rstrip()
    span = locate(lines, name, texts, what)
    if not span:
        return ""
    a, b = span[0] + 1, span[1] + 1
    counter[0] += 1
    anchor = f"x{counter[0]}"
    refs.setdefault(path, []).append((current["num"], anchor, a, b))
    lang = lang_of(path)
    rows, seen = [], set()
    for i in range(a, b + 1):
        rows.append(f'<span class="ln">{i}</span>{colour(lines[i - 1], lang, path, seen) or " "}')
    head = f'<div class="code-head"><span class="path">{esc(path)}</span><span class="lines">lines {a}-{b}</span></div>'
    pre = noted(rows, lines[a - 1:b], a, notes, what, True)
    return f'<figure class="excerpt" id="{anchor}">{head}{pre}</figure>'


def diff_block(commit, path, notes=""):
    try:
        d = subprocess.run(["git", "-C", ROOT, "show", "--format=", commit, "--", path], capture_output=True, text=True, check=True).stdout
    except subprocess.CalledProcessError as e:
        fail(f"diff {commit} {path}: {e}")
        return ""
    if not d.strip():
        fail(f"diff {commit} {path}: empty")
    counter[0] += 1
    anchor = f"x{counter[0]}"
    refs.setdefault(path, []).append((current["num"], anchor, 0, 0))
    out, texts = [], []
    lang = lang_of(path)
    for l in d.rstrip("\n").split("\n"):
        if l.startswith(("diff --git", "index ", "--- ", "+++ ", "new file")):
            continue
        cls = "add" if l.startswith("+") else "del" if l.startswith("-") else "hunk" if l.startswith("@@") else ""
        body = esc(l) if cls == "hunk" else (esc(l[:1]) + colour(l[1:], lang))
        out.append(f'<span class="{cls}">{body or " "}</span>')
        texts.append(l)
    head = f'<div class="code-head"><span class="path">{esc(path)}</span><span class="lines">in commit {esc(commit)}</span></div>'
    pre = noted(out, texts, 1, notes, f"chapter {current['num']}, diff of {path}", False)
    return f'<figure class="excerpt diff" id="{anchor}">{head}{pre}</figure>'


# ---- captures ----

with open(os.path.join(SRC, "captures.json"), encoding="utf-8") as f:
    CAPS = json.load(f)
used_caps = set()

NOTES = {}
with open(os.path.join(SRC, "notes.txt"), encoding="utf-8") as f:
    for line in f:
        if line.strip() and not line.startswith("#"):
            name, d = line.split(":", 1)
            NOTES[name.strip()] = d.strip()


def note_of(name):
    if name not in NOTES:
        fail(f"chunk {current['num']}: capture {name} has no line in notes.txt")
    return f'<figcaption>{NOTES.get(name, "")}</figcaption>'


def cap_block(name):
    c = CAPS.get(name)
    if not c:
        fail(f"chunk {current['num']}: no capture {name}")
        return ""
    used_caps.add(name)
    text = c["text"].rstrip("\n")
    n = text.count("\n") + 1
    pre = f'<pre class="cap">{esc(text)}</pre>'
    head = f'<div class="cap-head"><span class="tag">captured</span> <code>{esc(c["cmd"])}</code></div>'
    if n > 24:
        pre = f"<details class=\"long\"><summary>{n} lines; expand</summary>{pre}</details>"
    return f'<figure class="capture">{head}{pre}{note_of(name)}</figure>'


PALETTE = ["#1a1b26", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff", "#c0caf5",
           "#414868", "#f7768e", "#9ece6a", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff", "#ffffff"]


def pal(i):
    if i < 16:
        return PALETTE[i]
    if i < 232:
        i -= 16
        lv = lambda v: 0 if v == 0 else 55 + v * 40
        return "#%02x%02x%02x" % (lv(i // 36), lv(i // 6 % 6), lv(i % 6))
    g = 8 + (i - 232) * 10
    return "#%02x%02x%02x" % (g, g, g)


def sgr_css(s):
    p = s[2:-1].split(";") if s.startswith("\x1b[") else []
    fg = bg = None
    bold = inv = False
    i = 0
    while i < len(p):
        v = p[i]
        if v == "1":
            bold = True
        elif v == "7":
            inv = True
        elif v in ("38", "48") and i + 1 < len(p):
            if p[i + 1] == "2":
                col = "#%02x%02x%02x" % tuple(int(x) for x in p[i + 2:i + 5])
                i += 4
            else:
                col = pal(int(p[i + 2]))
                i += 2
            if v == "38":
                fg = col
            else:
                bg = col
        i += 1
    if inv:
        fg, bg = bg or "#1a1b26", fg or "#d8dce6"
    css = []
    if fg:
        css.append(f"color:{fg}")
    if bg:
        css.append(f"background:{bg}")
    if bold:
        css.append("font-weight:700")
    return ";".join(css)


def width(ch):
    return 2 if unicodedata.east_asian_width(ch) in ("W", "F") else 1


def screen_block(name):
    c = CAPS.get(name)
    if not c or "screen" not in c:
        fail(f"chunk {current['num']}: no screen capture {name}")
        return ""
    used_caps.add(name)
    sc = c["screen"]
    cols = sc["cols"]
    out = []
    cx, cy = sc["cursor"]
    for y, row in enumerate(sc["rows"]):
        st = sc["styles"][y] if y < len(sc["styles"]) else []
        spans, x, cur, buf = [], 0, None, ""
        chars = list(row) + [" "] * cols
        k = 0
        while x < cols:
            ch = chars[k]
            k += 1
            css = sgr_css(st[x]) if x < len(st) else ""
            if y == cy and x == cx:
                css = (css + ";" if css else "") + "outline:1px solid #d8dce6;outline-offset:-1px"
            if css != cur:
                if buf:
                    spans.append(f'<span style="{cur}">{esc(buf)}</span>' if cur else esc(buf))
                cur, buf = css, ""
            buf += ch
            x += width(ch)
        if buf:
            spans.append(f'<span style="{cur}">{esc(buf)}</span>' if cur else esc(buf))
        out.append("".join(spans))
    head = f'<div class="cap-head"><span class="tag">captured screen</span> <code>{esc(c["cmd"])}</code></div>'
    return f'<figure class="capture screen">{head}<pre class="term">' + "\n".join(out) + f"</pre>{note_of(name)}</figure>"


# ---- the small "you are here" diagram ----

PARTS = [  # id, label, x, y, w, h
    ("term", "your terminal", 4, 22, 70, 30),
    ("client", "ph client", 88, 22, 62, 30),
    ("sock", "socket", 160, 26, 40, 22),
    ("server", "server", 212, 4, 56, 20),
    ("core", "core loop", 212, 28, 56, 20),
    ("layout", "layout", 212, 52, 56, 20),
    ("input", "input", 274, 4, 56, 20),
    ("draw", "draw", 274, 28, 56, 20),
    ("copy", "copy", 274, 52, 56, 20),
    ("agents", "agents", 336, 4, 56, 20),
    ("vt", "Ghostty vt", 336, 28, 56, 20),
    ("pty", "pty", 336, 52, 56, 20),
    ("prog", "programs", 404, 22, 64, 30),
    ("files", "~/.ph files", 212, 78, 118, 18),
    ("tests", "runner", 404, 78, 64, 18),
]


def here(lit):
    lit = set(x.strip() for x in lit.split(",") if x.strip())
    if not lit:
        return ""  # the opening chapters come before the parts have names
    for x in lit:
        if x not in [p[0] for p in PARTS]:
            fail(f"chunk {current['num']}: unknown part {x} in here")
    g = ['<rect class="hd" x="206" y="0" width="192" height="76" rx="6"/>',
         '<text class="hdl" x="302" y="74">daemon</text>' if False else ""]
    for pid, label, x, y, w, h in PARTS:
        cls = "hp on" if pid in lit else "hp"
        g.append(f'<g class="{cls}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4"/><text x="{x + w / 2}" y="{y + h / 2 + 3.5}">{esc(label)}</text></g>')
    g.append('<path class="hl" d="M74 37 H88 M150 37 H160 M200 37 H212 M392 37 H404"/>')
    return f'<svg class="here" viewBox="0 0 472 100" role="img" aria-label="where this chunk sits">{"".join(g)}</svg>'


# ---- the module graph, as adrs/README.md has it ----

with open(os.path.join(ROOT, "adrs", "README.md"), encoding="utf-8") as f:
    graph_text = f.read().partition("flowchart TD\n")[2].partition("```")[0]
USES = {a: b.split(" & ") if b else [] for a, _, b in (l.strip().partition(" --> ") for l in graph_text.strip().split("\n"))}
BOXES = {  # where each module is drawn, and its job in 3 words
    "main": (500, 36, "commands"), "client": (420, 118, "in your terminal"), "server": (700, 118, "socket"),
    "proto": (80, 210, "frames, requests"), "core": (500, 210, "all state, 1 thread"),
    "setup": (180, 118, "outside ph"), "fx": (250, 210, "shader's numbers"), "look": (356, 400, "settings, curve"),
    "agents": (80, 305, "session ids"), "stream": (212, 305, "client queues"), "draw": (344, 305, "grid, diff"),
    "copy": (476, 305, "copy mode"), "input": (740, 305, "bytes and keys"),
    "proc": (80, 400, "look at processes"), "layout": (220, 400, "split tree"), "pty": (608, 400, "start programs"), "screen": (900, 400, "terminal as text"),
    "vt": (500, 480, "Ghostty binding"),
    "find": (720, 36, "ph find, fzf"), "index": (900, 118, "past sessions"), "notify": (320, 36, "when to interrupt"),
    "quick": (880, 36, "quick prompt box"), "temp": (900, 305, "temporary work"),
}


def modgraph():
    if set(USES) != set(BOXES):
        fail(f"the module graph and BOXES in build.py differ: {', '.join(sorted(set(USES) ^ set(BOXES)))}")
        return ""
    size = lambda m: (105, 24) if m == "core" else (58, 21)

    def edge(p, q, m):
        """Where the line from p to the middle of box m, at q, meets the box."""
        dx, dy = p[0] - q[0], p[1] - q[1]
        w, h = size(m)
        t = min(w / abs(dx) if dx else 9, h / abs(dy) if dy else 9)
        return f"{q[0] + dx * t:.0f} {q[1] + dy * t:.0f}"
    out = []
    for a in sorted(USES, key=lambda m: m != "core"):
        for b in USES[a]:
            p, q = BOXES[a][:2], BOXES[b][:2]
            out.append(f'<path class="{"a soft" if a == "core" else "a"}" d="M{edge(q, p, a)} L{edge(p, q, b)}"/>')
    for m, (x, y, job) in BOXES.items():
        w, h = size(m)
        out.append(f'<rect class="{"bon" if m == "core" else "b"}" x="{x - w}" y="{y - h}" width="{2 * w}" height="{2 * h}" rx="6"/>'
                   f'<text x="{x}" y="{y - 2}" text-anchor="middle">{m}</text><text class="sm" x="{x}" y="{y + 13}" text-anchor="middle">{job}</text>')
    return ('<svg class="dia" viewBox="0 0 1000 510" role="img" aria-label="which module uses which"><defs><marker id="ah" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z"/></marker></defs>'
            + "".join(out) + "</svg>")


# ---- glossary ----

GLOSS = {}
with open(os.path.join(SRC, "glossary.txt"), encoding="utf-8") as f:
    for line in f:
        if line.strip() and not line.startswith("#"):
            term, d = line.split(":", 1)
            GLOSS[term.strip()] = d.strip()


def gid(t):
    return "g-" + re.sub(r"[^a-z0-9]+", "-", t.lower()).strip("-")


def gloss_link(m):
    term, shown = m.group(1), m.group(2) or m.group(1)
    if term not in GLOSS:
        fail(f"chunk {current['num']}: [[{term}]] is not in glossary.txt")
        return esc(shown)
    return f'<a class="g" href="#{gid(term)}">{shown}</a>'


# ---- chunks ----

DIRECTIVE = re.compile(r"\{\{(code|diff|cap|screen|here) +(.*?)\}\}(?!\})((?:\n@.*)*)")


def counts(body):
    def one(m):
        if m.group(1) == "files":
            return str(len(glob.glob(os.path.join(ROOT, m.group(2)), recursive=True)))
        return f"{len(read_lines(m.group(2)) or [1]) - 1:,}"
    body = re.sub(r"\{\{(lines|files) ([^}]+)\}\}", one, body)
    body = re.sub(r"\{\{uses (\w+)\}\}", lambda m: ", ".join(USES[m.group(1)]) or "nothing", body)
    return body.replace("{{modgraph}}", modgraph())


def expand(body):
    def one(m):
        kind, arg = m.group(1), m.group(2).strip()
        if kind == "code":
            spec, _, texts = arg.partition(" | ")
            path, _, name = spec.partition(" ")
            return code_block(path, name.strip(), texts, m.group(3))
        if kind == "diff":
            commit, path = arg.split()
            return diff_block(commit, path, m.group(3))
        if kind == "cap":
            return cap_block(arg)
        if kind == "screen":
            return screen_block(arg)
        return here(arg)
    # Glossary links first, so captured text such as [["p1"]] is left alone.
    body = re.sub(r"\[\[([^\]|]+)(?:\|([^\]]+))?\]\]", gloss_link, body)
    # Notes and prose get cards; the check text of a note is source, not prose.
    body = re.sub(r"^(@ .*? \| )(.*)$|^((?!@ ).*)$", lambda m: m.group(1) + prose_cards(m.group(2)) if m.group(1) else prose_cards(m.group(0)), body, flags=re.M)
    return DIRECTIVE.sub(one, body)


def check_words(body):
    """Warn about code nobody introduced and about paragraphs that cram."""
    where = f"chapter {current['num']}"
    for m in DIRECTIVE.finditer(body):
        if m.group(1) in ("code", "diff") and not body[:m.start()].rstrip().endswith("</p>"):
            warnings.append(f"{where}: no paragraph right before {m.group(2)[:50]}")
    for text in re.findall(r'<p(?: class="rust")?>(.*?)</p>', body, re.S) + re.findall(r"^@ .*? \| (.*)$", body, re.M):
        plain = re.sub(r"<[^>]+>", "", text)
        n = len(re.findall(r"[.?!][\")]?(?=\s|$)", plain))
        if n > MAX_SENTENCES:
            warnings.append(f"{where}: {n} sentences in one paragraph: {plain[:50]!r}")


chunks = []
for path in sorted(glob.glob(os.path.join(SRC, "chunks", "*.html"))):
    base = os.path.basename(path)[:-5]
    num = int(base.split("-")[0])
    with open(path, encoding="utf-8") as f:
        text = f.read()
    meta = dict(re.findall(r"<!--\s*(title|intent|here):\s*(.*?)\s*-->", text))
    current.update(num=num, title=meta.get("title", base))
    body = re.sub(r"<!--\s*(title|intent|here):.*?-->\n?", "", text)
    body = counts(body)
    check_words(body)
    body = expand(body)
    intent = expand(meta.get("intent", ""))
    chunks.append(dict(num=num, id=f"c{num}", title=meta.get("title", base), intent=intent, here=here(meta.get("here", "")), body=body))

# ---- the files index: every source file, with every place it is shown ----

src_files = sorted(glob.glob(os.path.join(ROOT, "src", "**", "*.rs"), recursive=True))
other = ["build.rs", "Cargo.toml", "Makefile", "tools/gen-ffi.sh", "skills/ph/SKILL.md", "docs/protocol.md"] + sorted(
    os.path.relpath(p, ROOT) for p in glob.glob(os.path.join(ROOT, "tools/runner/src/**/*.rs"), recursive=True))
titles = {c["num"]: c["title"] for c in chunks}


def file_rows(paths, required):
    rows = []
    for p in paths:
        rel = os.path.relpath(p, ROOT) if os.path.isabs(p) else p
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            n = f.read().count("\n")
        rs = refs.get(rel, [])
        if required and not rs and not os.environ.get("WALK_DRAFT"):
            fail(f"files index: {rel} is never shown in any chunk")
        links = " ".join(f'<a href="#{a}">{num}: {f"{x}-{y}" if x else "diff"}</a>' for num, a, x, y in rs)
        chunk_set = sorted({num for num, *_ in rs})
        where = ", ".join(f'<a href="#c{num}">{num}. {esc(titles.get(num, ""))}</a>' for num in chunk_set)
        rows.append(f"<tr><td><code>{esc(rel)}</code></td><td class=\"num\">{n}</td><td>{where}</td><td class=\"refs\">{links}</td></tr>")
    return "\n".join(rows)


files_html = (
    '<table class="files"><thead><tr><th>file</th><th>lines</th><th>chapters</th><th>every excerpt (chapter: lines)</th></tr></thead><tbody>'
    + file_rows(src_files, True) + '<tr class="sep"><td colspan="4">outside src/</td></tr>' + file_rows(other, False) + "</tbody></table>"
)

with open(os.path.join(SRC, "minis.html"), encoding="utf-8") as f:
    MINIS = dict(re.findall(r"<!-- (.+?) -->\n(<svg.*)", f.read()))
for t in MINIS:
    if t not in GLOSS:
        fail(f"minis.html: {t} is not in glossary.txt")
gloss_html = "<dl class=\"gloss\">" + "".join(
    f'<dt id="{gid(t)}">{esc(t)}</dt><dd>{expand(d)}{MINIS.get(t, "")}</dd>' for t, d in sorted(GLOSS.items(), key=lambda x: x[0].lower())) + "</dl>"

unused = [k for k in CAPS if k != "_meta" and k not in used_caps]

# ---- the page ----

commit = subprocess.run(["git", "-C", ROOT, "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
subject = subprocess.run(["git", "-C", ROOT, "log", "-1", "--format=%s"], capture_output=True, text=True).stdout.strip()
with open(os.path.join(SRC, "style.css"), encoding="utf-8") as f:
    css = f.read()
with open(os.path.join(SRC, "app.js"), encoding="utf-8") as f:
    js = f.read()

cards_html = ident_cards()
ident_check()

nav = "".join(f'<li><a href="#{c["id"]}"><span class="n">{c["num"]}</span>{esc(c["title"])}</a></li>' for c in chunks)
nav += '<li class="extra"><a href="#glossary">Glossary</a></li><li class="extra"><a href="#files">Files index</a></li>'
mapl = "".join(f'<li><a href="#{c["id"]}"><b>{c["num"]}. {esc(c["title"])}</b></a> {c["intent"]}</li>' for c in chunks)
body = "".join(
    f'<section class="chunk" id="{c["id"]}"><header class="chunk-head"><div><h2><span class="n">{c["num"]}</span>{esc(c["title"])}</h2>'
    f'<p class="intent">{c["intent"]}</p></div>{c["here"]}</header>{c["body"]}</section>'
    for c in chunks)

page = f"""<!DOCTYPE html>
<!-- Last built from 35ac0e2 (2026-12-23). Not kept current: the code has moved on, and make walkthrough stops at the first quote that is gone. -->
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>phactory: a walkthrough of the code</title>
<style>{css}</style>
</head>
<body>
<header class="top">
  <a class="brand" href="#top">phactory walkthrough</a>
  <span class="built">built from <code>{esc(commit)}</code> ({esc(subject)}); captures of {esc(CAPS["_meta"]["when"])}</span>
  <input id="q" type="search" placeholder="search this page" autocomplete="off">
  <a class="tb" href="#glossary">glossary</a>
  <a class="tb" href="#files">files</a>
  <button id="theme" class="tb" type="button">light / dark</button>
  <div id="results" hidden></div>
</header>
<nav class="side"><ol>{nav}</ol></nav>
<main id="top">
<section class="intro">
<h1>The phactory code, walked through</h1>
<p class="lead">This page explains the code of <code>ph</code>, a terminal multiplexer: a program that runs several programs in 1 terminal window and keeps them alive when you close it. It assumes you program. It does not assume you have looked inside a tool like this. Read chapters 1 to 3 in order; the rest can be read as needed.</p>
<h3>How to read this page</h3>
<ul>
<li><b>Code blocks</b> have a file path and line numbers on top. They are read from the source when the page is built, at commit <code>{esc(commit)}</code>. The page finds them by name and text, so the numbers are always those of that commit. If a function shown here is renamed, the build fails and says so.</li>
<li><b>Notes inside a code block</b> (plain text with a blue edge) are ours, not in the file. Each one is about the lines right under it; the numbers say which.</li>
<li><b>Dashed boxes marked "Rust"</b> explain a part of the language or its standard library, once, where the code first needs it. Later uses link to the glossary.</li>
<li><b>Blocks marked "captured"</b> are real output of <code>ph</code>. The command or keys that produced it are on top, and the line underneath says what you are looking at. The run's home folder is shown as <code>/Users/you</code>.</li>
<li><b>Captured screens</b> (dark) are what the client drew in its window: the script fed every byte the client printed into an emulator and wrote down the cells. The colours are the ones ph sent. The thin outline marks the cursor.</li>
<li><b>The small map</b> at the top right of most chapters shows the parts of the program. The lit boxes are the ones that chapter is about. <code>vt</code> is the terminal emulator.</li>
<li><b>Rainbow-coloured words</b>, and names in code with a rainbow line under them, open a card with more detail: a term from the glossary, or one of our functions or types with its signature and its own comment. Hover, click, or press Tab to reach one; Escape closes it. You can skip them all and still follow the text.</li>
<li><b>Words about the project.</b> The "owner" is the person this tool was built for. An "agent" is a coding assistant in a terminal (Claude Code, Codex); <code>phfake</code> is a small stand-in program that pretends to be one. An "ADR" (architecture decision record) is a short file saying what was decided and why, in <code>.github/adrs/</code>. "Phase 0" and "phase 1" are the first 2 build stages, and each has a log of things learned.</li>
</ul>
<p>To rebuild the page: <code>make walkthrough</code>. To capture the screens again first: <code>make build tools</code>, then <code>python3 docs/walkthrough-src/capture.py</code>.</p>
<h3>The chapters</h3>
<ol class="map">{mapl}</ol>
</section>
{body}
<section class="chunk" id="glossary"><header class="chunk-head"><div><h2>Glossary</h2><p class="intent">The terminal and Rust terms this page uses. Underlined terms anywhere on the page show their entry in a card.</p></div></header>{gloss_html}</section>
<section class="chunk" id="files"><header class="chunk-head"><div><h2>Files index</h2><p class="intent">Every file in <code>src/</code> with every place this page shows it; the build fails if one is missing, so this table is the proof that nothing was skipped. The test tools and docs follow.</p></div></header>{files_html}</section>
</main>
<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs><marker id="mini-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="6" markerHeight="6" orient="auto"><path d="M0,0 L10,5 L0,10 z"/></marker></defs></svg>
{cards_html}
<div id="card" role="dialog" aria-label="more detail" tabindex="-1" hidden></div>
<script>{js}</script>
</body>
</html>
"""

# Nothing private may reach the page.
host = subprocess.run(["hostname", "-s"], capture_output=True, text=True).stdout.strip()
user = os.environ.get("USER", "")
for bad in [b for b in [host, user, os.path.expanduser("~")] if b and len(b) > 2]:
    if bad.lower() in page.lower():
        i = page.lower().index(bad.lower())
        fail(f"the page contains a private value ({bad[:3]}...) near: {page[max(0, i - 60):i + 20]!r}")

if errors:
    print("build FAILED:", file=sys.stderr)
    for e in errors:
        print("  " + e, file=sys.stderr)
    sys.exit(1)
with open(OUT, "w", encoding="utf-8") as f:
    f.write(page)
print(f"wrote {os.path.relpath(OUT, ROOT)}: {len(chunks)} chunks, {counter[0]} excerpts, {len(used_caps)} captures used, {len(page) // 1024} KiB")
for w in warnings:
    print("  note: " + w)
if unused:
    print("captures not used:", ", ".join(unused))
