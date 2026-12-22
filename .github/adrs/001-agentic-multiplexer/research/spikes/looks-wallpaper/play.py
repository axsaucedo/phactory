#!/usr/bin/env python3
Your own window, ph, config and pictures are not touched. The keys below work in the terminal you started it from."""
import sys, termios, tty, select
if not (sys.stdin.isatty() and sys.stdout.isatty()): sys.exit("play.py opens a window in front of you, so it only runs when you start it from a terminal.")
from stage import *
KEYS = """
                 q  close
"""
def main():
    try:
            p = next((p for p in of if state[p] in want), None)
            if p: d.say(p, word); state[p] = new; print(f"agent {p}: {new}")
        while w.alive():
            c = sys.stdin.read(1)
            if c == "q": break
            elif c == "m": motion = not motion; d.look(f"motion={'on' if motion else 'off'}"); print("motion", "on" if motion else "off")
    finally:
        termios.tcsetattr(0, termios.TCSADRAIN, old)
        if w: w.close()
        d.close(); print("closed")
if __name__ == "__main__": main()
