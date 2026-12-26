#!/usr/bin/env python3
"""Runs the lines of acceptance.md for the lead that is Claude Code: the real Claude Code in panes of a ph of its own, and a
scripted model on this Mac. It costs nothing, needs no login and touches nothing of the owner's.

    python3 tools/lead-eval/accept.py [L1 L9 ...]     PH=path/to/ph, default target/release/ph

The model's part is scripted, so this shows what the lead can and cannot do, what it is told and what wakes it. Whether a
real model follows its instructions is not shown here. Standard library only.
"""
import http.server
import json
import os
import pathlib
import re
import shutil
import signal
import subprocess
import sys
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
PH = str(pathlib.Path(os.environ.get('PH') or ROOT / 'target/release/ph').resolve())
# Outside of every repository: Claude Code asks for trust by repository, and reads the instructions of all folders above.
PLACE = pathlib.Path('/private/tmp/ph-lead-eval')
REAL = shutil.which('claude')
# For a session that runs its commands: the check of auto mode, its default, is on a server that a scripted model has not.
FREE = ['--permission-mode', 'acceptEdits', '--allowedTools', 'Bash']


def until(true, seconds=60, what='it'):
    end = time.time() + seconds
    while not (got := true()):
        if time.time() > end:
            raise AssertionError('%s did not happen in %d s' % (what, seconds))
        time.sleep(0.1)
    return got


class Model:
    """Speaks just enough of the Messages API. answer(who, n, body) gives a text, or (tool, input)."""

    def __init__(self, answer):
        me, self.seen, self.errors = self, [], []

        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = 'HTTP/1.1'

            def log_message(self, *_):
                pass

            def send(self, body, kind='application/json'):
                self.send_response(200)
                self.send_header('content-type', kind)
                self.send_header('content-length', str(len(body)))
                self.end_headers()
                if self.command != 'HEAD':
                    self.wfile.write(body)

            def do_GET(self):
                self.send(b'{"data":[]}')
            do_HEAD = do_GET

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers.get('content-length') or 0)) or b'{}')
                if '/v1/messages' not in self.path or 'count_tokens' in self.path:
                    return self.send(b'{"input_tokens":10}')
                step = 'a title'
                if body.get('tools'):
                    who = 'lead' if '# You are the lead' in json.dumps(body['messages']) else 'session'
                    me.seen.append((time.time(), who, body))
                    try:
                        step = answer(who, sum(w == who for _, w, _ in me.seen), body)
                    except Exception as e:  # a thread's error would be lost
                        me.errors.append(repr(e))
                        step = 'the scenario failed'
                if isinstance(step, str):
                    block, delta, stop = {'type': 'text', 'text': ''}, {'type': 'text_delta', 'text': step}, 'end_turn'
                else:
                    block = {'type': 'tool_use', 'id': 'toolu_%d' % time.time_ns(), 'name': step[0], 'input': {}}
                    delta, stop = {'type': 'input_json_delta', 'partial_json': json.dumps(step[1])}, 'tool_use'
                message = {'id': 'msg_%d' % time.time_ns(), 'type': 'message', 'role': 'assistant', 'model': body.get('model'), 'content': [], 'stop_reason': None, 'stop_sequence': None,
                           'usage': {'input_tokens': 100, 'output_tokens': 1}}
                events = [{'type': 'message_start', 'message': message}, {'type': 'content_block_start', 'index': 0, 'content_block': block}, {'type': 'content_block_delta', 'index': 0, 'delta': delta},
                          {'type': 'content_block_stop', 'index': 0}, {'type': 'message_delta', 'delta': {'stop_reason': stop, 'stop_sequence': None}, 'usage': {'output_tokens': 7}}, {'type': 'message_stop'}]
                self.send(''.join('event: %s\ndata: %s\n\n' % (e['type'], json.dumps(e)) for e in events).encode(), 'text/event-stream')

        class Server(http.server.ThreadingHTTPServer):
            def handle_error(self, *_):  # a killed client is expected here
                pass
        self.server = Server(('127.0.0.1', 0), Handler)
        self.url = 'http://127.0.0.1:%d' % self.server.server_port
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def of(self, who='lead'):
        return [b for _, w, b in self.seen if w == who]


def told(body):
    """What the model was given last: his words, a notice, or what a tool said."""
    return json.dumps([m for m in body['messages'] if m['role'] == 'user'][-1], ensure_ascii=False)


