package core

import (
	"context"
	"errors"

	"github.com/yetone/alma/server-go/internal/herdr"
	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/swarm"
)

// swarmHost is BoardHerdrHost over the herdr runtime.
type swarmHost struct {
	rt  *herdr.Runtime
	svc *herdr.Service
}

func (h swarmHost) Panes() map[string]*swarm.Pane {
	if !h.rt.Hub.Online() {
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
	out := make(map[string]*swarm.Pane, len(list))
	for _, v := range list {
		o, ok := jsonx.AsObject(v)
		if !ok {
			continue
		}
		str := func(k string) string { x, _ := o.Val(k).(string); return x }
		p := &swarm.Pane{PaneID: str("pane_id"), TabID: str("tab_id"), WorkspaceID: str("workspace_id"), AgentStatus: str("agent_status"), TurnTitle: str("turn_title"), TerminalTitleStripped: str("terminal_title_stripped")}
		if a, ok := o.Val("agent").(string); ok {
			p.Agent = &a
		}
		if c, ok := o.Val("cwd").(string); ok {
			p.Cwd = &c
		}
		out[p.PaneID] = p
	}
	return out
}

// boardErr is what the host's call throws for an {error} answer.
func boardErr(res *jsonx.Object) error {
	e, ok := jsonx.AsObject(res.Val("error"))
	if !ok {
		return nil
	}
	msg, _ := e.Val("message").(string)
	if e.Val("rpc") == true {
		code, _ := e.Val("code").(string)
		return &swarm.RPCError{Code: code, Message: msg}
	}
	return errors.New(msg)
}

func (h swarmHost) Start(body *jsonx.Object) (swarm.Started, error) {
	op := jsonx.NewObject()
	op.Set("op", "start")
	op.Set("body", body)
	res := h.svc.BoardOp(context.Background(), op)
	if err := boardErr(res); err != nil {
		return swarm.Started{}, err
	}
	var out swarm.Started
	if v, ok := jsonx.AsObject(res.Val("value")); ok {
		out.PaneID, _ = v.Val("pane_id").(string)
		out.Agent, _ = v.Val("agent").(string)
		out.WorkspaceID, _ = v.Val("workspace_id").(string)
	}
	return out, nil
}

func (h swarmHost) Call(method string, params *jsonx.Object) error {
	op := jsonx.NewObject()
	op.Set("op", "call")
	op.Set("method", method)
	op.Set("params", params)
	return boardErr(h.svc.BoardOp(context.Background(), op))
}

func (h swarmHost) Join(onStatus func()) func() {
	_, leave := h.rt.Hub.Join(func(msg *jsonx.Object) {
		if msg.Val("type") == "status" {
			onStatus()
		}
	})
	return leave
}
