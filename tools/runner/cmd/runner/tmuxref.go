package main

// tmux as the reference for copy mode, as ADR-002 asks wherever tmux can do
// the same thing:
//
//   tmuxcopy NAME COLS ROWS FILE keys...
//
// starts tmux on a private server (-L, no config file, vi copy mode, no
// status line) with one COLS x ROWS pane that shows FILE from the run's
// folder, enters copy mode, sends the keys, and keeps what tmux copied as
// the key NAME, with one trailing newline dropped as the owner's copy
// binding does. An expect can then compare: `expect buffer=$NAME`. A search
// is one token, /text or ?text, where ours types `/ t e x t Enter`.

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"time"
)

func (d *Daemon) tmuxCopy(name string, cols, rows int, file string, keys []string) string {
	sock := fmt.Sprintf("ph-ref-%d", os.Getpid())
	tmux := func(args ...string) (string, error) {
		cmd := exec.Command("tmux", append([]string{"-L", sock, "-f", "/dev/null"}, args...)...)
		for _, e := range os.Environ() {
			if !strings.HasPrefix(e, "TMUX") {
				cmd.Env = append(cmd.Env, e)
			}
		}
		out, err := cmd.CombinedOutput()
		return string(out), err
	}
	defer tmux("kill-server")
	path := filepath.Join(d.dir, file)
	if out, err := tmux("new-session", "-d", "-x", strconv.Itoa(cols), "-y", strconv.Itoa(rows), "sh -c 'cat "+path+"; exec sleep 600'",
		";", "set", "-g", "status", "off", ";", "set", "-g", "mode-keys", "vi"); err != nil {
		return "tmux would not start: " + out
	}
	b, _ := os.ReadFile(path)
	lines := strings.Split(strings.TrimRight(string(b), "\n"), "\n")
	last := strings.TrimRight(lines[len(lines)-1], " ")
	for end := time.Now().Add(3 * time.Second); ; time.Sleep(20 * time.Millisecond) {
		if out, _ := tmux("capture-pane", "-p", "-S", "-"); strings.Contains(out, last) {
			break
		}
		if time.Now().After(end) {
			return "tmux never showed " + file
		}
	}
	tmux("copy-mode")
	for _, k := range keys {
		args := []string{"send-keys", k}
		// tmux's own / and ? need a client to type into, so a search is
		// one token here: /text or ?text, sent as the copy-mode command.
		if len(k) > 1 && (k[0] == '/' || k[0] == '?') {
			args = []string{"send-keys", "-X", map[byte]string{'/': "search-forward-text", '?': "search-backward-text"}[k[0]], k[1:]}
		}
		if out, err := tmux(args...); err != nil {
			return "tmux send-keys " + k + ": " + out
		}
	}
	out, _ := tmux("show-buffer")
	d.extra[name] = strings.TrimSuffix(out, "\n")
	return ""
}