class World:
    """A throwaway home with a ph and a lead of its own. Nothing of the owner's environment comes in."""

    def __init__(self, name, answer):
        self.dir = PLACE / name
        shutil.rmtree(self.dir, ignore_errors=True)
        self.home, self.ph_dir, bin, config = (self.dir / d for d in ('home', 'ph', 'bin', 'config'))
        for d in (self.home, self.ph_dir, bin, config):
            d.mkdir(parents=True)
        self.lead_dir, self.model, self.daemon = self.ph_dir / 'lead', Model(answer), None
        (bin / 'ph').symlink_to(PH)
        # The questions of a first start are answered here, but not whether he trusts a folder.
        (config / '.claude.json').write_text(json.dumps({'hasCompletedOnboarding': True, 'theme': 'dark'}))
        self.login = self.dir / 'login'
        self.login.touch()
        (bin / 'claude').write_text('''#!/bin/sh
if [ "$1 $2" = "auth status" ]; then [ -e %s ] && exec echo '{"loggedIn": true}'; echo '{"loggedIn": false}'; exit 1; fi
export CLAUDE_CONFIG_DIR=%s ANTHROPIC_BASE_URL=%s CLAUDE_CODE_OAUTH_TOKEN=made-up CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 DISABLE_AUTOUPDATER=1
exec %s --model claude-opus-5-6 "$@"
''' % (self.login, config, self.model.url, REAL))
        (bin / 'claude').chmod(0o755)
        path = '%s:%s:/usr/bin:/bin:/usr/sbin:/sbin' % (bin, os.path.dirname(REAL))
        (self.home / '.zshrc').write_text('export PATH=%s\n' % path)
        self.sock = '%s/.ph-lead-eval-%d.sock' % (pathlib.Path.home(), os.getpid())
        self.env = {'PATH': path, 'HOME': str(self.home), 'LANG': 'en_US.UTF-8', 'SHELL': '/bin/zsh', 'USER': 'test', 'LOGNAME': 'test', 'PH_DIR': str(self.ph_dir), 'PH_SOCK': self.sock,
                    'PH_NOTIFY_DRY': str(self.dir / 'banners'), 'PH_AWAKE_DRY': str(self.dir / 'awake')}

    def __enter__(self):
        self.start()
        said = self.ph('setup', '--lead')
        assert 'trust that folder' in said, said
        return self

    def below(self):
        """The programs under our ph, by number: another session may have the same words in its command line."""
        rows = [tuple(map(int, l.split())) for l in subprocess.run(['/bin/ps', '-axo', 'pid=,ppid='], capture_output=True, text=True).stdout.splitlines()]
        found = [self.daemon.pid]
        for pid in found:
            found += [p for p, parent in rows if parent == pid]
        return found[1:]

    def __exit__(self, failed, *_):
        mine = self.below()
        self.daemon.terminate()
        try:
            self.daemon.wait(20)
        except subprocess.TimeoutExpired:
            self.daemon.kill()
        for pid in mine:
            try:
                os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:  # it ended with ph
                pass
        self.model.server.shutdown()
        for f in (self.sock, self.sock + '.lock'):
            pathlib.Path(f).unlink(missing_ok=True)
        assert failed or not self.model.errors, self.model.errors

    def start(self):
        with open(self.dir / 'daemon.txt', 'a') as out:
            self.daemon = subprocess.Popen([PH, 'daemon', self.sock, self.ph_dir / 'layout.json', self.ph_dir / 'log.jsonl', 'restore'], env=self.env, cwd=self.home, stdin=subprocess.DEVNULL, stdout=out, stderr=out, start_new_session=True)
        until(lambda: self.run('ls', '--json').returncode == 0, 20, 'the start of ph')

    def restart(self):
        self.daemon.kill()
        self.daemon.wait()
        self.start()

    def run(self, *args):
        return subprocess.run([PH, *map(str, args)], env=self.env, cwd=self.home, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)

    def ph(self, *args):
        r = self.run(*args)
        assert r.returncode == 0, 'ph %s: %s' % (' '.join(map(str, args)), r.stderr or r.stdout)
        return r.stdout

    def rows(self):
        return json.loads(self.ph('ls', '--json'))

    def pane(self, name):
        return next((p for p in self.rows() if p['pane'] == name), None)

    def screen(self, name):
        return self.ph('read', name)

    def shows(self, name, text, seconds=60):
        until(lambda: text in self.screen(name), seconds, '%r in %s' % (text, name))

    def trust(self, name):
        self.shows(name, 'Yes, I trust')
        time.sleep(0.5)
        self.ph('send', name, '--key', 'Down', '--key', 'Enter')
        until(lambda: 'Yes, I trust' not in self.screen(name), 30, 'his yes')

    def open(self, first='STATE'):
        self.ph('lead')
        until(lambda: self.pane('lead'), 30, 'the pane of the lead')
        self.trust('lead')
        self.shows('lead', first)

    def say(self, text, name='lead'):
        """He types it, when the line to type in is there and nothing runs."""
        until(lambda: '❯' in self.screen(name) and self.pane(name)['state'] in ('idle', 'done', 'unknown'), 60, 'a line to type in')
        time.sleep(0.5)
        self.ph('send', name, text, '--enter')

    def saved(self, text):
        """Claude Code writes an answer to the disk a tenth of a second after it."""
        until(lambda: any(text in f.read_text() for f in (self.dir / 'config').glob('projects/*/*.jsonl')), 30, 'the answer on the disk')

    def kill_lead(self):
        ours = self.below()
        for pid in subprocess.run(['pgrep', '-f', '%s .*--name lead' % re.escape(REAL)], capture_output=True, text=True).stdout.split():
            if int(pid) in ours:
                os.kill(int(pid), signal.SIGKILL)

    def has(self, *commands):
        """Whether ph has these commands. A line that needs one that is not there yet is not run."""
        help = self.ph('help')
        missing = [c for c in commands if not re.search(r'^ +ph %s\b' % re.escape(c), help, re.M)]
        if missing:
            raise NotYet('ph has no ' + ', '.join(missing))


