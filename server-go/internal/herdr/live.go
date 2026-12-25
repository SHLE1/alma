package herdr

// Claude Code writes a reply to its transcript once it is whole. Its
// MessageDisplay hook gives the lines as they come: agents started here post
// them back, and the chat's stream passes them on until the transcript has
// the reply.

import (
	"net/http"
	"slices"
	"sync"
	"time"

	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/jsonx"
)

// ClaudeSettings is a settings file Claude Code is started with, "" for none.
var ClaudeSettings string

// claudeArgs is args with ClaudeSettings, unless they bring their own.
func claudeArgs(args []string) []string {
	if ClaudeSettings == "" || slices.Contains(args, "--settings") {
		return args
	}
	return append([]string{"--settings", ClaudeSettings}, args...)
}

// liveKeep is how long a reply that never reached its transcript is kept.
const liveKeep = 10 * time.Minute

// liveLate is how long after its last line a reply counts as finished.
const liveLate = 15 * time.Second

type liveReply struct {
	id, text string
	at       time.Time
}

type liveState struct {
	mu sync.Mutex
	by map[string]liveReply // by session id
}

func (l *liveState) add(session, id, delta string, first bool) {
	l.mu.Lock()
	defer l.mu.Unlock()
	now := time.Now()
	for k, r := range l.by {
		if now.Sub(r.at) > liveKeep {
			delete(l.by, k)
		}
	}
	if l.by == nil {
		l.by = map[string]liveReply{}
	}
	r := l.by[session]
	if first || r.id != id {
		r = liveReply{id: id}
	}
	r.text += delta
	r.at = now
	l.by[session] = r
}

func (l *liveState) of(session string) liveReply {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.by[session]
}

// liveRoute is POST /api/herdr/live, Claude Code's MessageDisplay hook.
func (s *Service) liveRoute(w http.ResponseWriter, r *http.Request, body []byte, over bool) error {
	b, ok := b88Body(r, body, over)
	if !ok {
		rpcError(w, r, http.StatusBadRequest, "bad_request", "expected a JSON object")
		return nil
	}
	str := func(k string) string { v, _ := b.Val(k).(string); return v }
	// A subagent's words are its own chat's.
	if session := str("session_id"); session != "" && str("agent_id") == "" {
		index, _ := b.Val("index").(float64)
		s.live.add(session, str("message_id"), str("delta"), index == 0)
	}
	httpx.JSON(w, r, http.StatusOK, jsonx.NewObject())
	return nil
}

// sendLive passes on what the agent is writing, when it has moved.
func (c *ChatStream) sendLive() {
	if c.s == nil || c.sessionID == "" {
		return
	}
	r := c.s.live.of(c.sessionID)
	if r.text == "" || r.id == c.liveID && len(r.text) == c.liveLen {
		return
	}
	// A reader that comes late has a finished reply from the transcript.
	late := c.liveID == "" && time.Since(r.at) > liveLate
	c.liveID, c.liveLen = r.id, len(r.text)
	if late {
		return
	}
	c.out(obj("type", "live", "id", r.id, "text", r.text))
}
