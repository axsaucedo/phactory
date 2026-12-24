# /// script
# dependencies = ["playwright==1.65.2"]
# ///
# Drives a page in Firefox as the owner uses it: uv run --script tools/pages/test.py. The page is a small one of its own, whose
# content it changes the way we do.
# Never open its pages in an everyday browser: two files on disk can share one storage.
import json, pathlib, re, shutil, subprocess, sys, tempfile
from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
(ROOT / "tmp").mkdir(exist_ok=True)
T = pathlib.Path(tempfile.mkdtemp(prefix="pages-test-", dir=ROOT / "tmp"))
KEY = "phactory-review-2"
passed = 0

PAGE = """<review-page name="Demo" key="phactory-review-2" old="phactory-review" round="2">

# Demo, your review

> **News.** A line.

## Start here

1. Build it.
   ```sh
   make it
   ```

<review-section id="try" tick="I've tried it">

## To try

An intro.

<review-card id="one" was="0ld0ne:HASH1">

### 6. The first

> Try it.

Press [[C-a w]] or type `ph <name>`.

#### How to try it

1. Look.

</review-card>

<review-card id="two" was="0ldtw0:HASH2">

### 7. The second

> Pick one.

Two ways.

#### Your pick

- [both] Keep **both**
- [popup] Only [[C-a w]] (recommended)

It is quicker.

</review-card>

<review-card id="three">

### 8. The third

> Say something.

Only words.

</review-card>

</review-section>

<review-section id="answered" closed>

## Answered

<review-row id="gone" round="1">

### 9. An old one

**You:** Yes.

</review-row>

</review-section>

</review-page>
"""

NOTES = """# Code

Hover a line.

<code-notes src="SRC" item="Core::save">

- `let a` The first.
- `b(a)` The second.

</code-notes>
"""

def check(what, got, want=True):
    global passed
    if got != want: sys.exit(f"  FAILED {what}\n    got  {got!r}\n    want {want!r}")
    passed += 1

def build(text, stops=None):
    (T / "in.md").write_text(text)
    r = subprocess.run(["uv", "run", "-q", "--script", HERE / "build.py", T / "in.md", T / "page.html"], capture_output=True, text=True)
    if stops is None and r.returncode: sys.exit(r.stdout + r.stderr)
    if stops is not None: check(f"the build stops and says {stops!r}", (r.returncode != 0, stops in r.stderr), (True, True))

