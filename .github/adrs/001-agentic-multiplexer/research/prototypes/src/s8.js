/* ---------------------------------------------------------------------
   Scene 8: A day in phactory (the recommended defaults strung together)
   --------------------------------------------------------------------- */
scene((() => {
  function init() {
    return {
      plain: ["dim|Last login: Mon Dec 21 08:57:12 on ttys000"], clock: "08:58",
      tabs: [{ name: "webshop", panes: ["p1", "p2"] }, { name: "infra", panes: ["p3", "p4"] }, { name: "notes", panes: ["p5"] }, { name: "research", panes: ["p6", "p7"] }, { name: "tide", panes: ["p8", "p9"] }],
      at: 0, focus: "p1", log: [], sess: "main",
      P: {
        p1: { agent: "claude", proj: "price-svc" }, p2: { agent: "claude", proj: "webshop-ui" }, p3: { agent: "claude", proj: "infra-tf" }, p4: { agent: "shell", proj: "infra-tf", body: K.shell([]) },
        p8: { agent: "claude", proj: "tide-app" }, p9: { agent: "claude", proj: "tide-api" },
      },
    };
  }
  function build() {
    const steps = []; const at = (t, fn, cap) => steps.push({ t, fn, cap });
    const type = (t0, id, text, done) => { for (let i = 1; i <= text.length; i++) at(t0 + i * 0.05, S => { S.P[id].typing = text.slice(0, i); }); at(t0 + text.length * 0.05 + 0.3, S => { S.P[id].typing = ""; done(S); }); return t0 + text.length * 0.05 + 0.3; };
    const agents = ["p1", "p2", "p3", "p6", "p7", "p8", "p9"];
    const cmd = "ph attach";
    for (let i = 1; i <= cmd.length; i++) at(1 + i * 0.12, S => { S.plain = ["dim|Last login: Mon Dec 21 08:57:12 on ttys000", "~ ❯ " + cmd.slice(0, i)]; });
    at(2.6, S => {
      S.plain = null;
      for (const id of agents) { const p = S.P[id]; p.st = "unknown"; p.body = ["dim|resuming: " + (p.agent === "codex" ? "codex resume 019b…" : "claude --resume " + id.replace("p", "a") + "1f…")]; }
      S.toast = "restored 5 tabs, 9 panes · resuming 7 agents";
    agents.forEach((id, k) => at(3.4 + k * 0.45, S => { const p = S.P[id]; p.st = "idle"; p.body = p.agent === "codex" ? K.xIdle() : K.cIdle(["dim|⏺ (resumed) Last time: " + ["cache added, 14 tests pass", "drawer focus fixed", "plan written to tf.plan", "", "3 papers summarised", "reading list sorted", "chart sketch done", "API stubs in place"][k] + ".", ""]); }));
    // work
    let t = type(10, "p1", "add metrics for the cache hit rate", S => { S.P.p1.body = K.cWork("add metrics for the cache hit rate", ["⏺ Read(src/price/cache.ts)"], "Brewing"); S.P.p1.st = "working"; });
    t = type(14.5, "p3", "apply the bucket plan", S => { S.P.p3.body = K.cWork("apply the bucket plan", ["⏺ Read(tf.plan)"], "Moseying"); S.P.p3.st = "working"; });
    type(18.5, "p2", "make the cart drawer keyboard friendly", S => { S.P.p2.body = K.cWork("make the cart drawer keyboard friendly", ["⏺ Read(src/cart/Drawer.tsx)"], "Refactoring"); S.P.p2.st = "working"; });
    // interruption
    at(38, S => { goTab(S, 1, "p3"); S.hint = '<span class="k">^a n</span> → infra-tf, waiting 0:08 (1 of 1)'; }, "<b>^a n</b> takes you there.");
    at(44, S => { goTab(S, 0, "p1"); S.hint = '<span class="k">^a -</span> back to where you were'; }, "<b>^a -</b> returns you to where you were.");
    at(46, S => { S.hint = ""; });
    // find an old session
    const q = "flaky retry";
    for (let i = 1; i <= q.length; i++) at(64 + i * 0.12, S => { S.popup.query = q.slice(0, i); });
      { sel: true, cols: [col(GL.none, "dim", 2), col("basket-api", "", 12), col("why the checkout retry is flaky", "", 34), col("17 Dec", "dim", 7)] },
      { cols: [col("", "", 2), col("", "", 12), col('… "the retry is <b>flaky</b> because the timeout is shorter than…"', "dim")] },
      { cols: [col(GL.none, "dim", 2), col("price-svc", "", 12), col("retry budget for the price client", "", 34), col("2 Dec", "dim", 7)] },
      { cols: [col(GL.none, "dim", 2), col("~ temp", "", 12), col("look for the flaky retry session", "", 34), col("wiped", "dim", 7)] }];
    at(70, S => { S.popup = null; S.tabs.push({ name: "basket-api", panes: ["r1"] }); S.P.r1 = { agent: "claude", proj: "basket-api", st: "unknown", body: ["dim|resuming: claude --resume 4f2a…"] }; goTab(S, 5, "r1"); }, "<b>enter</b> resumes it in a new tab, in its own folder.");
    at(71.2, S => { S.P.r1.st = "idle"; S.P.r1.body = K.cIdle(["dim|⏺ (resumed) Fixed: the timeout is now twice the backoff. Merged.", ""]); });
    type(73, "r1", "same bug in price-svc's client? check and tell me", S => { S.P.r1.body = K.cWork("same bug in price-svc's client? check and tell me", ["⏺ Read(../price-svc/src/client.ts)"], "Comparing"); S.P.r1.st = "working"; });
    at(84, S => { S.P.r1.body = K.cDone("same bug in price-svc's client? check and tell me", ["⏺ Read(../price-svc/src/client.ts)"], "Same pattern there; a two-line fix. Want me to make it?"); setSt(S, "r1", "idle"); }, "It answers while you watch.");
    // temp session
    at(97, S => { S.popup = null; S.tabs.push({ name: "~ idea", panes: ["s1"] }); S.P.s1 = { agent: "claude", proj: "scratch 1221-b", temp: "wiped 28 Dec unless kept", st: "idle", caret: true, body: K.cIdle() }; goTab(S, 6, "s1"); });
    type(98, "s1", "a small app to log sailing trips: what is the smallest useful version?", S => { S.P.s1.body = K.cWork("a small app to log sailing trips: what is the smallest useful version?", ["⏺ Thinking about who logs a trip, and when."], "Brainstorming"); S.P.s1.st = "working"; });
    at(121, S => { S.toast = null; });
  }
  function render(S) {
    if (S.plain) return `<div class="win"><div class="chrome"><i></i><i></i><i></i><span>Ghostty</span></div><div class="term" style="padding:10px 12px;justify-content:flex-start">${S.plain.map(x => rItem(x)).join("")}<span class="caret">▌</span></div></div>`;
    return desk(term(S, { mode: "ph" }), S);
  }
  return {
    id: "s8", short: "A day in phactory", title: "A day in phactory", adr: "the recommended defaults together",
    build, render,
  };
})());