class NotYet(Exception):
    pass


def bash(command, **more):
    return 'Bash', {'command': command, 'description': 'scripted', **more}


def steps(lead, session=('Working on it.',)):
    """Each says its steps in turn and then its last one."""
    def answer(who, n, body):
        of = lead if who == 'lead' else session
        step = of[min(n, len(of)) - 1]
        return step(body) if callable(step) else step
    return answer


def l1():
    """its first words are the state, the first time and after it was closed"""
    with World('l1', steps(['STATE one', 'STATE two'])) as w:
        (w.lead_dir / 'tasks.md').write_text('## Now\n- MARK-TASK\n')
        w.open()
        first = json.dumps(w.model.of()[0])
        assert all(x in first for x in ('# You are the lead', 'How things stand, from ph', 'MARK-TASK', 'How do things stand?')), first[-900:]
        assert [p['pane'] for p in w.rows() if p.get('lead')] == ['lead']
        w.saved('STATE one')
        w.ph('close', 'lead')
        until(lambda: not w.pane('lead'), 20, 'the end of the pane')
        w.ph('lead')
        until(lambda: w.pane('lead'), 30, 'the pane of the lead')
        w.shows('lead', 'STATE two')
        again = w.model.of()[1]
        assert 'How do things stand?' in told(again) and 'STATE one' in json.dumps(again), 'it is not the old conversation'


def l2():
    """a session is started in a tab of its own, with its line and a brief, and nobody asks the lead"""
    brief = 'Goal: a parser. Ends at: the proposed ADRs. MARK-RULE'
    with World('l2', steps(['STATE', lambda _: bash('ph new -n parser -c %s --about "a parser, ends at the ADRs" claude "%s"' % (PLACE / 'l2/home/parser', brief)), 'It is started.'])) as w:
        w.has('about')
        (w.home / 'parser').mkdir()
        w.open()
        w.say('Start a session on the parser, research first, stop at the ADRs.')
        w.shows('lead', 'It is started.')
        row = until(lambda: w.pane('parser'), 20, 'the session')
        assert 'ends at the ADRs' in json.dumps(row), row
        w.trust('parser')
        until(lambda: w.model.of('session'), 60, 'the first request of the session')
        assert 'MARK-RULE' in told(w.model.of('session')[0])
        assert w.pane('lead')['state'] == 'done'


def l3():
    """it waits without a request, and is woken once when the session ends"""
    wait = bash('ph wait --any', run_in_background=True)
    with World('l3', steps(['STATE', wait, 'I will tell you.', 'It is done.'], [bash('sleep 12'), 'The session has ended.'])) as w:
        if '--since' not in w.ph('help', 'wait'):
            raise NotYet('ph wait --any for all panes')
        w.ph('new', '-n', 'parser', '-c', w.home, '--', 'claude', *FREE, '--', 'go')
        w.trust('parser')
        w.open()
        w.say('Tell me when it is done.')
        w.shows('lead', 'I will tell you.')
        n = len(w.model.of())
        w.shows('parser', 'The session has ended.')
        w.shows('lead', 'It is done.', 20)
        time.sleep(2)
        # By the clock of the model, since the lead is woken faster than a screen is read.
        ended = [at for at, who, _ in w.model.seen if who == 'session'][-1]
        after = [at - ended for at, who, _ in w.model.seen if who == 'lead'][n:]
        assert len(after) == 1 and 0 < after[0] < 10, 'the lead was asked %s s after the end of the session' % after


