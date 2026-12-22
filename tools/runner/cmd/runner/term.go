package main

// The real client in a real pty, as the owner runs it, and the ph commands
// as an agent runs them. What a client drew is read back through the real
// emulator: its bytes go through the hidden `ph screen-text`, a fresh
// libghostty-vt terminal of the pty's size, which prints every cell.
//
//   term N COLS ROWS [@own] [ph args...]  start `ph [args]` in a pty; @own gives it
//                                  its own socket and folder (so `ph` starts a daemon)
//   termkeys N keys...             what the outer terminal sends for keys (as keys)
//   termraw N "bytes"              raw bytes from the outer terminal (mouse, focus)
//   termpaste N "text"             a bracketed paste
//   termsize N COLS ROWS           resize the pty (the client gets SIGWINCH)
//   termkill N SIG                 signal the client process
//   termclose N                    close the terminal (the client's session gets SIGHUP)
//   samescreen N M                 the two clients' drawn screens are identical, cell for cell
//   phrun NAME [@own|@N] args...   run `ph args` and wait; NAME.out NAME.err NAME.code
//   phbg NAME [@own|@N] args...    the same in the background; NAME.code is "" until it ends
//
// Keys for term N: N.row.Y, N.screen, N.cursor, N.cursor_visible, N.sgr.X.Y
// (the SGR of one cell), N.modes, N.tty (raw or cooked), N.alive, N.code,
// N.bells (BEL bytes the client wrote), N.title (the last window title) and
// N.clip (the last clipboard write, OSC 52, decoded).

import (
	"bytes"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"
	"unsafe"
)

type term struct {
	mu         sync.Mutex
	master     *os.File
	cmd        *exec.Cmd
	out        []byte
	cols, rows int
	done       chan struct{}
	code       string
	composed   bool // the whole screen, not one pane passed through
}

type own struct{ sock, dir string }

func phBin() string {
	if b := os.Getenv("PH_BIN"); b != "" {
		return b
	}
	b, _ := filepath.Abs("target/release/ph")
	return b
}

func ioctlPtr(fd uintptr, req uintptr, p unsafe.Pointer) error {
	if _, _, e := syscall.Syscall(syscall.SYS_IOCTL, fd, req, uintptr(p)); e != 0 {
		return e
	}
	return nil
}

func setSize(f *os.File, cols, rows int) {
	ws := [4]uint16{uint16(rows), uint16(cols), 0, 0}
	ioctlPtr(f.Fd(), syscall.TIOCSWINSZ, unsafe.Pointer(&ws))
}

func openPTY() (*os.File, *os.File, error) {
	// Non-blocking, so Go's poller owns the master and closing it really
	// closes it (a blocked read would otherwise keep the terminal open).
	fd, err := syscall.Open("/dev/ptmx", syscall.O_RDWR|syscall.O_NOCTTY|syscall.O_NONBLOCK|syscall.O_CLOEXEC, 0)
	if err != nil {
		return nil, nil, err
	}
	m := os.NewFile(uintptr(fd), "ptmx")
	var name [128]byte
	if err := ioctlPtr(m.Fd(), syscall.TIOCPTYGRANT, nil); err != nil {
		return nil, nil, err
	}
	if err := ioctlPtr(m.Fd(), syscall.TIOCPTYUNLK, nil); err != nil {
		return nil, nil, err
	}
	if err := ioctlPtr(m.Fd(), syscall.TIOCPTYGNAME, unsafe.Pointer(&name)); err != nil {
		return nil, nil, err
	}
	s, err := os.OpenFile(string(name[:bytes.IndexByte(name[:], 0)]), os.O_RDWR|syscall.O_NOCTTY, 0)
	if err != nil {
		m.Close()
		return nil, nil, err
	}
	return m, s, nil
}

