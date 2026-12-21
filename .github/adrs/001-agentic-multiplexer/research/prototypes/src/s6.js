/* ---------------------------------------------------------------------
   Scene 6: Projects, domains and groups
   --------------------------------------------------------------------- */
const DOM = { "price-svc": "shop", "webshop-ui": "shop", "basket-api": "shop", "shop-search": "shop", "infra-tf": "ops", "ci-cache": "ops", "deploy-bot": "ops", "notes": "personal", "tide-app": "personal", "tide-api": "personal", "paper-scan": "research", "reading-list": "research", "eval-suite": "research", "ledger-sync": "money", "budget-sheet": "money", "sailing-log": "personal" };
scene((() => {
  const OPTS = [
    { id: "none", label: "No groups, just tabs", rec: true,
    { id: "auto", label: "Grouped by project, automatically",
    { id: "autodom", label: "Grouped by domain, automatically",
    { id: "named", label: "Named groups you switch between",
  ];
  const TG = [
  ];
  function init(o, tg) {
    const S = {
      tabs: [
        { name: "webshop", panes: ["a1", "a2"], g: "work" }, { name: "infra", panes: ["a3", "a4"], g: "work" }, { name: "notes", panes: ["a5"], g: "side" },
        { name: "research", panes: ["a6", "a7"], g: "reading" }, { name: "tide", panes: ["a8", "a9"], g: "side" },
      ],
      at: 0, focus: "a1", log: [], sess: "main",
      P: {
        a1: { agent: "claude", proj: "price-svc", st: "working", body: K.cWork("add cache metrics", ["⏺ Update(src/price/metrics.ts)"]) },
        a2: { agent: "claude", proj: "webshop-ui", st: "idle", body: K.cIdle() },
        a3: { agent: "claude", proj: "infra-tf", st: "working", body: K.cWork("tidy the modules", ["⏺ Read(main.tf)"]) },
        a4: { agent: "shell", proj: "infra-tf", body: K.shell([]) },
        a6: { agent: "codex", proj: "paper-scan", st: "done", since: 0, body: K.xIdle() },
        a7: { agent: "claude", proj: "reading-list", st: "idle", body: K.cIdle() },
        a8: { agent: "claude", proj: "tide-app", st: "working", body: K.cWork("draw the tide chart", ["⏺ Update(src/chart.tsx)"]) },
        a9: { agent: "claude", proj: "tide-api", st: "idle", body: K.cIdle() },
      },
    };
    if (tg.size === "22") {
      const more = [["webshop", ["basket-api", "shop-search"]], ["infra", ["ci-cache", "deploy-bot"]], ["research", ["eval-suite"]], ["tide", ["sailing-log"]]];
      let k = 0;
      for (const [tn, projs] of more) { const tab = S.tabs.find(t => t.name === tn); for (const pr of projs) { const id = "b" + k++; S.P[id] = { agent: "claude", proj: pr, st: k % 3 ? "working" : "idle", body: K.cWork("keep going", []) }; tab.panes.push(id); } }
      S.tabs.push({ name: "ledger", panes: [], g: "side" }, { name: "evals", panes: [], g: "reading" });
      for (const [tn, projs] of [["ledger", ["ledger-sync", "budget-sheet", "ledger-sync"]], ["evals", ["eval-suite", "eval-suite", "paper-scan"]]]) { const tab = S.tabs.find(t => t.name === tn); for (const pr of projs) { const id = "b" + k++; S.P[id] = { agent: "claude", proj: pr, st: "working", body: K.cWork("keep going", []) }; tab.panes.push(id); } }
      S.P.b9 = Object.assign(S.P.b9 || {}, {});
    }
    return S;
  }
  const projRows = (filter, sel) => {
    const list = [["price-svc", "shop", "folder ~/Programming/shop", "3 live · 41 past", "2m"], ["webshop-ui", "shop", "folder ~/Programming/shop", "1 live · 28 past", "1h"], ["basket-api", "shop", "folder ~/Programming/shop", "0 live · 19 past", "4d"], ["shop-search", "shop", "folder ~/Programming/shop", "0 live · 6 past", "3w"],
      ["infra-tf", "ops", "remote: ops-team", "1 live · 22 past", "5m"], ["tide-app", "personal", "remote: you", "1 live · 9 past", "10m"], ["tide-api", "personal", "remote: you", "1 live · 3 past", "2h"], ["paper-scan", "research", "folder ~/Programming/research", "1 live · 7 past", "1h"]];
    return list.filter(r => !filter || r[1] === filter).map(r => ({ sel: r[0] === sel, cols: [col("▸", "dim", 1), col(esc(r[0]), "", 13), col("@" + esc(r[1] === "personal" && sel === "tide-api*" ? "sailing" : r[1]), "dom", 10), col(esc(r[2]), "dim", 28), col(esc(r[3]), "dim", 17), col(esc(r[4]), "dim", 4)] }));
  };
  function build(o, tg) {
    const steps = []; const at = (t, fn, cap) => steps.push({ t, fn, cap });
    const q = "@shop";
    for (let i = 1; i <= q.length; i++) at(4 + i * 0.1, S => { S.popup.query = q.slice(0, i); });
    const q2 = "@shop cache";
    for (let i = q.length + 1; i <= q2.length; i++) at(6.5 + (i - q.length) * 0.08, S => { S.popup.query = q2.slice(0, i); });
    at(7.2, S => { S.popup.rows = [{ sec: "sessions in @shop matching 'cache' (3)" },
      { sel: true, cols: [col(mark("working"), "", 2), col("price-svc", "", 13), col("add cache metrics", ""), col("live, tab 1", "dim", 12)] },
      { cols: [col(mark("idle"), "", 2), col("price-svc", "", 13), col("add a cache to the price lookup", ""), col("yesterday", "dim", 12)] },
      { cols: [col(GL.none, "dim", 2), col("basket-api", "", 13), col("why the basket cache goes stale on deploy", ""), col("9 Dec", "dim", 12)] }];
    at(11.5, S => { S.popup.rows = [{ sec: "projects" }, ...projRows("personal", "tide-api*")]; S.popup.foot = null; S.toast = "tide-api → @sailing (was @personal, from its git remote)"; });
    at(13.0, S => { S.popup = null; S.toast = null; });
    if (o === "autodom") {
    } else if (o === "auto") {
    } else if (o === "named") {
    } else {
    }
    return { dur: 19, init: () => init(o, tg), steps };
  }
  function render(S, o, tg) {
    const S2 = Object.assign({}, S);
    S2.tabs = S.tabs.map(t => {
      const fp = S.P[t.panes.includes(S.focus) ? S.focus : t.panes[0]];
      return Object.assign({}, t, { dom: fp ? DOM[fp.proj] || "" : "", head: fp ? (o === "autodom" ? "@" + (DOM[fp.proj] || "other") : fp.proj) : "", group: t.g });
    });
    let cfg = { mode: "ph", domOnTabs: tg.dom === "on", maxTabs: 99 };
    if (o === "auto" || o === "autodom") {
      const order = S2.tabs.map((t, i) => ({ t, i })).sort((a, b) => a.t.head.localeCompare(b.t.head) || a.i - b.i);
      const map = order.map(x => x.i); S2.tabs = order.map(x => x.t); S2.at = map.indexOf(S.at);
      cfg.autoGroups = true;
    }
    if (o === "named") {
      const g = S.grp || "work";
      cfg.group = g;
      const roll = name => { let best = "none"; S.tabs.filter(t => t.g === name).forEach(t => { const r = rollup(S, t); if (RANK[r] > RANK[best]) best = r; }); return best; };
      cfg.groupSwitch = ["work", "side", "reading"].map(n => ({ n, st: n !== g && ["blocked", "error", "done"].includes(roll(n)) ? roll(n) : null }));
    }
    return desk(term(S2, cfg), S);
  }
  return {
    id: "s6", short: "Projects, domains, groups", title: "Projects, domains and groups", adr: "ADR-001 sections 2 to 4",
    optLabel: "Group tabs", options: OPTS, toggles: TG, build, render,
  };
})());
