package core

import (
	"context"
	"errors"
	"net/http"
	"slices"

	"github.com/yetone/alma/server-go/internal/herdr"
	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/lead"
)

// leadHost runs leads over the agents in herdr. There are no chats of
// Alma's own here, so everything about one answers as for a chat that is gone.
type leadHost struct{ c *Core }

var errNoChats = errors.New("this Alma has only coding agents, no chats of its own")

func (h *leadHost) Thread(context.Context, string) *lead.Thread { return nil }
func (h *leadHost) CreateThread(context.Context, string, string, string, string) (string, error) {
	return "", errNoChats
}
func (h *leadHost) SendAlma(context.Context, string, string, string, string, string) (int, any) {
	e := jsonx.NewObject()
	e.Set("error", errNoChats.Error())
	return http.StatusNotFound, e
}
func (h *leadHost) AlmaStatus(context.Context, string) *lead.AlmaStatus      { return nil }
func (h *leadHost) WaitsOnUser(context.Context, string) (bool, error)        { return false, nil }
func (h *leadHost) AlmaMessages(context.Context, string, int) []lead.Message { return nil }
func (h *leadHost) LeadTurn(context.Context, string, string) (string, error) { return "failed", nil }
func (h *leadHost) Notice(context.Context, string, string)                   {}
func (h *leadHost) Computers(context.Context) ([]lead.ComputerState, error)  { return nil, nil }
func (h *leadHost) Summarize(context.Context, string) (string, error)        { return "", nil } // the hand-off quotes the chat instead

func (h *leadHost) Remote(context.Context, string, string, string, any) (int, any, error) {
	return http.StatusServiceUnavailable, nil, errors.New("other computers are not reached from here")
}

func (h *leadHost) Herdr() lead.Herdr { return leadHerdr{h.c.rt, h.c.svc} }

func (h *leadHost) DefaultAgent(ctx context.Context) string {
	kinds, _ := h.InstalledAgents(ctx)
	if a := h.c.prefs.get().Agent; slices.Contains(kinds, a) {
		return a
	}
	for _, k := range kinds {
		if k == "claude" {
			return k
		}
	}
	if len(kinds) > 0 {
		return kinds[0]
	}
	return "claude"
}

// Changed tells the clients which leads changed.
func (h *leadHost) Changed(refs []string) {
	a := make([]any, len(refs))
	for i, r := range refs {
		a[i] = r
	}
	h.c.broadcast("lead_changed", "refs", a)
}

func (h *leadHost) boardOp(ctx context.Context, kv ...any) (any, error) {
	return leadBoardOp(ctx, h.c.svc, kv...)
}

func leadBoardOp(ctx context.Context, svc *herdr.Service, kv ...any) (any, error) {
	op := jsonx.NewObject()
	for i := 0; i+1 < len(kv); i += 2 {
		op.Set(kv[i].(string), kv[i+1])
	}
	res := svc.BoardOp(ctx, op)
	if e, ok := jsonx.AsObject(res.Val("error")); ok {
		msg, _ := e.Val("message").(string)
		if e.Val("rpc") == true {
			code, _ := e.Val("code").(string)
			return nil, &lead.RPCError{Code: code, Message: msg}
		}
		return nil, errors.New(msg)
	}
	return res.Val("value"), nil
}

func (h *leadHost) HerdrMessages(ctx context.Context, pane string, limit int) ([]lead.Message, error) {
	v, err := h.boardOp(ctx, "op", "messages", "pane", pane, "limit", float64(limit))
	if err != nil {
		return nil, err
	}
	a, ok := v.([]any)
	if !ok {
		return nil, nil
	}
	out := make([]lead.Message, 0, len(a))
	for _, x := range a {
		if o, ok := jsonx.AsObject(x); ok {
			role, _ := o.Val("role").(string)
			text, _ := o.Val("text").(string)
			out = append(out, lead.Message{Role: role, Text: text})
		}
	}
	return out, nil
}

