/* ---------------------------------------------------------------------
   Scene 7: Temporary sessions and how sessions relate
   --------------------------------------------------------------------- */
scene((() => {
  const OPTS = [
    { id: "indent", label: "Indented in the popup list", rec: true,
    { id: "tree", label: "A small tree in the preview",
    { id: "crumb", label: "A breadcrumb on the pane",
  ];
  const TG = [{ id: "where", label: "Temporary sessions", short: "Temporary", values: [
  function init() {
    return {
      tabs: [{ name: "webshop", panes: ["p1"] }, { name: "infra", panes: ["p3"] }],
      at: 0, focus: "p1", log: [], sess: "main",
      P: {
        p1: { agent: "claude", proj: "price-svc", st: "idle", crumb: "price-svc › add cache metrics", body: K.cIdle(["dim|⏺ Cache metrics added.", ""]) },
        p3: { agent: "claude", proj: "infra-tf", st: "working", crumb: "infra-tf › tidy the modules", body: K.cWork("tidy the modules", ["⏺ Read(main.tf)"]) },
      },
    };
  }
  function family(S, o) {
    // rows for the go popup after promotion
    const promoted = S.promoted;
    const rows = [];
    const r = (st, name, what, when, depth, sel) => rows.push({ sel, cols: [col(mark(st), "", 2), col((depth ? "  ".repeat(depth - 1) + "└ " : "") + esc(name), "", o === "indent" ? 40 : 34), col(esc(what), "dim"), col(esc(when), "dim", 9)] });
    if (o === "indent") {
      rows.push({ sec: promoted ? "tide-tables · new project, from a brainstorm" : "temporary · outside any project" });
      r(S.P.t1.st, promoted ? "brainstorm: tide app for sailors" : "~ brainstorm: tide app for sailors", promoted ? "was temporary, promoted 10:51" : "wiped 28 Dec unless kept", "live", 1, true);
      r("done", "worker: compare tide data sources", "background, started by brainstorm", "finished", 2);
      r(S.P.t2.st, "draft the data model", "pane started by brainstorm", "live", 2);
      rows.push({ sec: "tide-app" });
      r("idle", "chart screen", "", "2 days", 1);
      if (S.P.t3) { rows.push({ sec: "temporary in price-svc" }); r(S.P.t3.st, "~ find the retry-bug session", "wiped 28 Dec unless kept · k keep · x wipe now", "live", 1); }
    } else {
      rows.push({ sec: "sessions matching 'tide'" });
      r(S.P.t1.st, "brainstorm: tide app for sailors", promoted ? "tide-tables" : "temporary", "live", 0, true);
      r("done", "worker: compare tide data sources", promoted ? "tide-tables" : "temporary", "finished", 0);
      r(S.P.t2.st, "draft the data model", promoted ? "tide-tables" : "temporary", "live", 0);
      r("idle", "chart screen", "tide-app", "2 days", 0);
      if (S.P.t3) r(S.P.t3.st, "~ find the retry-bug session", "temporary in price-svc", "live", 0);
    }
    return rows;
  }
  function treePreview(S) {
    const pr = S.promoted ? "tide-tables" : "~ scratch 1221-a";
    return `<div style="color:var(--t-dim);font-size:10.5px;text-transform:uppercase;letter-spacing:.06em">family</div>
<div class="ln">${esc(pr)}${S.promoted ? ' <span style="color:var(--t-dim)">(project since 10:51)</span>' : ""}</div>
<div class="ln">└ ${mark(S.P.t1.st)} brainstorm <span style="color:var(--t-focus)">◀ you are here</span></div>
<div class="ln">   ├ ${mark("done")} worker: compare tide data</div>
<div class="ln">   └ ${mark(S.P.t2.st)} draft the data model</div>
<div class="ln dim"> </div><div class="ln dim">started 10:44 from the popup</div><div class="ln dim">${S.promoted ? "promoted 10:51, folder moved to" : "folder"}</div><div class="ln dim">  ${S.promoted ? "~/Programming/tide-tables" : "~/.local/share/phactory/scratch/1221-a"}</div>`;
  }
  function build(o, tg) {
    const steps = []; const at = (t, fn, cap) => steps.push({ t, fn, cap });
    const both = tg.where === "both";
    at(3.0, S => {
      S.popup = null;
      S.tabs.push({ name: "~ brainstorm", panes: ["t1"] }); goTab(S, 2, "t1");
      S.P.t1 = { agent: "claude", proj: "scratch 1221-a", temp: "wiped 28 Dec unless kept", crumb: "~ scratch 1221-a › brainstorm", st: "working", body: K.cWork("help me think through a tide-table app for sailors", ["⏺ Let me start with who would use it and when."], "Brainstorming") };
    at(6.0, S => {
      S.P.t1.body = K.cWork("help me think through a tide-table app for sailors", ["⏺ Agent(compare tide data sources) · running in background", "⏺ Bash(ph spawn --split right -- claude \"draft the data model\")"], "Brainstorming");
      S.tabs[2].panes.push("t2");
      S.P.t2 = { agent: "claude", proj: "scratch 1221-a", temp: "with its parent", crumb: "~ scratch 1221-a › brainstorm › data model", st: "working", body: K.cWork("draft the data model", ["⏺ Write(model.md)"], "Modelling") };
    if (both) {
      at(9.0, S => { goTab(S, 0, "p1"); S.tabs[0].panes.push("t3"); S.focus = "t3"; S.P.t3 = { agent: "claude", proj: "price-svc", temp: "in price-svc · wiped 28 Dec", crumb: "price-svc › ~ find the retry-bug session", st: "working", body: K.cWork("find the session where we fixed the flaky retry", ["⏺ Bash(ph find \"flaky retry\" --json)"], "Searching") }; },
    }
    const tp = both ? 13 : 9.5;
    at(tp + 2, S => {
      S.popup = null; S.promoted = true;
      S.tabs[2].name = "tide-tables";
      for (const id of ["t1", "t2"]) { S.P[id].temp = null; S.P[id].proj = "tide-tables"; S.P[id].crumb = S.P[id].crumb.replace("~ scratch 1221-a", "tide-tables"); }
      S.toast = "moved scratch/1221-a → ~/Programming/tide-tables · 2 sessions and 1 worker now belong to tide-tables";
    at(tp + 4.5, S => { S.toast = null; S.popup = { title: "ᗣ go", query: "tide", rows: family(S, o), preview: o === "tree" ? treePreview(S) : null, count: "" }; },
    return { dur: both ? 25 : 18, init, steps };
  }
  return {
    id: "s7", short: "Temporary sessions, relations", title: "Temporary sessions and how sessions relate", adr: "ADR-001 sections 2 and 5",
    optLabel: "Show relations", options: OPTS, toggles: TG, build,
    render: (S, o) => desk(term(S, { mode: "ph", crumbs: o === "crumb" }), S),
  };
})());
