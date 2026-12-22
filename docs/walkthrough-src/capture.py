#!/usr/bin/env python3
"""Run ph for real and capture what the walkthrough shows.

Starts the real client in a pty of its own (100x30), which starts a daemon
on a private socket (~/.ph-walk-<pid>.sock) with HOME, PH_DIR and every
folder under ./tmp/walk, types into it the bytes Ghostty would send, and
reads back what it drew through the hidden `ph screen-text`. Every capture
records the command or keys that produced it. Paths are rewritten so no
real home folder, user name or host name ends up in the page: the run's
HOME becomes /Users/you. Writes docs/walkthrough-src/captures.json.

Needs `make build tools` first (`make walkthrough` does not run this script). Stops everything it started.
"""
import base64, json, os, pty, re, select, shutil, signal, socket, struct, subprocess, sys, time, threading

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PH = os.path.join(ROOT, "target/release/ph")
FAKE = os.path.join(ROOT, "target/tools/release/phfake")
WALK = os.path.join(ROOT, "tmp/walk")
H = os.path.join(WALK, "home")
BIN = os.path.join(WALK, "bin")
SOCK = os.path.expanduser(f"~/.ph-walk-{os.getpid()}.sock")
REAL_HOME = os.path.expanduser("~")
COLS, ROWS = 100, 30
SID = "5b1e2c9a-4d7f-4e21-9c3a-7d2f1e0b8a64"

caps = {}


def clean(s):
    s = s.replace(H, "/Users/you").replace(SOCK, "/Users/you/.ph/ph.sock")
    s = s.replace(ROOT, "<repo>").replace(REAL_HOME, "/Users/you")
    return s


def put(name, cmd, text, **kw):
    caps[name] = dict(cmd=clean(cmd), text=clean(text) if isinstance(text, str) else text, **kw)


def env():
    e = {k: v for k, v in os.environ.items() if not k.startswith(("PH_", "TMUX", "LC_", "CLAUDE", "CODEX"))}
    e.update(HOME=H, PH_SOCK=SOCK, PH_DIR=os.path.join(H, ".ph"), LANG="en_US.UTF-8", TERM="xterm-256color",
             PH_DEFAULT_CMD="/bin/bash -i", SHELL="/bin/bash", PATH=f"{BIN}:/usr/bin:/bin:/usr/sbin:/sbin",
             CLAUDE_CONFIG_DIR=os.path.join(H, ".claude"), PH_SCROLLBACK_BYTES=str(4 << 20))
    e.pop("PROMPT_COMMAND", None)
    return e


def ph(*args, cwd=None):
    r = subprocess.run([PH, *args], env=env(), cwd=cwd or H, capture_output=True, text=True, timeout=20)
    return r.stdout + r.stderr, r.returncode


def shader_id():
    """What `ph look install` tells a window about its shader, from a folder of our own."""
    d = os.path.join(WALK, "look")
    subprocess.run([PH, "look", "install", "--no-config"], env={**env(), "PH_DIR": d}, capture_output=True, check=True)
    with open(os.path.join(d, "ghostty.conf")) as f:
        return re.search(r"PH_SHADER=(\w+)", f.read()).group(1)


class Client:
    """The real `ph` client in a pty, answering its probe as Ghostty does."""

    def __init__(self, cwd, args=(), shader=False):
        self.out = bytearray()
        self.lock = threading.Lock()
        pid, fd = pty.fork()
        if pid == 0:
            os.chdir(cwd)
            os.execve(PH, [PH, *args], {**env(), "PH_SHADER": shader_id()} if shader else env())
        self.pid, self.fd = pid, fd
        fcntl_size(fd, COLS, ROWS)
        self.alive = True
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        replies = {b"\x1b[?u": b"\x1b[?0u", b"\x1b]10;?": b"\x1b]10;rgb:d8d8/dcdc/e6e6\x1b\\",
                   b"\x1b]11;?": b"\x1b]11;rgb:1a1a/1b1b/2626\x1b\\", b"\x1b]12;?": b"\x1b]12;rgb:d8d8/dcdc/e6e6\x1b\\",
                   b"\x1b[>q": b"\x1bP>|ghostty 1.4.0\x1b\\", b"\x1b[16t": b"\x1b[6;17;8t", b"\x1b[c": b"\x1b[?62;22c"}
        while True:
            try:
                b = os.read(self.fd, 65536)
            except OSError:
                break
            if not b:
                break
            with self.lock:
                self.out += b
            for q, a in replies.items():
                if q in b:
                    os.write(self.fd, a)
        self.alive = False

    def keys(self, b, wait=0.25):
        os.write(self.fd, b)
        time.sleep(wait)

    def mark(self):
        with self.lock:
            return len(self.out)

    def since(self, m):
        with self.lock:
            return bytes(self.out[m:])

    def screen(self):
        with self.lock:
            b = bytes(self.out)
        r = subprocess.run([PH, "screen-text", str(COLS), str(ROWS)], input=b, capture_output=True, timeout=20)
        return json.loads(r.stdout)

    def wait_for(self, text, t=6):
        end = time.time() + t
        while time.time() < end:
            s = self.screen()
            if text in "\n".join(s["rows"]):
                return s
            time.sleep(0.1)
        raise SystemExit(f"timed out waiting for {text!r}:\n" + "\n".join(self.screen()["rows"]))

    def close(self):
        try:
            os.kill(self.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            os.waitpid(self.pid, 0)
        except ChildProcessError:
            pass
        try:
            os.close(self.fd)
        except OSError:
            pass


def fcntl_size(fd, cols, rows):
    import fcntl, termios
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))


