#!/usr/bin/env python3
"""The smallest notification decision for phactory, and a replay of a real day through it.

One function, step(), takes the current memory and one input, and returns the new memory and what to do:
    ("post", pane, title, body)   show or replace this pane's one banner
    ("clear", pane)               withdraw it (the pane was focused, or its state moved on)

Inputs are dicts with a "t" (seconds):
    {"t", "pane", "state", "kind", "msg", "project", "child"}   a pane changed state (the six ADR-003 states)
    {"t", "focus": pane or None, "front": bool}                  the client's focused pane, and whether the terminal is frontmost
    {"t", "tick": True}                                          time passed (grace periods end on ticks)

Rules are a plain dict so a rule set is one line in the replay table.

    python3 decide.py replay <passive.jsonl>    banners per day under each rule set, from a real recording
"""
import json
import sys
from datetime import datetime

NOTIFY = {"blocked", "done", "error"}

RULES = {
    # name: (notify on, blocked grace s, done grace s, done only after a run of at least s, cap per 10 min,
    #        skip children, suppress when focused and front, quiet hours (start, end) or None)
    "every change": dict(on=NOTIFY, grace_blocked=0, grace_done=0, min_run=0, cap=None, skip_child=False, focus=False, quiet=None),
    "today": dict(on={"blocked", "done"}, grace_blocked=6, grace_done=60, min_run=0, cap=None, skip_child=True, focus=False, quiet=None),
    "+ no children": dict(on=NOTIFY, grace_blocked=0, grace_done=0, min_run=0, cap=None, skip_child=True, focus=False, quiet=None),
    "+ grace 6s / 2s": dict(on=NOTIFY, grace_blocked=6, grace_done=2, min_run=0, cap=None, skip_child=True, focus=False, quiet=None),
    "+ done only after 2 min work": dict(on=NOTIFY, grace_blocked=6, grace_done=2, min_run=120, cap=None, skip_child=True, focus=False, quiet=None),
    "+ cap 3 per 10 min": dict(on=NOTIFY, grace_blocked=6, grace_done=2, min_run=120, cap=3, skip_child=True, focus=False, quiet=None),
    "blocked and error only": dict(on={"blocked", "error"}, grace_blocked=6, grace_done=2, min_run=120, cap=3, skip_child=True, focus=False, quiet=None),
}


def new_memory():
    # per pane: state, since, run_start, pending (due time) and shown (banner up); plus focus and the cap window
    return {"panes": {}, "focus": None, "front": False, "sent": [], "muted": set()}


def _due(rules, p):
    if p["state"] == "blocked":
        return p["since"] + rules["grace_blocked"]
    if p["state"] == "done":
        return p["since"] + rules["grace_done"]
    return p["since"]


def _looking(m, rules, pane):
    return rules["focus"] and m["front"] and m["focus"] == pane


def _quiet(rules, t):
    if not rules["quiet"]:
        return False
    h = datetime.fromtimestamp(t).hour
    a, b = rules["quiet"]
    return h >= a or h < b if a > b else a <= h < b


def _text(p):
    title = f"{p['project']}: " + {"blocked": "needs you", "done": "finished", "error": "error"}[p["state"]]
    body = (f"{p['kind']}: " if p.get("kind") else "") + (p.get("msg") or "")
    return title, body.strip()


