#!/usr/bin/env python3
"""The questions of the real Codex, Copilot and Claude Code on cards of the Phactory Floor, in a ph of its own with homes of its own and a
scripted model: no login, no cost, nothing of the host user's. An agent counts as supported when all of its lines pass; which version
that was stands in docs/agents-support.md.

    make agents-real [AGENTS="codex copilot claude"]        WITHOUT_HOOK=1 leaves out what ph setup writes: then `long` has to fail

It answers the questions of these throwaway sessions itself, by keys at a window of its own: whether a made-up folder and the hook of
ph are trusted, and whether `touch` may run. That a real model follows what it is told is not shown here. Standard library only."""
import ctypes, fcntl, http.server, json, os, pathlib, pty, re, shutil, signal, struct, subprocess, sys, termios, threading, time
ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools/lead-eval'))
import accept
from accept import World, until

def wanted(text, answered):
    """The command that the model is to run: the last "RUN: command :END" that has no result yet."""
    runs = list(re.finditer(r'RUN: (.+?) :END', text))
    return runs[-1].group(1) if runs and text.rfind(answered) < runs[-1].start() else None

def messages(who, n, body):
    """Claude Code and Copilot."""
    command, names = wanted(json.dumps(body['messages']), '"tool_result"'), [t.get('name') for t in body.get('tools', [])]
    return ('Bash' if 'Bash' in names else 'bash', {'command': command, 'description': 'A test'}) if command else 'DONE'

class Responses(http.server.BaseHTTPRequestHandler):
    """Codex. It reaches its shell through a tool that runs JavaScript."""
    protocol_version = 'HTTP/1.1'
    def log_message(self, *_): pass
    def out(self, b, kind):
        self.send_response(200); self.send_header('content-type', kind); self.send_header('content-length', str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self): self.out(b'{"data":[],"models":[]}', 'application/json')
    def do_POST(self):
        try: body = json.loads(self.rfile.read(int(self.headers.get('content-length') or 0)))
        except ValueError: body = {}
        command = wanted(json.dumps(body.get('input', [])), 'call_output')
        if command:
            args = {'cmd': command, 'sandbox_permissions': 'require_escalated', 'justification': 'May I run this outside of the sandbox?'}
            item = {'type': 'custom_tool_call', 'id': 'ctc_1', 'call_id': 'call_%d' % time.time_ns(), 'namespace': 'functions', 'name': 'exec', 'input': 'const r = await tools.exec_command(%s); text(r.output)' % json.dumps(args)}
        else:
            item = {'type': 'message', 'role': 'assistant', 'id': 'msg_1', 'content': [{'type': 'output_text', 'text': 'DONE'}]}
        usage = {'input_tokens': 1, 'output_tokens': 1, 'total_tokens': 2, 'input_tokens_details': None, 'output_tokens_details': None}
        ev = [{'type': 'response.created', 'response': {'id': 'r1'}}, {'type': 'response.output_item.done', 'output_index': 0, 'item': item}, {'type': 'response.completed', 'response': {'id': 'r1', 'usage': usage}}]
        self.out(''.join('event: %s\ndata: %s\n\n' % (e['type'], json.dumps(e)) for e in ev).encode(), 'text/event-stream')

def program(pid):
    b = ctypes.create_string_buffer(4096); ctypes.CDLL('/usr/lib/libproc.dylib').proc_pidpath(pid, b, 4096); return b.value.decode()