func (h *leadHost) HerdrSessionFile(ctx context.Context, pane string) (string, error) {
	v, err := h.boardOp(ctx, "op", "sessionFile", "pane", pane)
	if err != nil {
		return "", err
	}
	f, _ := v.(string)
	return f, nil
}

func (h *leadHost) InstalledAgents(context.Context) ([]string, error) {
	found := map[string]bool{}
	if h.c.rt.Installed != nil {
		for _, a := range h.c.rt.Installed.Kinds() {
			found[a] = true
		}
	}
	for _, a := range lead.CodingAgents {
		if herdr.AgentInstalled(a) {
			found[a] = true
		}
	}
	out := make([]string, 0, len(found))
	for _, a := range lead.CodingAgents {
		if found[a] {
			out = append(out, a)
		}
	}
	return out, nil
}

// leadHerdr is BoardHerdrHost over the herdr runtime, as a lead uses it.
type leadHerdr struct {
	rt  *herdr.Runtime
	svc *herdr.Service
}

func (h leadHerdr) Online() bool { return h.rt.Hub != nil && h.rt.Hub.Online() }

func (h leadHerdr) Panes() []lead.Pane {
	if !h.Online() {
		return nil
	}
	snap := h.rt.Hub.CurrentSnapshot()
	if snap == nil {
		return nil
	}
	list, ok := snap.Val("panes").([]any)
	if !ok {
		return nil
	}
	wsFolder := map[string]string{}
	if wss, ok := snap.Val("workspaces").([]any); ok {
		for _, v := range wss {
			o, ok := jsonx.AsObject(v)
			if !ok {
				continue
			}
			id, _ := o.Val("workspace_id").(string)
			if id == "" {
				continue
			}
			if f, _ := o.Val("folder").(string); f != "" {
				wsFolder[id] = f
				continue
			}
			if wt, ok := jsonx.AsObject(o.Val("worktree")); ok {
				if p, _ := wt.Val("checkout_path").(string); p != "" {
					wsFolder[id] = p
					continue
				}
				if p, _ := wt.Val("repo_root").(string); p != "" {
					wsFolder[id] = p
				}
			}
		}
	}
	for _, v := range list {
		o, ok := jsonx.AsObject(v)
		if !ok {
			continue
		}
		wsID, _ := o.Val("workspace_id").(string)
		cwd, _ := o.Val("cwd").(string)
		if wsID != "" && cwd != "" && wsFolder[wsID] == "" {
			wsFolder[wsID] = cwd
		}
	}
	out := make([]lead.Pane, 0, len(list))
	for _, v := range list {
		o, ok := jsonx.AsObject(v)
		if !ok {
			continue
		}
		str := func(k string) string { x, _ := o.Val(k).(string); return x }
		cwd := str("cwd")
		if cwd == "" {
			cwd = wsFolder[str("workspace_id")]
		}
		out = append(out, lead.Pane{ID: str("pane_id"), WorkspaceID: str("workspace_id"), Agent: str("agent"), AgentStatus: str("agent_status"), TurnTitle: str("turn_title"), Cwd: cwd, BlockedKind: str("blocked_kind")})
	}
	return out
}

func (h leadHerdr) EnsureOnline(ctx context.Context) bool {
	v, err := leadBoardOp(ctx, h.svc, "op", "ensureOnline")
	return err == nil && v == true
}

func (h leadHerdr) Start(ctx context.Context, body *jsonx.Object) (string, error) {
	v, err := leadBoardOp(ctx, h.svc, "op", "start", "body", body)
	if err != nil {
		return "", err
	}
	o, _ := jsonx.AsObject(v)
	if o == nil {
		return "", errors.New("herdr started no chat")
	}
	pane, _ := o.Val("pane_id").(string)
	return pane, nil
}

func (h leadHerdr) LastReply(ctx context.Context, pane string) (*string, error) {
	v, err := leadBoardOp(ctx, h.svc, "op", "lastReply", "pane", pane)
	if err != nil {
		return nil, err
	}
	if t, ok := v.(string); ok {
		return &t, nil
	}
	return nil, nil
}
