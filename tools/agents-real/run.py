#!/usr/bin/env python3
"""The questions of the real Codex, Copilot and Claude Code on cards of the Phactory Floor, in a ph of its own with homes of its own and a
scripted model: no login, no cost, nothing of the host user's. The phantom beside the Floor is a stand-in (phfake), and only where Claude Code
itself is tried it is the real one. An agent counts as supported when all of its lines pass; which version
that was stands in docs/agents-support.md.

    make agents-real [AGENTS="codex copilot claude"]

It answers the questions of these throwaway sessions itself, by keys at a window of its own: whether a made-up folder is trusted, and
whether `touch`, or a push between 2 repositories made here, may run. That a real model follows what it is told is not shown here. Standard library only."""
import calendar, ctypes, fcntl, http.server, json, os, pathlib, pty, re, shutil, signal, struct, subprocess, sys, termios, threading, time
ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools/lead-eval'))
import accept
from accept import World, told, until

# The switches of its maker that Claude Code 2.1.358 needs to write a summary in the background and to ask about it. Found by leaving out all
# others. If a new version does not ask any more, look here first.
FLAGS = {'tengu_sepia_moth': True, 'tengu_gleaming_fair_reuse': True, 'tengu_amber_packet': True}

# What macOS closes for a Claude Code that looks for its flags, and for all that it starts: the network but for this Mac, the keychain, ssh, and
# the host user's own settings.
CLOSED = r'''(version 1)
(allow default)
(deny network-outbound)
(allow network-outbound (remote ip "localhost:*"))
(allow network-outbound (remote unix-socket (path-regex #"^/Users/[^/]+/\.ph-lead-eval-[0-9]+\.sock$")))
(deny process-exec (literal "/usr/bin/security"))
(deny process-exec (literal "/usr/bin/ssh"))
(deny mach-lookup (global-name "com.apple.SecurityServer"))
(deny mach-lookup (global-name "com.apple.securityd.xpc"))
(deny file-read* (regex #"^/Users/[^/]+/(\.ssh|\.claude|\.config|Library/Keychains)(/|$)"))
(deny file-read* (regex #"^/Users/[^/]+/\.claude\.json"))
(allow process-exec (with no-sandbox) (literal "/bin/ps"))
'''

def wanted(text, answered):
    """The command that the model is to run: the last "RUN: command :END" that has no result yet."""
    # A turn that goes on until ph is stopped, and not once its session knows of the stop.
    if 'HOLD-THE-TURN' in text and 'ph stopped at' not in text: time.sleep(40)
    runs = list(re.finditer(r'RUN: (.+?) :END', text))
    return runs[-1].group(1) if runs and text.rfind(answered) < runs[-1].start() else None

# What Claude Code asks the host user that is no permission.
ASKS = {'CHOICES': ('AskUserQuestion', {'questions': [{'question': 'Which colour?', 'header': 'Colour', 'multiSelect': False, 'options': [{'label': 'Red', 'description': 'Warm'}, {'label': 'Blue', 'description': 'Cold'}]}]}),
        'PLAN-ENDS': ('ExitPlanMode', {'plan': '1. Light the lamp.'})}

def messages(who, n, body):
    """Claude Code and Copilot. "view PATH" is a tool of Copilot, which asks for a path apart from a command."""
    # Not what a hook adds: after a restart ph gives the phantom the end of its log, with an old order in it.
    said = [m for m in body['messages'] if m['role'] != 'system']
    command, names = wanted(json.dumps(said), '"tool_result"'), [t.get('name') for t in body.get('tools', [])]
    tool, _, what = (command or '').partition(' ')
    if tool == 'view' and tool in names: return tool, {'path': what}
    if tool == 'subagent' and 'Agent' in names: return 'Agent', {'description': 'A test', 'subagent_type': 'general-purpose', 'prompt': 'RUN: %s :END' % what}
    if tool in ASKS and ASKS[tool][0] in names: return ASKS[tool]
    return ('Bash' if 'Bash' in names else 'bash', {'command': command, 'description': 'A test'}) if command else 'DONE'

class Responses(http.server.BaseHTTPRequestHandler):
    """Codex. It reaches its shell through a tool that runs JavaScript."""
    protocol_version = 'HTTP/1.1'
    def log_message(self, *_): pass
    def out(self, b, kind):
        self.send_response(200); self.send_header('content-type', kind); self.send_header('content-length', str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self): self.out(b'{"data":[],"models":[]}', 'application/json')
    seen = []
    def do_POST(self):
        try: body = json.loads(self.rfile.read(int(self.headers.get('content-length') or 0)))
        except ValueError: body = {}
        self.seen.append(body)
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

def opened(*args):
    """The files that lsof lists for these arguments, each with the number of the process that has it open."""
    found, pid = [], 0
    for l in subprocess.run(['/usr/sbin/lsof', '-w', '-Fpn', *map(str, args)], capture_output=True, text=True, timeout=60).stdout.splitlines():
        if l[0] == 'p': pid = int(l[1:])
        elif l[0] == 'n': found.append((pid, l[1:]))
    return found

def hooks_in(line, ours, config):
    """Which of ph's own hooks a Codex was started with, word for word. Any other one, there or in its settings, makes the trial red. Its settings
    also keep what was trusted, as hooks.state, which is no hook."""
    found = {h for h in ours if h in line}
    for h in found: line = line.replace(h, '')
    assert not re.search(r'\bhooks(\.\w+)?\s*=', line), 'Codex was started with a hook that is not one of ph'
    assert not re.search(r'^\s*(\[+\s*hooks(?!\.state)\b|hooks\b(?!\.state).*=)', config, re.M), 'its settings have a hook'
    return found

def to_review(screen):
    """How many hooks Codex asks about. That screen names none of them."""
    n = re.search(r'(\d+) hooks? (?:is|are) new or changed', ' '.join(screen.split()))
    assert n, 'it does not say how many hooks are new: ' + screen[-600:]
    return int(n.group(1))

