package herdr

import (
	"context"
	"encoding/json"
	"net"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"testing"

	"github.com/coder/websocket"
)

func TestCodexSocket(t *testing.T) {
	got := codexSocket(filepath.FromSlash("/h/.codex/sessions/2026/12/25/rollout-a.jsonl"))
	if want := filepath.FromSlash("/h/.codex/app-server-control/app-server-control.sock"); got != want {
		t.Fatalf("got %q, want %q", got, want)
	}
	if got := codexSocket("/tmp/rollout-a.jsonl"); got != "" {
		t.Fatalf("got %q", got)
	}
}

// codexServer answers as Codex's app-server does, then says events.
func codexServer(t *testing.T, loaded, page string, events ...string) string {
	t.Helper()
	dir, err := os.MkdirTemp("", "cx") // a socket's path is short
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { os.RemoveAll(dir) })
	sock := filepath.Join(dir, "s")
	l, err := net.Listen("unix", sock)
	if err != nil {
		t.Skip(err)
	}
	srv := httptest.NewUnstartedServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		c, err := websocket.Accept(w, r, nil)
		if err != nil {
			return
		}
		defer c.CloseNow()
		say := func(s string) { _ = c.Write(r.Context(), websocket.MessageText, []byte(s)) }
		for {
			_, b, err := c.Read(r.Context())
			if err != nil {
				return
			}
			var m struct{ Method string }
			_ = json.Unmarshal(b, &m)
			switch m.Method {
			case "initialize":
				say(`{"id":1,"result":{}}`)
			case "thread/loaded/list":
				say(`{"id":2,"result":{"data":[` + loaded + `]}}`)
			case "thread/resume":
				say(`{"id":3,"result":{"initialTurnsPage":` + page + `}}`)
				for _, e := range events {
					say(e)
				}
				c.Close(websocket.StatusNormalClosure, "")
				return
			}
		}
	}))
	srv.Listener.Close()
	srv.Listener = l
	srv.Start()
	t.Cleanup(srv.Close)
	return sock
}

func TestCodexLiveGathersAReply(t *testing.T) {
	delta := func(thread, item, text string) string {
		return `{"method":"item/agentMessage/delta","params":{"threadId":"` + thread + `","itemId":"` + item + `","delta":"` + text + `"}}`
	}
	sock := codexServer(t, `"a","b"`,
		`{"data":[{"status":"inProgress","items":[{"type":"agentMessage","id":"m1","text":"one "}]}]}`,
		delta("a", "m1", "two"),
		delta("b", "m1", "another thread's"),
		delta("a", "m0", "with no beginning"),
		`{"id":9,"method":"item/fileChange/requestApproval","params":{"threadId":"a"}}`,
		`{"method":"item/started","params":{"threadId":"a","item":{"type":"agentMessage","id":"m2","text":""}}}`,
		delta("a", "m2", "three"))
	var live liveState
	got := map[string]string{}
	_ = codexLive(context.Background(), sock, "a", func(id, d string, first bool) {
		live.add("a", id, d, first)
		got[id] = live.of("a").text
	})
	if len(got) != 2 || got["m1"] != "one two" || got["m2"] != "three" {
		t.Fatalf("got %v", got)
	}
}

func TestCodexLiveOpensNoThread(t *testing.T) {
	sock := codexServer(t, `"b"`, `null`)
	err := codexLive(context.Background(), sock, "a", func(string, string, bool) { t.Fatal("said something") })
	if err != errCodexLive {
		t.Fatalf("got %v", err)
	}
}
