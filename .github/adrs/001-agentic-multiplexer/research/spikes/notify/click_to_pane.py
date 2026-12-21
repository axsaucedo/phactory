#!/usr/bin/env python3
"""Workflow check: a banner click lands on the right pane in a running client.

Steps: start the round 3 daemon on a private socket, open two tabs, run the TUI client in a pty we own, post a
banner whose click runs `amux focus <pane in tab 2>`, press that banner (through the Accessibility API, only the
banner carrying our marker), then check that the daemon's layout and the client's tab bar both moved to tab 2.

    AMUX=<path to amux> python3 click_to_pane.py <marker> [--no-press]

Uses terminal-notifier's -execute for the click. Sends one labelled test banner.
"""
import json
import os
import pty
import select
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
AMUX = os.environ.get("AMUX") or os.path.join(HERE, "../tui-client/bin/amux")
SOCK = os.path.expanduser("~/.r4-notify.sock")
ENV = dict(os.environ, AMUX_SOCK=SOCK, AMUX_SHELL="/bin/sh")
ENV.pop("TMUX", None)
marker = sys.argv[1]


def amux(*a):
    return subprocess.run([AMUX, *a], env=ENV, capture_output=True, text=True, timeout=10).stdout.strip()


def summary():
    """Which tab is current and which pane is focused, from the daemon's layout."""
    L = json.loads(subprocess.run([AMUX, "list", "-json"], env=ENV, capture_output=True, text=True).stdout or "{}")
    return json.dumps({k: L.get(k) for k in ("cur", "focus", "Cur", "Focus") if k in L} or L)[:300]


log = os.path.join(HERE, "../../../../../../tmp/click-daemon.log")
d = subprocess.Popen([AMUX, "daemon", log], env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
try:
    for _ in range(50):
        if os.path.exists(SOCK):
            break
        time.sleep(0.1)
    p1 = amux("new", "--", "/bin/sh", "-f")
    p2 = amux("newtab", p1, "--", "/bin/sh", "-f")
    amux("focus", p1)
    pid, fd = pty.fork()
    if pid == 0:
        os.execve(AMUX, [AMUX, "ui"], dict(ENV, TERM="xterm-256color", COLUMNS="100", LINES="30"))
    import fcntl, struct, termios
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
    screen = b""

    def drain(sec):
        global screen
        end = time.time() + sec
        while time.time() < end:
            r, _, _ = select.select([fd], [], [], 0.05)
            if r:
                try:
                    screen += os.read(fd, 65536)
                except OSError:
                    return

    drain(1.5)
    L0 = summary()
    print("panes:", p1, p2)
    print("before:", L0)
    t_post = time.time()
    subprocess.run(["terminal-notifier", "-title", f"{marker}, ignore", "-message", f"click goes to pane {p2}",
                    "-group", "phactory-test", "-execute", f"AMUX_SOCK={SOCK} {AMUX} focus {p2}"],
                   capture_output=True, timeout=10)
    screen = b""
    if "--no-press" not in sys.argv:
        r = subprocess.run(["osascript", os.path.join(HERE, "press.applescript"), marker], capture_output=True, text=True)
        t_press = time.time()
        print("press:", r.stdout.strip(), f"(banner posted {t_press - t_post:.2f} s earlier)")
    t0 = time.time()
    moved = None
    while time.time() - t0 < 5:
        drain(0.05)
        L = summary()
        if L != L0:
            moved = time.time() - t0
            break
    drain(0.5)
    print("after:", L)
    print(f"daemon layout changed {moved:.2f} s after the press" if moved is not None else "layout did not change")
    print(f"client redrew {len(screen)} bytes after the press")
    os.kill(pid, 15)
finally:
    d.terminate()
    d.wait(timeout=5)
    if os.path.exists(SOCK):
        os.remove(SOCK)