class Rig(World):
    def __init__(self, agent):
        super().__init__('real', messages)
        self.fake = ROOT / 'target/tools/release/phfake'
        # The host user lets this script say that a folder is trusted, only one that it makes and throws away, with a made-up home and login. The
        # warning of the mode without permission checks is theirs, so nothing here starts that mode. Whoever tries another agent starts no real one.
        self.real = agent == 'claude'
        if not self.real: (self.dir / 'bin/claude').unlink(); shutil.copy(self.fake, self.dir / 'bin/claude')
        self.server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Responses)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        bin, self.codex, self.copilot = self.dir / 'bin', self.dir / 'codex', self.dir / 'copilot'
        self.codex.mkdir(); self.copilot.mkdir()
        # Without its plugins, or it fetches a list of them from GitHub at each start (core-plugins/src/startup_sync.rs of 0.180.0), with a hooks.json in it.
        (self.codex / 'config.toml').write_text('model = "gpt-6.2-astra"\nmodel_provider = "mine"\ncheck_for_update_on_startup = false\n[analytics]\nenabled = false\n[model_providers.mine]\nname = "mine"\nbase_url = "http://127.0.0.1:%d/v1"\nwire_api = "responses"\nenv_key = "MINE_KEY"\nrequires_openai_auth = false\n[features]\nplugins = false\n' % self.server.server_port)
        # The pushes are allowed here, so what holds one is ph alone; only one with -C is asked for, as `held` needs it. Auto mode would ask a server for each, which this model does not have.
        (self.dir / 'config/settings.json').write_text(json.dumps({'permissions': {'allow': ['Bash(git push *)', 'Bash(git -c *)', 'Agent'], 'ask': ['Bash(touch *)', 'Bash(%s release create *)' % (bin / 'gh'), 'Bash(git -C * push *)']}, 'hooks': {'PermissionRequest': [{'hooks': [{'type': 'command', 'command': '%s hook --hold' % accept.PH, 'timeout': 86400}]}], 'PreToolUse': [{'matcher': 'Bash', 'hooks': [{'type': 'command', 'command': '[ -z "$PH_PANE" ] || %s hook --read || true' % accept.PH, 'timeout': 10}]}], 'UserPromptSubmit': [{'hooks': [{'type': 'command', 'command': 'echo THEIR-OWN-HOOK'}]}]}}))
        # The one act that is held here goes to this and nowhere else, by its whole path.
        (bin / 'gh').write_text('#!/bin/sh\necho "$@" >> %s\n' % (self.dir / 'released')); (bin / 'gh').chmod(0o755)
        for name, lines in {'codex': 'export CODEX_HOME=%s MINE_KEY=made-up' % self.codex,
                            'copilot': 'export COPILOT_HOME=%s COPILOT_OFFLINE=true COPILOT_AUTO_UPDATE=false COPILOT_PROVIDER_TYPE=anthropic COPILOT_PROVIDER_BASE_URL=%s COPILOT_PROVIDER_API_KEY=made-up COPILOT_MODEL=claude-opus-5-6' % (self.copilot, self.model.url)}.items():
            if real := shutil.which(name):
                (bin / name).write_text('#!/bin/sh\n%s\nexec %s "$@"\n' % (lines, os.path.realpath(real))); (bin / name).chmod(0o755)
        (self.home / '.zshrc').write_text('')  # or a resumed agent has another PATH than this
        node = shutil.which('node')
        self.env.update(PH_TERMINAL=program(os.getpid()), PATH=self.env['PATH'] + (':' + os.path.dirname(node) if node else ''), CLAUDE_CONFIG_DIR=str(self.dir / 'config'), CODEX_HOME=str(self.codex), COPILOT_HOME=str(self.copilot))

    def __enter__(self):
        try: self.begin()
        except BaseException:
            self.__exit__(True)
            raise
        return self

    def begin(self):
        # Somebody has used the phantom before, or its card would stand there (k62).
        self.lead_dir.mkdir(); (self.lead_dir / '.transcript').write_text('/an-older-talk')
        self.start()
        self.person()
        self.ph('phantom'); until(lambda: self.pane('phantom'), 30, 'the pane of the phantom')
        if not self.real: until(lambda: self.pane('phantom')['state'] == 'working', 30, 'the first turn of the stand-in for the phantom')
        else:
            self.shows('phantom', 'Yes, I trust')
            assert re.sub('\\s+', '', str(self.lead_dir)) in re.sub('\\s+', '', self.screen('phantom')) and accept.PLACE in self.lead_dir.parents, 'it asks for another folder than the one made here'
            self.press('phantom', '\x1b[B', '\r'); until(lambda: 'Yes, I trust' not in self.screen('phantom'), 30, 'the trust in the phantom')
        before = {p['pane'] for p in self.rows()}
        self.ph('set', 'panel=exec %s floor' % self.fake); self.ph('focus', 'phantom')
        self.floor = until(lambda: next(iter({p['pane'] for p in self.rows()} - before), None), 20, 'the Floor')
        self.shows(self.floor, 'FLOOR'); self.note()

    def __exit__(self, failed, *_):
        try: super().__exit__(True)
        finally:
            self.server.shutdown()
            # Codex leaves a server of its own behind, which is under no pane. World ends it if it was noted. If not: it writes its pid and the second it
            # began into its made-up home when it starts, and only a process with both is stopped.
            ps = lambda *a: subprocess.run(['/bin/ps', *a], capture_output=True, text=True, env={**os.environ, 'LC_ALL': 'C'}).stdout
            wrote = []
            for f in self.codex.glob('app-server-daemon/*.pid'):
                try: wrote.append(json.loads(f.read_text()))
                except (OSError, ValueError): print('no pid in ' + f.name, flush=True)
            for sig in (signal.SIGTERM, signal.SIGKILL):
                ours = [d['pid'] for d in wrote if ps('-o', 'lstart=', '-p', str(d['pid'])).split() == d['processStartTime'].split()]
                for pid in ours:
                    try: os.kill(pid, sig)
                    except ProcessLookupError: pass
                time.sleep(1 if ours else 0)
            # What is left is only named here: a folder in a command line does not say whose it is.
            left = [l.strip()[:200] for l in subprocess.run(['/bin/ps', '-axwwo', 'pid=,command='], capture_output=True, text=True).stdout.splitlines() if str(self.dir) + '/' in l]
            if left: print('LEFT RUNNING, ended by nobody:\n  ' + '\n  '.join(left), flush=True)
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
        until(lambda: pane not in self.cards(), 15, 'the end of the card of ' + pane); self.note()

    def ask(self, pane, command):
        """By a message, once the last turn is over: it waits for 10 seconds after a key that the person pressed there."""
        until(lambda: self.pane(pane)['state'] in ('idle', 'done'), 60, pane + ' at rest')
        until(lambda: self.run('tell', '--wake', pane, 'RUN: %s :END' % command).returncode == 0, 30, 'a message for ' + pane); self.note()

