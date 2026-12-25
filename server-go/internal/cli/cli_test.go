package cli

import (
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

type asked struct {
	path string
	body map[string]any
}

func run(t *testing.T, status int, answer, stdin string, args ...string) (code int, out, errs string, got asked) {
	t.Helper()
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		raw, _ := io.ReadAll(r.Body)
		got = asked{path: r.URL.String()}
		json.Unmarshal(raw, &got.body)
		w.WriteHeader(status)
		io.WriteString(w, answer)
	}))
	defer srv.Close()
	var o, e strings.Builder
	env := map[string]string{"HC_TERMINAL_ID": "t1"}
	code = Run(args, Env{Getenv: func(k string) string { return env[k] }, Stdin: strings.NewReader(stdin), Out: &o, Err: &e, Base: srv.URL})
	return code, o.String(), e.String(), got
}

func TestSpawnReadsTheBriefWhereverTheFlagStands(t *testing.T) {
	for _, args := range [][]string{
		{"lead", "spawn", "--agent", "codex", "Fix it", "--file", "-"},
		{"lead", "spawn", "--file", "-", "Fix it", "--agent", "codex"},
	} {
		code, out, errs, got := run(t, 200, `{"n":1,"title":"Fix it","agent":"codex","ref":"herdr:hc:t2"}`, "the brief\n--any", args...)
		if code != 0 || out != "Started #1 Fix it — Codex (herdr:hc:t2)\n" {
			t.Fatalf("%v: %d %q %q", args, code, out, errs)
		}
		if got.path != "/api/lead/spawn" || got.body["lead"] != "herdr:hc:t1" || got.body["title"] != "Fix it" || got.body["brief"] != "the brief\n--any" || got.body["agent"] != "codex" {
			t.Fatalf("%v: %+v", args, got)
		}
	}
}

func TestSpawnWithoutABriefAsksNothing(t *testing.T) {
	if code, _, errs, got := run(t, 200, `{}`, "", "lead", "spawn", "Fix it"); code != 1 || got.path != "" || !strings.HasPrefix(errs, "Usage:") {
		t.Fatalf("%d %q %+v", code, errs, got)
	}
}

func TestErrorsKeepTheirCodes(t *testing.T) {
	if code, _, errs, _ := run(t, 409, `{"error":"busy"}`, "", "lead", "send", "#1", "go"); code != 3 || errs != "Error: busy\n" {
		t.Fatalf("%d %q", code, errs)
	}
	if code, _, errs, _ := run(t, 200, `{"error":{"code":"x","message":"no such member"}}`, "", "swarm", "kill", "a"); code != 1 || errs != "Error: no such member\n" {
		t.Fatalf("%d %q", code, errs)
	}
	if code, _, _, _ := run(t, 200, `{"timedOut":true,"children":[{"n":1,"state":"working"}]}`, "", "lead", "wait", "--timeout", "10ms"); code != 2 {
		t.Fatalf("a wait that timed out ends with %d", code)
	}
}

func TestSwarmAddSendsEveryTask(t *testing.T) {
	code, out, _, got := run(t, 200, `{"added":[{"name":"r-1","pane":"hc:t2"}],"errors":[],"title":"T","swarm":"s"}`, "",
		"swarm", "add", "r", "--brief", "look", "--task", "a", "--task", "b", "--channel", "c")
	if code != 0 || !strings.Contains(out, "@r-1 started (hc:t2)") {
		t.Fatalf("%d %q", code, out)
	}
	if raw, _ := json.Marshal(got.body); string(raw) != `{"brief":"look","channels":["c"],"name":"r","pane":"hc:t1","tasks":["a","b"]}` {
		t.Fatal(string(raw))
	}
}