// env for ph: the test daemon's socket (or an own one), and fakes for panes.
func (d *Daemon) phEnv(target string) []string {
	sock, dir := d.sock, d.dir
	if target != "" {
		o, ok := d.owns[target]
		if !ok {
			o = own{fmt.Sprintf("%s/.%s-%d-own%d.sock", os.Getenv("HOME"), sockPrefix(), os.Getpid(), len(d.owns)+sockN*10), filepath.Join(d.dir, "own-"+strings.TrimPrefix(target, "@"))}
			d.owns[target] = o
		}
		sock, dir = o.sock, o.dir
	}
	var env []string
	for _, e := range os.Environ() {
		if !strings.HasPrefix(e, "PH_") && !strings.HasPrefix(e, "TMUX") && !strings.HasPrefix(e, "LC_") && !strings.HasPrefix(e, "LANG=") {
			env = append(env, e)
		}
	}
	return append(env, "PH_SOCK="+sock, "PH_DIR="+dir, "PH_DEFAULT_CMD="+d.fake+" sh", "TERM=xterm-256color", "LANG=en_US.UTF-8")
}

func (d *Daemon) startTerm(name string, cols, rows int, args []string) error {
	target := ""
	if len(args) > 0 && strings.HasPrefix(args[0], "@") {
		target, args = args[0], args[1:]
	}
	m, s, err := openPTY()
	if err != nil {
		return fmt.Errorf("pty: %v", err)
	}
	setSize(m, cols, rows)
	cmd := exec.Command(phBin(), args...)
	cmd.Env = d.phEnv(target)
	cmd.Dir = d.dir
	cmd.Stdin, cmd.Stdout, cmd.Stderr = s, s, s
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true, Setctty: true, Ctty: 0}
	if err := cmd.Start(); err != nil {
		m.Close()
		s.Close()
		return err
	}
	s.Close()
	t := &term{master: m, cmd: cmd, cols: cols, rows: rows, done: make(chan struct{}), composed: len(args) == 0}
	d.terms[name] = t
	go func() {
		buf := make([]byte, 64<<10)
		for {
			n, err := m.Read(buf)
			if n > 0 {
				t.mu.Lock()
				t.out = append(t.out, buf[:n]...)
				t.mu.Unlock()
				// Answer the client's questions the way Ghostty does, with
				// colours and a cell size of our own so a test can tell
				// them from the emulator library's defaults.
				q := buf[:n]
				if bytes.Contains(q, []byte("\x1b[?u")) {
					m.Write([]byte("\x1b[?0u"))
				}
				for k, v := range map[string]string{"10": "c0c0/c0c0/c0c0", "11": "1010/2020/3030", "12": "ffff/cccc/0000", "4;1": "d6d6/3232/3232"} {
					if bytes.Contains(q, []byte("\x1b]"+k+";?")) {
						m.Write([]byte("\x1b]" + k + ";rgb:" + v + "\x1b\\"))
					}
				}
				if bytes.Contains(q, []byte("\x1b[16t")) {
					m.Write([]byte("\x1b[6;33;16t"))
				}
				if bytes.Contains(q, []byte("\x1b[c")) {
					m.Write([]byte("\x1b[?62;22c"))
				}
			}
			if err != nil {
				return
			}
		}
	}()
	go func() {
		err := cmd.Wait()
		t.mu.Lock()
		t.code = "0"
		if ee, ok := err.(*exec.ExitError); ok {
			t.code = strconv.Itoa(ee.ExitCode())
		}
		t.mu.Unlock()
		close(t.done)
	}()
	return nil
}

func (t *term) alive() bool {
	select {
	case <-t.done:
		return false
	default:
		return true
	}
}

// screen: the client's bytes through a real emulator of the pty's size.
func (t *term) screen() (map[string]any, error) {
	t.mu.Lock()
	b := append([]byte(nil), t.out...)
	cols, rows := t.cols, t.rows
	t.mu.Unlock()
	cmd := exec.Command(phBin(), "screen-text", strconv.Itoa(cols), strconv.Itoa(rows))
	cmd.Stdin = bytes.NewReader(b)
	out, err := cmd.Output()
	if err != nil {
		return nil, fmt.Errorf("screen-text: %v", err)
	}
	var v map[string]any
	return v, json.Unmarshal(out, &v)
}