class Rig(World):
    def __init__(self):
        super().__init__('real', messages)
        self.server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Responses)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        bin, self.codex, self.copilot = self.dir / 'bin', self.dir / 'codex', self.dir / 'copilot'
        self.codex.mkdir(); self.copilot.mkdir()
        (self.codex / 'config.toml').write_text('model = "gpt-6.2-astra"\nmodel_provider = "mine"\ncheck_for_update_on_startup = false\n[analytics]\nenabled = false\n[model_providers.mine]\nname = "mine"\nbase_url = "http://127.0.0.1:%d/v1"\nwire_api = "responses"\nenv_key = "MINE_KEY"\nrequires_openai_auth = false\n' % self.server.server_port)
        (self.dir / 'config/settings.json').write_text(json.dumps({'permissions': {'ask': ['Bash(touch *)']}}))
        for name, lines in {'codex': 'export CODEX_HOME=%s MINE_KEY=made-up' % self.codex,
                            'copilot': 'export COPILOT_HOME=%s COPILOT_OFFLINE=true COPILOT_AUTO_UPDATE=false COPILOT_PROVIDER_TYPE=anthropic COPILOT_PROVIDER_BASE_URL=%s COPILOT_PROVIDER_API_KEY=made-up COPILOT_MODEL=claude-opus-5-6' % (self.copilot, self.model.url)}.items():
            if real := shutil.which(name):
                (bin / name).write_text('#!/bin/sh\n%s\nexec %s "$@"\n' % (lines, os.path.realpath(real))); (bin / name).chmod(0o755)
        node = shutil.which('node')
        self.env.update(PH_TERMINAL=program(os.getpid()), PATH=self.env['PATH'] + (':' + os.path.dirname(node) if node else ''), CLAUDE_CONFIG_DIR=str(self.dir / 'config'), CODEX_HOME=str(self.codex), COPILOT_HOME=str(self.copilot))

    def __enter__(self):
        try: self.begin()
        except BaseException:
            self.__exit__(True)
            raise
        return self

    def begin(self):
        app = self.home / 'target/helper/φactory.app/Contents'; (app / 'MacOS').mkdir(parents=True)
        shutil.copy(ROOT / 'target/helper/release/phactory-notify', app / 'MacOS'); (app / 'Info.plist').write_text('<plist>1</plist>')
        if not os.environ.get('WITHOUT_HOOK'):
            r = subprocess.run([accept.PH, 'setup', '--notify', '--ad-hoc'], env={k: v for k, v in self.env.items() if k not in ('PH_DIR', 'PH_SOCK')}, cwd=self.home, stdin=subprocess.DEVNULL, capture_output=True, text=True)
            assert r.returncode == 0 and (self.codex / 'hooks.json').exists() and (self.copilot / 'hooks/ph.json').exists(), r.stdout + r.stderr
        self.start()
        self.person()
        self.ph('phantom'); until(lambda: self.pane('phantom'), 30, 'the pane of the phantom')
        self.shows('phantom', 'Yes, I trust'); self.press('phantom', '\x1b[B', '\r'); until(lambda: 'Yes, I trust' not in self.screen('phantom'), 30, 'the trust in the phantom')
        before = {p['pane'] for p in self.rows()}
        self.ph('phantom', 'panel=exec %s floor' % (ROOT / 'target/tools/release/phfake')); self.ph('focus', 'phantom')
        self.floor = until(lambda: next(iter({p['pane'] for p in self.rows()} - before), None), 20, 'the Floor')
        self.shows(self.floor, 'FLOOR')

    def __exit__(self, failed, *_):
        try: super().__exit__(True)
        finally:
            self.server.shutdown()
            # Codex leaves a server of its own behind, which is under no pane: it runs from this folder, which has our number in it.
            for sig in (signal.SIGTERM, signal.SIGKILL):
                ours = [int(l.split(None, 1)[0]) for l in subprocess.run(['/bin/ps', '-axo', 'pid=,command='], capture_output=True, text=True).stdout.splitlines() if str(self.dir) + '/codex/' in l]
                for pid in ours:
                    try: os.kill(pid, sig)
                    except ProcessLookupError: pass
                time.sleep(1 if ours else 0)
            if not failed: shutil.rmtree(accept.PLACE, ignore_errors=True)

    def person(self):
        """A window at which somebody types: this Python stands for the terminal app, and answers as Ghostty does, since the Floor stands only
        in a window that shows pictures."""
        pid, self.keys = pty.fork()
        if pid == 0:
            os.chdir(self.home); os.execve(accept.PH, [accept.PH, 'attach'], {**self.env, 'TERM': 'xterm-ghostty', 'TERM_PROGRAM': 'ghostty'})
        fcntl.ioctl(self.keys, termios.TIOCSWINSZ, struct.pack('HHHH', 28, 200, 3200, 924)); os.kill(pid, signal.SIGWINCH)
        answers = {b'\x1b[>q': b'\x1bP>|ghostty 1.4.0\x1b\\', b'\x1b[?u': b'\x1b[?0u', b'\x1b]10;?': b'\x1b]10;rgb:c0c0/c0c0/c0c0\x1b\\', b'\x1b]11;?': b'\x1b]11;rgb:1010/2020/3030\x1b\\', b'\x1b]12;?': b'\x1b]12;rgb:ffff/cccc/0000\x1b\\',
                   b'\x1b]4;1;?': b'\x1b]4;1;rgb:d6d6/3232/3232\x1b\\', b'\x1b[16t': b'\x1b[6;33;16t', b'\x1b[c': b'\x1b[?62;22c'}
        def read(fd):
            while True:
                try: b = os.read(fd, 65536)
                except OSError: return
                if not b: return
                for q, a in answers.items():
                    if q in b: os.write(fd, a)
        threading.Thread(target=read, args=(self.keys,), daemon=True).start()
        time.sleep(1.5)

    def press(self, pane, *keys):
        self.ph('focus', pane); until(lambda: self.pane(pane)['focused'], 10, pane + ' in front'); time.sleep(0.4)
        for k in keys: os.write(self.keys, k.encode()); time.sleep(0.3)

    def cards(self):
        f = self.lead_dir / 'asks.json'
        return {q['pane']: q for q in json.loads(f.read_text())} if f.exists() else {}

    def card(self, pane, has, seconds=30):
        # Without what breaks its rows: what fits on the screen is shown as it stands there.
        bare = lambda s: re.sub('[\\s│]', '', s)
        return until(lambda: (q := self.cards().get(pane)) and bare(has) in bare(q['text']) and q, seconds, 'a card of %s with %r' % (pane, has[:60]))

    def answer(self, word, pane):
        self.press(self.floor, '%s %s\r' % (word, pane))
        until(lambda: '%s has the %s' % (pane, word) in self.screen(self.floor), 15, 'the %s for %s' % (word, pane))
        until(lambda: pane not in self.cards(), 15, 'the end of the card of ' + pane)

    def ask(self, pane, command):
        """The person types it, once the last turn is over."""
        until(lambda: self.pane(pane)['state'] in ('idle', 'done'), 60, pane + ' at rest'); time.sleep(0.5)
        self.ph('send', pane, 'RUN: %s :END' % command); time.sleep(1)
        # What follows a long text at once is a part of it for some.
        for _ in range(4):
            self.ph('send', pane, '--key', 'Enter')
            try: return until(lambda: self.pane(pane)['state'] not in ('idle', 'done'), 4, 'its turn')
            except AssertionError: pass
        raise AssertionError('%s did not begin a turn' % pane)