with sync_playwright() as p:
    firefox = p.firefox.launch(); errors = []
    def fresh():
        g = firefox.new_context().new_page(); g.on("pageerror", lambda e: errors.append(str(e))); return g
    page = fresh(); url = (T / "page.html").as_uri()
    card = lambda i: page.locator(f'[id="{i}"]')
    note = lambda i: card(i).locator(".say textarea")
    ticked = lambda *ids: [card(i).locator(".done").is_checked() for i in ids]
    earlier = lambda i: card(i).locator(".earlier p").all_text_contents()
    changed = lambda: page.locator(".is-changed").evaluate_all("l => l.map(c => c.id)")
    hashes = lambda: page.locator("review-card").evaluate_all("l => Object.fromEntries(l.map(c => [c.id, c.dataset.hash]))")
    def load():
        page.goto(url); page.wait_for_selector("html[data-ready]", state="attached")
        check("no mistakes in the content", page.evaluate("document.documentElement.dataset.ready"), "0")
    def start(state, old):
        page.evaluate("([k, s, o]) => { localStorage.setItem(k, s); localStorage.setItem('phactory-review', o); }", [KEY, json.dumps(state), json.dumps(old)]); load()
    def review():
        page.click("#copyall"); t = page.locator("dialog textarea").input_value(); page.click("dialog form button"); return t

    # 1. Answers from the page before this one: its ticks carry over by was=, everything else by the id.
    build(PAGE); load(); h = hashes(); text = PAGE.replace("HASH1", h["one"]).replace("HASH2", h["two"]); build(text)
    old = lambda **k: {"round": 2, "note": "", "n": "0", "title": "An old title", "section": "try", **k}
    start({"one": old(done="0ld0ne", seen="0ld0ne", wrong=True, note="two\nlines"), "two": old(done="0ldtw0", seen="0ldtw0", pick="both", earlier=[{"round": 1, "text": "from round 1"}]),
           "left": old(note="on a card that is gone", n="X", title="Left")}, {"gone": {"note": "on a row", "n": "9", "title": "An old one"}, "three": {"note": "first words", "n": "8", "title": "The third"}})
    check("ticks", ticked("one", "two", "three"), [True, True, False])
    check("nothing marked as changed", changed(), [])
    check("pick", card("two").locator("[value=both]").is_checked())
    check("comment and not right", [note("one").input_value(), card("one").locator(".wrong").get_attribute("aria-pressed")], ["two\nlines", "true"])
    check("earlier answers, read-only", [earlier(i) for i in ("two", "three", "gone")], [["from round 1"], ["first words"], ["on a row"]])
    check("progress", page.locator("#count").inner_text(), "2 of 3 done1 not right")
    check("a <name> in backticks is seen", "ph <name>" in card("one").inner_text())
    r = review()
    for part in ("Demo review, 2 of 3 done", "[x] 6. The first (one)\n    NOT RIGHT\n    new comment: two\n      lines", "    pick: Keep both\n    earlier, round 1: from round 1", "NO LONGER ON THE PAGE\n[ ] X. Left (left)"): check(f"the copy has {part[:30]!r}", part in r)

    # 2. Reorder, add, reword a quote: nothing moves. Reword a card: only that one asks again.
    one, two = (re.search(rf'<review-card id="{i}".*?</review-card>\n', text, re.S)[0] for i in ("one", "two"))
    new = '<review-card id="new">\n\n### 40. New\n\n> Try it.\n\nText.\n\n</review-card>\n'
    text = text.replace(one, "\0").replace(two, one).replace("\0", new + "\n" + two).replace("> Pick one.", "> Pick the one you like."); build(text); load()
    check("order", list(hashes()), ["new", "two", "one", "three"])
    check("ticks stay", [*ticked("new", "one", "two"), changed()], [False, True, True, []])
    text = text.replace("Two ways.", "There are two ways."); build(text); load()
    check("the reworded one asks again", [*ticked("one", "two"), changed()], [True, False, ["two"]])
    check("and keeps its pick", card("two").locator("[value=both]").is_checked())

    # 3. The next round: his words are read-only, once each, with an empty box under them.
    note("two").fill("said in round 2"); text = text.replace('round="2">\n\n# ', 'round="3">\n\n# '); build(text); load(); load()
    check("both rounds, once each", [earlier("two"), note("two").input_value()], [["from round 1", "said in round 2"], ""])
    note("two").fill("ne")  # Playwright types into a page behind another tab only where it has typed before
    tab = page.context.new_page(); tab.goto(url); tab.locator("#three .done").check()
    page.wait_for_function("document.querySelector('#three .done').checked")
    note("two").fill("new")
    state = page.evaluate("k => JSON.parse(localStorage.getItem(k))", KEY)
    check("two tabs keep both answers", [bool(state["three"]["done"]), state["two"]["note"]], [True, "new"]); tab.close()

    # 4. The buttons.
    page.click("[data-f=picks]"); check("decisions", page.locator("review-card:visible").count(), 1)
    page.click("[data-f=wrong]"); check("needs work", page.locator("review-card:visible").count(), 1)
    page.click("[data-f=todo]"); check("not done", page.locator("review-card:visible").count(), 2)
    page.click("[data-f=all]"); page.evaluate("scrollTo(0, 0)"); page.keyboard.press("n"); check("n goes to the first open card", page.evaluate("document.activeElement.id"), "new")
    check("the command has a Copy button", page.locator(".hero .cmd button").inner_text(), "Copy")

    # 5. A mistake in the content stops the build.
    for bad, says in [(text.replace("Only words.", "Type ph <name> here."), "three: <name> is no tag of ours"),
                      (text.replace("</review-card>", "", 1), "new: it is not closed before two"),
                      (text.replace('<review-card id="new">\n', '<review-card id="new">'), "new: it needs an empty line"),
                      (text.replace("Text.\n\n</review-card>", "Text.\n</review-card>"), "new: </review-card> closes <p>"),
                      (text.replace("- [popup]", "-"), "two: a pick needs an id"),
                      (text.replace("> Say something.", ""), "three: it needs a line like"),
                      (text.replace('id="new"', 'id="gone"'), "gone: two items have this id")]: build(bad, says)

    # 6. Code with notes.
    src = T / "a.rs"; src.write_text("impl Core {\n    /// Saves.\n    fn save(&self) {\n        let a = 1;\n        b(a);\n    }\n}\n")
    walk = NOTES.replace("SRC", str(src.relative_to(ROOT))); build(walk.replace("`b(a)`", "`c(a)`"), "no line starts with c(a)"); build(walk); load()
    page.locator(".noted").nth(1).hover(); check("the note shows", page.locator("#hover").inner_text(), "The second.")
    page.locator(".noted").nth(0).click(); page.keyboard.press("Escape"); check("Escape closes it", page.locator("#hover").is_visible(), False)
    check("no script errors", errors, []); firefox.close()
shutil.rmtree(T)
print(f"{passed} checks passed; {len(h)} open cards on its first page")
