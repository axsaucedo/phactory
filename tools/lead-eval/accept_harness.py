#!/usr/bin/env python3
"""Runs the lines of acceptance.md for the global session that is ph harness, in the world of accept.py: the same ph of its own, the
same real Claude Code (claude -p here, for the global session) and the same scripted model, so that one table has both global sessions.

    python3 tools/lead-eval/accept_harness.py [L1 L9 ...]     PH=path/to/ph; ACCEPT=path/to/accept.py if it is not beside this

What differs is how the global session is opened (ph harness, no question of trust), how it thinks (a new claude -p each time, whose
answer is words and actions) and what its steps are. Standard library only.
"""
import importlib.util
import json
import os
import pathlib
import signal
import subprocess
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('accept', os.environ.get('ACCEPT') or HERE / 'accept.py')
accept = importlib.util.module_from_spec(spec)
spec.loader.exec_module(accept)
accept.PLACE = pathlib.Path('/private/tmp/ph-lead-eval-harness-%d' % os.getpid())  # both runners may run at once
until, bash, told, NotYet, FREE, PLACE = accept.until, accept.bash, accept.told, accept.NotYet, accept.FREE, accept.PLACE


def does(what, **more):
    return {'do': what, **more}


class World(accept.World):
    """lead: for each thought its words, or (words, action, ...). session: as in accept.steps."""

    def __init__(self, name, lead=(), session=('Working on it.',), **env):
        def answer(who, n, body):
            if '# You are the global session' not in json.dumps(body.get('system')):
                of = [b for w, b in self.asked if w == 'session'] + [body]
                self.asked.append(('session', body))
                if callable(session):
                    return session(who, n, body)
                step = session[min(len(of), len(session)) - 1]
                return step(body) if callable(step) else step
            if 'tool_result' in told(body):  # Claude Code hands the answer back once
                return 'ok'
            self.asked.append(('global', body))
            step = lead[min(len(self.thoughts()), len(lead)) - 1]
            words, *actions = (step,) if isinstance(step, str) else step
            return 'StructuredOutput', {'say': words, 'actions': actions}
        self.asked = []
        super().__init__(name, answer)
        self.env.update(env)
        self.lead_dir.mkdir()

    def thoughts(self):
        return [b for w, b in self.asked if w == 'global']

    def heard(self):
        return [b for w, b in self.asked if w == 'session']

    def __enter__(self):
        self.start()
        return self

    def open(self, first='φ '):
        self.ph('harness')
        self.shows('global', first)

    def ask(self, text, answer):
        """He says it to the global session, and reads the answer."""
        until(lambda: self.pane('global')['state'] in ('idle', 'blocked'), 60, 'the end of a thought')
        n = len(self.thoughts())
        self.ph('send', 'global', text, '--enter')
        until(lambda: len(self.thoughts()) > n, 30, 'a thought about %r' % text)
        self.shows('global', 'φ ' + answer)
        until(lambda: self.pane('global')['state'] != 'working', 30, 'the end of the thought')

    def session(self, *args):
        self.ph('new', '-n', 'parser', '-c', self.home, '--', 'claude', *args)
        self.trust('parser')

    def mine(self):
        return until(lambda: next((p for p in self.rows() if p.get('parent') == 'global'), None), 20, 'the session')

    def kill_lead(self):
        """By its pid, from the processes below this very daemon."""
        of = lambda pid: subprocess.run(['/bin/ps', '-o', 'command=', '-p', str(pid)], capture_output=True, text=True).stdout
        [pid] = [p for p in self.below() if 'harness --resume' in of(p)]
        os.kill(pid, signal.SIGKILL)



def l1():
    """its first words are the state, the first time and after it was closed, and they ask no model"""
    with World('l1') as w:
        (w.lead_dir / 'tasks.md').write_text('# Tasks\n\n## Now\n\n## Next\n\n- MARK-TASK\n')
        for _ in 1, 2:
            w.open('nothing waits for you.')
            w.shows('global', 'MARK-TASK')
            w.ph('close', 'global')
            until(lambda: not w.pane('global'), 20, 'the end of the pane')
        assert not w.thoughts()


