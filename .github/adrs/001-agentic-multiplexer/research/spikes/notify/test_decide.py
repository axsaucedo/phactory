#!/usr/bin/env python3
"""Workflow checks for the notification decision: each test is a short day in the life of a few panes, and checks
what the owner would have seen on screen after each step. Run: python3 test_decide.py (well under a second)."""
import decide

R = dict(decide.RULES["+ cap 3 per 10 min"], focus=True)


def run(steps, rules=R, m=None):
    """Feed inputs with a tick every second in between; return the actions with their time."""
    m = m or decide.new_memory()
    seen, t = [], steps[0]["t"]
    end = steps[-1]["t"] + 10
    i = 0
    while t <= end:
        while i < len(steps) and steps[i]["t"] <= t:
            m, out = decide.step(rules, m, steps[i])
            seen += [(steps[i]["t"],) + o for o in out]
            i += 1
        m, out = decide.step(rules, m, {"t": t, "tick": True})
        seen += [(t,) + o for o in out]
        t += 1
    return seen, m


def st(t, pane, state, **kw):
    return dict(t=t, pane=pane, state=state, project=kw.pop("project", "api"), **kw)


def test_quick_approval_makes_no_noise_but_a_slow_one_does():
    # He is in pane a. Pane b asks for a permission and he answers in 3 s: nothing. Later it asks again and he is
    # away for a minute: one banner after the 6 s grace, withdrawn the moment the agent moves on.
    seen, _ = run([
        {"t": 0, "focus": "a", "front": True},
        st(1, "b", "working"),
        st(10, "b", "blocked", kind="permission", msg="Bash: make test"),
        st(13, "b", "working"),
        st(40, "b", "blocked", kind="permission", msg="Bash: rm -rf build"),
        st(100, "b", "working"),
    ])
    assert [(t, a[0]) for t, *a in seen] == [(46, "post"), (100, "clear")], seen
    assert "rm -rf build" in seen[0][4]


def test_one_banner_per_pane_replaced_then_cleared_by_looking():
    seen, m = run([
        {"t": 0, "focus": "a", "front": True},
        st(1, "b", "working"),
        st(5, "b", "blocked", kind="question", msg="Which database?"),
        st(20, "b", "blocked", kind="question", msg="And which port?"),
        {"t": 30, "focus": "b", "front": True},
    ])
    posts = [s for s in seen if s[1] == "post"]
    assert len(posts) == 2 and all(p[2] == "b" for p in posts)  # same pane id: the second replaces the first
    assert seen[-1][1:3] == ("clear", "b")


def test_looking_at_the_pane_means_no_banner_but_switching_apps_brings_it_back():
    steps = [
        {"t": 0, "focus": "b", "front": True},
        st(1, "b", "working"),
        st(200, "b", "done", msg="All tests pass"),
    ]
    seen, _ = run(steps)
    assert seen == [], seen  # he watched it finish
    steps[0] = {"t": 0, "focus": "b", "front": False}  # same pane selected, but he is in the browser
    seen, _ = run(steps)
    assert [s[1] for s in seen] == ["post"]


def test_short_turns_never_ping_and_children_never_ping():
    seen, _ = run([
        {"t": 0, "focus": "a", "front": True},
        st(1, "b", "working"), st(20, "b", "done"),             # an 19 s answer: mark only
        st(1, "c", "working", child=True), st(400, "c", "done", child=True),  # a `claude -p` child
        st(30, "d", "working"), st(400, "d", "done", msg="Refactor finished"),  # a long run: one banner
    ])
    assert [(s[1], s[2]) for s in seen] == [("post", "d")], seen


def test_burst_is_capped_and_muted_project_is_silent():
    m = decide.new_memory()
    m["muted"].add("noisy")
    steps = [{"t": 0, "focus": "z", "front": True}]
    for i in range(6):
        steps += [st(1, f"p{i}", "working"), st(300 + i, f"p{i}", "error", msg="rate limited")]
    steps += [st(1, "q", "working", project="noisy"), st(300, "q", "blocked", kind="permission", project="noisy")]
    seen, _ = run(steps, m=m)
    assert len([s for s in seen if s[1] == "post"]) == 3  # the other three are still in the list, just no banner
    assert not any(s[2] == "q" for s in seen)


if __name__ == "__main__":
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            fn()
            print("ok", name)
