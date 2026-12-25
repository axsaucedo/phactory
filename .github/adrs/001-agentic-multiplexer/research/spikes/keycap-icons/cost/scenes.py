import os, pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2] / 'perf-100x-a'))
import scenes as s
sc = s.sc; s.OUT = s.ROOT / 'tmp/cost/scenes'; s.OUT.mkdir(parents=True, exist_ok=True); d = sc.Daemon()
try:
    d.look('sidebar=on'); c = sc.Client(d); s.panes(d); c.run(1.5)
    d.do('focus', pane='t2'); c.run(1)
        d.look(f'icons={k}'); c.run(.6); d.do('focus', pane='a'); c.run(.06); s.save(c, f'switch-{k}', 60); c.run(1); d.do('focus', pane='t2'); c.run(1)
    c.type(b'\x01w')
finally: d.close()