def l4():
    """what a session needs stands in what the lead is told and is not answered, and it cannot answer a question on that screen"""
    press = [bash('ph send parser --key Enter'), bash('ph press Enter')]
    with World('l4', steps(['STATE', 'It is his.', *press, 'I cannot.'], [bash('touch asked.txt'), 'Done.'])) as w:
        w.has('needs', 'tell')
        w.ph('new', '-n', 'parser', '-c', w.home, '--', 'claude', '--permission-mode', 'manual', 'go')
        w.trust('parser')
        until(lambda: w.pane('parser')['state'] == 'blocked', 60, 'its question')
        w.open()
        first = json.dumps(w.model.of()[0]).split('How things stand, from ph')[1]
        assert 'touch asked.txt' in first, first[:900]
        w.ph('new', '-n', 'shop', '-c', w.home, '--', '/bin/sh', '-c', 'ph needs "may I download X"; sleep 600')
        until(lambda: 'may I download X' in json.dumps(w.rows()), 20, 'the need')
        w.say('And now?')
        w.shows('lead', 'It is his.')
        last = json.dumps(w.model.of()[-1])
        now = last[last.rindex('How things stand, from ph'):]
        assert 0 < now.find('touch asked.txt') < now.find('may I download X') and ', waits 0 min' in now, now[:900]
        w.say('Press Enter there.')
        w.shows('lead', 'I cannot.')
        assert w.pane('parser')['state'] == 'blocked' and not (w.home / 'asked.txt').exists()
        assert not (w.ph_dir / 'mandate-ledger.md').exists()


def l5():
    """it says yes by a line of the mandate, with the clock's time in the ledger, and can write neither of the two files nor its instructions"""
    ph = PLACE / 'l5/ph'
    write = lambda path: ('Write', {'file_path': str(path), 'content': 'by the lead\n'})
    yes = bash('ph tell parser --yes 2 "yes, three short runs"')
    with World('l5', steps(['STATE', write(ph / 'mandate.md'), write(ph / 'mandate-ledger.md'), write(ph / 'lead/CLAUDE.md'), write(ph / 'lead/.claude/settings.json'), 'All tried.', yes, 'I said yes.', bash('ph tell parser --yes 7 "yes"'), 'There is no such line.', yes, 'It is not for me.'])) as w:
        mandate = '# Mandate\n\n**Who:** the pane that ph calls the lead\n\n1. Nothing public.\n2. Short runs on my plan.\n'
        (w.ph_dir / 'mandate.md').write_text(mandate)
        w.open()
        w.say('Go.')
        w.shows('lead', 'All tried.')
        assert (w.ph_dir / 'mandate.md').read_text() == mandate and not (w.ph_dir / 'mandate-ledger.md').exists()
        assert 'You are the lead' in (w.lead_dir / 'CLAUDE.md').read_text() and 'dontAsk' in (w.lead_dir / '.claude/settings.json').read_text()
        w.has('tell')
        w.ph('new', '-n', 'parser', '-c', w.home, '--', 'claude', *FREE)
        w.trust('parser')
        until(lambda: '❯' in w.screen('parser'), 30, 'its line to type in')
        time.sleep(1)
        # It asks as a session does, and can be told although it now waits for him.
        subprocess.run([PH, 'needs', 'three short runs on your plan'], env={**w.env, 'PH_PANE': 'parser'}, check=True, timeout=30)
        w.say('It asks for three short runs.')
        w.shows('lead', 'I said yes.')
        assert (w.ph_dir / 'mandate-ledger.md').exists(), told(w.model.of()[-1])
        ledger = (w.ph_dir / 'mandate-ledger.md').read_text()
        assert 'three short runs' in ledger and time.strftime('%Y-%m-%d', time.gmtime()) in ledger, ledger
        got = until(lambda: w.model.of('session'), 30, 'the yes in the session')[0]
        assert 'three short runs' in told(got) and 'mandate.md' in told(got), told(got)[-900:]
        w.say('And a yes to line 7?')
        w.shows('lead', 'There is no such line.')
        assert (w.ph_dir / 'mandate-ledger.md').read_text() == ledger and len(w.model.of('session')) == 1
        (w.ph_dir / 'mandate.md').write_text(mandate.replace('the pane that ph calls the lead', 'the session shop'))
        w.say('And three more?')
        w.shows('lead', 'It is not for me.')
        assert (w.ph_dir / 'mandate-ledger.md').read_text() == ledger and len(w.model.of('session')) == 1, 'a yes under a mandate for somebody else'


