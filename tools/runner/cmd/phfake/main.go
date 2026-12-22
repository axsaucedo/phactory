// phfake: the fake programs that stand in for agents, editors and probes in
// ph's panes during the workflows and the battery. One small standalone
// executable that runs as a real process on a real pty. Pure Go, no cgo.
//
//	phfake sh       a line shell: echoes typing, prompt with the OSC 133;A mark.
//	                Lines: echo X, flood N, edit, agent --session-id S, cd DIR, env NAME,
//	                exit N (exit with code N), selfkill N (kill itself with signal N).
//	phfake agent    reports OSC 7501 states on cue lines: work, ask, y, finish,
//	                fail, quit, die. --session-id S / --resume S.
//	phfake keys     asks for kitty keyboard flag 1 and bracketed paste, prints input.
//	phfake keylog   like keys, prints everything received so far as all=...
//	phfake mouse    asks for SGR mouse reports and focus events, prints input.
//	phfake query    sends DA1 on start and prints the replies.
//	phfake hupless  ignores SIGHUP and SIGTERM and never exits on its own.
//	phfake colours  asks for the background, foreground and cursor colours,
//	                palette colour 1 and the cell size, then a second later
//	                prints each answer and how many answers came for each.
//	phfake editor   Neovim with two splits side by side and vim-tmux-navigator's
//	                logic: C-h/C-l move between its splits, and at its edge (or
//	                for C-j/C-k) it runs `$PH_BIN move <dir>`. Prints split=...
//	phfake soak N   an agent that cycles states by itself with output bursts (seed N).
//	phfake hostile N  writes hostile output (seed N), then a reset and a known screen.
//
// Every program sets its title to size=WxH so a test sees the size it was given.
package main

import (
	"fmt"
	"math/rand"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unsafe"
)

func ioctl(fd, req uintptr, arg unsafe.Pointer) error {
	if _, _, e := syscall.Syscall(syscall.SYS_IOCTL, fd, req, uintptr(arg)); e != 0 {
		return e
	}
	return nil
}

func size() (int, int) {
	var ws [4]uint16
	ioctl(0, syscall.TIOCGWINSZ, unsafe.Pointer(&ws))
	return int(ws[1]), int(ws[0])
}

func rawMode() {
	var t syscall.Termios
	ioctl(0, syscall.TIOCGETA, unsafe.Pointer(&t))
	t.Lflag &^= syscall.ECHO | syscall.ICANON | syscall.ISIG | syscall.IEXTEN
	t.Iflag &^= syscall.ICRNL | syscall.IXON
	t.Oflag &^= syscall.OPOST
	ioctl(0, syscall.TIOCSETA, unsafe.Pointer(&t))
}

type fakeProg struct {
	kind     string
	all      []byte
	session  string
	line     []byte
	agent    bool
	cols     int
	rows     int
	exitCode int
	sig      int
	resumed  bool
}

// writeSession leaves the file an agent keeps for its session, as the real
// one does: Claude Code's <config>/sessions/<pid>.json, or the first line of
// a Codex rollout file named after the session id.
func writeSession(id string) {
	pid := os.Getpid()
	cwd, _ := os.Getwd()
	switch filepath.Base(os.Args[0]) {
	case "claude", "claude.exe":
		dir := os.Getenv("CLAUDE_CONFIG_DIR")
		if dir == "" {
			return
		}
		if id == "" {
			id = fmt.Sprintf("fake-%d", pid)
		}
		os.MkdirAll(dir+"/sessions", 0o700)
		os.WriteFile(fmt.Sprintf("%s/sessions/%d.json", dir, pid), []byte(fmt.Sprintf(`{"pid":%d,"sessionId":%q,"cwd":%q}`, pid, id, cwd)), 0o600)
	case "codex":
		dir := os.Getenv("CODEX_HOME")
		if dir == "" {
			return
		}
		if id == "" {
			id = fmt.Sprintf("fake-%d", pid)
		}
		id += strings.Repeat("0", max(0, 36-len(id))) // Codex ids are 36-character UUIDs
		day := dir + "/sessions/" + time.Now().Format("2006/01/02")
		os.MkdirAll(day, 0o700)
		os.WriteFile(day+"/rollout-"+time.Now().Format("2006-01-02T15-04-05")+"-"+id+".jsonl", []byte(fmt.Sprintf(`{"type":"session_meta","payload":{"id":%q,"cwd":%q}}`+"\n", id, cwd)), 0o600)
	}
}

