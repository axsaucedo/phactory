"""Shared by play.py, preview.py and measure.py: a daemon of our own with agents that do nothing, and what they say."""
import importlib.util, json, os, pathlib, subprocess, sys
HERE = pathlib.Path(__file__).resolve().parent
ROOT = pathlib.Path(subprocess.check_output(["git", "-C", str(HERE), "rev-parse", "--show-toplevel"], text=True).strip())
TMP = ROOT / "tmp/wallpaper"; TMP.mkdir(parents=True, exist_ok=True)
sys.path.insert(0, str(ROOT / "tools"))
import shadercheck as sc                      # its daemon, its headless client, its small terminal
_s = importlib.util.spec_from_file_location("make_shader", HERE / "make-shader.py"); make = importlib.util.module_from_spec(_s); _s.loader.exec_module(make)
REGIONS = pathlib.Path(os.environ.get("WP_REGIONS", HERE / "regions-dj.txt"))

TALK = """\x1b[1m> move the retry logic out of the client\x1b[0m

\x1b[36m*\x1b[0m I'll look at how the client retries now, then move it.

\x1b[32m*\x1b[0m \x1b[1mRead\x1b[0m(src/client.rs)
  \x1b[90m| 214 lines\x1b[0m
\x1b[32m*\x1b[0m \x1b[1mUpdate\x1b[0m(src/retry.rs)
  \x1b[90m| 31 additions, 4 removals\x1b[0m
   \x1b[90m12\x1b[0m   pub fn next(&mut self) -> Option<Duration> {
   \x1b[90m13\x1b[0m \x1b[31m-     let d = self.base * 2u32.pow(self.n);\x1b[0m
   \x1b[90m13\x1b[0m \x1b[32m+     let d = (self.base * 2u32.pow(self.n)).min(self.cap);\x1b[0m
   \x1b[90m14\x1b[0m \x1b[32m+     self.n += 1;\x1b[0m
   \x1b[90m15\x1b[0m       (self.n <= self.most).then_some(d)
   \x1b[90m16\x1b[0m   }
\x1b[32m*\x1b[0m \x1b[1mBash\x1b[0m(cargo test retry)
  \x1b[90m| running 9 tests\x1b[0m
  \x1b[90m| test result: ok. 9 passed; 0 failed\x1b[0m

The wait between two tries now stops growing at 30 seconds, and the
client asks \x1b[34mretry.rs\x1b[0m for it. Nothing else calls the old function.

"""
def daemon():
def agent(d, op, name, folder="api", lines=99, **k):
    f = d.dir / folder; f.mkdir(exist_ok=True)
    d.do(op, name=name, argv=["/bin/sh", "-c", f"head -n {lines} '{TMP / 'talk.txt'}'; exec '{sc.FAKE}' agent"], cwd=str(f), **k)
def scene(d, panes=3):
    """4 tabs; the first has `panes` panes: a in front, b and c beside it."""
    agent(d, "newtab", "a"); d.do("kill", pane="p1")
    if panes > 1: agent(d, "split", "b", pane="a", data="h")
    if panes > 2: agent(d, "split", "c", pane="b", data="v", lines=9)
    for n, f in (("t2", "docs"), ("t3", "deploy"), ("t4", "web")): agent(d, "newtab", n, f)
    d.do("focus", pane="a")