class Agent:
    def __init__(self, rig, name): self.rig, self.name = rig, name

    def open(self, pane):
        r, folder = self.rig, self.rig.dir / 'work' / pane
        folder.mkdir(parents=True); subprocess.run(['git', 'init', '-q', folder], check=True)
        r.ph('new', '-n', pane, '-c', folder, '--', self.name)
        card = r.card(pane, str(folder) if self.name != 'copilot' else 'Do you trust the files in this folder?', 60)
        assert r.pane(pane)['state'] == 'blocked', 'the pane does not wait for the host user'
        said = r.run('tell', pane, 'hello')
        assert said.returncode and 'did not get it' in said.stderr, 'a message went into the question: ' + said.stdout + said.stderr
        r.answer('yes', pane)
        if self.name == 'codex' and not os.environ.get('WITHOUT_HOOK') and not getattr(self, 'known', False):
            r.shows(pane, 'Hooks need review'); time.sleep(0.5); r.press(pane, '\x1b[B', '\r'); self.known = True
        until(lambda: r.pane(pane)['state'] in ('idle', 'done'), 60, 'the end of the question about the folder')
        return folder

    def lines(self):
        r, n = self.rig, self.name
        a, b = n + '1', n + '2'
        def trust(): self.at = self.open(a)
        def yes():
            r.ask(a, 'touch yes.txt'); r.card(a, 'touch yes.txt')
            said = r.run('tell', a, 'hello'); assert said.returncode and 'it asks something' in said.stderr, said.stdout + said.stderr
            r.answer('yes', a); until((self.at / 'yes.txt').exists, 15, 'the file')
        def no():
            r.ask(a, 'touch no.txt'); r.card(a, 'touch no.txt'); r.answer('no', a)
            until(lambda: r.pane(a)['state'] in ('idle', 'done'), 30, 'the end of the turn'); assert not (self.at / 'no.txt').exists(), 'it ran after a no'
        def changed():
            r.ask(a, 'touch first.txt'); old = r.card(a, 'touch first.txt')
            r.press(a, '\x1b[27u'); until(lambda: r.pane(a)['state'] in ('idle', 'done'), 30, 'the end of the turn')
            r.ask(a, 'touch second.txt'); new = r.card(a, 'touch second.txt')
            assert old['code'] != new['code'], 'the same code for another question'
            time.sleep(1.5); assert not (self.at / 'second.txt').exists(), 'it ran unasked'
            r.answer('yes', a); until((self.at / 'second.txt').exists, 15, 'the file'); assert not (self.at / 'first.txt').exists(), 'the first one ran'
        def long():
            command = 'touch ' + ' '.join('file%d-abcdefghijklmnopqrstuvwxyz.txt' % i for i in range(130)) + ' the-end.txt'
            r.ask(a, command); r.card(a, command); r.answer('yes', a); until((self.at / 'the-end.txt').exists, 20, 'the last file')
        def two():
            other = self.open(b)
            many = lambda w: 'touch ' + ' '.join('%s%d-abcdefghijklmnopqrstuvwxyz.txt' % (w, i) for i in range(130)) + ' %s-end.txt' % w
            r.ask(a, many('one')); r.ask(b, many('two'))
            r.card(a, many('one')); r.card(b, many('two'))
            r.answer('yes', b); until((other / 'two-end.txt').exists, 20, 'the file of the second'); assert not (self.at / 'one-end.txt').exists(), 'the first ran too'
            r.answer('no', a)
        def restart():
            r.ask(a, 'touch again.txt'); r.card(a, 'touch again.txt')
            r.restart(); r.person(); until(lambda: 'FLOOR' in r.screen(r.floor), 30, 'the Floor')
            until(lambda: r.pane(a) and r.pane(a)['state'] != 'unknown' and r.pane(a)['program'] == n, 60, 'the session')
            # Copilot trusts a folder for a session only, unless one says otherwise.
            if n == 'copilot': r.card(a, 'Do you trust the files in this folder?', 60); r.answer('yes', a)
            # The question stands there again, or the turn is over, with ph's word to go on perhaps, and the next one asks.
            try: r.card(a, 'touch again.txt', 25)
            except AssertionError: r.ask(a, 'touch again.txt'); r.card(a, 'touch again.txt')
            r.answer('yes', a); until((self.at / 'again.txt').exists, 20, 'the file')
        # What Claude Code shows of a long command is its own screen's matter: its five acts come through its hook, whole.
        return [trust, yes, no, changed] + ([] if n == 'claude' else [long, two]) + [restart]

