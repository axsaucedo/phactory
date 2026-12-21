/* ---------------------------------------------------------------------
   Shared: who-needs-me list (used by the popup, the inbox, the sidebar)
   --------------------------------------------------------------------- */
function lifeOf(p) {
  if (p.st === "working" || p.st === "blocked" || p.st === "done" || p.st === "error") return "active";
  const m = p.lastMin || 0;
  return m < 60 ? "active" : m < 1440 ? "paused" : "dormant";
}
const ago = m => m < 60 ? m + "m" : m < 1440 ? Math.round(m / 60) + "h" : Math.round(m / 1440) + "d";
function waitList(S, opts) {
  opts = opts || {};
  const all = Object.entries(S.P).filter(([, p]) => p.agent !== "shell").map(([id, p]) => ({ id, p }));
  const secs = [];
  const by = f => all.filter(x => f(x.p));
  const ord = (a, b) => (a.p.since || 0) - (b.p.since || 0);
  const need = by(p => p.st === "blocked" && !p.snoozed).sort(ord);
  const err = by(p => p.st === "error");
  const done = by(p => p.st === "done" && !p.snoozed && !p.settled).sort(ord);
  const work = by(p => p.st === "working" && !p.settled);
  const rest = by(p => (p.st === "idle" || p.st === "unknown") && !p.settled);
  const shelf = by(p => p.snoozed || p.settled);
  secs.push(["needs you", need], ["error", err], ["done, not seen", done], ["working", work]);
  if (opts.life) {
    secs.push(["at rest: paused (idle 1 to 24 h)", rest.filter(x => lifeOf(x.p) !== "dormant")]);
    const dorm = rest.filter(x => lifeOf(x.p) === "dormant");
    secs.push(["dormant (idle over a day) · folded", dorm.length ? [{ fold: dorm.length }] : []]);
  } else secs.push(["idle", rest]);
  if (shelf.length) secs.push(["snoozed and settled", shelf]);
  return secs.filter(s => s[1].length);
}
function waitRows(S, opts) {
  const rows = [];
  for (const [name, items] of waitList(S, opts)) {
    rows.push({ sec: name + (items[0] && items[0].fold ? "" : " (" + items.length + ")") });
    for (const it of items) {
      if (it.fold) { rows.push({ cols: [col("+" + it.fold + " dormant sessions, folded", "dim")] }); continue; }
      if (opts.max && rows.length > opts.max) { if (!rows.more) { rows.push({ cols: [col("…", "dim")] }); rows.more = 1; } continue; }
      const p = it.p;
      const age = p.since !== undefined && (p.st === "blocked" || p.st === "done") ? fmt(S.T - p.since) : p.lastMin && p.st !== "working" ? ago(p.lastMin) : "";
      let what = p.st === "blocked" ? (p.kind || "") + (p.msg ? ": " + p.msg : "") : p.st === "error" ? (p.msg || "") : p.msg || p.task || "";
      if (p.snoozed) what = "snoozed until " + p.snoozed; if (p.settled) what = "settled: back when it needs you";
      if (p.quiet) what += " · quiet";
      const keys = opts.keys && p.st === "blocked" ? (p.kind === "permission" ? '<span style="color:var(--t-focus)">a</span> allow <span style="color:var(--t-focus)">d</span> deny' : '<span style="color:var(--t-focus)">1-3</span> answer') : opts.acts && !p.snoozed && !p.settled && (p.st === "done" || p.st === "idle") ? '<span style="color:var(--t-focus)">z</span> snooze <span style="color:var(--t-focus)">D</span> settle <span style="color:var(--t-focus)">q</span> quiet' : "";
      rows.push({ sel: S.sel === it.id, cols: [col(mark(p.st), "", 2), col(esc(p.proj), "", 14), col(esc(p.agent), "dim", 7), col(esc(what), "dim"), col(keys, "dim"), col(age, "dim", 5)] });
    }
  }
  return rows;
}
function sidebarHtml(S, opts) {
  let h = "";
  for (const [name, items] of waitList(S, opts)) {
    h += `<div class="sh">${esc(name.split(" (")[0])}</div>`;
    let n = 0;
    for (const it of items) {
      if (it.fold) { h += `<div class="row"><span class="x">+${it.fold} folded</span></div>`; continue; }
      if (++n > (opts.cap || 99)) { if (n === (opts.cap || 99) + 1) h += `<div class="row"><span class="x">+${items.length - opts.cap} more</span></div>`; continue; }
      const p = it.p; const age = p.since !== undefined && (p.st === "blocked" || p.st === "done") ? fmt(S.T - p.since) : p.lastMin ? ago(p.lastMin) : "";
      h += `<div class="row ${S.sel === it.id ? "sel" : ""}">${mark(p.st)}<span>${esc(p.proj)}</span><span class="x">${esc(p.st === "blocked" ? p.kind : "")} ${age}</span></div>`;
    }
  }
  return h;
}

