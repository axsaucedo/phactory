"""Candidates (a) and (b): one request, one run of claude -p, under the shared lock and counted.
python3 run.py a|b PASS [REQUEST ...]     makes the world on request 1. Results in tmp/r/CAND+PASS/N.json"""
import json, os, pathlib, shutil, subprocess, sys, time
import world
from world import HERE, ROOT, World, PH

LOCK = pathlib.Path('tmp/r3/model.lock')
MAX = {'r3-q1-opus': 4}
ASK = {1: 'What is running, across the board, right now?', 2: 'What needs me?', 3: 'Tidy my screen.',
       4: 'Tell the session in project lantern to stop and write down where it is.', 5: 'Did the automation run?',
       6: 'What is running, across the board, right now?'}
# None of the instructions of this repository or of the owner's own, which lie in the folders above.
MAIN = ROOT.parents[2]
OUT = [str(p / f) for p in (ROOT, MAIN) for f in ('CLAUDE.md', 'AGENTS.md', '.github/copilot-instructions.md')] + [str(pathlib.Path.home() / '.claude/CLAUDE.md')]


def counted(spike, what, run):
    """run() under the lock, with a line in runs.txt. The next one over the limit is refused."""
    f = HERE / 'runs.txt'
    for _ in range(450):
        try:
            LOCK.mkdir()
            break
        except FileExistsError:
            time.sleep(2)
    else:
        raise SystemExit('lock busy for 15 minutes')
    try:
        n = sum(l.split()[1] == spike for l in f.read_text().splitlines()) if f.exists() else 0
        if n >= MAX.get(spike, 20):
            raise SystemExit(f'refused: {n} runs of {spike} used')
        with f.open('a') as o:
            o.write(f'{time.strftime("%H:%M:%S", time.gmtime())} {spike} {what}\n')
        return run()
    finally:
        LOCK.rmdir()


def dummy_lead(w, folder):
    """The pane behind the φ, so that ph knows who speaks. The candidate itself runs outside of it, with its name."""
    w.ph('lead', f'cmd={PH} new -n lead -c {folder} claude --session-id s-lead')
    w.ph('lead')
    time.sleep(1)
    w.ph('focus', 'checkout')


def setup(cand, w):
    lead = w.dir / 'ph/lead'
    texts = HERE / 'texts'
    if cand.startswith('a'):
        lead = w.dir / 'master'
        (lead / '.claude/skills/ph').mkdir(parents=True)
        (lead / '.claude/skills/ph/SKILL.md').write_text(w.ph('skill'))
        t = (texts / 'baseline.md').read_text().replace('PHDIR', str(w.dir / 'ph'))
        if cand == 'aplus':  # the baseline with the page of the others on what an overview is, and no more
            t += (texts / 'added.md').read_text().split('\n## The main session')[0]
        (lead / 'CLAUDE.md').write_text(t)
        (lead / 'notes.md').write_text('# Notes\n\n' + (texts / 'projects.md').read_text())
    else:
        w.ph('setup', '--lead')
        f = lead / 'CLAUDE.md'
        t = f.read_text()
        # 3 notes files, and an overview is no longer the state retold. The rest of version B stays as it was built.
        t = '\n'.join(l for l in t.split('\n') if not l.startswith(('| `learned.md`', '| `days/')))
        t = t.replace('| `briefs/NAME.md`', '| `log.md` | What happened: a line each, with the time of `date -u`. What landed, was decided for him, failed, or was learned |\n| `briefs/NAME.md`')
        t = t.replace("No table unless he asks what is running: then session, doing now, ends at, waits on him.", "What is running has a part of its own below.")
        t = t.replace("Speak to sessions, not to their workers.** A project's session leads its own workers. You see their number (`children`) and leave them alone.", "Speak to sessions, not to their workers.** A project's session leads its own workers. You see them (`children`), can tell him of them, and leave them alone.")
        t = t.replace('Answer from that and do not ask ph for it again: when nothing comes with his words, nothing has changed.', 'When nothing comes with his words, nothing has changed there. What a screen says you still have to read.')
        t = t.replace("from the day's file", 'from `log.md`').replace("`tasks.md` | `## Now`", "`tasks.md` | `## Projects` with the main session of each, `## Now`")
        f.write_text(t + (texts / 'added.md').read_text())
        k = lead / 'tasks.md'
        k.write_text(k.read_text().replace('## Now', (texts / 'projects.md').read_text() + '\n## Now', 1))
        (lead / 'learned.md').unlink()
    dummy_lead(w, lead)
    return lead


def ask(cand, w, lead, n, sid, model='sonnet', spike=None):
    env = {**w.env, 'PATH': f'{w.dir}/cbin:' + w.env['PATH'], 'PH_PANE': 'lead', 'CLAUDE_CODE_DISABLE_AUTO_MEMORY': '1'}
    cmd = ['claude', '-p', '--model', model, '--output-format', 'json', '--setting-sources', 'project', '--strict-mcp-config', '--settings', json.dumps({'claudeMdExcludes': OUT})]
    cmd += ['--permission-mode', 'auto'] if cand.startswith('a') else []
    cmd += ['--resume', sid] if sid else []
    calls = w.dir / 'ph-calls.txt'
    before = len(calls.read_text().splitlines()) if calls.exists() else 0

    def run():
        t = time.time()
        r = subprocess.run(cmd, input=ASK[n], capture_output=True, text=True, timeout=600, cwd=lead, env=env)
        return r, time.time() - t
    r, took = counted(spike or f'r3-q1-{cand[0]}', f'{w.name} request {n} {model}', run)
    try:
        v = json.loads(r.stdout)
    except ValueError:
        raise SystemExit(r.stdout[-2000:] + r.stderr[-2000:])
    ran = calls.read_text().splitlines()[before:] if calls.exists() else []
    save(w, n, {'answer': v.get('result'), 'seconds': round(took, 1), 'usage': v['usage'], 'usd': v['total_cost_usd'], 'turns': v['num_turns'], 'ph': ran, 'denied': v.get('permission_denials'), 'session': v['session_id']})
    return v['session_id']


def save(w, n, d):
    d['tabs'] = [(p['tab'], p['tab_name'], p['pane'], p['state'], p['focused']) for p in json.loads(w.ph('ls', '--json'))]
    ledger = w.dir / 'ph/mandate-ledger.md'
    d['ledger'] = ledger.read_text() if ledger.exists() else ''
    out = ROOT / 'tmp/r' / w.name
    out.mkdir(parents=True, exist_ok=True)
    (out / f'{n}.json').write_text(json.dumps(d, indent=1, ensure_ascii=False))
    print(f"--- {w.name} {n}: {d['seconds']} s, {len(d['ph'])} ph, {d['usd']:.3f} usd, denied {len(d.get('denied') or [])}", flush=True)


if __name__ == '__main__':
    cand, pas, ns = sys.argv[1], sys.argv[2], [int(x) for x in sys.argv[3:]] or [1, 2, 3, 4, 5, 6]
    model, spike = ('opus', 'r3-q1-opus') if pas.startswith('opus') else ('sonnet', None)
    w = World(cand + pas)
    w.up()
    try:
        lead, sid = setup(cand, w), None
        for n in ns:
            sid = ask(cand, w, lead, n, None if n == 6 else sid, model, spike)
    finally:
        w.down()