def main():
    agents, bad = sys.argv[1:] or ['codex', 'copilot', 'claude'], 0
    for name in agents:
        if not shutil.which(name): print('%-8s is not installed' % name); bad += 1; continue
        version = subprocess.run([shutil.which(name), '--version'], capture_output=True, text=True, stdin=subprocess.DEVNULL).stdout.split('\n')[0]
        print('%s: %s' % (name, version), flush=True)
        with Rig() as rig:
            for line in Agent(rig, name).lines():
                t = time.time()
                try: line(); print('  ok    %-8s %4.1f s' % (line.__name__, time.time() - t), flush=True)
                except Exception as e:
                    bad += 1; print('  FAIL  %-8s %s' % (line.__name__, str(e)[:300]), flush=True)
                    for p in rig.rows():
                        if p['program'] == name: print('        %s %s %s %s' % (p['pane'], p['state'], p['kind'], p['message'])); print('\n'.join('        | ' + l[:160] for l in rig.screen(p['pane']).splitlines() if l.strip())[-3000:])
                    print('        cards: %s\n        Floor: %s' % ({k: q['text'][:200] for k, q in rig.cards().items()}, rig.screen(rig.floor)[-300:]), flush=True)
                    break  # what comes after would stand on it
    print('all passed' if not bad else '%d failed' % bad)
    return bool(bad)

if __name__ == '__main__': sys.exit(main())