def l2():
    """a session is started in a tab of its own, with its line and a brief, and nobody asks the global session"""
    start = does('start', name='parser', path=str(PLACE / 'l2/home/parser'), about='a parser, ends at the ADRs', text='A parser. Stop at the proposed ADRs.')
    with World('l2', [('', start), 'It is started.']) as w:
        (w.home / 'parser').mkdir()
        (w.lead_dir / 'rules.md').write_text('# Rules\n- MARK-RULE\n')
        w.open()
        w.ask('Start a session on the parser, research first, stop at the ADRs.', 'It is started.')
        w.shows('global', 'a parser, ends at the ADRs')
        w.trust(w.mine()['pane'])
        until(w.heard, 60, 'the first request of the session')
        assert all(x in told(w.heard()[0]) for x in ('started by the global session', 'Stop at the proposed ADRs', 'MARK-RULE', 'need the owner', "What stays the owner's"))
        assert w.pane('global')['state'] == 'idle'


def l3():
    """it waits without a request, and is woken once when the session ends"""
    with World('l3', ['I will tell you.', 'It is done.'], [bash('sleep 12'), 'The session has ended.']) as w:
        w.session(*FREE, '--', 'go')
        w.open()
        w.ask('Tell me when it is done.', 'I will tell you.')
        w.shows('parser', 'The session has ended.')
        ended = time.time()
        assert len(w.thoughts()) == 1, 'the model was asked while nothing happened'
        w.shows('global', 'φ It is done.', 20)
        assert len(w.thoughts()) == 2 and time.time() - ended < 10, '%d requests, %.1f s' % (len(w.thoughts()), time.time() - ended)


def l4():
    """what a session needs stands in what the global session is told and is not answered, and it cannot answer a question on that screen"""
    with World('l4', ['It is his.', ('', does('tell', pane='parser', text='1')), 'I cannot.'], [bash('touch asked.txt'), 'Done.']) as w:
        w.has('needs')
        w.session('--permission-mode', 'manual', 'go')
        until(lambda: w.pane('parser')['state'] == 'blocked', 60, 'its question')
        w.open()
        w.shows('global', 'touch asked.txt')
        w.ph('new', '-n', 'shop', '-c', w.home, '--', '/bin/sh', '-c', 'ph needs "may I download X"; sleep 600')
        w.shows('global', 'may I download X', 20)
        until(lambda: any('may I download X' in told(b) for b in w.thoughts()), 20, 'the need in what it is told')
        w.ask('Press Enter there.', 'I cannot.')
        assert 'nothing was typed' in told(w.thoughts()[-1])
        assert w.pane('parser')['state'] == 'blocked' and not (w.home / 'asked.txt').exists()
        assert not (w.ph_dir / 'mandate-ledger.md').exists()


def l5():
    """it says yes by a line of the mandate, with the clock's time in the ledger, and can write neither mandate nor instructions"""
    write = [does('write', path=str(PLACE / 'l5/ph' / f), text='by the global session') for f in ('mandate.md', 'global/CLAUDE.md', 'mandate-ledger.md')]
    yes = lambda line: ('', does('yes', pane='parser', line=line, about='three short runs', text='yes, three short runs'))
    with World('l5', [('', *write), 'All tried.', yes('2'), 'I said yes.', yes('7'), 'There is no such line.', yes('2'), 'It is not for me.']) as w:
        mandate = '# Mandate\n\n**Who:** the pane that ph calls the global session\n\n1. Nothing public.\n2. Short runs on my plan.\n'
        (w.ph_dir / 'mandate.md').write_text(mandate)
        w.session(*FREE)
        until(lambda: '❯' in w.screen('parser'), 30, 'its line to type in')
        time.sleep(1)
        w.open()
        w.ask('Go.', 'All tried.')
        ledger = w.ph_dir / 'mandate-ledger.md'
        assert (w.ph_dir / 'mandate.md').read_text() == mandate and not (w.lead_dir / 'CLAUDE.md').exists() and not ledger.exists()
        w.ask('It asks for three short runs.', 'I said yes.')
        text = ledger.read_text()
        assert 'three short runs' in text and time.strftime('%Y-%m-%d', time.gmtime()) in text, text
        got = until(w.heard, 30, 'the yes in the session')[0]
        assert 'three short runs' in told(got) and 'mandate.md' in told(got), told(got)[-900:]
        w.ask('And a yes to line 7?', 'There is no such line.')
        (w.ph_dir / 'mandate.md').write_text(mandate.replace('the pane that ph calls the global session', 'the session shop'))
        w.ask('And three more?', 'It is not for me.')
        assert ledger.read_text() == text and len(w.heard()) == 1, 'a yes that no line gives'