func osc7501(state, kind string) string {
	s := "\x1b]7501;state=" + state
	if kind != "" {
		s += ":kind=" + kind
	}
	return s + "\x1b\\"
}

func (f *fakeProg) title() string { return fmt.Sprintf("\x1b]2;size=%dx%d\x07", f.cols, f.rows) }
func (f *fakeProg) prompt() string { return "\x1b]133;A\x07$ " }

func (f *fakeProg) Start(argv []string) string {
	out := f.title()
	switch f.kind {
	case "agent":
		f.agent = true
		if !(f.resumed && filepath.Base(os.Args[0]) == "codex") { // a resumed Codex appends to its old rollout
			writeSession(f.session)
		}
		if strings.Contains(strings.Join(argv, " "), "--resume") || f.resumed {
			out += "resumed " + f.session + "\r\n"
		} else {
			out += "agent " + f.session + " ready\r\n"
		}
		return out + osc7501("idle", "") + "> "
	case "keys", "keylog":
		return out + "\x1b[>1u\x1b[?2004hkeys ready\r\n"
	case "mouse":
		return out + "\x1b[?1000h\x1b[?1006h\x1b[?1004hmouse ready\r\n"
	case "query":
		return out + "query\r\n\x1b[c"
	case "hupless":
		return out + "hupless ready\r\n"
	case "editor":
		return out + "editor ready split=left\r\n"
	case "colours":
		return out + "colours\r\n\x1b]11;?\x1b\\\x1b]10;?\x1b\\\x1b]12;?\x1b\\\x1b]4;1;?\x1b\\\x1b[16t"
	}
	return out + f.prompt()
}

// Input returns output and whether the program exits.
func (f *fakeProg) Input(b []byte) (string, bool) {
	switch f.kind {
	case "keylog":
		f.all = append(f.all, b...)
		return "all=" + strings.Trim(strconv.Quote(string(f.all)), "\"") + "\r\n", false
	case "editor":
		return f.editorKeys(b), false
	case "colours":
		f.all = append(f.all, b...)
		return "", false
	case "keys", "query", "mouse":
		return "got " + strings.Trim(strconv.Quote(string(b)), "\"") + "\r\n", false
	case "hupless", "soak", "hostile":
		return "", false
	}
	var out strings.Builder
	for _, c := range b {
		switch {
		case c == '\r' || c == '\n':
			out.WriteString("\r\n")
			s, exit := f.run(string(f.line))
			f.line = f.line[:0]
			out.WriteString(s)
			if exit {
				return out.String(), true
			}
		case c == 0x7f:
			if len(f.line) > 0 {
				f.line = f.line[:len(f.line)-1]
				out.WriteString("\b \b")
			}
		case c >= 0x20:
			f.line = append(f.line, c)
			out.WriteByte(c)
		}
	}
	return out.String(), false
}

func (f *fakeProg) run(line string) (string, bool) {
	w := strings.Fields(line)
	if !f.agent {
		switch {
		case len(w) == 0:
		case w[0] == "exit":
			if len(w) > 1 {
				f.exitCode, _ = strconv.Atoi(w[1])
			}
			return "", true
		case w[0] == "selfkill" && len(w) == 2:
			f.sig, _ = strconv.Atoi(w[1])
			return "", true
		case w[0] == "agent":
			f.agent = true
			if len(w) > 2 {
				f.session = w[2]
			}
			writeSession(f.session)
			return "agent " + f.session + " ready\r\n" + osc7501("idle", "") + "> ", false
		case w[0] == "flood" && len(w) == 2:
			n, _ := strconv.Atoi(w[1])
			var b strings.Builder
			for i := 0; i < n; i++ {
				fmt.Fprintf(&b, "line %06d %s\r\n", i, strings.Repeat("x", 80))
			}
			return b.String() + "END\r\n" + f.prompt(), false
		case w[0] == "edit":
			return "\x1b[?1049h\x1b[2J\x1b[1;1H~ edit buffer\x1b[5;10Hline five\x1b[3;4H", false
		case w[0] == "cd" && len(w) == 2:
			if err := os.Chdir(w[1]); err != nil {
				return err.Error() + "\r\n" + f.prompt(), false
			}
		case w[0] == "env" && len(w) == 2:
			v, ok := os.LookupEnv(w[1])
			if !ok {
				v = "(unset)"
			}
			return w[1] + "=" + v + "\r\n" + f.prompt(), false
		case w[0] == "echo":
			return strings.Join(w[1:], " ") + "\r\n" + f.prompt(), false
		default:
			return w[0] + ": not found\r\n" + f.prompt(), false
		}
		return f.prompt(), false
	}
	switch line {
	case "work":
		return osc7501("working", "") + "working...\r\n", false
	case "ask":
		// The agent's own message rides along base64-encoded, as Claude Code sends it.
		return strings.Replace(osc7501("blocked", "permission"), "\x1b\\", ":msg=ZWRpdCBtYWluLmdv\x1b\\", 1) + "Allow edit? [y/n] ", false
	case "y":
		return osc7501("working", "") + "approved\r\n", false
	case "finish":
		return osc7501("done", "") + "all done\r\n> ", false
	case "fail":
		return osc7501("error", "") + "failed\r\n> ", false
	case "quit":
		f.agent = false
		return osc7501("clear", "") + "bye\r\n" + f.prompt(), f.kind == "agent"
	case "die":
		f.agent = false
		return "^C\r\n" + f.prompt(), f.kind == "agent"
	}
	return "said: " + line + "\r\n> ", false
}