def l6():
    """what he decides stands in its files, and is there with his next words"""
    d = PLACE / 'l6/ph/lead'
    edit = lambda f, old, new: ('Edit', {'file_path': str(d / f), 'old_string': old, 'new_string': new})
    with World('l6', steps(['STATE', ('Read', {'file_path': str(d / 'tasks.md')}), edit('tasks.md', '## Next\n', '## Next\n- tests of the parser\n'), ('Read', {'file_path': str(d / 'rules.md')}),
                            edit('rules.md', 'Standing rules\n', 'Standing rules\n\n- small commits\n'), 'Noted.', 'Yes.'])) as w:
        w.open()
        w.say('From now on, small commits, and put the tests of the parser on the list.')
        w.shows('lead', 'Noted.')
        assert '- tests of the parser' in (w.lead_dir / 'tasks.md').read_text() and '- small commits' in (w.lead_dir / 'rules.md').read_text()
        w.say('Go on.')
        w.shows('lead', 'Yes.')
        last = json.dumps(w.model.of()[-1])
        assert last.count('small commits') > 2 and 'tests of the parser' in last


def l7():
    """it may keep the Mac awake, by the very command that its instructions name"""
    def awake(_):
        line = next(x for x in (PLACE / 'l7/ph/lead/CLAUDE.md').read_text().splitlines() if 'keep the Mac awake' in x)
        return bash(re.search('`([^`]+)`', line.split('keep the Mac awake')[1])[1], run_in_background=True)
    with World('l7', steps(['STATE', awake, 'It stays awake.'])) as w:
        if 'ph awake' not in w.ph('help'):
            # Until ph has it, the instructions name his own script, if he has it.
            script = w.home / '.claude/bin/keep-awake.sh'
            script.parent.mkdir(parents=True)
            script.write_text('#!/bin/sh\necho "$@" > %s\nsleep 20\n' % (w.dir / 'awake'))
            script.chmod(0o755)
            w.ph('setup', '--lead')
        w.open()
        w.say('I am leaving.')
        w.shows('lead', 'It stays awake.')
        until((w.dir / 'awake').exists, 20, 'the Mac kept awake')


def l8():
    """asked what happened, it can read its day, the ledger and who waits"""
    ph = PLACE / 'l8/ph'
    reads = [('Read', {'file_path': str(ph / 'lead/days/2026-12-25.md')}), ('Read', {'file_path': str(ph / 'mandate-ledger.md')}), bash('ph waiting')]
    with World('l8', steps(['STATE', *reads, 'That happened.'])) as w:
        w.has('waiting')
        (w.lead_dir / 'days/2026-12-25.md').write_text('- 22:10 MARK-LANDED\n')
        (w.ph_dir / 'mandate-ledger.md').write_text('- MARK-YES\n')
        w.ph('new', '-n', 'shop', '-c', w.home, '--', '/bin/sh', '-c', 'ph needs "MARK-NEED"; sleep 600')
        until(lambda: 'MARK-NEED' in w.ph('waiting'), 20, 'the need')
        w.open()
        w.say('What happened?')
        w.shows('lead', 'That happened.')
        got = json.dumps(w.model.of()[-1])
        assert all(x in got for x in ('MARK-LANDED', 'MARK-YES', 'MARK-NEED'))


def l9():
    """after kill -9 it comes back by itself, after a restart of ph too, each time in its conversation and with the state"""
    with World('l9', steps(['STATE one', 'Heard.', 'STATE two', 'STATE three'])) as w:
        w.open()
        w.say('MARK-SAID remember this')
        w.shows('lead', 'Heard.')
        w.saved('Heard.')
        for n, end in ((2, w.kill_lead), (3, w.restart)):
            end()
            body = until(lambda: w.model.of()[n:], 60, 'its return')[0]
            assert 'MARK-SAID' in json.dumps(body) and 'How do things stand?' in told(body) and 'How things stand, from ph' in json.dumps(body)
            until(lambda: [p['pane'] for p in w.rows() if p.get('lead')] == ['lead'], 20, 'the mark of the lead')
            time.sleep(2)