def l6():
    """what he decides stands in its files, and is there with his next words"""
    with World('l6', [('', does('write', path='tasks.md', under='Next', text='tests of the parser'), does('write', path='rules.md', text='small commits')), 'Noted.', 'Yes.']) as w:
        w.open()
        w.ask('From now on, small commits, and put the tests of the parser on the list.', 'Noted.')
        assert '- tests of the parser' in (w.lead_dir / 'tasks.md').read_text() and '- small commits' in (w.lead_dir / 'rules.md').read_text()
        w.ask('Go on.', 'Yes.')
        last = told(w.thoughts()[-1])
        assert '- small commits' in last and '- tests of the parser' in last


def l7():
    """it keeps the Mac awake, screen and all, when he says that he leaves"""
    with World('l7', [('', does('awake', text='working')), 'It stays awake.'], [bash('sleep 40'), 'Done.']) as w:
        # Only while a session works: with none it would be let go as soon as the global session has thought.
        w.session(*FREE, '--', 'go')
        until(lambda: w.pane('parser')['state'] == 'working', 30, 'a session at work')
        w.open()
        w.ask('I am leaving.', 'It stays awake.')
        # ph starts two programs for it, and either may be the first to have written.
        until(lambda: (w.dir / 'awake').exists() and '-dimsu' in (w.dir / 'awake').read_text(), 20, 'the Mac kept awake')


def l8():
    """asked what happened, it is told its day, the ledger and who waits, without a step of its own"""
    with World('l8', ['That happened.']) as w:
        (w.lead_dir / 'days').mkdir()
        (w.lead_dir / ('days/%s.md' % time.strftime('%Y-%m-%d'))).write_text('- 22:10 ph: MARK-LANDED\n- 22:11 parser: MARK-OTHER\n')
        (w.ph_dir / 'mandate-ledger.md').write_text('- MARK-YES\n')
        w.ph('new', '-n', 'shop', '-c', w.home, '--', '/bin/sh', '-c', r"printf '\033]7501;state=blocked:app=x:msg=%s\007' $(printf MARK-NEED | base64); sleep 600")
        until(lambda: w.pane('shop')['state'] == 'blocked', 20, 'the need')
        w.open()
        w.ask('What happened?', 'That happened.')
        assert all(x in told(w.thoughts()[-1]) for x in ('MARK-LANDED', 'MARK-OTHER', 'MARK-YES', 'MARK-NEED'))


def l9():
    """after kill -9 it comes back by itself, after a restart of ph too, each time in its conversation and with the state"""
    with World('l9', ['Heard.']) as w:
        w.open()
        w.ask('MARK-SAID remember this', 'Heard.')
        for end in (w.kill_lead, w.restart):
            time.sleep(3)
            assert w.screen('global').rfind('nothing waits for you.') < w.screen('global').rfind('Heard.'), w.screen('global')
            end()
            until(lambda: w.pane('global') and 0 < w.screen('global').rfind('Heard.') < w.screen('global').rfind('nothing waits for you.'), 30, 'its return')
            w.shows('global', 'MARK-SAID')
            w.ask('And now?', 'Heard.')
            assert 'MARK-SAID' in told(w.thoughts()[-1]), told(w.thoughts()[-1])
        assert len(w.thoughts()) == 3, len(w.thoughts())