/* ---------------------------------------------------------------------
   Scene 2: What interrupts me
   --------------------------------------------------------------------- */
scene((() => {
  const OPTS = [
    { id: "mark", label: "Mark always, interrupt rarely", rec: true,
    { id: "inbox", label: "Inbox, answering in place",
    { id: "sidebar", label: "Persistent sidebar of agents",
  ];
  const TG = [
  ];
  const EXTRA = [["ledger-sync", "claude"], ["fan-1", "claude"], ["fan-2", "claude"], ["fan-3", "claude"], ["fan-4", "codex"], ["fan-5", "claude"], ["img-resize", "claude"], ["search-rank", "codex"], ["docs-site", "claude"], ["cli-tools", "claude"], ["mail-filter", "claude"], ["tide-api", "claude"], ["sailing-log", "claude"], ["paper-notes", "claude"], ["budget-sheet", "claude"], ["ci-cache", "codex"], ["deploy-bot", "claude"], ["metrics-exp", "claude"], ["rss-reader", "claude"], ["photo-tag", "claude"], ["eval-suite", "claude"], ["sql-lint", "claude"], ["auth-proxy", "claude"]];
  const workBody = (prompt, w) => K.cWork(prompt, ["⏺ Read(src/index.ts)", "dim|  ⎿ Read 210 lines", "⏺ Update(src/index.ts)"], w || "Working");
  function init(o, tg) {
    const S = {
      tabs: [
        { name: "webshop", panes: ["p1", "p2"] }, { name: "infra", panes: ["p3", "p4"] }, { name: "notes", panes: ["p5"] },
        { name: "research", panes: ["p6", "p7"] }, { name: "tide", panes: ["p8"] },
      ],
      at: 0, focus: "p1", log: [], sess: "main", clock: "10:42",
      P: {
        p1: { agent: "claude", proj: "price-svc", st: "idle", caret: true, lastMin: 1, body: K.cIdle(["dim|⏺ Cache added. 14 tests pass.", "dim|"]) },
        p2: { agent: "claude", proj: "webshop-ui", st: "working", body: workBody("make the cart drawer keyboard friendly", "Refactoring"), task: "cart drawer keys" },
        p3: { agent: "claude", proj: "infra-tf", st: "working", body: workBody("apply the bucket plan", "Moseying"), task: "apply the bucket plan" },
        p4: { agent: "shell", proj: "infra-tf", body: K.shell(["dim|~/Programming/infra-tf ❯ terraform fmt", "main.tf"]) },
        p5: { agent: "claude", proj: "notes-site", st: "working", body: workBody("publish the tide draft", "Publishing"), task: "publish the tide draft" },
        p6: { agent: "codex", proj: "paper-scan", st: "working", body: K.xWork("summarise the three new papers", ["• Read papers/2026-12-*.pdf"]), task: "summarise papers" },
        p7: { agent: "claude", proj: "reading-list", st: "idle", lastMin: 190, body: K.cIdle(), task: "" },
        p8: { agent: "claude", proj: "tide-app", st: "working", body: workBody("sketch the tide chart screen", "Sketching"), task: "tide chart screen" },
      },
    };
    if (tg.n === "30") {
      const tabNames = ["ledger", "fan-out", "fan-out 2", "media", "docs", "sailing", "money", "ops", "reading", "evals"];
      let k = 0;
      tabNames.forEach((nm, ti) => {
        const panes = [];
        const per = ti < 3 ? 3 : 2;
        for (let j = 0; j < per && k < EXTRA.length; j++, k++) {
          const [proj, agent] = EXTRA[k]; const id = "q" + k;
          const idle = k % 3 === 2;
          S.P[id] = { agent, proj, st: idle ? "idle" : "working", lastMin: idle ? [20, 300, 2900, 5000, 90][k % 5] : 0, task: idle ? "" : "background task", body: agent === "codex" ? K.xWork("keep going", ["• Ran tests"]) : workBody("keep going") };
          panes.push(id);
        }
        if (panes.length) S.tabs.push({ name: nm, panes });
      });
    }
    return S;
  }
  function build(o, tg) {
    const steps = []; const at = (t, fn, cap) => steps.push({ t, fn, cap });
    const big = tg.n === "30";
    const st = (id, s, x) => S => { setSt(S, id, s, Object.assign({ since: S.now }, x || {})); if (s !== "working") notifyOrBurst(S, id); };
    function notifyOrBurst(S, id) { if (S.burstUntil && S.now < S.burstUntil) return; notify(S, id); }
    const held = o === "inbox";
    const prompt = "now add the cache metrics";
    for (let i = 1; i <= prompt.length; i++) at(0.3 + i * 0.04, S => { S.P.p1.typing = prompt.slice(0, i); });
    at(1.5, S => { S.P.p1.typing = ""; S.P.p1.st = "working"; S.P.p1.body = workBody(prompt, "Brewing"); });
    at(4.0, S => {
      S.P.p3.body = held
        ? ["user|> apply the bucket plan", "⏺ Bash(terraform apply tf.plan)", { box: "held", text: "permission held by phactory for the inbox" }, { box: "input" }]
        : K.cPerm("apply the bucket plan", ["⏺ Bash(terraform plan -out=tf.plan)", "dim|  ⎿ Plan: 2 to add, 1 to change"], "Bash command", "terraform apply tf.plan", "Apply the bucket plan");
      st("p3", "blocked", { kind: "permission", msg: "approve Bash: terraform apply tf.plan" })(S);
    if (big) at(7.5, S => {
      const ids = ["q1", "q3", "q0", "q20"];
      st("q1", "done")(S); st("q3", "done")(S);
      S.P.q0.body = K.cPerm("keep going", [], "Bash command", "npm run migrate", "Run the migration"); setSt(S, "q0", "blocked", { kind: "permission", msg: "approve Bash: npm run migrate", since: S.now });
      setSt(S, "q20", "blocked", { kind: "permission", msg: "approve Bash: python eval.py --all", since: S.now });
      S.banner = { at: S.now, icon: "tn", app: "terminal-notifier", title: "4 agents need you", sub: "ledger-sync, eval-suite and 2 more", body: "2 permissions, 2 finished" };
      S.burstUntil = S.now + 2;
    at(8.0, S => { S.P.p6.body = ["user|› summarise the three new papers", "• Wrote notes/papers-2026-12.md", "dim|  └ 3 summaries, 1,240 words", { box: "input", cx: true }]; st("p6", "done")(S); });
    at(9.0, S => {
      S.P.p2.body = held ? ["user|> make the cart drawer keyboard friendly", "⏺ Bash(npm run e2e)", { box: "held", text: "permission held by phactory for the inbox" }, { box: "input" }] : K.cPerm("make the cart drawer keyboard friendly", ["⏺ Update(src/cart/Drawer.tsx)"], "Bash command", "npm run e2e", "Run the browser tests");
      st("p2", "blocked", { kind: "permission", msg: "approve Bash: npm run e2e" })(S);
    // the response
    if (o === "mark" || o === "sidebar") {
      const sb = o === "sidebar";
      at(12.0, S => { S.hint = ""; S.P.p3.body = workBody("apply the bucket plan", "Applying"); setSt(S, "p3", "working"); }, "You read the real prompt in the pane and approve it there.");
      at(14.5, S => { S.hint = ""; S.P.p8.body = workBody("sketch the tide chart screen", "Drawing"); setSt(S, "p8", "working"); });
      at(17.0, S => { S.hint = ""; S.P.p2.body = workBody("make the cart drawer keyboard friendly", "Testing"); setSt(S, "p2", "working"); S.sel = null; });
    } else {
      at(12.5, S => { S.toast = "allowed: terraform apply tf.plan (infra-tf) · from the inbox"; S.P.p3.body = ["user|> apply the bucket plan", "⏺ Bash(terraform apply tf.plan)", "dim|  ⎿ allowed by you from phactory's inbox", "acc|✻ Applying… (esc to interrupt)", { box: "input" }]; setSt(S, "p3", "working"); S.sel = "p8"; },
      at(15.0, S => { S.P.p8.body = workBody("sketch the tide chart screen", "Drawing"); setSt(S, "p8", "working"); S.sel = "p2"; S.toast = "answered 1. Curve (tide-app)"; });
    }
    if (tg.acts === "on") {
    }
    return {
      dur: 25, init: () => init(o, tg), steps, hint: "Switch between 7 and 30 sessions to see what scales.",
      after: (S) => {
        if (S.toast && S.now && S.T - S.now > 2.2 && !S.keepToast) {}
        if (S.popupFn && S.popup) S.popup.rows = waitRows(S, { life: tg.life === "on", acts: tg.acts === "on", keys: o === "inbox", max: big ? 17 : 0 });
        for (const id in S.P) { const p = S.P[id]; if (p.body) for (const it of p.body) if (it && it.box === "held") it.text = "permission held by phactory for the inbox · the pane shows no prompt · " + fmt(S.T - p.since); }
      },
    };
  }
  return {
    id: "s2", short: "What interrupts me", title: "What interrupts me", adr: "ADR-003 section 3",
    optLabel: "Interrupt by", options: OPTS, toggles: TG, build,
    render: (S, o, tg) => desk(term(S, { mode: "ph", maxTabs: tg.n === "30" ? (o === "sidebar" ? 5 : 7) : 99, sidebar: o === "sidebar" ? sidebarHtml(S, { life: tg.life === "on", cap: 6 }) : null }), S),
  };
})());