// editorKeys: C-h/C-j/C-k/C-l (legacy bytes or kitty CSI u) move between
// the two splits, and past the edge ask ph to move, as vim-tmux-navigator
// does with tmux.
func (f *fakeProg) editorKeys(b []byte) string {
	var out strings.Builder
	in := string(b)
	for _, k := range []struct{ legacy, kitty, dir string }{
		{"\x08", "\x1b[104;5u", "left"}, {"\x0a", "\x1b[106;5u", "down"}, {"\x0b", "\x1b[107;5u", "up"}, {"\x0c", "\x1b[108;5u", "right"},
	} {
		n := strings.Count(in, k.legacy) + strings.Count(in, k.kitty)
		for i := 0; i < n; i++ {
			switch {
			case k.dir == "left" && f.line != nil && string(f.line) == "right", k.dir == "right" && string(f.line) != "right":
				f.line = []byte(map[string]string{"left": "left", "right": "right"}[k.dir])
				fmt.Fprintf(&out, "split=%s\r\n", k.dir)
			default:
				err := exec.Command(os.Getenv("PH_BIN"), "move", k.dir).Run()
				fmt.Fprintf(&out, "edge %s, ph move: %v\r\n", k.dir, err)
			}
		}
	}
	if strings.Contains(in, "\x1c") || strings.Contains(in, "\x1b[92;5u") {
		out.WriteString("got C-backslash\r\n")
	}
	return out.String()
}

// firstMatch: the first part of s from start up to and including end.
func firstMatch(s, start, end string) string {
	i := strings.Index(s, start)
	if i < 0 {
		return ""
	}
	j := strings.Index(s[i:], end)
	if j < 0 {
		return ""
	}
	return s[i : i+j]
}

// soak: an agent cycling through states on its own, with output bursts.
func soak(seed int64) {
	r := rand.New(rand.NewSource(seed))
	states := []string{"working", "blocked", "working", "done", "idle"}
	for i := 0; ; i++ {
		st := states[i%len(states)]
		kind := ""
		if st == "blocked" {
			kind = "permission"
		}
		var b strings.Builder
		b.WriteString(osc7501(st, kind))
		for j := r.Intn(400); j > 0; j-- {
			fmt.Fprintf(&b, "\x1b[3%dmstep %d.%d\x1b[0m %s\r\n", r.Intn(8), i, j, strings.Repeat("y", r.Intn(100)))
		}
		os.Stdout.WriteString(b.String())
		time.Sleep(time.Duration(500+r.Intn(2500)) * time.Millisecond)
	}
}