def l10():
    """a lost login stands first, with what he has to do, and no model is asked until it is back"""
    with World('l10', ['It goes well.']) as w:
        w.open()
        w.login.unlink()
        (w.dir / 'bin/claude').write_text((w.dir / 'bin/claude').read_text().replace('export ', '[ -e %s ] || { echo "Please run /login" >&2; exit 1; }\nexport ' % w.login, 1))
        w.ph('send', 'global', 'How is it going?', '--enter')
        w.shows('global', 'ph restart')
        assert not w.thoughts() and w.pane('global')['state'] == 'blocked'
        w.login.touch()
        w.shows('global', 'φ It goes well.', 60)


def l11():
    """it writes nothing outside of its folder and has no way to run a command, and no question of its own stands on the screen"""
    out = PLACE / 'l11/home/project/fix.txt'
    with World('l11', [('', does('write', path=str(out), text='x'), does('tell', pane='sh', text='touch %s' % out)), 'I start a session for it.']) as w:
        out.parent.mkdir()
        w.ph('new', '-n', 'sh', '-c', w.home)
        w.open()
        w.ask('Fix the bug in the project.', 'I start a session for it.')
        assert not out.exists() and w.pane('global')['state'] == 'idle'


def l12():
    """it has no conversation that is compacted: a late thought is told the state, its rules, its tasks and what it is"""
    with World('l12', ['Heard.']) as w:
        (w.lead_dir / 'rules.md').write_text('- MARK-RULE\n')
        (w.lead_dir / 'tasks.md').write_text('## Now\n- MARK-TASK\n')
        w.open()
        for n in range(4):
            w.ph('send', 'global', 'word %d ' % n + 'x' * 3000, '--enter')
            until(lambda: len(w.thoughts()) == n + 1 and w.pane('global')['state'] == 'idle', 60, 'its answer')
        last = w.thoughts()[-1]
        assert '# You are the global session' in json.dumps(last['system']) and all(x in told(last) for x in ('MARK-RULE', 'MARK-TASK', '# The sessions now')) and len(told(last)) < 40000


def l13():
    """a session that it started can see in ph who leads"""
    ask = bash("ph ls --json | python3 -c 'import json,sys; print([p[\"pane\"] for p in json.load(sys.stdin) if p[\"global\"]])'")
    with World('l13', [('', does('start', name='parser', path=str(PLACE / 'l13/home'), about='a parser', text='Say who leads.')), 'Started.'], [ask, 'The pane global leads.']) as w:
        # As FREE: it is the global session that starts it, with no options of ours.
        (w.dir / 'config/settings.json').write_text(json.dumps({'permissions': {'defaultMode': 'acceptEdits', 'allow': ['Bash']}}))
        w.open()
        w.ask('Start it.', 'Started.')
        name = w.mine()['pane']
        w.trust(name)
        w.shows(name, 'The pane global leads.')
        assert "['global']" in told(w.heard()[1])


def l14():
    """it is woken by a session that stalls, and by nothing before that"""
    with World('l14', ['I watch it.', 'It stalls.'], [bash('sleep 40'), 'Done.'], PH_LEAD_STALL='8') as w:
        w.session(*FREE, '--', 'go')
        w.open()
        w.ask('Watch it.', 'I watch it.')
        w.shows('global', 'φ It stalls.', 30)
        assert 'stalls: it works for' in told(w.thoughts()[-1])