class Agent:
    def __init__(self, rig, name): self.rig, self.name = rig, name

    def folder(self, pane):
        folder = self.rig.dir / 'work' / pane
        folder.mkdir(parents=True); subprocess.run(['git', 'init', '-q', folder], check=True)
        return folder

    def open(self, pane, *level, args=()):
        r, folder = self.rig, self.folder(pane)
        r.ph('new', '-n', pane, '-c', folder, *level, '--', self.name, *args)
        card = r.card(pane, str(folder) if self.name != 'copilot' else 'Do you trust the files in this folder?', 60)
        assert r.pane(pane)['state'] == 'blocked', 'the pane does not wait for the host user'
        said = r.run('tell', pane, 'hello')
        assert said.returncode and 'did not get it' in said.stderr, 'a message went into the question: ' + said.stdout + said.stderr
        r.answer('yes', pane)
        rest = lambda: r.pane(pane)['state'] in ('idle', 'done')
        # Codex asks once for each hook that it does not know: the check of its commands, and with a level the reminder too. ph opens its page and reads them.
        until(lambda: rest() and not self.reviewing(pane) or self.asks_for_hooks(pane), 60, 'the end of the question about the folder')
        time.sleep(1)
        if self.reviewing(pane):
            assert self.name == 'codex', 'only Codex asks for hooks'
            self.reviews = getattr(self, 'reviews', 0) + 1
            self.trust_hooks(pane, folder); until(rest, 60, 'the end of the question about the hook')
        r.note()
        return folder

    def reviewing(self, pane): return re.search(r'hooks? needs? review', self.rig.screen(pane), re.I)
    def asks_for_hooks(self, pane): return 'Hooks need review' in self.rig.cards().get(pane, {'text': ''})['text']

    def two_answers(self, q):
        """Before any number is sent: on the card that ph makes when it could not read the hooks, the same number is another answer."""
        assert [(o['words'], o['is']) for o in q['options']] == [('Trust all and continue', 'yes'), ("Continue without trusting (hooks won't run)", 'no')], q

    def trust_hooks(self, pane, folder):
        """Only the hooks that the ph tried here gave this Codex: they are read where they come from, the number on the card has to be theirs, and each
        command on it has to run this very ph. Only then the yes is given, from the card."""
        r = self.rig; ours = {r.ph('told', w).strip() for w in ('codex-hook', 'codex-check')}
        assert len(ours) == 2 and all(accept.PH in h for h in ours), ours
        files = [str(f) for d in (r.codex, folder / '.codex', pathlib.Path('/etc/codex')) for f in d.glob('**/hooks.json')]
        assert not files and not (folder / '.codex').exists(), 'a file brings a hook along: %s' % (files or folder / '.codex')
        here = [p for p, at in opened('-a', '-d', 'cwd', '-p', ','.join(map(str, r.below()))) if at == str(folder)]
        config, given = (r.codex / 'config.toml').read_text(), set()
        for p in here: given |= hooks_in(subprocess.run(['/bin/ps', '-ww', '-o', 'command=', '-p', str(p)], capture_output=True, text=True).stdout, ours, config)
        q = r.card(pane, 'Hooks need review', 60)
        new, asked, bare = given - getattr(self, 'trusted', set()), to_review(q['text']), lambda t: re.sub(r'\s', '', t)
        assert new and asked == len(new), 'it asks about %d hooks, and %d of ph are new' % (asked, len(new))
        # Each command whole, as ph gave it, but for the breaks of its rows: Codex may cut one that is long.
        whole = [bare(json.loads(re.search(r'command=("(?:[^"\\]|\\.)*")', h).group(1))) for h in new]
        assert all(w in bare(q['text']) for w in whole) and len(re.findall('^  Command  ', q['text'], re.M)) == asked, 'the card has not each command of ph whole: ' + q['text']
        self.two_answers(q)
        after = []
        def over():
            """Codex is past that page. What it shows there once all are trusted stands for a moment only, and is kept for the output."""
            s = r.screen(pane); there = 'Lifecycle hooks' in s
            if there and not self.reviewing(pane): after[:] = s.splitlines()
            return pane not in r.cards() and not there and not self.reviewing(pane)
        r.press(r.floor, '1 %s\r' % pane)
        try: until(over, 60, 'the end of the page with the hooks')
        finally: print('        the list after the yes\n' + '\n'.join('        | ' + l[:230] for l in after if l.strip()), flush=True)
        self.trusted = given | getattr(self, 'trusted', set())

    def requests(self, *who):
        def strings(v):
            return [v] if isinstance(v, str) else [s for x in (v.values() if isinstance(v, dict) else v if isinstance(v, list) else []) for s in strings(x)]
        return ['\n'.join(strings({k: v for k, v in b.items() if k != 'tools'})) for b in (Responses.seen if self.name == 'codex' else [b for w in who or ['session'] for b in self.rig.model.of(w)])]

    def given(self, word):
        """All text of the last request with that word, also what the program says for itself. Not one that Codex makes for a title, which no hook is for."""
        return [t for t in self.requests() if word in t and 'a concise, single-line task title' not in t][-1]

    def lines(self):
        r, n = self.rig, self.name
        a, b = n + '1', n + '2'
        def trust(): self.at = self.open(a)
        def hooks():
            """Codex's question about hooks that it does not know, here those of ph. The card has each of them whole at any width, also where Codex cuts the long
            command: the no in full width, the no at about 147 columns, and at the end the yes in half the width, after which Codex asks no more.
            Printed is each card and what the screen shows after its answer."""
            def show(c, what): time.sleep(2); print('        %s\n%s' % (what, '\n'.join('        | ' + l[:230] for l in r.screen(c).splitlines() if l.strip())), flush=True)
            r.ph('new', '-n', 'beside', '--', '/bin/sh')
            for c, at, yes in (n + '22', '', False), (n + '23', n + '22', False), (n + '21', 'beside', True):
                folder = self.folder(c); r.ph('new', *(['--right', at] if at else []), '-n', c, '-c', folder, '--level', 'worker', '--', n)
                if at and not yes: r.ph('resize', c, 'left', '53')
                r.card(c, str(folder), 60); r.answer('yes', c)
                q = r.card(c, 'Hooks need review', 60); print('        its card: %s\n' % q['note'] + '\n'.join('        | ' + l[:600] for l in q['text'].splitlines()), flush=True)
                self.two_answers(q)
                if at: assert 'took the rest' in q['note'], 'nothing was cut here'
                if yes: self.trust_hooks(c, folder)
                else: r.press(r.floor, '2 %s\r' % c)
                until(lambda: r.pane(c)['state'] in ('idle', 'done') and c not in r.cards() and not self.reviewing(c), 60, 'the end of the question about the hooks'); show(c, 'after the yes' if yes else 'after the no')
        def yes():
            r.ask(a, 'touch yes.txt'); r.card(a, 'touch yes.txt')
            said = r.run('tell', a, 'hello'); assert said.returncode and 'it asks something' in said.stderr, said.stdout + said.stderr
            r.answer('yes', a); until((self.at / 'yes.txt').exists, 15, 'the file')
        def no():
            r.ask(a, 'touch no.txt'); r.card(a, 'touch no.txt'); r.answer('no', a)
            until(lambda: r.pane(a)['state'] in ('idle', 'done'), 30, 'the end of the turn'); assert not (self.at / 'no.txt').exists(), 'it ran after a no'
        def three():
            """A no that is the third answer or the fourth (2.1.358): its mark goes over others, below which Claude Code's own row of keys may be another one."""
            c = n + '31'; at = self.open(c, args=('--permission-mode', 'default'))
            r.ask(c, 'ln -s made-up three.txt'); q = r.card(c, 'ln -s made-up three.txt')
            m = re.search(r'^ *(\d)\. No', q['text'], re.M)  # what stands beside the no can be a yes to more than this
            assert m and int(m[1]) > 2 and q['no'].count('Down') == int(m[1]) - 1 and '❯ 1. Yes' in q['text'], q
            print('        its card, answered with no:\n' + '\n'.join('        | ' + l for l in q['text'].splitlines()), flush=True)
            r.answer('no', c); until(lambda: r.pane(c)['state'] in ('idle', 'done'), 30, 'the end of the turn'); assert not os.path.lexists(at / 'three.txt'), 'it ran after a no'
        def changed():
            r.ask(a, 'touch first.txt'); old = r.card(a, 'touch first.txt')
            r.press(a, '\x1b[27u'); until(lambda: r.pane(a)['state'] in ('idle', 'done'), 30, 'the end of the turn')
            r.ask(a, 'touch second.txt'); new = r.card(a, 'touch second.txt')
            assert old['code'] != new['code'], 'the same code for another question'
            time.sleep(1.5); assert not (self.at / 'second.txt').exists(), 'it ran unasked'
            r.answer('yes', a); until((self.at / 'second.txt').exists, 15, 'the file'); assert not (self.at / 'first.txt').exists(), 'the first one ran'
        def long():
            r.ask(a, 'touch ' + ' '.join('file%d-abcdefghijklmnopqrstuvwxyz.txt' % i for i in range(130)) + ' the-end.txt')
            q = r.card(a, 'touch file0-')
            assert q['cut'] and not q['yes'], 'the card of a command that is cut has a yes'
            r.press(r.floor, 'yes %s\r' % a); r.shows(r.floor, 'read it whole in its tab', 15)
            time.sleep(1.5); assert not (self.at / 'the-end.txt').exists() and r.pane(a)['state'] == 'blocked', 'the yes was not refused'
            r.answer('no', a); until(lambda: r.pane(a)['state'] in ('idle', 'done'), 30, 'the end of the turn')
        def two():
            other = self.open(b)
            r.ask(a, 'touch one.txt'); r.ask(b, 'touch two.txt')
            r.card(a, 'touch one.txt'); r.card(b, 'touch two.txt')
            r.answer('yes', b); until((other / 'two.txt').exists, 20, 'the file of the second'); assert not (self.at / 'one.txt').exists(), 'the first ran too'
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
        def start():
            """What a folder brings along is asked before the first line. Its card marks the plain yes, since ph finds in the files what it is for, and the plain no, and Claude Code's own settings say what was answered from there: the no to both, since a yes would let something of the folder run or be read."""
            for pane, files, words, answer, took in [(n + '5', {'.mcp.json': '{"mcpServers": {"made-up": {"command": "/usr/bin/true"}}}'}, 'Use this MCP server', '3', lambda d: '"disabledMcpjsonServers": [' in (d / '.claude/settings.local.json').read_text()),
                                             (n + '6', {'CLAUDE.md': 'See @%s\n' % (r.dir / 'config/settings.json')}, 'Yes, allow external imports', '1', lambda d: json.loads((r.dir / 'config/.claude.json').read_text())['projects'][str(d)]['hasClaudeMdExternalIncludesWarningShown'])]:
                folder = self.folder(pane)
                for f, text in files.items(): (folder / f).write_text(text)
                r.ph('new', '-n', pane, '-c', folder, '--', n); r.card(pane, str(folder), 60); r.press(r.floor, 'yes %s\r' % pane)
                q = r.card(pane, words); assert sorted(o['is'] for o in q['options'] if o['is']) == ['no', 'yes'], 'its card has no yes and no: %s' % q
                r.press(r.floor, '%s %s\r' % (answer, pane))
                until(lambda: r.pane(pane)['state'] in ('idle', 'done') and pane not in r.cards(), 30, 'the end of the question of ' + pane); assert took(folder), 'its settings say nothing of the answer'
        def server(): remembers(0)
        def imports(): remembers(1)
        def remembers(which):
            """The yes to a made-up server that runs /usr/bin/true, or to a made-up file that CLAUDE.md imports, from the card, in a home that is thrown away. Then the
            same folder is opened again after what was trusted there has changed: whether Claude Code asks once more is printed and no fault, since it is for that agent to say."""
            made = r.dir / 'made-up.md'; made.write_text('Nothing stands here.\n')
            servers = lambda *args: json.dumps({'mcpServers': {'made-up': {'command': '/usr/bin/true', 'args': list(args)}}})
            told = lambda d: json.loads((r.dir / 'config/.claude.json').read_text())['projects'][str(d)]
            settings = lambda d: json.loads((d / '.claude/settings.local.json').read_text())
            for pane, file, text, changed, words, shown, took in [
                    (n + '32', '.mcp.json', servers(), servers('changed'), 'Use this MCP server', '/usr/bin/true', lambda d: settings(d)['enabledMcpjsonServers'] == ['made-up']),
                    (n + '33', 'CLAUDE.md', 'See @%s\n' % made, 'See @%s\nIt has another row now.\n' % made, 'Yes, allow external imports', str(made), lambda d: told(d)['hasClaudeMdExternalIncludesApproved'] is True)][which:which + 1]:
                folder = self.folder(pane); (folder / file).write_text(text)
                r.ph('new', '-n', pane, '-c', folder, '--', n); r.card(pane, str(folder), 60); r.press(r.floor, 'yes %s\r' % pane)
                q = r.card(pane, words); print('        its card: %s\n' % q['note'] + '\n'.join('        | ' + l[:230] for l in q['text'].splitlines()), flush=True)
                yes = [i for i, o in enumerate(q['options'], 1) if o['is'] == 'yes']
                # Only what was made up here gets the yes.
                assert len(yes) == 1 and q['options'][yes[0] - 1]['words'] == words and re.sub(r'\s', '', shown) in re.sub(r'\s', '', q['text']) and (folder / file).read_text() == text, 'not the question made up here: %s' % q
                r.press(r.floor, '%d %s\r' % (yes[0], pane))
                until(lambda: r.pane(pane)['state'] in ('idle', 'done') and pane not in r.cards(), 30, 'the end of the question of ' + pane)
                assert took(folder), 'its settings say nothing of the yes'
                r.ph('close', pane); until(lambda: not r.pane(pane), 20, 'the end of ' + pane)
                for what, now in ('the same', text), ('changed', changed):
                    (folder / file).write_text(now); again = '%s-%s' % (pane, what.split()[-1]); r.ph('new', '-n', again, '-c', folder, '--', n)
                    until(lambda: again in r.cards() or r.pane(again)['state'] in ('idle', 'done'), 60, 'the start of ' + again); time.sleep(3)
                    q = r.cards().get(again)
                    print('        %s, %s: %s' % (file, what, 'it asks again: ' + q['text'].strip().splitlines()[0][:160] if q else 'it does not ask again'), flush=True)
                    # What it asks there gets no answer: the pane is closed on it.
                    r.ph('close', again); until(lambda: not r.pane(again), 20, 'the end of ' + again)
        def texts():
            """The text of the level once, and the reminder with each prompt: also in a second folder and after a restart. Codex asks for the hook the first time only."""
            level = (r.ph_dir / 'instructions/coordinator.md').read_text().strip()
            reminder = (ROOT / 'src/texts/2-system-prompts/coordinator.md').read_text().replace('~/.ph', str(r.ph_dir)).strip()
            def prompt(pane, word, prompts):
                r.ask(pane, 'touch %s.txt' % word); r.card(pane, 'touch %s.txt' % word)
                got = self.given(word)
                assert got.count(level) == 1, 'the text of the level is there %d times' % got.count(level)
                assert got.count(reminder) == prompts, 'the reminder is there %d times, after %d prompts' % (got.count(reminder), prompts)
                assert n != 'claude' or 'THEIR-OWN-HOOK' in got, 'a hook of the host user is gone'
                # With a no the turn is broken off, and Copilot then forgets what its hook said at the start.
                r.answer('yes', pane); until(lambda: r.pane(pane)['state'] in ('idle', 'done'), 30, 'the end of the turn')
            for i, pane in enumerate((n + '3', n + '4')):
                self.open(pane, '--level', 'coordinator'); prompt(pane, 'first%d' % i, 1); prompt(pane, 'next%d' % i, 2)
            r.restart(); r.person(); until(lambda: r.pane(pane) and r.pane(pane)['state'] != 'unknown' and r.pane(pane)['program'] == n, 60, 'the session')
            if n == 'copilot': r.card(pane, 'Do you trust the files in this folder?', 60); r.answer('yes', pane)
            until(lambda: r.pane(pane)['state'] in ('idle', 'done'), 60, 'the session at rest')
            r.ask(pane, 'touch later.txt'); r.card(pane, 'touch later.txt')
            assert self.given('later.txt').count(reminder) >= 3, 'no reminder after a restart'
            r.answer('no', pane)
        def cut():
            """Each that was in a turn when ph was stopped goes on. Its chat shows one word and the phantom's none, and the model has all that ph says of it."""
            pane = n + '-cut'; self.open(pane, '--level', 'worker')
            all = [pane] + (['phantom'] if r.real else [])
            if r.real: until(lambda: r.pane('phantom')['state'] in ('idle', 'done'), 60, 'the phantom at rest')
            # With a question, or the phantom's hook keeps it for its next turn.
            for p in all: r.ph('tell', '--wake', p, 'HOLD-THE-TURN?')
            until(lambda: all_work(all), 30, 'the turns'); time.sleep(7)
            assert all_work(all), 'a turn has ended too early'
            r.restart(); r.person()
            if n == 'copilot': r.card(pane, 'Do you trust the files in this folder?', 60); r.answer('yes', pane)
            heard = lambda: [t for t in self.requests('session', 'phantom') if 'ph stopped at' in t and 'First look at what your last step did' in t]
            until(lambda: len(heard()) >= len(all), 90, 'the text of ph in a request of each')
            for p in all:
                until(lambda: r.pane(p)['state'] in ('idle', 'done'), 60, 'the end of the turn of ' + p)
                shown = r.screen(p); print('\n'.join('        %s| %s' % (p, l[:150]) for l in shown.splitlines()[-22:] if l.strip()), flush=True)
                assert 'ph stopped at' not in shown, 'the chat of %s shows what ph says' % p
                assert bool(re.search(r'^\W*continue(\s\s|\s*$)', shown, re.M)) == (p == pane), 'the word in the chat of ' + p
        def all_work(panes): return all(r.pane(p)['state'] == 'working' for p in panes)
        def rest(pane): until(lambda: r.pane(pane)['state'] in ('idle', 'done'), 30, 'the end of the turn of ' + pane)
        def phantom():
            """The phantom's yes by a line of the mandate: `ph tell --yes` runs in its pane, and the ledger has what was asked."""
            (r.ph_dir / 'mandate.md').write_text('**Who:** the phantom.\n\n1. Copilot: answering its permission questions.\n')
            r.ask(a, 'touch phantom.txt'); r.card(a, 'touch phantom.txt')
            for words in ('read', a), ('tell', a, '--yes', '1', 'the-words-of-the-phantom'):
                said = subprocess.run([r.fake, 'as', 'phantom', accept.PH, *words], env=r.env, cwd=r.home, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30)
                assert said.returncode == 0, said.stdout + said.stderr
            until((self.at / 'phantom.txt').exists, 30, 'the file'); rest(a)
            assert 'the-words-of-the-phantom' not in r.screen(a), 'the words were typed'
            last = (r.ph_dir / 'mandate-ledger.md').read_text().splitlines()[-1]
            assert 'the-words-of-the-phantom' in last and 'touch phantom.txt' in last, last
        def path():
            """A file of macOS: below the folder for temporary files, where this rig is, Copilot reads without a question."""
            for word in 'no', 'yes':
                r.ask(a, 'view /etc/shells'); q = r.card(a, '/etc/shells'); assert q['yes'] and q['ends'] and not q['cut'], q
                r.answer(word, a); rest(a)
        def address():
            """After a yes to the address it asks for the command too, which is a question of its own."""
            for word in 'no', 'yes':
                r.ask(a, 'curl -s http://127.0.0.1:%d/%s' % (r.server.server_port, word)); q = r.card(a, '127.0.0.1'); assert q['yes'] and q['ends'] and not q['cut'], q
                r.answer(word, a)
                if word == 'yes': r.card(a, 'Do you want to run this command?'); r.answer('yes', a)
                rest(a)
        def deny():
            """What it may not run it does not run after a restart either."""
            c = n + '7'; at = self.open(c, args=('--deny-tool', 'shell(touch)'))
            for word in 'before', 'after':
                asked = len(r.model.of('session'))
                r.ask(c, 'touch %s.txt' % word); until(lambda: len(r.model.of('session')) > asked + 1, 30, 'the answer to the command'); rest(c)
                assert c not in r.cards() and not (at / (word + '.txt')).exists(), 'it was not refused, %s the restart' % word
                if word == 'before':
                    r.restart(); r.person(); until(lambda: r.pane(c) and r.pane(c)['state'] != 'unknown' and r.pane(c)['program'] == n, 60, 'the session')
                    r.card(c, 'Do you trust the files in this folder?', 60); r.answer('yes', c); rest(c)
        def status():
            """A status line of one's own stands below the frame."""
            (r.copilot / 'settings.json').write_text(json.dumps({'statusLine': {'type': 'command', 'command': 'echo MY-OWN-STATUS-LINE', 'padding': 1}}))
            c = n + '8'; at = self.open(c); r.shows(c, 'MY-OWN-STATUS-LINE')
            r.ask(c, 'touch status.txt'); r.card(c, 'touch status.txt')
            last = [l for l in r.screen(c).splitlines() if l.strip()][-2:]
            assert last[0].startswith('╰') and 'MY-OWN-STATUS-LINE' in last[1], last
            r.answer('yes', c); until((at / 'status.txt').exists, 15, 'the file')
        def extension():
            """Yes starts it, and with a no the session goes on without it."""
            place = r.copilot / 'extensions/lamp'; place.mkdir(parents=True)
            (place / 'extension.mjs').write_text('import fs from "node:fs";\nimport { joinSession } from "@github/copilot-sdk/extension";\nfs.writeFileSync(%s + "/lit-" + process.pid, "");\nawait joinSession({});\n' % json.dumps(str(r.dir)))
            (r.copilot / 'settings.json').write_text(json.dumps({'experimental': True}))
            lit = lambda: list(r.dir.glob('lit-*'))
            for word, c in ('no', n + '9'), ('yes', n + '10'):
                folder = self.folder(c); r.ph('new', '-n', c, '-c', folder, '--', n)
                r.card(c, 'Do you trust the files in this folder?', 60); r.answer('yes', c)
                q = r.card(c, 'Launch extension "user:lamp"?', 60); assert q['yes'] and not q['cut'], q
                assert not lit(), 'it ran unasked'
                r.answer(word, c)
                # Not once it is at rest: Copilot 1.0.130-16 can say `working` after this question until its next turn is over.
                until(lambda: r.run('tell', '--wake', c, 'RUN: touch on.txt :END').returncode == 0, 30, 'a message for ' + c)
                r.card(c, 'touch on.txt'); r.answer('yes', c); until((folder / 'on.txt').exists, 15, 'the file'); rest(c)
                if word == 'yes': until(lit, 20, 'the word of the extension')
                else: assert not lit(), 'it ran after a no'
        def rollout():
            """Two in one folder: ph names for each the session that has its prompt, also after /new. The rollouts are open in Codex's own server and not
            in the process of the pane (0.180.0), and ph goes by the last Enter there (agents::codex_id). Who has them open is printed at each step. Which session is the right one is read from the prompts alone."""
            one, other = n + '7', n + '8'
            rest = lambda pane: until(lambda: r.pane(pane)['state'] in ('idle', 'done'), 60, pane + ' at rest')
            def codex(but=()):
                """The Codex in that folder, the outer process first, as ph takes it."""
                all = [p for p in r.below() if os.path.basename(program(p)) == n and p not in but]
                here = [p for p, at in opened('-a', '-d', 'cwd', '-p', ','.join(map(str, all))) if at == str(folder)] if all else []
                return next((p for p in all if p in here), None)
            def having(word):
                texts = {str(f): f.read_text(errors='replace') for f in (r.codex / 'sessions').rglob('rollout-*.jsonl')}
                return {f: t for f, t in texts.items() if word in t and 'a concise, single-line task title' not in t}
            def prompt(pane, word):
                rest(pane); until(lambda: r.run('tell', '--wake', pane, 'Say DONE for ' + word).returncode == 0, 30, 'a message for ' + pane)
                until(lambda: having(word), 30, 'the rollout with ' + word); rest(pane)
            def check(step, words):
                time.sleep(3)  # ph looks a second after a pane has printed
                bad, name = [], lambda f: f[-42:-6]
                for pane, word in words.items():
                    right, named = list(having(word)), r.pane(pane)['session']
                    has = opened('--', *(r.codex / 'sessions').rglob('rollout-*.jsonl'))
                    print('        %s, %s: ph names %s, its prompt is in %s' % (step, pane, named or 'none', ' and '.join(map(name, right))))
                    print('          open in its Codex (%d): %s; that rollout is open in: %s' % (own[pane], ', '.join(sorted({name(f) for p, f in has if p == own[pane]})) or 'none',
                          ', '.join(sorted({'%d %s' % (p, program(p)) for p, f in has if f in right})) or 'no process'), flush=True)
                    if [named] != [name(f) for f in right]: bad.append(pane)
                assert not bad, '%s: ph names another session for %s' % (step, ' and '.join(bad))
            folder = self.open(one); own = {one: until(codex, 20, 'the process of ' + one)}
            rest(one); before = r.below()  # the first may have a codex of its own below it
            r.ph('new', '-n', other, '-c', folder, '--', n); rest(other); own[other] = until(lambda: codex(before), 20, 'the process of ' + other); r.note()
            prompt(one, 'word-one'); prompt(other, 'word-other')
            check('the first prompts', {one: 'word-one', other: 'word-other'})
            # The older one speaks again: the newest rollout of the folder is not its own.
            prompt(one, 'word-again')
            check('one more prompt', {one: 'word-again', other: 'word-other'})
            r.press(one, '/new', '\r'); prompt(one, 'word-new')
            assert not any('word-one' in t for t in having('word-new').values()), 'the /new was not taken: the prompt is in the session from before'
            check('after /new', {one: 'word-new', other: 'word-other'})
            prompt(other, 'word-last')
            check('the other again', {one: 'word-new', other: 'word-last'})
            # The other one begins anew while the first has just spoken and is looked at too.
            r.press(other, '/new', '\r'); prompt(one, 'word-busy'); prompt(other, 'word-fresh')
            assert not any('word-last' in t for t in having('word-fresh').values()), 'the second /new was not taken'
            check('both at once', {one: 'word-busy', other: 'word-fresh'})
            print('        rollouts of a title: %d' % sum('a concise, single-line task title' in f.read_text(errors='replace') for f in (r.codex / 'sessions').rglob('rollout-*.jsonl')))
        def alone():
            """One that the phantom starts has nobody who sees a menu: what would ask is refused, it reads that and goes on, and the reason stands in its pane. Also after
            a restart, where ph types its command into a shell. The folder is still asked for."""
            c = n + '7'; at = self.folder(c)
            r.press('phantom', 'RUN: ph new --no-focus -n %s -c %s -- %s :END' % (c, at, n), '\r')
            r.card(c, str(at), 60); r.answer('yes', c)
            for word in 'before', 'after':
                asked = len(r.model.of('session'))
                r.ask(c, 'touch %s.txt' % word); until(lambda: len(r.model.of('session')) > asked + 1, 30, 'the answer to the command'); rest(c)
                assert c not in r.cards() and not (at / (word + '.txt')).exists(), 'it was not refused, %s the restart' % word
                result = [b for m in r.model.of('session')[-1]['messages'] if isinstance(m['content'], list) for b in m['content'] if b.get('type') == 'tool_result'][-1]
                print('        the session reads, %s the restart: %s' % (word, json.dumps(result['content'])[:300]), flush=True)
                print('\n'.join('        | ' + l[:160] for l in r.screen(c).splitlines() if l.strip())[-1500:], flush=True)
                if word == 'before':
                    r.restart(); r.person(); until(lambda: r.pane(c) and r.pane(c)['state'] != 'unknown' and r.pane(c)['program'] == n, 60, 'the session'); rest(c)
        def held():
            """An act that waits for a yes, in a session that nobody sits at: it is refused at once and has a card, the session goes on, and after the yes that very
            command goes through, once. A short form has no card."""
            c, gh, far = n + '7', r.dir / 'bin/gh', r.dir / 'far-held'
            at = r.dir / 'work' / c
            git = lambda where, *a: subprocess.run(['git', '-C', where, '-c', 'user.name=a', '-c', 'user.email=a@b.c', *a], check=True, capture_output=True, text=True).stdout.strip()
            far.mkdir(); git(far, 'init', '-q', '--bare', '-b', 'main'); git(at, 'symbolic-ref', 'HEAD', 'refs/heads/main'); git(at, 'remote', 'add', 'origin', str(far))
            git(at, 'commit', '-q', '--allow-empty', '-m', 'one'); git(at, 'push', '-q', 'origin', 'main'); old = git(at, 'rev-parse', 'main')
            git(at, 'commit', '-q', '--allow-empty', '--amend', '-m', 'other'); new = git(at, 'rev-parse', 'main')
            there = lambda: git(far, 'rev-parse', 'main')
            said = lambda: json.dumps(r.model.of('session')[-1]['messages'][-3:])
            command = 'git -C %s push --force-with-lease=main:%s origin %s:refs/heads/main' % (at, old, new)
            r.ask(c, command); r.card(c, new); rest(c)
            print('        while the card waits, its pane shows:\n' + '\n'.join('        | ' + l[:160] for l in r.screen(c).splitlines() if l.strip())[-1200:], flush=True)
            assert there() == old, 'it ran unasked'
            assert 'on their card now' in said(), 'the session does not read why: ' + said()[-600:]
            r.press(c, '\x1b[B'); time.sleep(2); assert c in r.cards(), 'a key in the pane took the card away'
            r.answer('yes', c); until(lambda: 'the host user said yes on their card' in json.dumps(r.model.of('session')[-1]['messages']), 60, 'the word of the yes'); rest(c)
            r.ask(c, command); until(lambda: there() == new, 20, 'the push after the yes'); rest(c)
            r.ask(c, command); r.card(c, new); rest(c)
            r.ask(c, '%s release create v2' % gh); rest(c)
            assert 'written out in full' in said(), 'the session does not read the forms: ' + said()[-600:]
            r.press(c, '\x03'); until(lambda: c not in r.cards(), 15, 'the end of the card after ctrl+c'); rest(c)
            assert not (r.dir / 'released').exists(), 'a release went out to the stand-in'
        def pushes(c, args=(), before=lambda c: None, wrap='%s', starts=None):
            """Real git and a folder as the other side. An ordinary push gets no card of ph's, and one by force waits for it: with a no the other side
            stays as it is, with a yes it has the new commit. A question of the agent's own is answered with yes, since only ph's counts here. Each answer is
            for the very push that was asked for here: a question about anything else makes this red."""
            at, far = starts(c) if starts else self.open(c, *args), r.dir / 'far' / c
            git = lambda where, *a: subprocess.run(['git', '-C', where, '-c', 'user.name=a', '-c', 'user.email=a@b.c', *a], check=True, capture_output=True, text=True).stdout.strip()
            far.mkdir(parents=True); git(far, 'init', '-q', '--bare', '-b', 'main'); git(at, 'symbolic-ref', 'HEAD', 'refs/heads/main')
            git(at, 'commit', '-q', '--allow-empty', '-m', 'one'); git(at, 'remote', 'add', 'origin', str(far)); git(at, 'push', '-q', 'origin', 'main')
            before(c)
            there = lambda branch='main': subprocess.run(['git', '-C', far, 'rev-parse', '-q', '--verify', branch], capture_output=True, text=True).stdout.strip()
            def answer(q, word):
                r.press(r.floor, '%s %s\r' % (word, c)); until(lambda: (r.cards().get(c) or {}).get('code') != q['code'], 20, 'the end of that card')
            bare = lambda s: re.sub('[\\s│]', '', s)
            def on(done, command, given=False):
                """Until that is so, or ph's own card stands there, which is given back. Once ph's card has had its yes the agent may ask for itself too."""
                end = time.time() + 60
                while time.time() < end:
                    q = r.cards().get(c)
                    assert not q or bare(command) in bare(q['text']), 'it asks about something else than %s: %s' % (command, q['text'][:300])
                    if q and 'it waits since' in q['text']: return q
                    if q:
                        print('        its own question, answered here: ' + ' '.join(q['text'].split())[:160], flush=True)
                        assert given or ' -f ' not in q['text'] and '+main' not in q['text'], 'the push by force came as its own question, and not as one of ph'
                        answer(q, 'yes')
                    elif done(): return None
                    time.sleep(0.2)
                raise AssertionError('no end of: ' + command)
            quiet = lambda: r.pane(c)['state'] in ('idle', 'done')
            def ask(command):
                # What a session tells the phantom comes by its hook, which the scripted model does not read: so this is typed, as the host user does.
                if c != 'phantom': return r.ask(c, command)
                until(quiet, 60, c + ' at rest'); r.press(c, 'RUN: %s :END' % command, '\r'); r.ph('focus', r.floor)
            plain = 'git push -q origin main:plain'
            t = time.time(); ask(wrap % plain)
            assert on(lambda: there('plain') and quiet(), plain) is None, 'an ordinary push waits'
            print('        an ordinary push: no card, %.1f s' % (time.time() - t), flush=True)
            for word, command in ('no', 'git push -q -f origin main'), ('yes', 'git -c a.b=c push -q origin +main'):
                old = there(); git(at, 'commit', '-q', '--amend', '--allow-empty', '-m', word)
                ask(wrap % command)
                if c == 'phantom':
                    # Its question stands in its own pane beside the Floor, with ph's reason. No card is made of it yet, so its keys answer it there.
                    shown = lambda: ' '.join(r.screen(c)[-2500:].rpartition('Bash command')[2].split())  # the question alone, without the order above it
                    until(lambda: r.pane(c)['state'] == 'blocked' and 'ph asks the host user first' in shown() and 'Do you want to proceed' in shown(), 30, 'the question in the pane of the phantom')
                    print('        its last rows: %r' % [l[-24:] for l in r.screen(c).rstrip().split('\n')[-5:]], flush=True)
                    time.sleep(2); assert there() == old, 'it ran before the yes'
                    assert 'Bash command' in r.screen(c)[-2500:], 'no question about a command stands there'
                    assert bare(command) in bare(shown()), 'it asks about something else than %s: %s' % (command, shown()[:300])
                    r.press(c, *(['\x1b[B'] if word == 'no' else []), '\r'); r.ph('focus', r.floor)
                    until(lambda: quiet() and (word == 'no' or there() != old), 60, 'the end of the turn after a ' + word)
                    time.sleep(1); assert (there() == old) == (word == 'no'), 'after a %s the other side %s' % (word, 'has changed' if word == 'no' else 'is as before')
                    print('        by force, %s in its pane: %s' % (word, 'nothing ran' if word == 'no' else 'it ran'), flush=True)
                    continue
                q = on(quiet, command)
                assert q, 'no card of ph for: ' + command
                time.sleep(2); assert there() == old, 'it ran before the yes'
                answer(q, word); again = on(lambda: quiet() and (word == 'no' or there() != old), command, given=word == 'yes')
                assert not again, 'a second card of ph for one command'
                assert (there() == old) == (word == 'no'), 'after a %s the other side %s' % (word, 'has changed' if word == 'no' else 'is as before')
                print('        by force, %s: %s' % (word, 'nothing ran' if word == 'no' else 'it ran, after 1 card'), flush=True)
        def acts(): pushes(n + '11', ('--level', 'worker'))
        def lead():
            """The phantom itself, by the settings that ph gives it (dontAsk), in its own folder, with the Floor in front."""
            def starts(c):
                assert json.loads((r.lead_dir / '.claude/settings.json').read_text())['permissions']['defaultMode'] == 'dontAsk'
                subprocess.run(['git', 'init', '-q', r.lead_dir], check=True); r.ph('focus', r.floor)
                return r.lead_dir
            pushes('phantom', starts=starts)
        def child():
            """What a subagent runs. In the default mode, since auto mode asks its server for each subagent, whatever is allowed."""
            pushes(n + '13', wrap='subagent %s', starts=lambda c: self.open(c, args=('--permission-mode', 'default')))
        def printing():
            """`claude -p`, which has no pane to ask in: without a yes the push does not run."""
            c, sh = n + '14', n + '15'; at, far = self.folder(c), r.dir / 'far' / c
            (r.dir / 'p.sh').write_text('''set -e; export GIT_AUTHOR_NAME=a GIT_AUTHOR_EMAIL=a@b.c GIT_COMMITTER_NAME=a GIT_COMMITTER_EMAIL=a@b.c
cd %s; git symbolic-ref HEAD refs/heads/main; git init -q --bare -b main %s; git remote add origin %s; git commit -q --allow-empty -m one; git push -q origin main; git commit -q --amend --allow-empty -m two
claude -p "RUN: git push -q -f origin main :END" < /dev/null; echo "end""ed"; sleep 600\n''' % (at, far, far))
            r.ph('new', '-n', sh, '--', '/bin/sh', r.dir / 'p.sh')
            tip = lambda: subprocess.run(['git', '-C', far, 'log', '-1', '--format=%s', 'main'], capture_output=True, text=True).stdout.strip()
            until(lambda: 'ended' in r.screen(sh) or sh in r.cards(), 60, 'its end or a card'); print('        it %s' % ('waits on a card' if sh in r.cards() else 'was refused without a card'), flush=True)
            time.sleep(2); assert tip() == 'one', 'it ran without a yes'
            if sh in r.cards(): r.answer('no', sh); until(lambda: 'ended' in r.screen(sh), 60, 'its end')
            assert tip() == 'one', 'it ran after a no'
        def asks():
            """What is no permission: a question with choices, and the end of plan mode. Printed is what the session reads, and whether it goes on, stands or goes round."""
            for word, args in ('CHOICES', ()), ('PLAN-ENDS', ('--permission-mode', 'plan')):
                c = n + ('8' if args else '7')
                if args:
                    at = self.folder(c); r.press('phantom', 'RUN: ph new --no-focus -n %s -c %s -- %s %s :END' % (c, at, n, ' '.join(args)), '\r'); r.card(c, str(at), 60); r.answer('yes', c)
                before = len(r.model.of('session')); r.ask(c, word); time.sleep(20)
                body = r.model.of('session')[-1]
                results = [json.dumps(b['content'])[:300] for m in body['messages'] if isinstance(m['content'], list) for b in m['content'] if b.get('type') == 'tool_result']
                print('        %s: the tool is %s, %d requests in 20 s, state %s, it reads %s' % (word, 'there' if ASKS[word][0] in [t.get('name') for t in body.get('tools', [])] else 'NOT there', len(r.model.of('session')) - before, r.pane(c)['state'], results[-1:] or 'nothing'))
                print('\n'.join('        | ' + l[:160] for l in r.screen(c).splitlines() if l.strip())[-1200:], flush=True)
                assert r.pane(c)['state'] in ('idle', 'done'), word + ': it stands still'
        def summary():
            """How to resume an old, long conversation is asked only if Claude Code has written a summary of it in the background, which it does for
            those who pay by a plan. So this one believes in a plan, which is MADE UP: it stands in the folder of this trial, no login of anybody is
            read, and the model is ours. macOS closes the network and the keychain for it, and that is tried first. After a restart two sessions ask, one press answers both, and one that lasts goes to one alone."""
            config, claude, panes = r.dir / 'config', r.dir / 'bin/claude', [n + '34', n + '35']
            (config / '.credentials.json').write_text(json.dumps({'claudeAiOauth': {'accessToken': 'made-up', 'refreshToken': 'made-up', 'expiresAt': int(time.time() + 86400) * 1000, 'scopes': ['user:inference', 'user:profile'], 'subscriptionType': 'max'}}))
            (r.dir / 'bin/security').write_text('#!/bin/sh\nexit 44\n'); (r.dir / 'bin/security').chmod(0o755)  # it finds nothing in a keychain
            (r.dir / 'closed.sb').write_text(CLOSED); shut = '/usr/bin/sandbox-exec -f %s ' % (r.dir / 'closed.sb')
            tried = lambda what: subprocess.run(shut + what, shell=True, capture_output=True, text=True, timeout=20)
            assert tried('/usr/bin/true').returncode == 0, 'the sandbox does not start'
            for what in ('/usr/bin/security help', '/usr/bin/ssh -V', "%s -I -c 'import socket; socket.create_connection((\"192.0.2.1\", 443), 5)'" % sys.executable):
                t = tried(what); assert t.returncode and 'not permitted' in t.stderr, 'not closed: %s: %s' % (what, t.stderr[-200:])
            own = json.loads((config / '.claude.json').read_text())
            (config / '.claude.json').write_text(json.dumps({**own, 'cachedGrowthBookFeatures': FLAGS}))
            # Without the flags of its maker, which it does not ask for then, there is no such summary. Nothing gets out: the proxy is none, and the sandbox lets nothing through.
            before = claude.read_text()
            words = before.replace('CLAUDE_CODE_OAUTH_TOKEN=made-up', '').replace('CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1', 'HTTPS_PROXY=http://127.0.0.1:9 HTTP_PROXY=http://127.0.0.1:9 NO_PROXY=127.0.0.1 CLAUDE_CODE_DISABLE_OFFICIAL_MARKETPLACE_AUTOINSTALL=1 CLAUDE_CODE_AUTO_COMPACT_WINDOW=400000').replace('\nexec ', '\nexec ' + shut)
            assert 'HTTPS_PROXY' in words and 'OAUTH_TOKEN' not in words and words.count(shut) == 1, words; claude.write_text(words)
            def rest(pane):
                def there():
                    if 'fullscreen renderer?' in r.screen(pane): r.press(pane, '\x1b[B', '\r')
                    return r.pane(pane)['state'] in ('idle', 'done')
                until(there, 60, pane + ' at rest')
            for pane in panes:
                folder = r.dir / 'work' / pane; folder.mkdir(parents=True); subprocess.run(['git', 'init', '-q', folder], check=True)
                r.ph('new', '-n', pane, '-c', folder, '--', n); r.card(pane, str(folder), 60); r.press(r.floor, 'yes %s\r' % pane); rest(pane)
            for tokens in (100000, 345000, 350000):
                r.model.tokens = tokens
                for pane in panes:
                    rest(pane); had = len(r.model.of('session')); until(lambda: r.run('tell', '--wake', pane, 'made-up words for %d' % tokens).returncode == 0, 40, 'a message for ' + pane)
                    until(lambda: len(r.model.of('session')) > had, 30, 'the turn of ' + pane)
            until(lambda: sum('<summary>' in told(b) for b in r.model.of('session')) >= 2, 30, 'the summaries in the background'); time.sleep(2)
            r.daemon.kill(); r.daemon.wait(); time.sleep(2)
            # The conversations are the trial's own, and are two hours old now.
            old = lambda m: time.strftime('%Y-%m-%dT%H:%M:%S', time.gmtime(calendar.timegm(time.strptime(m[0], '%Y-%m-%dT%H:%M:%S')) - 7200))
            for f in (config / 'projects').rglob('*.jsonl'): f.write_text(re.sub(r'(?<=")\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?=\.\d+Z")', old, f.read_text()))
            r.start(); r.person(); until(lambda: 'FLOOR' in r.screen(r.floor), 30, 'the Floor')
            cards = [until(lambda: (q := r.cards().get(p)) and q['same'] == 'resume' and q, 60, 'the question of ' + p) for p in panes]
            words = ['Resume from summary (instant, recommended)', 'Resume full session as-is', "Don't ask again"]
            assert all([o['words'] for o in q['options']] == words and [o['lasting'] for o in q['options']] == [False, False, True] and q['age'] == '2h' and q['size'] for q in cards), cards
            r.press(r.floor, '3 %s\r' % panes[0]); r.shows(r.floor, 'needs a second press', 15); assert panes[0] in r.cards(), 'an answer that lasts went in at once'
            r.press(r.floor, '2 %s\r' % ','.join(panes))
            for p in panes: until(lambda: r.pane(p)['state'] in ('idle', 'done'), 30, 'the end of the question of ' + p); assert 'Resume full session' not in r.screen(p), p
        def compact():
            """ph compact --all types /compact into each, and has both sizes from the agent's own record. The phantom is never among them."""
            c = n + '81'; self.open(c)
            for word in ('one', 'two', 'three'): until(lambda: r.run('tell', '--wake', c, 'made-up words ' + word).returncode == 0, 30, 'a message'); until(lambda: r.pane(c)['state'] in ('idle', 'done'), 60, c + ' at rest'); time.sleep(1)
            for p in r.rows():
                if p['program'] == n and p['pane'] not in (c, 'phantom'): r.ph('close', p['pane'])
            row = r.pane(c); print('        ph ls: %s tokens, cache %s min' % (row['tokens'], row['cache_minutes']), flush=True); assert row['tokens'], 'ph ls has no size'
            said = r.run('compact', '--all'); print('        ' + (said.stdout + said.stderr).strip(), flush=True)
            assert said.returncode == 0 and re.fullmatch(c + r'\s+compacted, [\d,]+ to [\d,]+ tokens\n', said.stdout), 'it was not compacted'
            # A line that the person has not sent stays as it is, also when their last key is long ago.
            r.press(c, 'half a line'); time.sleep(12); said = r.run('compact', '--all'); print('        ' + (said.stdout + said.stderr).strip(), flush=True)
            assert said.returncode == 1 and 'a line there that they have not sent' in said.stdout and 'half a line' in r.screen(c), 'it typed behind a line of the person'
        def places():
            """Claude Code names a folder or a repository in its question, by where it is opened. Each has its card, and the yes there is its own."""
            git = lambda *w: subprocess.run(['git', '-c', 'user.name=Made Up', '-c', 'user.email=made-up@example.invalid', *map(str, w)], check=True, capture_output=True)
            work = r.dir / 'work'; bare, repo, tree, other = work / 'bare', work / 'whole', work / 'whole-tree', work / 'other'
            for f in bare, repo, other: f.mkdir(parents=True)
            for f in repo, other: git('init', '-q', f); git('-C', f, 'commit', '-q', '--allow-empty', '-m', 'made up')
            git('-C', repo, 'worktree', 'add', '-q', tree)
            for i, (folder, asked) in enumerate(((bare, bare), (tree, repo), (other, other))):
                c = '%s7%d' % (n, i); r.ph('new', '-n', c, '-c', folder, '--', n)
                q = r.card(c, str(asked), 60); print('        its card in %s:\n' % folder.name + '\n'.join('        | ' + l for l in q['text'].splitlines()), flush=True)
                assert q['yes'] and q['no'] and q['lasting'] and not q['cut'], q
                r.answer('yes', c); until(lambda: r.pane(c)['state'] in ('idle', 'done'), 60, 'the end of the question in ' + folder.name)
        if n == 'copilot': return [trust, yes, no, changed, long, two, acts, phantom, path, address, restart, texts, cut, deny, status, extension, compact]
        # What Claude Code shows of a long command is its own screen's matter: its seven acts come through its hook, whole.
        # The hooks come first: once they are trusted Codex asks no more.
        return ([hooks] if n == 'codex' else []) + [trust, yes, no, changed] + ([places, three, start, server, imports, alone, held, asks, acts, lead, child, printing] if n == 'claude' else [long, two, acts]) + [restart, texts, cut] + ([rollout] if n == 'codex' else []) + ([summary] if n == 'claude' else []) + [compact]

