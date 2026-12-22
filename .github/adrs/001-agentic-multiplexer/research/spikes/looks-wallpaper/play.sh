#!/bin/sh
# Run this in a terminal. It builds ph in this worktree if it is not built, and opens one window.
[ -t 0 ] && [ -t 1 ] || { echo "run this yourself, in a terminal: it opens a window in front of you" >&2; exit 1; }
here=$(cd "$(dirname "$0")" && pwd); W=$(git -C "$here" rev-parse --show-toplevel)
make -s -C "$W" build tools || exit 1
[ -x "$W/tmp/venv/bin/python" ] || python3 -m venv "$W/tmp/venv"
"$W/tmp/venv/bin/python" -c "import moderngl, numpy, PIL, pyte" 2>/dev/null || "$W/tmp/venv/bin/python" -m pip install --quiet moderngl numpy pillow pyte || exit 1
exec "$W/tmp/venv/bin/python" -B "$here/play.py"