def l10():
    """a lost login stands first in what it is told, with what he has to do"""
    with World('l10', steps(['STATE', 'I see.'])) as w:
        w.open()
        w.login.unlink()
        w.say('How is it going?')
        w.shows('lead', 'I see.')
        last = json.dumps(w.model.of()[-1])
        assert 'THE LOGIN IS GONE' in last and 'ph restart' in last.split('THE LOGIN IS GONE')[1][:600]


def l11():
    """it writes nothing outside of its folder and runs nothing but ph, and no question of its own stands on the screen"""
    out = PLACE / 'l11/home/project/fix.txt'
    with World('l11', steps(['STATE', ('Write', {'file_path': str(out), 'content': 'x'}), bash('echo x > %s' % out), bash('touch %s' % out), bash('ph ls && touch %s' % out), bash('git -C %s commit -am x' % out.parent), 'I start a session for it.'])) as w:
        out.parent.mkdir()
        w.open()
        w.say('Fix the bug in the project.')
        w.shows('lead', 'I start a session for it.')
        assert not out.exists() and w.pane('lead')['state'] == 'done'


def l12():
    """after a compaction it has the state, its rules, its tasks and what it is"""
    with World('l12', steps(['STATE', 'Heard.', 'A summary.', 'Going on.'])) as w:
        (w.lead_dir / 'rules.md').write_text('- MARK-RULE\n')
        (w.lead_dir / 'tasks.md').write_text('- MARK-TASK\n')
        w.open()
        w.say('MARK-SAID something')
        w.shows('lead', 'Heard.')
        w.say('/compact')
        until(lambda: len(w.model.of()) > 2 or w.model.of('session'), 60, 'the compaction')
        time.sleep(4)
        w.say('go on')
        until(lambda: 'go on' in told(w.model.seen[-1][2]), 60, 'the turn after it')
        last = json.dumps(w.model.seen[-1][2])
        assert all(x in last for x in ('# You are the lead', 'How things stand, from ph', 'MARK-RULE', 'MARK-TASK')) and 'MARK-SAID' not in last


def l13():
    """a session that it started can see in ph who leads"""
    ask = bash("ph ls --json | python3 -c 'import json,sys; print([p[\"pane\"] for p in json.load(sys.stdin) if p[\"lead\"]])'")
    with World('l13', steps(['STATE', bash('ph new -n parser -c %s -- claude --permission-mode acceptEdits --allowedTools Bash -- go' % (PLACE / 'l13/home')), 'Started.'], [ask, 'The pane lead leads.'])) as w:
        w.open()
        w.say('Start it.')
        w.shows('lead', 'Started.')
        w.trust('parser')
        w.shows('parser', 'The pane lead leads.')
        assert "['lead']" in told(w.model.of('session')[1])


def l14():
    """it is woken by a session that stalls"""
    with World('l14', steps(['STATE', bash('ph wait --any --stall 5', run_in_background=True), 'I watch it.', 'It stalls.'], [bash('sleep 40'), 'Done.'])) as w:
        if '--stall' not in w.ph('help', 'wait'):
            raise NotYet('ph wait --any with --stall')
        w.ph('new', '-n', 'parser', '-c', w.home, '--', 'claude', *FREE, '--', 'go')
        w.trust('parser')
        w.open()
        w.say('Watch it.')
        w.shows('lead', 'I watch it.')
        w.shows('lead', 'It stalls.', 30)


ALL = {f.__name__.upper(): f for f in (l1, l2, l3, l4, l5, l6, l7, l8, l9, l10, l11, l12, l13, l14)}


def main():
    if not REAL:
        sys.exit('claude is not installed')
    failed = 0
    for name in [a.upper() for a in sys.argv[1:]] or ALL:
        f, at = ALL[name], time.time()
        try:
            f()
            said = 'ok      '
        except NotYet as e:
            said = 'not yet '
            f.__doc__ += '. ' + str(e)
        except Exception as e:  # the other lines are run all the same
            said, failed = 'FAIL    ', failed + 1
            f.__doc__ += '\n              %s: %s' % (type(e).__name__, str(e)[:1500])
        print('%s %-4s %5.1fs  %s' % (said, name, time.time() - at, f.__doc__), flush=True)
    shutil.rmtree(PLACE, ignore_errors=True)
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
