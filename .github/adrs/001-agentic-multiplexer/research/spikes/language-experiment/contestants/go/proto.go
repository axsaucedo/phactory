package main

// Wire protocol, as in round 3: a frame is 1 type byte, a 4-byte big-endian
// length, then the payload. 'J' JSON request or reply, 'O' pane output,
// 'E' status event. One request per connection; "subscribe" turns the
// connection into a stream of 'O' and 'E' frames.

import (
	"bufio"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"net"
	"os"
	"os/signal"
	"strconv"
	"strings"
	"syscall"
)

type Req struct {
	Op   string   `json:"op"`
	Pane string   `json:"pane,omitempty"` // target pane by name ("" = focused)
	Name string   `json:"name,omitempty"` // name for a new pane
	Cwd  string   `json:"cwd,omitempty"`
	Argv []string `json:"argv,omitempty"`
	Data []byte   `json:"data,omitempty"`
	Cols int      `json:"cols,omitempty"`
	Rows int      `json:"rows,omitempty"`
	A    int      `json:"a,omitempty"`
	B    int      `json:"b,omitempty"`
	Tab  int      `json:"tab,omitempty"`     // move-pane, move-tab: 1-based tab (move-pane: 0 = new tab)
	To   int      `json:"to,omitempty"`      // move-tab: new 1-based position
	Dir  string   `json:"dir,omitempty"`     // move-pane: "v" below, else right
	Hist bool     `json:"history,omitempty"` // read: scrollback too
}

type Reply struct {
	OK   bool   `json:"ok"`
	Err  string `json:"err,omitempty"`
	ID   int    `json:"id,omitempty"`
	Data []byte `json:"data,omitempty"`
	Text string `json:"text,omitempty"`
}

func writeFrame(w io.Writer, t byte, p []byte) error {
	h := [5]byte{t}
	binary.BigEndian.PutUint32(h[1:], uint32(len(p)))
	if _, err := w.Write(append(h[:], p...)); err != nil {
		return err
	}
	return nil
}

func frame(t byte, p []byte) []byte {
	var b strings.Builder
	writeFrame(&b, t, p)
	return []byte(b.String())
}

func readFrame(r *bufio.Reader) (byte, []byte, error) {
	var h [5]byte
	if _, err := io.ReadFull(r, h[:]); err != nil {
		return 0, nil, err
	}
	p := make([]byte, binary.BigEndian.Uint32(h[1:]))
	_, err := io.ReadFull(r, p)
	return h[0], p, err
}

// call sends one request over the socket and returns the reply.
func call(sock string, req Req) (Reply, net.Conn, error) {
	c, err := net.Dial("unix", sock)
	if err != nil {
		return Reply{}, nil, err
	}
	b, _ := json.Marshal(req)
	if err := writeFrame(c, 'J', b); err != nil {
		c.Close()
		return Reply{}, nil, err
	}
	t, p, err := readFrame(bufio.NewReader(c))
	if err != nil {
		c.Close()
		return Reply{}, nil, err
	}
	var rep Reply
	if t != 'J' || json.Unmarshal(p, &rep) != nil {
		c.Close()
		return Reply{}, nil, fmt.Errorf("bad reply frame %q", t)
	}
	return rep, c, nil
}

// serve: one connection of the socket server. All logic is in Core.Do.
func serve(core *Core, c net.Conn) {
	defer c.Close()
	t, b, err := readFrame(bufio.NewReader(c))
	var req Req
	if err != nil || t != 'J' || json.Unmarshal(b, &req) != nil {
		return
	}
	if req.Op == "subscribe" {
		s, err := core.Subscribe(c, req.Pane, req.A)
		if err != nil {
			out, _ := json.Marshal(Reply{Err: err.Error()})
			writeFrame(c, 'J', out)
			return
		}
		s.run()
		core.Unsubscribe(s)
		return
	}
	out, _ := json.Marshal(core.Do(req))
	writeFrame(c, 'J', out)
}

func runDaemon(sock, statePath, logPath string, restore bool) int {
	core := NewCore(ptySpawner, statePath)
	core.defaultArgv = defaultArgv()
	if n, err := strconv.ParseUint(os.Getenv("PH_SCROLLBACK_BYTES"), 10, 64); err == nil {
		core.scrollback = uint(n)
	}
	if n, err := strconv.Atoi(os.Getenv("PH_CLIENT_BUFFER")); err == nil && n > 0 {
		core.clientBuf = n
	}
	if logPath != "" {
		core.logf, _ = os.OpenFile(logPath, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o600)
	}
	if restore {
		if err := core.Restore(); err != nil {
			log.Printf("restore: %v", err)
		}
	}
	signal.Ignore(syscall.SIGPIPE)
	os.Remove(sock)
	ln, err := net.Listen("unix", sock)
	if err != nil {
		log.Print(err)
		return 1
	}
	for {
		c, err := ln.Accept()
		if err != nil {
			log.Print(err)
			return 1
		}
		go serve(core, c)
	}
}

func jsonReply(r Reply) ([]byte, error) { return json.Marshal(r) }
