/* ---------------------------------------------------------------------
   Scene 3: How a notification reaches me
   --------------------------------------------------------------------- */
scene((() => {
  const OPTS = [
    { id: "tn", label: "terminal-notifier", rec: true,
    { id: "app", label: "A small signed helper app",
    { id: "mark", label: "In-terminal mark only",
    { id: "phone", label: "A phone message",
  ];
  function init() {
    return {
      tabs: [{ name: "webshop", panes: ["p1", "p2"] }, { name: "infra", panes: ["p3"] }, { name: "notes", panes: ["p5"] }],
      at: 0, focus: "p1", log: [], sess: "main", front: "browser",
      P: {
        p1: { agent: "claude", proj: "price-svc", st: "working", body: K.cWork("add cache metrics", ["⏺ Update(src/price/metrics.ts)"], "Brewing") },
        p2: { agent: "claude", proj: "webshop-ui", st: "idle", body: K.cIdle() },
        p3: { agent: "claude", proj: "infra-tf", st: "working", body: K.cWork("apply the bucket plan", ["⏺ Read(tf.plan)"], "Moseying") },
        p5: { agent: "claude", proj: "notes-site", st: "idle", body: K.cIdle() },
      },
    };
  }
  function build(o) {
    const steps = []; const at = (t, fn, cap) => steps.push({ t, fn, cap });
    at(1.5, S => {
      S.P.p3.body = K.cPerm("apply the bucket plan", ["⏺ Read(tf.plan)"], "Bash command", "terraform apply tf.plan", "Apply the bucket plan");
      setSt(S, "p3", "blocked", { kind: "permission", msg: "approve Bash: terraform apply tf.plan", since: S.now });
      if (o === "tn") S.banner = { at: S.now, dur: 4, icon: "tn", app: "terminal-notifier", title: "infra-tf needs a permission", sub: "phactory · tab 2 · claude", body: "approve Bash: terraform apply tf.plan" };
      if (o === "app") S.banner = { at: S.now, dur: 4, icon: "ph", app: "phactory", title: "infra-tf needs a permission", sub: "tab 2 · claude · waiting since 10:42", body: "approve Bash: terraform apply tf.plan", acts: ["Show", "Snooze 1 h"] };
      if (o === "mark") S.bounce = S.now;
    if (o === "phone") {
      at(7.0, S => { S.front = "ghostty"; goTab(S, 1, "p3"); }, "You come back to the desk and press <b>^a n</b>.");
      return { dur: 11, init, steps };
    }
    at(3.8, S => { S.cursor = o === "mark" ? "dock" : "banner"; }, o === "mark" ? "You notice the dock icon and click Ghostty." : "You click the banner.");
    at(4.4, S => { S.click = S.now; });
    at(5.0, S => { S.click = false; S.cursor = null; S.front = "ghostty"; if (o !== "mark") goTab(S, 1, "p3"); S.bounce = false; S.banner = null; },
    at(8.0, S => { S.hint = ""; S.P.p3.body = K.cWork("apply the bucket plan", ["⏺ Bash(terraform apply tf.plan)"], "Applying"); setSt(S, "p3", "working"); }, "You read the prompt in the pane and approve it.");
    return { dur: 10, init, steps };
  }
  function render(S, o) {
    const front = S.front === "ghostty";
    const other = `<div class="otherapp" style="${front ? "z-index:1;opacity:.0" : ""}"><div class="bar">◀ ▶ &nbsp; a long article about tides and harbours</div><div class="pg"><b style="color:var(--fg)">Why the tide is late in narrow harbours</b><div style="width:92%"></div><div style="width:85%"></div><div style="width:88%"></div><div style="width:60%"></div><div style="width:90%"></div><div style="width:76%"></div></div></div>`;
    const dock = `<div class="dock"><i style="background:#3b7ddd">◎</i><i class="${S.bounce ? "bounce" : ""}" style="background:#222;${S.bounce ? "animation-delay:-" + (S.T - S.bounce).toFixed(2) + "s" : ""}">👻${S.bounce ? '<span class="bd">1</span>' : ""}</i><i style="background:#999">✉</i>${o === "app" ? '<i style="background:#0a7fc0">ᗣ</i>' : ""}</div>`;
    let cur = "";
    if (S.cursor === "banner") cur = `<div class="cursor ${S.click ? "click" : ""}" style="right:180px;top:44px;--d:-${S.click ? (S.T - S.click).toFixed(2) : 0}s"></div>`;
    if (S.cursor === "dock") cur = `<div class="cursor ${S.click ? "click" : ""}" style="left:50%;bottom:20px;--d:-${S.click ? (S.T - S.click).toFixed(2) : 0}s"></div>`;
    let phone = "";
    if (o === "phone") phone = `<div class="phone"><div class="scr"><div class="clock">10:43</div>${S.phone && !S.phone.gone ? `<div class="note" style="animation-delay:-${(S.T - S.phone.at).toFixed(2)}s"><div class="a">ntfy · phactory</div><b>${esc(S.phone.title)}</b><div>${esc(S.phone.body)}</div></div>` : S.phone && S.phone.gone ? '<div class="note" style="opacity:.6"><div class="a">ntfy · phactory</div>withdrawn: you answered at the desk</div>' : ""}</div></div>`;
    return desk(`<div style="position:relative;z-index:${front ? 5 : 2}">${term(S, { mode: "ph" })}</div>` + other + dock + cur + phone, S);
  }
  return {
    id: "s3", short: "How a notification reaches me", title: "How a notification reaches me", adr: "ADR-003 section 4",
    optLabel: "Delivered by", options: OPTS, build, render,
  };
})());
