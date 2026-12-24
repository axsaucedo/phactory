// Where the text and the links are, in pixels of the page (CSS). For each line of
// each text its characters' left edges, so that the pager can select by letter.
(() => {
  const runs = [], blocks = new Map(), range = document.createRange();
  const blockOf = (e) => {
    while (e.parentElement && getComputedStyle(e).display.startsWith('inline')) e = e.parentElement;
    if (!blocks.has(e)) blocks.set(e, blocks.size + 1);
    return blocks.get(e);
  };
  const pen = document.createElement('canvas').getContext('2d'), fonts = new Map();
  const lettersOf = (font) => {
    if (!fonts.has(font)) fonts.set(font, new Map());
    const known = fonts.get(font);
    return (c) => {
      if (!known.has(c)) { pen.font = font; known.set(c, pen.measureText(c).width); }
      return known.get(c);
    };
  };
  const sx = scrollX, sy = scrollY;
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    const p = n.parentElement;
    if (!n.data.trim() || /^(SCRIPT|STYLE|TEXTAREA|NOSCRIPT)$/.test(p.tagName)) continue;
    range.selectNodeContents(n);
    const all = range.getClientRects();
    if (!all.length || getComputedStyle(p).visibility === 'hidden') continue;
    const block = blockOf(p);
    let run = null;
    const add = (c, from, to, r) => {
      if (!run || Math.abs(run.y - r.top - sy) > 2 || from + sx < run.xs[run.xs.length - 1] - 1) {
        run = { y: r.top + sy, h: r.height, text: '', xs: [from + sx], block };
        runs.push(run);
      }
      run.text += c;
      run.xs.push(to + sx);
    };
    // Asking for a letter costs 20 us, so we ask for words, and share the width of
    // one among its letters by how wide the font has them.
    const letters = lettersOf(getComputedStyle(p).font);
    for (const m of n.data.matchAll(/\s+|\S+/g)) {
      range.setStart(n, m.index); range.setEnd(n, m.index + m[0].length);
      const rects = range.getClientRects();
      if (!rects.length || !rects[0].width) continue;
      const word = /\s/.test(m[0]) ? [' '] : [...m[0]], r = rects[0];
      if (rects.length > 1) { // broken inside: letter by letter
        let i = m.index;
        for (const c of word) {
          range.setStart(n, i); range.setEnd(n, i += c.length);
          const r = range.getClientRects()[0];
          if (r && r.width) add(c, r.left, r.right, r);
        }
        continue;
      }
      const wide = word.map(letters), all = wide.reduce((a, w) => a + w, 0) || 1;
      let x = r.left;
      word.forEach((c, i) => add(c, x, x += r.width * wide[i] / all, r));
    }
  }
  const links = [];
  for (const a of document.querySelectorAll('a[href]'))
    for (const r of a.getClientRects()) links.push([r.left + sx, r.top + sy, r.width, r.height, a.getAttribute('href')]);
  const top = (e) => e.getBoundingClientRect().top + sy, anchors = [], headings = [];
  for (const h of document.querySelectorAll('h1,h2,h3,h4')) if (h.getClientRects().length) {
    headings.push(top(h));
    if (!h.id) anchors.push([h.textContent.toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replace(/ /g, '-'), top(h)]);
  }
  for (const e of document.querySelectorAll('[id]')) anchors.push([e.id, top(e)]);
  return JSON.stringify({ runs, links, anchors, headings, height: document.documentElement.scrollHeight });
})()