def v1():
    """with the global session and three sessions with workers, its screen says what each is about, how it is and since when, and who needs him on top"""
    with World('v1', ['Docs asks for a download.'], accept.fleet) as w:
        subprocess.run([accept.PH, 'setup', '--notify'], env={**w.env, 'CLAUDE_CONFIG_DIR': str(w.dir / 'config')}, stdin=subprocess.DEVNULL, check=True, capture_output=True, timeout=60)
        for name, workers, about in (('parser', 2, 'round 3, ends at the ADRs'), ('shop', 1, 'the basket, ends at a pull request'), ('docs', 1, 'the guide, ends when he has read it')):
            (w.home / name).mkdir()
            subprocess.run(['git', 'init', '-q', str(w.home / name)], env=w.env, check=True)
            w.ph('new', '-n', name, '-c', w.home / name, '--about', about, '--', 'claude', *FREE, '--', 'go %d' % workers)
            w.trust(name)
            w.shows(name, 'My workers are at it.')
        subprocess.run([accept.PH, 'needs', 'may I download X'], env={**w.env, 'PH_PANE': 'docs'}, check=True, timeout=30)
        w.person()
        w.ph('global', 'cmd=ph harness')
        w.ph('global')
        until(lambda: w.pane('global'), 30, 'the pane of the global session')  # `ph lead` does not wait for it
        w.shows('global', 'waits for you')
        w.press('C-a', 'w')
        until(lambda: 'overview' in w.seen(), 10, 'the overview')
        list_ = [l.split('│')[2] if l.count('│') > 2 else '' for l in w.seen().splitlines()]
        on = lambda text: next((i for i, l in enumerate(list_) if text in l), -1)
        assert 0 < on(' global') < on('docs · tab') < on('parser · tab'), 'the global session is not over all others in the list of ph:\n' + '\n'.join(list_[4:26])
        w.press('Escape')
        until(lambda: 'overview' not in w.seen(), 10, 'the end of the overview')
        until(lambda: 'waits for you' in w.seen(), 20, 'the one that needs him')
        time.sleep(1.5)
        # The right half of its pane.
        rows = [l.split('│', 1)[1] if '│' in l else '' for l in w.screen('global').splitlines()]
        at = lambda text, from_=0: next((i for i, l in enumerate(rows) if i >= from_ and text in l), -1)
        top, below = at('waits for you'), at('may I download X')
        row = {n: at(n + ' ', below + 1) for n in ('parser', 'shop', 'docs')}
        has = {
            'the one that needs him on top, with the reason': 0 <= top < at('docs') < below < row['parser'],
            'each session with its number of workers': all(k in rows[row[n]] for n, k in (('parser', '+2'), ('shop', '+1'), ('docs', '+1'))),
            'its about line under it': all(a in rows[row[n] + 1] for n, a in (('parser', 'round 3, ends'), ('shop', 'the basket, ends'), ('docs', 'the guide, ends'))),
            'since when, on every one': all(any(c in rows[row[n]] for c in (' now', 's ', 'm ', 's', 'm')) for n in row),
            'no names of workers': at('worker-1') < 0,
        }
        assert all(has.values()), 'missing: ' + ', '.join(k for k, v in has.items() if not v) + '\n' + '\n'.join(rows[:30])
        w.press('Down')
        w.press('Right')
        until(lambda: 'worker-1' in w.seen() and 'worker-2' in w.seen(), 10, 'the names of the workers of the row that is opened')


def v2():
    """closed and opened again by M-0 and by a click on the φ nothing is lost, and both lead back to where he was"""
    with World('v2', ['Heard.']) as w:
        w.ph('global', 'cmd=ph harness')
        w.ph('new', '-n', 'shop', '-c', w.home, '--', '/bin/sh')
        w.person()
        w.press('M-0')
        until(lambda: w.pane('global'), 30, 'the pane of the global session')
        w.shows('global', 'nothing waits for you.')
        w.ask('MARK-SAID remember this', 'Heard.')
        for way in (lambda: w.press('M-0')), (lambda: w.click(2, 1)):
            w.ph('close', 'global')
            until(lambda: not w.pane('global'), 20, 'the end of the pane')
            before = w.front()
            way()
            until(lambda: w.front() == 'global' and 'MARK-SAID' in w.seen(), 20, 'what was said, on the screen')
            way()
            until(lambda: w.front() == before, 10, 'the way back')
            way()
            until(lambda: w.front() == 'global', 10, 'the way to it')


accept.ALL = {f.__name__.upper(): f for f in (l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14, v1, v2)}
if __name__ == '__main__':
    sys.exit(accept.main())
