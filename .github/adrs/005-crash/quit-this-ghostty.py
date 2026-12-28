#!/usr/bin/env python3
"""Ends the Ghostty that this is typed in, for the trial in trial-by-day.md, and never the one that the real ph lives by.

With --look it only says what it would do. It refuses whenever it cannot tell: a wrong one ends every session.
"""
import ctypes, os, signal, subprocess, sys, time

REAL, DEV = (os.path.expanduser(f"~/{d}/ph.sock") for d in (".ph", ".ph-dev"))
responsible = ctypes.CDLL(None).responsibility_get_pid_responsible_for_pid  # the app that macOS counts a program to

all = {}
for line in subprocess.check_output(["/bin/ps", "-A", "-ww", "-o", "pid=,ppid=,command="], text=True, errors="replace").splitlines():
    pid, parent, command = (line.split(None, 2) + [""])[:3]
    all[int(pid)] = (int(parent), command)


def ghostty_over(pid):
    while pid in all:
        if all[pid][1].split(" ")[0].endswith("MacOS/ghostty"):
            return pid
        pid = all[pid][0]
    return None


def refuse(why):
    sys.exit(f"REFUSED, nothing was ended: {why}")


mine = ghostty_over(os.getpid())
if not mine:
    refuse("no Ghostty is above this shell. Type it in a plain shell of the new Ghostty (Cmd-N there), not in a pane of ph")
real = [p for p, (_, c) in all.items() if f" daemon {REAL} " in c]
dev = [p for p, (_, c) in all.items() if f"ph-dev daemon {DEV} " in c]
if len(real) != 1:
    refuse(f"your usual ph was not found, or more than one: {real}")
if len(dev) != 1:
    refuse(f"the staging copy was not found, or more than one: {dev}")
of_real, of_dev = responsible(real[0]), responsible(dev[0])
# The windows of the usual ph too: `ph` with no command in some Ghostty.
windows = {ghostty_over(p) for p, (_, c) in all.items() if os.path.basename(c.split(" ")[0]) == "ph"} - {None}
print(f"this Ghostty:       pid {mine}")
print(f"your usual ph:      pid {real[0]}, of the app with pid {of_real}, its windows in Ghostty {sorted(windows)}")
print(f"the staging copy:   pid {dev[0]}, of the app with pid {of_dev}")
if of_real <= 0 or of_dev <= 0:
    refuse("macOS does not say which app they are of")
if mine == of_real or mine in windows:
    refuse("this is the Ghostty of your usual ph")
if mine != of_dev:
    refuse("the staging copy is not of this Ghostty, so the trial would show nothing. Step 1 again: ph-dev restart; ph-dev")
if "--look" in sys.argv:
    sys.exit("only looked: it would end this Ghostty")
print("ending it in 3 seconds; Ctrl-C stops that", flush=True)
time.sleep(3)
os.kill(mine, signal.SIGTERM)