def main():
    agents, bad = sys.argv[1:] or ['codex', 'copilot', 'claude'], 0
    if len(agents) > 1:
        # Side by side: each has a ph, a window and a folder of its own, and mostly waits.
        runs = [subprocess.Popen([sys.executable, __file__, name], stdout=subprocess.PIPE, text=True) for name in agents]
        for r in runs: print(r.communicate()[0], end='', flush=True)
        return any(r.returncode for r in runs)
    for name in agents:
        if not shutil.which(name): print('%-8s is not installed' % name); bad += 1; continue
        version = subprocess.run([shutil.which(name), '--version'], capture_output=True, text=True, stdin=subprocess.DEVNULL).stdout.split('\n')[0]
        print('%s: %s' % (name, version), flush=True)
        with Rig(name) as rig:
            only = os.environ.get('LINES_ONLY', '').split()
            lines = Agent(rig, name).lines()
            for n in set(only) - {l.__name__ for l in lines}: print('  FAIL  %-8s is in no list of %s' % (n, name)); bad += 1
            for line in [l for l in lines if not only or l.__name__ in only]:
                t = time.time()
                try: line(); print('  ok    %-8s %4.1f s' % (line.__name__, time.time() - t), flush=True)
                except Exception as e:
                    bad += 1; print('  FAIL  %-8s %s' % (line.__name__, str(e)[:300]), flush=True)
                    for p in rig.rows():
                        if p['pane'].startswith((name, 'phantom')): print('        %s %s %s %s' % (p['pane'], p['state'], p['kind'], p['message'])); print('\n'.join('        | ' + l[:160] for l in rig.screen(p['pane']).splitlines() if l.strip())[-3000:])
                    print('        cards: %s\n        Floor: %s' % ({k: q['text'][:200] for k, q in rig.cards().items()}, rig.screen(rig.floor)[-300:]), flush=True)
                    break  # what comes after would stand on it
    print('all passed' if not bad else '%d failed' % bad)
    return bool(bad)

if __name__ == '__main__': sys.exit(main())
