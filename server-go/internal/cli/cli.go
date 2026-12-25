// Package cli is alma-code's command line: `alma-code lead …` and
// `alma-code swarm …`, which an agent runs in its own chat to delegate work.
// It only talks to the alma-core that is already running.
package cli

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"

	"github.com/yetone/alma/server-go/internal/cliname"
)

// Env is what a command runs with.
type Env struct {
	Getenv func(string) string
	Stdin  io.Reader
	Out    io.Writer
	Err    io.Writer
	// Base is the server, http://127.0.0.1:<port>.
	Base string
}

// Is reports whether args are a command of this package.
func Is(args []string) bool {
	if len(args) == 0 {
		return false
	}
	switch args[0] {
	case "lead", "swarm", "workspaces", "help", "--help", "-h":
		return true
	}
	return false
}

// exit ends a command with a code, and with a message when there is one.
type exit struct {
	code int
	msg  string
}

func (e exit) Error() string { return e.msg }

func fail(format string, a ...any) error { return exit{1, "Error: " + fmt.Sprintf(format, a...)} }

// Run runs one command and returns its exit code.
func Run(args []string, env Env) int {
	c := &cmd{Env: env, args: &flags{}}
	if len(args) > 1 {
		c.args.rest = append(c.args.rest, args[1:]...)
	}
	var err error
	switch args[0] {
	case "lead":
		err = c.lead()
	case "swarm":
		err = c.swarm()
	case "workspaces":
		err = c.workspaces()
	default:
		c.say("Usage: %s lead | swarm | workspaces", cliname.Name)
	}
	var e exit
	switch {
	case err == nil:
		return 0
	case errors.As(err, &e):
		if e.msg != "" {
			fmt.Fprintln(c.Err, e.msg)
		}
		return e.code
	}
	fmt.Fprintln(c.Err, "Error: "+err.Error())
	return 1
}

type cmd struct {
	Env
	args *flags
}

func (c *cmd) say(format string, a ...any) { fmt.Fprintf(c.Out, format+"\n", a...) }

// pane is the herdr chat this runs in: Herdr's own variable, or the Herdr
// Core terminal's id as its pane.
func (c *cmd) pane() string {
	if p := c.Getenv("HERDR_PANE_ID"); p != "" {
		return p
	}
	t := strings.TrimSpace(c.Getenv("HC_TERMINAL_ID"))
	if t == "" || strings.HasPrefix(t, "hc:") {
		return t
	}
	return "hc:" + t
}

// text is the message of a command: --file's (- is standard input), else the
// words left.
func (c *cmd) text() (string, error) {
	file, ok := c.args.take("--file")
	if !ok {
		return strings.Join(c.args.rest, " "), nil
	}
	var b []byte
	var err error
	if file == "-" {
		b, err = io.ReadAll(c.Stdin)
	} else {
		b, err = os.ReadFile(file)
	}
	return strings.TrimPrefix(string(b), "\ufeff"), err
}

// flags takes --name value pairs out of the words, wherever they stand.
type flags struct{ rest []string }

func (f *flags) index(name string) int {
	for i, a := range f.rest {
		if a == name {
			return i
		}
	}
	return -1
}

func (f *flags) take(name string) (string, bool) {
	i := f.index(name)
	if i < 0 {
		return "", false
	}
	if i+1 >= len(f.rest) {
		f.rest = f.rest[:i]
		return "", false
	}
	v := f.rest[i+1]
	f.rest = append(f.rest[:i], f.rest[i+2:]...)
	return v, true
}

func (f *flags) all(name string) []string {
	var out []string
	for v, ok := f.take(name); ok; v, ok = f.take(name) {
		out = append(out, v)
	}
	return out
}

func (f *flags) has(name string) bool {
	i := f.index(name)
	if i < 0 {
		return false
	}
	f.rest = append(f.rest[:i], f.rest[i+1:]...)
	return true
}

func (f *flags) shift() string {
	if len(f.rest) == 0 {
		return ""
	}
	v := f.rest[0]
	f.rest = f.rest[1:]
	return v
}

// title takes the first word that is not --file and its value.
func (f *flags) title() string {
	i := 0
	if len(f.rest) > 0 && f.rest[0] == "--file" {
		i = 2
	}
	if i >= len(f.rest) {
		return ""
	}
	v := f.rest[i]
	f.rest = append(f.rest[:i], f.rest[i+1:]...)
	return v
}