func (t *term) keys(name string, m map[string]string) {
	v, err := t.screen()
	if err != nil {
		m[name+".error"] = err.Error()
		return
	}
	rows, _ := v["rows"].([]any)
	var all []string
	for y, r := range rows {
		s, _ := r.(string)
		m[fmt.Sprintf("%s.row.%d", name, y)] = s
		all = append(all, s)
	}
	m[name+".screen"] = strings.Join(all, "\n")
	styles, _ := v["styles"].([]any)
	for y, r := range styles {
		cells, _ := r.([]any)
		for x, c := range cells {
			s, _ := c.(string)
			m[fmt.Sprintf("%s.sgr.%d.%d", name, x, y)] = s
		}
	}
	if c, ok := v["cursor"].([]any); ok && len(c) == 2 {
		m[name+".cursor"] = fmt.Sprintf("%v,%v", c[0], c[1])
	}
	m[name+".cursor_visible"] = fmt.Sprint(v["cursor_visible"])
	m[name+".modes"], _ = v["modes"].(string)
	var tio syscall.Termios
	ioctlPtr(t.master.Fd(), syscall.TIOCGETA, unsafe.Pointer(&tio))
	m[name+".tty"] = "raw"
	if tio.Lflag&syscall.ICANON != 0 && tio.Lflag&syscall.ECHO != 0 {
		m[name+".tty"] = "cooked"
	}
	t.mu.Lock()
	m[name+".code"] = t.code
	m[name+".bells"] = strconv.Itoa(bytes.Count(t.out, []byte{7}))
	if i := bytes.LastIndex(t.out, []byte("\x1b]2;")); i >= 0 {
		rest := t.out[i+4:]
		if j := bytes.Index(rest, []byte("\x1b\\")); j >= 0 {
			m[name+".title"] = string(rest[:j])
		}
	}
	t.mu.Unlock()
	// The last clipboard write (OSC 52) the client sent its terminal, decoded.
	m[name+".clip"] = ""
	if i := bytes.LastIndex(t.out, []byte("\x1b]52;c;")); i >= 0 {
		rest := t.out[i+7:]
		if j := bytes.Index(rest, []byte("\x1b\\")); j >= 0 {
			d, _ := base64.StdEncoding.DecodeString(string(rest[:j]))
			m[name+".clip"] = string(d)
		}
	}
	m[name+".alive"] = strconv.FormatBool(t.alive())
}

// termKeys adds the drawn screen of every client the step names.
func (d *Daemon) termKeys(text string, m map[string]string) {
	for name, t := range d.terms {
		if strings.Contains(text, name+".") {
			t.keys(name, m)
		}
	}
	d.cmdMu.Lock()
	for k, v := range d.cmdOut {
		m[k] = v
	}
	d.cmdMu.Unlock()
}

// drawnInvariants: what must hold on every live client's drawn screen once
// it has caught up with the daemon: the tab bar on row 0, exactly one
// focused border, and every focused corner closed inside the window.
func (d *Daemon) drawnInvariants(s Snap) []string {
	var bad []string
	for name, t := range d.terms {
		t.mu.Lock()
		sized := t.cols == s.Cols && t.rows == s.Rows
		t.mu.Unlock()
		if !t.composed || !t.alive() || len(s.Tabs) == 0 || !sized || s.Clients == 0 {
			continue
		}
		m := map[string]string{}
		t.keys(name, m)
		if !strings.HasPrefix(m[name+".row.0"], " 1 ") {
			bad = append(bad, fmt.Sprintf("client %s: row 0 is not the tab bar: %q", name, m[name+".row.0"]))
			continue
		}
		active := "38;2;43;183;253"
		cell := func(x, y int) (string, string) {
			r := []rune(m[fmt.Sprintf("%s.row.%d", name, y)])
			ch := " "
			if x < len(r) {
				ch = string(r[x])
			}
			return ch, m[fmt.Sprintf("%s.sgr.%d.%d", name, x, y)]
		}
		var corners [][2]int
		for y := 0; y < t.rows; y++ {
			for x := 0; x < t.cols; x++ {
				if ch, st := cell(x, y); ch == "╭" && strings.Contains(st, active) {
					corners = append(corners, [2]int{x, y})
				}
			}
		}
		if len(corners) != 1 {
			bad = append(bad, fmt.Sprintf("client %s: %d focused borders drawn, want 1", name, len(corners)))
			continue
		}
		x0, y0 := corners[0][0], corners[0][1]
		closed := false
		for y := y0 + 1; y < t.rows-1 && !closed; y++ {
			ch, st := cell(x0, y)
			closed = ch == "╰" && strings.Contains(st, active)
		}
		if y0 < 1 || !closed {
			bad = append(bad, fmt.Sprintf("client %s: the focused border at %d,%d is not closed inside the window", name, x0, y0))
		}
	}
	return bad
}