def shot(c, name, cmd, note=""):
    s = c.screen()
    if not s["cursor_visible"]:
        s["cursor"] = [-1, -1]
    put(name, cmd, "\n".join(s["rows"]), screen=dict(rows=[clean(r) for r in s["rows"]], styles=s["styles"], cursor=s["cursor"], cols=COLS), note=note)


# Keys as Ghostty sends them with kitty keyboard flag 1 on.
CA = b"\x1b[97;5u"


def ctrl(c):
    return f"\x1b[{ord(c)};5u".encode()


def alt(c):
    return f"\x1b[{ord(c)};3u".encode()


def frames(data):
    out, i = [], 0
    while i + 5 <= len(data):
        n = struct.unpack(">I", data[i + 1:i + 5])[0]
        out.append((chr(data[i]), data[i + 5:i + 5 + n]))
        i += 5 + n
    return out


def daemon_pid():
    with open(os.path.join(H, ".ph/daemon.log")) as f:
        pids = re.findall(r"daemon pid (\d+) on", f.read())
    return int(pids[-1])


def main():
    if os.path.exists(WALK):
        shutil.rmtree(WALK)
    for d in ["code/webshop/src", "code/infra", ".claude", ".ph"]:
        os.makedirs(os.path.join(H, d))
    os.makedirs(BIN)
    for n in ["claude", "nvim"]:
        os.link(FAKE, os.path.join(BIN, n))
    # The daemon passes few variables on, so the prompt is set here.
    with open(os.path.join(H, ".bashrc"), "w") as f:
        f.write("export BASH_SILENCE_DEPRECATION_WARNING=1\nPS1='$ '\nexport CLAUDE_CONFIG_DIR=$HOME/.claude\n")
    for i in range(1, 6):
        open(os.path.join(H, f"code/webshop/src/cart_{i}.py"), "w").close()
    clients = []
    try:
        run(clients)
    finally:
        for c in clients:
            c.close()
        ph("kill-server")
        time.sleep(0.5)
        for f in [SOCK, SOCK + ".lock"]:
            if os.path.exists(f):
                os.remove(f)
    caps["_meta"] = dict(cols=COLS, rows=ROWS, when=time.strftime("%Y-%m-%d"))
    out = os.path.join(os.path.dirname(os.path.abspath(__file__)), "captures.json")
    with open(out, "w") as f:
        json.dump(caps, f, indent=1, ensure_ascii=False)
    print("wrote", out, len(caps), "captures")


