package herdr

// Codex writes a reply to its rollout once it is whole. Since 0.165 its
// terminal works through an app-server that others may listen to as well: an
// open chat rejoins its thread there, changing nothing, and gets the reply as
// it is written.

import (
	"context"
	"encoding/json"
	"errors"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/coder/websocket"

	"github.com/yetone/alma/server-go/internal/herdrtranscript"
)

var errCodexLive = errors.New("codex: the thread is not open there")

const (
	codexLiveRetry = 2 * time.Second
	codexLiveWait  = 5 * time.Second
)

// codexSocket is the app-server's, for the Codex that wrote rollout; "" for a
// file outside a Codex folder.
func codexSocket(rollout string) string {
	i := strings.LastIndex(rollout, string(filepath.Separator)+"sessions"+string(filepath.Separator))
	if i < 0 {
		return ""
	}
	return filepath.Join(rollout[:i], "app-server-control", "app-server-control.sock")
}

// followCodex keeps s.live at what a Codex chat's reply is so far, until ctx
// ends. A Codex with no app-server, or an older one, has none to give.
func (c *ChatStream) followCodex(ctx context.Context) {
	if c.t.Format != herdrtranscript.Codex || c.sessionID == "" {
		return
	}
	sock := codexSocket(c.t.Path)
	if sock == "" {
		return
	}
	for {
		if _, err := os.Stat(sock); err == nil {
			_ = codexLive(ctx, sock, c.sessionID, func(id, delta string, first bool) {
				c.s.live.add(c.sessionID, id, delta, first)
			})
		}
		select {
		case <-ctx.Done():
			return
		case <-time.After(codexLiveRetry):
		}
	}
}

type codexItem struct {
	Type string `json:"type"`
	ID   string `json:"id"`
	Text string `json:"text"`
}

type codexMessage struct {
	ID     int             `json:"id"`
	Method string          `json:"method"`
	Error  json.RawMessage `json:"error"`
	Result struct {
		Data []string `json:"data"`
		Page struct {
			Data []struct {
				Status string      `json:"status"`
				Items  []codexItem `json:"items"`
			} `json:"data"`
		} `json:"initialTurnsPage"`
	} `json:"result"`
	Params struct {
		Thread string    `json:"threadId"`
		Item   codexItem `json:"item"`
		ItemID string    `json:"itemId"`
		Delta  string    `json:"delta"`
	} `json:"params"`
}

// codexLive passes on thread's replies as they are written. It returns when
// the thread is not one the app-server has open: asking for it then would
// open it.
func codexLive(ctx context.Context, sock, thread string, add func(id, delta string, first bool)) error {
	ctx, cancel := context.WithCancel(ctx)
	defer cancel()
	dial := &http.Client{Transport: &http.Transport{
		DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
			return (&net.Dialer{}).DialContext(ctx, "unix", sock)
		},
	}}
	defer dial.CloseIdleConnections()
	opening, opened := context.WithTimeout(ctx, codexLiveWait)
	defer opened()
	conn, _, err := websocket.Dial(opening, "ws://codex/", &websocket.DialOptions{HTTPClient: dial})
	if err != nil {
		return err
	}
	defer conn.CloseNow()
	conn.SetReadLimit(-1)

	say := func(id int, method string, params any) error {
		m := map[string]any{"method": method}
		if id > 0 {
			m["id"], m["params"] = id, params
		}
		b, err := json.Marshal(m)
		if err != nil {
			return err
		}
		return conn.Write(ctx, websocket.MessageText, b)
	}
	read := func() (m codexMessage, err error) {
		_, b, err := conn.Read(ctx)
		if err != nil {
			return m, err
		}
		// One it can't read is one it has no use for.
		if json.Unmarshal(b, &m) != nil {
			return codexMessage{}, nil
		}
		return m, nil
	}

	const hello, loaded, join = 1, 2, 3
	if err := say(hello, "initialize", map[string]any{
		"clientInfo":   map[string]any{"name": "alma_code", "title": "Alma Code", "version": "1"},
		"capabilities": map[string]any{"experimentalApi": true, "requestAttestation": false},
	}); err != nil {
		return err
	}
	// The items whose beginning it has: a reply is shown from its first word.
	whole := map[string]bool{}
	for {
		m, err := read()
		if err != nil {
			return err
		}
		if m.Method == "" && len(m.Error) > 0 {
			return errCodexLive
		}
		switch {
		case m.Method == "" && m.ID == hello:
			if err := say(0, "initialized", nil); err != nil {
				return err
			}
			if err := say(loaded, "thread/loaded/list", map[string]any{}); err != nil {
				return err
			}
		case m.Method == "" && m.ID == loaded:
			if !slices.Contains(m.Result.Data, thread) {
				return errCodexLive
			}
			if err := say(join, "thread/resume", map[string]any{
				"threadId": thread, "excludeTurns": true,
				"initialTurnsPage": map[string]any{"limit": 1, "itemsView": "full"},
			}); err != nil {
				return err
			}
		case m.Method == "" && m.ID == join:
			for _, t := range m.Result.Page.Data {
				if n := len(t.Items); t.Status == "inProgress" && n > 0 && t.Items[n-1].Type == "agentMessage" {
					whole[t.Items[n-1].ID] = true
					add(t.Items[n-1].ID, t.Items[n-1].Text, true)
				}
			}
		case m.Params.Thread != thread:
		case m.Method == "item/started" && m.Params.Item.Type == "agentMessage":
			whole[m.Params.Item.ID] = true
			add(m.Params.Item.ID, m.Params.Item.Text, true)
		case m.Method == "item/agentMessage/delta" && whole[m.Params.ItemID]:
			add(m.Params.ItemID, m.Params.Delta, false)
		case m.Method == "item/completed":
			delete(whole, m.Params.Item.ID)
		}
	}
}