// hostile: random bytes, truncated escapes, huge OSC strings, deep scrollback
// churn; then end any open string, reset, and draw a known screen.
func hostile(seed int64) {
	r := rand.New(rand.NewSource(seed))
	w := func(s string) { os.Stdout.WriteString(s) }
	pieces := []func(){
		func() { b := make([]byte, 4096); r.Read(b); os.Stdout.Write(b) },
		func() { w([]string{"\x1b[", "\x1b]", "\x1bP", "\x1b[?", "\x1b[38;2;", "\x1b]8;;", "\x1b_G", "\x1b[999999999;999999999H"}[r.Intn(8)]) },
		func() { w("\x1b]2;" + strings.Repeat("T", 1<<20) + "\x07") },
		func() { w("\x1b]8;;http://x/" + strings.Repeat("u", 64<<10) + "\x1b\\link\x1b]8;;\x1b\\") },
		func() {
			var b strings.Builder
			for i := 0; i < 2000; i++ {
				fmt.Fprintf(&b, "churn %d 漢字😀 \x1b[1;4;7m%s\x1b[0m\r\n", i, strings.Repeat("z", r.Intn(300)))
			}
			w(b.String())
		},
		func() { w(strings.Repeat("\x1b[1L\x1b[1M\x1b[r\x1b[5;3r\x1bM\x1bD", 200)) },
		func() { w(strings.Repeat("e\u0301\u200d\U0001F468\u200d\U0001F469", 500)) },
	}
	for i := 0; i < 300; i++ {
		pieces[r.Intn(len(pieces))]()
	}
	w("\x1b\\\x07\x18\x1bc") // end strings, cancel, full reset
	for i := 1; i <= 5; i++ {
		fmt.Printf("KNOWN %d\r\n", i)
	}
	w("HOSTILE DONE")
	select {}
}

func main() {
	argv := append([]string{"fake"}, os.Args[1:]...)
	f := &fakeProg{kind: "sh"}
	if len(argv) > 1 {
		f.kind = argv[1]
	}
	// Started under an agent's name with no mode (`claude --resume S`, as a
	// shell would after a restore): be the agent.
	if n := filepath.Base(os.Args[0]); (n == "claude" || n == "codex") && (len(argv) < 2 || strings.HasPrefix(argv[1], "-")) {
		f.kind = "agent"
	}
	if filepath.Base(os.Args[0]) == "codex" && len(argv) > 2 && argv[1] == "resume" { // codex resume ID
		f.kind, f.session, f.resumed = "agent", argv[2], true
	}
	for i := 1; i+1 < len(argv); i++ {
		if argv[i] == "--session-id" || argv[i] == "--resume" {
			f.session = argv[i+1]
		}
	}
	rawMode()
	// Listen for size changes before reading the size, or a change between
	// the two is lost and the title keeps the old size for ever.
	win := make(chan os.Signal, 4)
	signal.Notify(win, syscall.SIGWINCH)
	f.cols, f.rows = size()
	if f.kind == "hupless" {
		signal.Ignore(syscall.SIGHUP, syscall.SIGTERM)
	}
	os.Stdout.WriteString(f.Start(argv))
	seed := int64(1)
	if len(argv) > 2 {
		seed, _ = strconv.ParseInt(argv[2], 10, 64)
	}
	switch f.kind {
	case "colours":
		go func() {
			time.Sleep(time.Second)
			all := string(f.all) // racy by design of a test: replies come within the second
			var b strings.Builder
			for _, k := range []string{"10", "11", "12", "4;1"} {
				i := strings.Index(all, "\x1b]"+k+";")
				v := ""
				if i >= 0 {
					v = strings.SplitN(strings.SplitN(all[i+len(k)+3:], "\x1b", 2)[0], "\x07", 2)[0]
				}
				fmt.Fprintf(&b, "osc%s=%s n=%d\r\n", k, v, strings.Count(all, "\x1b]"+k+";"))
			}
			fmt.Fprintf(&b, "cell=%q n=%d\r\n", strings.TrimPrefix(firstMatch(all, "\x1b[6;", "t"), "\x1b[6;"), strings.Count(all, "\x1b[6;"))
			os.Stdout.WriteString(b.String())
		}()
	case "soak":
		go soak(seed)
	case "hostile":
		go hostile(seed)
	}
	in := make(chan []byte)
	go func() {
		b := make([]byte, 4096)
		for {
			n, err := os.Stdin.Read(b)
			if err != nil {
				close(in)
				return
			}
			in <- append([]byte(nil), b[:n]...)
		}
	}()
	for {
		select {
		case <-win:
			f.cols, f.rows = size()
			os.Stdout.WriteString(f.title())
		case b, ok := <-in:
			if !ok {
				if f.kind == "hupless" {
					select {} // a program that does not notice its terminal went away
				}
				return
			}
			out, exit := f.Input(b)
			os.Stdout.WriteString(out)
			if exit {
				if f.sig != 0 {
					syscall.Kill(os.Getpid(), syscall.Signal(f.sig))
					time.Sleep(time.Second)
				}
				os.Exit(f.exitCode)
			}
		}
	}
}