def step(rules, m, ev):
    out = []
    t = ev["t"]
    if "focus" in ev:
        m["focus"], m["front"] = ev["focus"], ev["front"]
        p = m["panes"].get(ev["focus"])
        if p and _looking(m, rules, ev["focus"]):
            p["pending"] = None
            if p.get("shown"):
                p["shown"] = False
                out.append(("clear", ev["focus"]))
            if p["state"] in ("done", "error"):
                p["state"] = "idle"  # seen
    elif "state" in ev:
        pane = ev["pane"]
        p = m["panes"].setdefault(pane, {"state": "unknown", "since": t, "run_start": None, "pending": None, "shown": False})
        old = p["state"]
        if ev["state"] == old and ev.get("msg") == p.get("msg"):
            return m, out
        if ev["state"] == "working" and old != "working":
            p["run_start"] = p["run_start"] if old == "blocked" else t  # a permission inside a turn is one run
        p.update(state=ev["state"], since=t, kind=ev.get("kind"), msg=ev.get("msg"),
                 project=ev.get("project") or "?", child=ev.get("child", False), pending=None)
        if p["shown"] and ev["state"] not in NOTIFY:
            p["shown"] = False
            out.append(("clear", pane))  # the state moved on: a stale banner is worse than none
        wanted = ev["state"] in rules["on"]
        if ev["state"] == "done" and rules["min_run"] and (t - (p["run_start"] or t)) < rules["min_run"]:
            wanted = False
        if p["child"] and rules["skip_child"]:
            wanted = False
        if p["project"] in m["muted"]:
            wanted = False
        if wanted:
            p["pending"] = _due(rules, p)
    # any input moves time on: post what has waited out its grace
    for pane, p in m["panes"].items():
        if p["pending"] is not None and p["pending"] <= t:
            p["pending"] = None
            if _looking(m, rules, pane) or _quiet(rules, t):
                continue
            m["sent"] = [s for s in m["sent"] if s > t - 600]
            if rules["cap"] and len(m["sent"]) >= rules["cap"]:
                continue  # still marked on the tab bar and in the list; just not a banner
            m["sent"].append(t)
            p["shown"] = True
            out.append(("post", pane) + _text(p))
    return m, out


# ---- replay of the passive recording (Claude Code session files, one line per change) ----

def load_passive(path):
    """Claude session-file status per process -> pane state events. busy and shell -> working, waiting -> blocked,
    idle after work -> done (unseen), process gone -> idle. sdk-cli entrypoints are child `claude -p` runs."""
    evs, last = [], {}
    for line in open(path):
        r = json.loads(line)
        if r["src"] != "claude_session":
            continue
        status, entry, pane, alive = r["value"].split("|")
        key = r["key"]
        prev = last.get(key)
        if alive == "alive=False":
            st = "idle"
        elif status in ("busy", "shell"):
            st = "working"
        elif status == "waiting":
            st = "blocked"
        elif status == "idle":
            st = "done" if prev in ("working", "blocked") else "idle"
        else:
            st = "unknown"
        last[key] = st
        evs.append({"t": r["ts"], "pane": key, "state": st, "project": pane or key, "child": entry != "cli"})
    return evs


def replay_with_ticks(rules, evs):
    m, posts = new_memory(), []
    t_end = evs[-1]["t"] + 120
    i, t = 0, evs[0]["t"]
    while t <= t_end:
        while i < len(evs) and evs[i]["t"] <= t:
            m, out = step(rules, m, evs[i])
            posts += [(evs[i]["t"],) + o for o in out if o[0] == "post"]
            i += 1
        m, out = step(rules, m, {"t": t, "tick": True})
        posts += [(t,) + o for o in out if o[0] == "post"]
        t += 1
    return posts


def acted_within(evs, posts, seconds):
    """How many banners were followed by the owner acting on that pane within `seconds` (the pane went back to
    working): a proxy for 'he was already there', since the recording has no focus data."""
    n = 0
    for (t, _, pane, *_rest) in posts:
        for e in evs:
            if e["pane"] == pane and t < e["t"] <= t + seconds and e["state"] == "working":
                n += 1
                break
    return n


if __name__ == "__main__" and sys.argv[1:2] == ["replay"]:
    evs = load_passive(sys.argv[2])
    hours = (evs[-1]["t"] - evs[0]["t"]) / 3600
    kinds = {}
    for e in evs:
        kinds[e["state"]] = kinds.get(e["state"], 0) + 1
    print(f"{len(evs)} state changes over {hours:.1f} h, {len({e['pane'] for e in evs})} processes; {kinds}")
    print(f"{'rule set':32} banners  of which blocked/done  acted on within 30 s")
    for name, rules in RULES.items():
        posts = replay_with_ticks(rules, evs)
        b = sum(1 for p in posts if "needs you" in p[3])
        d = sum(1 for p in posts if "finished" in p[3])
        print(f"{name:32} {len(posts):7}  {b:3} / {d:<3}            {acted_within(evs, posts, 30)}")
