/* ---------------------------------------------------------------------
   Scene 5: What gets installed in my configuration
   --------------------------------------------------------------------- */
scene((() => {
  const OPTS = [
    { id: "none", label: "Nothing in agent settings", rec: true,
    { id: "plugin", label: "Hooks, as one script file",
    { id: "wrap", label: "A wrapper on PATH",
  ];
  function files(o, phase, removed) {
    const add = s => `<span class="add">${esc(s)}</span>`, del = s => `<span class="del">${esc(s)}</span>`, cm = s => `<span class="cm">${esc(s)}</span>`;
    const installed = phase === "after";
    const F = [];
    // .zshrc
    let z = cm(Z_BEFORE) + "\n";
    F.push({ fn: "~/.zshrc", tag: installed ? "1 line changed" : "", body: z + (installed ? "\n" + cm("# phactory sets PH_PANE in its panes, so they no longer attach to tmux.\n# When you stop using tmux, this line becomes: ph attach") : "") });
    // claude settings
    if (installed && o === "plugin") c += add('  "hooks": { "PermissionRequest": [ …yours…, { "hooks": [{ "type": "command",') + add('      "command": "~/.local/share/phactory/hook claude" }] } ],') + add('    …the same one line under PreToolUse, Stop, StopFailure, SessionStart } }');
    c += cm("}");
    F.push({ fn: "~/.claude/settings.json", tag: installed && o === "plugin" ? "5 entries added" : "unchanged", body: c, none: !(installed && o === "plugin") });
    // codex hooks
    let x = cm("{ …your existing Codex hooks… }");
    if (installed && o !== "none") x = cm('{ "hooks": [ …yours…,') + "\n" + add('  { "event": "permission_request", "command": "~/.local/share/phactory/hook codex" },') + add('  …the same line for session_start, stop, interrupt') + cm("] }") + "\n" + cm("Codex asks you to trust this once in /hooks.");
    F.push({ fn: "~/.codex/hooks.json", tag: installed && o !== "none" ? "4 entries added" : "unchanged", body: x, none: !(installed && o !== "none") });
    // ours
    let ours = installed ? (o === "none" ? add("~/.local/share/phactory/   the daemon's state, the session index, scratch folders") : o === "plugin" ? add("~/.local/share/phactory/hook     one small script: forwards the event to the socket, exits") + add("~/.local/share/phactory/         state, index, scratch") : add("~/.local/share/phactory/bin/claude   the wrapper, first on PATH inside phactory panes") + add("~/.local/share/phactory/hook        the hook it injects with --settings") + add("~/.local/share/phactory/            state, index, scratch")) : cm("(nothing yet)");
    F.push({ fn: "phactory's own files", tag: "", body: ours });
    // how to remove
    F.push({ fn: "How to remove it", tag: removed ? "done: back to before" : "", body: removed ? add(rm) : rm });
    return F;
  }
  function build(o) {
    const steps = [];
    return { dur: 10, init: () => ({ P: {}, tabs: [], log: [] }), steps };
  }
  function render(S, o) {
    const F = files(o, S.phase === "removed" ? "before" : S.phase, S.phase === "removed");
    return `<div class="files">${F.map(f => `<div class="file ${f.none ? "none" : ""}"><div class="fn"><span>${esc(f.fn)}</span><span>${esc(f.tag || "")}</span></div><pre>${f.body}</pre></div>`).join("")}</div>`;
  }
  return {
    id: "s5", short: "What gets installed", title: "What gets installed in my configuration", adr: "ADR-003 section 7",
    optLabel: "Install", options: OPTS, build, render,
  };
})());
