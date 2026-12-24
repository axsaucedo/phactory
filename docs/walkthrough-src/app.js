// The page's few behaviours: theme, steppers, the current chunk in the
// side navigation, and a search over the page's text. No libraries.
(function () {
  var root = document.documentElement;
  var saved = null;
  try { saved = localStorage.getItem("ph-walk-theme"); } catch (e) {}
  if (saved) root.setAttribute("data-theme", saved);
  document.getElementById("theme").addEventListener("click", function () {
    var dark = root.getAttribute("data-theme") === "dark" ||
      (!root.getAttribute("data-theme") && matchMedia("(prefers-color-scheme: dark)").matches);
    var next = dark ? "light" : "dark";
    root.setAttribute("data-theme", next);
    try { localStorage.setItem("ph-walk-theme", next); } catch (e) {}
  });

  // Steppers: a diagram whose parts carry data-s, and one .step per number.
  document.querySelectorAll(".stepper").forEach(function (box) {
    var steps = box.querySelectorAll(".step");
    var n = steps.length, i = 0;
    var pos = box.querySelector(".pos");
    function show(k) {
      i = Math.max(0, Math.min(n - 1, k));
      steps.forEach(function (s, j) { s.classList.toggle("on", j === i); });
      box.querySelectorAll("[data-s]").forEach(function (el) {
        if (el.classList.contains("step")) return;
        var on = el.getAttribute("data-s").split(" ").indexOf(String(i + 1)) >= 0;
        el.classList.toggle("on", on);
      });
      pos.textContent = "step " + (i + 1) + " of " + n;
      box.querySelector(".prev").disabled = i === 0;
      box.querySelector(".next").disabled = i === n - 1;
    }
    box.querySelector(".next").addEventListener("click", function () { show(i + 1); });
    box.querySelector(".prev").addEventListener("click", function () { show(i - 1); });
    box.querySelectorAll("[data-s]").forEach(function (el) {
      if (el.classList.contains("step")) return;
      el.style.cursor = "pointer";
      el.addEventListener("click", function () { show(parseInt(el.getAttribute("data-s").split(" ")[0], 10) - 1); });
    });
    show(0);
  });

  // The chunk in view is marked in the side navigation.
  var links = {};
  document.querySelectorAll(".side a").forEach(function (a) { links[a.getAttribute("href").slice(1)] = a; });
  var io = new IntersectionObserver(function (es) {
    es.forEach(function (e) {
      if (e.isIntersecting && links[e.target.id]) {
        Object.keys(links).forEach(function (k) { links[k].classList.remove("cur"); });
        links[e.target.id].classList.add("cur");
      }
    });
  }, { rootMargin: "-50px 0px -70% 0px" });
  document.querySelectorAll("section.chunk").forEach(function (s) { io.observe(s); });

  // Hover cards: a glossary entry for a.g, a <template> for data-card. One
  // card at a time; it stays while the pointer is on it, or once clicked.
  var card = document.getElementById("card"), owner = null, pinned = false, timer = 0, quiet = false;
  function fill(el) {
    var id = el.getAttribute("data-card") || el.getAttribute("href").slice(1), src = document.getElementById(id);
    if (!src) return false;
    card.textContent = "";
    if (src.tagName === "TEMPLATE") card.appendChild(src.content.cloneNode(true));
    else {
      var h = document.createElement("h6");
      h.textContent = src.textContent;
      card.appendChild(h);
      Array.prototype.forEach.call(src.nextElementSibling.cloneNode(true).childNodes, function (n) { card.appendChild(n.cloneNode(true)); });
      var p = document.createElement("p"), a = document.createElement("a");
      p.className = "where"; a.href = "#" + id; a.textContent = "in the glossary";
      p.appendChild(a); card.appendChild(p);
    }
    card.scrollTop = 0;
    return true;
  }
  function place() {
    var r = owner.getClientRects()[0], gap = 6, top = 54, vh = window.innerHeight, vw = document.documentElement.clientWidth;
    if (!r || r.bottom < top || r.top > vh) { hide(); return; }
    var below = vh - r.bottom - gap - 8, above = r.top - gap - top;
    card.style.maxHeight = "none";
    var down = card.offsetHeight <= below || below >= above;
    card.style.maxHeight = Math.max(80, down ? below : above) + "px";
    card.style.left = Math.max(8, Math.min(r.left, vw - card.offsetWidth - 8)) + "px";
    card.style.top = (down ? r.bottom + gap : r.top - gap - card.offsetHeight) + "px";
  }
  function show(el, pin) {
    clearTimeout(timer);
    if (owner !== el || card.hidden) { if (!fill(el)) return; owner = el; pinned = false; card.hidden = false; place(); }
    pinned = pinned || pin;
  }
  function hide() { clearTimeout(timer); card.hidden = true; owner = null; pinned = false; }
  function trigger(e) { return e.target.closest && e.target.closest("a.g, [data-card]"); }
  document.addEventListener("mouseover", function (e) {
    var t = trigger(e);
    if (card.contains(e.target) || (t && t === owner)) { clearTimeout(timer); return; }
    if (pinned) return;
    clearTimeout(timer);
    if (t) timer = setTimeout(function () { show(t, false); }, 180);
    else if (!card.hidden) timer = setTimeout(hide, 300);
  });
  document.addEventListener("focusin", function (e) {
    var t = trigger(e);
    if (quiet) return;
    if (t && !card.contains(t) && t.matches(":focus-visible")) show(t, false);
    else if (!t && !card.contains(e.target)) hide();
  });
  document.addEventListener("click", function (e) {
    var t = trigger(e);
    if (card.contains(e.target)) {
      if (t) { e.preventDefault(); fill(t); place(); }
      else if (e.target.closest("a")) setTimeout(hide, 0);
    } else if (t) { e.preventDefault(); show(t, true); }
    else hide();
  });
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape" && !card.hidden) { var o = owner, inside = card.contains(document.activeElement); hide(); if (inside) { quiet = true; o.focus(); quiet = false; } }
    else if (e.key === "Enter" && trigger(e) && !card.contains(e.target)) { e.preventDefault(); show(trigger(e), true); card.focus(); }
  });
  window.addEventListener("scroll", function () { if (!card.hidden) place(); }, { passive: true });
  window.addEventListener("resize", hide);

  // Search: headings, prose, captions and glossary entries that contain the words.
  var q = document.getElementById("q"), out = document.getElementById("results");
  var items = [];
  document.querySelectorAll("main h2, main h3, main h4, main h5, main p, main li, main dt, main dd, main td, main figcaption, main .code-head .path").forEach(function (el) {
    var host = el.closest("[id]");
    var chunk = el.closest("section.chunk, section.intro");
    var title = chunk ? (chunk.querySelector("h2, h1") || {}).textContent || "" : "";
    if (host) items.push({ el: el, id: host.id, text: el.textContent.replace(/\s+/g, " ").trim(), chunk: title.trim() });
  });
  function esc(s) { return s.replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  q.addEventListener("input", function () {
    var v = q.value.trim().toLowerCase();
    if (v.length < 2) { out.hidden = true; return; }
    var words = v.split(/\s+/), hits = [];
    for (var k = 0; k < items.length && hits.length < 40; k++) {
      var t = items[k].text.toLowerCase();
      if (words.every(function (w) { return t.indexOf(w) >= 0; })) hits.push(items[k]);
    }
    out.innerHTML = hits.length ? hits.map(function (h, j) {
      var t = h.text, at = t.toLowerCase().indexOf(words[0]);
      var snip = t.slice(Math.max(0, at - 50), at + 90);
      return '<a href="#' + h.id + '" data-k="' + j + '"><b>' + esc(h.chunk.slice(0, 40)) + "</b>" + esc(snip) + "</a>";
    }).join("") : '<a>nothing found</a>';
    out.hidden = false;
    out.querySelectorAll("a[data-k]").forEach(function (a) {
      a.addEventListener("click", function () {
        var h = hits[parseInt(a.getAttribute("data-k"), 10)];
        out.hidden = true;
        var d = h.el.closest("details");
        if (d) d.open = true;
        setTimeout(function () { h.el.scrollIntoView({ block: "center" }); h.el.style.background = "var(--hl)"; setTimeout(function () { h.el.style.background = ""; }, 1800); }, 0);
      });
    });
  });
  q.addEventListener("keydown", function (e) { if (e.key === "Escape") { out.hidden = true; q.blur(); } });
  document.addEventListener("click", function (e) { if (!out.contains(e.target) && e.target !== q) out.hidden = true; });
})();