// body is a request's JSON; put leaves out what was not given.
type body map[string]any

func (b body) put(k, v string) body {
	if v != "" {
		b[k] = v
	}
	return b
}

func (b body) flag(f *flags, name, key string) body {
	v, _ := f.take(name)
	return b.put(key, v)
}

func query(kv ...string) string {
	q := url.Values{}
	for i := 0; i+1 < len(kv); i += 2 {
		if kv[i+1] != "" {
			q.Set(kv[i], kv[i+1])
		}
	}
	return "?" + q.Encode()
}

// call asks the server and reads its answer into out.
func (c *cmd) call(method, path string, b body, out any) error {
	var r io.Reader
	if b != nil {
		raw, err := json.Marshal(b)
		if err != nil {
			return err
		}
		r = bytes.NewReader(raw)
	}
	req, err := http.NewRequest(method, c.Base+path, r)
	if err != nil {
		return err
	}
	req.Header.Set("Content-Type", "application/json")
	resp, err := http.DefaultClient.Do(req)
	switch {
	case errors.Is(err, syscall.ECONNREFUSED):
		return fail("Alma is not running (nothing listens at %s).", c.Base)
	case errors.Is(err, syscall.EPERM), errors.Is(err, syscall.EACCES):
		return fail("connecting to Alma at %s was blocked, most likely by a sandbox with network access off. Alma itself may be running fine.", c.Base)
	case err != nil:
		return err
	}
	defer resp.Body.Close()
	raw, err := io.ReadAll(resp.Body)
	if err != nil {
		return err
	}
	var e struct {
		Error json.RawMessage `json:"error"`
	}
	if json.Unmarshal(raw, &e) != nil {
		return fail("HTTP %s", resp.Status)
	}
	if len(e.Error) > 0 && string(e.Error) != "null" {
		code := 1
		if resp.StatusCode == http.StatusConflict {
			code = 3
		}
		return exit{code, "Error: " + errorText(e.Error)}
	}
	if out == nil {
		return nil
	}
	return json.Unmarshal(raw, out)
}

// errorText is an error's message. herdr's own texts name the full app's
// command for the list of workspaces.
func errorText(raw json.RawMessage) string {
	var s string
	if json.Unmarshal(raw, &s) != nil {
		var o struct{ Message string }
		if json.Unmarshal(raw, &o) != nil || o.Message == "" {
			return string(raw)
		}
		s = o.Message
	}
	return strings.NewReplacer("`alma herdr workspaces`", "`"+cliname.Name+" workspaces`", "`alma herdr chats`", "`"+cliname.Name+" lead status`").Replace(s)
}

func (c *cmd) workspaces() error {
	var o struct {
		Workspaces []struct {
			ID     string `json:"workspace_id"`
			Label  string
			Folder string
			Chats  []struct{ Agent, Status string }
		}
	}
	if err := c.call("GET", "/api/herdr/workspaces", nil, &o); err != nil {
		return err
	}
	if len(o.Workspaces) == 0 {
		c.say("No workspaces.")
	}
	for _, w := range o.Workspaces {
		agents, free := 0, 0
		for _, ch := range w.Chats {
			if ch.Agent != "" {
				agents++
				if ch.Status == "idle" || ch.Status == "done" {
					free++
				}
			}
		}
		c.say("%s  %q  %s  %d chats (%d free)", w.ID, w.Label, w.Folder, agents, free)
	}
	return nil
}

func absolute(dir string) string {
	if dir == "" {
		return ""
	}
	if a, err := filepath.Abs(dir); err == nil {
		return a
	}
	return dir
}

// span reads a wait's length: 90s, 9m, 1h, or a number of milliseconds.
func span(v string) (time.Duration, error) {
	if ms, err := strconv.ParseFloat(v, 64); err == nil && ms >= 0 {
		return time.Duration(ms * float64(time.Millisecond)), nil
	}
	d, err := time.ParseDuration(v)
	if err != nil || d < 0 {
		return 0, fail("--timeout takes a duration like 90s, 9m or 1h")
	}
	return d, nil
}

func indent(s string) string { return "  " + strings.ReplaceAll(s, "\n", "\n  ") }