def run(clients):
    web = os.path.join(H, "code/webshop")
    c = Client(web)
    clients.append(c)
    c.wait_for("$ ")
    time.sleep(0.3)
    shot(c, "first", "cd ~/code/webshop && ph")

    # A split with an agent (phfake under the name claude) on the right.
    c.keys(CA + b"s", 0.6)
    c.keys(f"claude --session-id {SID}\r".encode(), 0.8)
    c.wait_for("ready")
    shot(c, "split-agent", f"C-a s, then type: claude --session-id {SID}  (claude is phfake under that name)")

    # Raw pane output, read the way an attached pane stream reads it.
    s = socket.socket(socket.AF_UNIX)
    s.connect(SOCK)
    req = json.dumps({"op": "subscribe", "pane": "p2", "v": 2}).encode()
    s.sendall(b"J" + struct.pack(">I", len(req)) + req)
    time.sleep(0.3)
    ph("send", "p2", "work", "--enter")
    time.sleep(0.4)
    shot(c, "working", "ph send p2 work --enter")
    ph("send", "p2", "ask", "--enter")
    time.sleep(0.6)
    s.setblocking(False)
    raw = b""
    try:
        while True:
            raw += s.recv(65536)
    except BlockingIOError:
        pass
    s.close()
    fr = frames(raw)
    put("stream", "a subscribe request for pane p2, then: ph send p2 work --enter; ph send p2 ask --enter",
        "\n".join(f"{k} {v!r}"[:400] for k, v in fr))
    shot(c, "blocked", "ph send p2 ask --enter")
    out, _ = ph("ls")
    put("ls-blocked", "ph ls", out)

    # A second tab in another project, and renaming it.
    c.keys(CA + b"c", 0.6)
    c.keys(b"cd ~/code/infra\r", 0.5)
    c.wait_for("infra")
    ph("send", "p2", "y", "--enter")
    time.sleep(0.3)
    ph("send", "p2", "finish", "--enter")
    time.sleep(0.6)
    shot(c, "done-unseen", "C-a c, type cd ~/code/infra; then ph send p2 y --enter; ph send p2 finish --enter while tab 2 is in front")
    out, _ = ph("ls", "--json")
    put("ls-json", "ph ls --json", json.dumps(json.loads(out), indent=1))
    out, _ = ph("ls")
    put("ls", "ph ls", out)
    c.keys(alt("1"), 0.6)
    shot(c, "done-seen", "M-1 (back to tab 1)")
    c.keys(alt("2"), 0.4)
    c.keys(CA + b",", 0.6)
    shot(c, "rename-ask", "M-2, C-a ,")
    c.keys(b"cluster", 0.6)
    shot(c, "renaming", "C-a , then type: cluster  (Enter not pressed yet)")
    c.keys(b"\r", 0.4)
    c.keys(alt("1"), 0.6)

    # One keystroke into a shell and the frame the client got for it.
    c.keys(ctrl("h"), 0.5)
    m = c.mark()
    c.keys(b"l", 0.5)
    put("frame-l", "with p1 focused, type: l   (bytes the client wrote to its terminal)", repr(c.since(m)))
    c.keys(b"s\r", 0.6)

    # Shift-enter into a program in legacy mode and one in kitty mode.
    show = "import sys,tty,os;tty.setraw(0);print('%s ready',end='\\r\\n',flush=True);b=os.read(0,64);print('got',repr(b),end='\\r\\n',flush=True);os.read(0,1)"
    kitty = "import sys,tty,os;tty.setraw(0);sys.stdout.write('\\x1b[>1u');print('%s ready',end='\\r\\n',flush=True);b=os.read(0,64);print('got',repr(b),end='\\r\\n',flush=True);os.read(0,1)"
    ph("new", "-n", "legacy", "-c", web, sys.executable, "-c", show % "legacy")
    ph("new", "-n", "kitty", "-c", web, sys.executable, "-c", kitty % "kitty")
    time.sleep(0.8)
    for name in ["legacy", "kitty"]:
        ph("do", SOCK, json.dumps({"op": "focus", "pane": name}))
        time.sleep(0.4)
        c.keys(b"\x1b[13;2u", 0.6)
        out, _ = ph("read", name)
        put("shift-enter-" + name, f"the outer terminal sends ESC[13;2u (shift-enter) while pane {name} is focused; then ph read {name}", out)
    ph("close", "legacy")
    ph("close", "kitty")
    # A program that fails, and its pane that stays.
    ph("new", "-n", "check", "-c", web, "/bin/sh", "-c", "echo checking the cart; echo cart_3.py: no such field; exit 3")
    ph("do", SOCK, json.dumps({"op": "focus", "pane": "check"}))
    c.wait_for("ended with status 3")
    shot(c, "ended", "ph new -n check /bin/sh -c '...; exit 3', then that pane brought to the front")
    ph("close", "check")
    time.sleep(0.5)

    # Scrolled back with the wheel.
    c.keys(alt("1"), 0.4)
    c.keys(b"seq 1 300\r", 0.8)
    c.keys(b"\x1b[<64;20;15M" * 12, 0.6)
    shot(c, "scrolled", "seq 1 300, then 12 wheel reports up over the left pane (ESC[<64;20;15M 12 times)")
    c.keys(b"\x1b[<65;20;15M" * 14, 0.5)

    # Copy mode: select and copy two numbers.
    c.keys(CA + b"[", 0.5)
    c.keys(b"kkk", 0.3)
    c.keys(b"0v", 0.3)
    c.keys(b"j$", 0.5)
    shot(c, "copy-select", "C-a [  k k k  0  v  j  $   (copy mode, a selection over two rows)")
    m = c.mark()
    c.keys(b"y", 0.6)
    raw = c.since(m)
    clip = re.search(rb"\x1b\]52;c;([A-Za-z0-9+/=]*)\x1b\\", raw)
    put("copy-osc52", "y  (copy and leave copy mode): the clipboard part of the next frame, and what it decodes to",
        repr(clip.group(0)) + "\n= " + repr(base64.b64decode(clip.group(1)).decode()) if clip else "no OSC 52 seen")
    out, _ = ph("do", SOCK, '{"op":"get-buffer"}')
    put("get-buffer", "ph do SOCK '{\"op\":\"get-buffer\"}'", out)
    c.keys(b"clear\r", 0.6)

    # Zoom.
    c.keys(CA + b"z", 0.6)
    shot(c, "zoomed", "C-a z")
    c.keys(CA + b"z", 0.6)

    # The look: its settings, and what a client with the shader gets.
    out, _ = ph("look")
    put("look", "ph look", out)
    g = Client(web, shader=True)
    clients.append(g)
    g.wait_for("webshop")
    time.sleep(0.5)
    first = dict((int(n), v) for n, v in re.findall(rb";(\d+);#([0-9a-f]{6})", g.since(0)[:4000]))
    pair = lambda v: f"{int(v, 16) >> 12},{int(v, 16) & 0xfff}"
    v = lambda n: first[n].decode()
    put("numbers", "PH_SHADER=<its id> ph, in a terminal that calls itself Ghostty: from its first frame",
        f"16 #{v(16)}   {bytes.fromhex(v(16))[:2].decode()}, version {int(v(16)[4:], 16)}\n"
        f"17 #{v(17)}   the clock: {int(v(17), 16)} ms\n"
        f"18 #{v(18)}   a cell is {int(v(18)[:2], 16)} by {int(v(18)[2:4], 16)} pixels; flags\n"
        f"19 #{v(19)}   {pair(v(19))} columns and rows\n"
        f"20 #{v(20)}   {int(v(20)[:2], 16)} panes, {int(v(20)[2:4], 16)} tabs, pane {int(v(20)[4:], 16)} in front (from 0)\n"
        f"21 #{v(21)}   {pair(v(21))}: where the box of the light starts")
    time.sleep(0.6)
    g.keys(b"\x1b[I", 0)  # the owner does something, and the colours turn
    time.sleep(0.4)
    m = g.mark()
    time.sleep(0.1)
    put("numbers-tick", "0.1 s of what this client prints while nobody types", "\n".join(repr(b"\x1b]" + x)[:120] for x in g.since(m).split(b"\x1b]")[1:4]))
    g.close()
    clients.remove(g)
    c.keys(b"", 0.3)

    # Files on disk.
    time.sleep(1.5)  # let the daemon look at the panes (it learns a second after output settles)
    ph("ls")
    with open(os.path.join(H, ".ph/layout.json")) as f:
        put("layout", "cat ~/.ph/layout.json  (pretty-printed)", json.dumps(json.load(f), indent=1))
    with open(os.path.join(H, ".ph/log.jsonl")) as f:
        lines = f.read().splitlines()
    put("log", f"tail ~/.ph/log.jsonl  (the first {min(len(lines), 40)} of {len(lines)} lines)", "\n".join(lines[:40]))
    out, _ = ph("wait", "p2", "--state", "done,idle", "--timeout", "2")
    put("wait", "ph wait p2 --state done,idle --timeout 2", out)
    out, code = ph("wait", "p1", "--text", "never-there", "--timeout", "1")
    put("wait-timeout", "ph wait p1 --text never-there --timeout 1; echo $?", out + str(code))
    out, _ = ph("read", "p2")
    put("read", "ph read p2", out)
    out, _ = ph("do", SOCK, '{"op":"state"}')
    st = json.loads(json.loads(out)["text"])
    for t in st["tabs"]:
        for p in t["panes"]:
            p["text"] = p["text"][:60] + ("..." if len(p["text"]) > 60 else "")
    put("state", "ph do SOCK '{\"op\":\"state\"}'  (the snapshot; each pane's text cut to 60 characters here)", json.dumps(st, indent=1))
    shot(c, "before-crash", "the screen before the daemon is killed")

    # kill -9 the daemon, then run ph again: the client starts it with restore.
    pid = daemon_pid()
    os.kill(pid, signal.SIGKILL)
    time.sleep(1.0)
    tail = c.since(max(0, c.mark() - 400))
    c.close()
    clients.remove(c)
    put("crash-client", f"kill -9 <daemon pid>: the last bytes the attached client printed", repr(tail[-120:]))
    c2 = Client(web)
    clients.append(c2)
    c2.wait_for("resumed")
    time.sleep(1.2)
    shot(c2, "restored", "kill -9 <daemon pid>; then ph again (it starts the daemon with restore)")
    out, _ = ph("ls")
    put("ls-restored", "ph ls  (after the restore)", out)
    with open(os.path.join(H, ".ph/daemon.log")) as f:
        put("daemon-log", "cat ~/.ph/daemon.log", f.read())


if __name__ == "__main__":
    main()
