# /// script
# dependencies = ["markdown-it-py==4.0.0"]
# ///
# One Markdown file in, one HTML file out that needs nothing else: uv run --script tools/pages/build.py page.md page.html
# The tags it knows are at the top of pages.js. A mistake in the content stops it, and no page is written.
import html, pathlib, re, sys
from html.parser import HTMLParser
from markdown_it import MarkdownIt

HERE = pathlib.Path(__file__).resolve().parent
ROOT = next(p for p in HERE.parents if (p / ".git").exists())
OURS = {"review-page", "review-section", "review-card", "review-row", "code-notes"}
MARKDOWN = set("p h1 h2 h3 h4 ul ol li pre code em strong a blockquote br hr img".split())

def code(m):
    """The function named by <code-notes src item>, with its doc comment, cut from the source at build time."""
    lines, name = (ROOT / m[1]).read_text().split("\n"), m[2].split("::")[-1]
    at = [i for i, l in enumerate(lines) if re.match(rf"\s*(pub(\(\w+\))? )?(fn|struct|enum) {name}\b", l)]
    if len(at) != 1: sys.exit(f"{m[1]}: {len(at)} items named {name}")
    a = at[0]; pad = re.match(r"\s*", lines[a])[0]
    b = lines.index(pad + "}", a)
    while lines[a - 1].strip().startswith("///"): a -= 1
    body = [l.removeprefix(pad) for l in lines[a:b + 1]]
    for note in re.findall(r"^- `(.+?)`", m[3], re.M):
        if not any(l.strip().startswith(note) for l in body): sys.exit(f"{m[1]} {m[2]}: no line starts with {note}")
    return f'<code-notes src="{m[1]}" item="{m[2]}">\n\n```rust\n' + "\n".join(body) + f"\n```\n{m[3]}</code-notes>"

class Check(HTMLParser):
    """Reads the built page as a browser would, and stops at what a browser would hide without a word."""
    def __init__(self, page):
        super().__init__()
        self.open, self.ids, self.counts = [], set(), {}
        self.item, self.seen, self.text, self.picks = "", set(), "", False
        self.under = ""  # the "####" heading just closed: a list has to follow it, or the page shows a red box
        self.feed(page); self.close()
        if self.open: self.stop(f"<{self.open[-1]}> is not closed")

    def stop(self, what): sys.exit(f"{self.item or 'the page'}: {what}")

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if tag not in OURS | MARKDOWN: self.stop(f"<{tag}> is no tag of ours. Put it in backticks")
        if tag in ("br", "hr", "img"): return
        if self.under and tag not in ("ol", "ul"): self.stop(f'a list has to follow "#### {self.under}", with nothing between. Put a sentence of introduction above the heading')
        self.under = ""
        if tag in ("review-card", "review-row"):
            if self.item: self.stop(f"it is not closed before {attrs.get('id')}")
            self.item, self.seen = attrs.get("id") or "", set()
            if not self.item: self.stop(f"a {tag} has no id")
            if self.item in self.ids: self.stop("two items have this id")
            self.ids.add(self.item)
        self.open.append(tag); self.seen.add(tag); self.counts[tag] = self.counts.get(tag, 0) + 1
        if tag in ("h3", "h4", "li", "p"): self.text = ""

    def handle_endtag(self, tag):
        if not self.open or self.open[-1] != tag: self.stop(f"</{tag}> closes <{self.open[-1] if self.open else 'nothing'}>. Is an empty line missing before it, or a tag not closed?")
        self.open.pop(); text = self.text.strip()
        if tag == "h3" and not re.match(r"\w+\.\s+\S", text): self.stop(f'the title needs a short name, like "### 6. Title": {text}')
        if tag == "h4": self.picks = text == "Your pick"
        if tag == "h4" and self.item: self.under = text
        if tag == "li" and self.picks and not re.match(r"\[[\w-]+\]\s", text): self.stop(f'a pick needs an id, like "- [keep] Keep it": {text}')
        if tag == "ul": self.picks = False
        if tag in ("review-card", "review-row"):
            if "h3" not in self.seen: self.stop('it needs an empty line after its tag and then a line like "### 6. Title"')
            if self.under: self.stop(f'a list has to follow "#### {self.under}"')
            if tag == "review-card" and "blockquote" not in self.seen: self.stop('it needs a line like "> What we need from you"')
            self.item = ""

    def handle_data(self, data): self.text += data

src, out = map(pathlib.Path, sys.argv[1:])
text = re.sub(r'<code-notes src="(.+?)" item="(.+?)">(.*?)</code-notes>', code, src.read_text(), flags=re.S)
title = html.escape(re.search(r"^# (.+)", text, re.M)[1])
body = MarkdownIt("commonmark", {"html": True}).render(text)
found = Check(body).counts
out.parent.mkdir(parents=True, exist_ok=True)
out.write_text(f"""<!doctype html>
<html lang="en"><!-- Built by tools/pages/build.py from {src.name}. Change that file, not this one. -->
<head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>{title}</title>
<style>{(HERE / "pages.css").read_text()}</style></head>
<body>
{body}
<script>{(HERE / "pages.js").read_text()}</script>
</body></html>
""")
print(f"built {out}" + (f", {found['review-card']} open and {found.get('review-row', 0)} closed" if "review-card" in found else ""))