func (d *Daemon) phCommand(name string, args []string, wait bool) string {
	target := ""
	if len(args) > 0 && strings.HasPrefix(args[0], "@") {
		target, args = args[0], args[1:]
	}
	for i, a := range args {
		if a == "fake" {
			args[i] = d.fake
		}
	}
	cmd := exec.Command(phBin(), args...)
	cmd.Env = d.phEnv(target)
	cmd.Dir = d.dir
	var so, se bytes.Buffer
	cmd.Stdout, cmd.Stderr = &so, &se
	if err := cmd.Start(); err != nil {
		return err.Error()
	}
	d.cmdMu.Lock()
	d.cmdOut[name+".code"] = ""
	d.cmdMu.Unlock()
	finished := make(chan struct{})
	go func() {
		err := cmd.Wait()
		code := "0"
		if ee, ok := err.(*exec.ExitError); ok {
			code = strconv.Itoa(ee.ExitCode())
		}
		d.cmdMu.Lock()
		d.cmdOut[name+".out"], d.cmdOut[name+".err"], d.cmdOut[name+".code"] = strings.TrimRight(so.String(), "\n"), se.String(), code
		d.cmdMu.Unlock()
		close(finished)
	}()
	if !wait {
		d.bg = append(d.bg, cmd)
		return ""
	}
	select {
	case <-finished:
		return ""
	case <-time.After(15 * time.Second):
		cmd.Process.Kill()
		return fmt.Sprintf("ph %s did not finish in 15 s", strings.Join(args, " "))
	}
}

func (d *Daemon) termStep(w []string) string {
	arg := func(i int) string {
		if i < len(w) {
			return w[i]
		}
		return ""
	}
	num := func(i int) int { n, _ := strconv.Atoi(arg(i)); return n }
	if w[0] == "term" {
		return errText(d.startTerm(arg(1), num(2), num(3), w[min(4, len(w)):]))
	}
	if w[0] == "phrun" || w[0] == "phbg" {
		return d.phCommand(arg(1), w[2:], w[0] == "phrun")
	}
	t := d.terms[arg(1)]
	if t == nil {
		return "no client " + arg(1)
	}
	if w[0] == "samescreen" {
		u := d.terms[arg(2)]
		if u == nil {
			return "no client " + arg(2)
		}
		var diff string
		settleFor(d, d.Patience(), func(Snap) []string {
			a, b := map[string]string{}, map[string]string{}
			t.keys("x", a)
			u.keys("x", b)
			diff = ""
			for k, v := range a {
				if (strings.Contains(k, ".row.") || strings.Contains(k, ".sgr.") || k == "x.cursor") && b[k] != v {
					diff = fmt.Sprintf("%s: %q against %q", k, v, b[k])
					return []string{diff}
				}
			}
			return nil
		})
		if diff != "" {
			return "the screens differ at " + diff
		}
		return ""
	}
	switch w[0] {
	case "termkeys":
		var b []byte
		for _, k := range w[2:] {
			b = append(b, outerKey(k)...)
		}
		_, err := t.master.Write(b)
		return errText(err)
	case "termraw":
		_, err := t.master.Write([]byte(arg(2)))
		return errText(err)
	case "termpaste":
		_, err := t.master.Write([]byte("\x1b[200~" + arg(2) + "\x1b[201~"))
		return errText(err)
	case "termsize":
		t.mu.Lock()
		t.cols, t.rows = num(2), num(3)
		t.mu.Unlock()
		setSize(t.master, num(2), num(3))
	case "termkill":
		return errText(t.cmd.Process.Signal(syscall.Signal(num(2))))
	case "termclose":
		t.master.Close()
		select {
		case <-t.done:
		case <-time.After(3 * time.Second):
			return "the client did not end when its terminal closed"
		}
	}
	return ""
}

func (d *Daemon) closeTerms() {
	for _, t := range d.terms {
		if t.alive() {
			t.cmd.Process.Kill()
		}
		t.master.Close()
	}
	for _, c := range d.bg {
		if c.ProcessState == nil {
			c.Process.Kill()
		}
	}
	for target := range d.owns {
		d.phCommand("cleanup", []string{target, "kill-server"}, true)
		os.Remove(d.owns[target].sock)
		os.Remove(d.owns[target].sock + ".lock")
	}
}
