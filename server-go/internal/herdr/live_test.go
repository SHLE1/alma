package herdr

import (
	"context"
	"slices"
	"testing"

	"github.com/yetone/alma/server-go/internal/nodebridge"
	"github.com/yetone/alma/server-go/internal/router"
	"github.com/yetone/alma/server-go/internal/routetest"
)

func TestLiveReplyGathersItsLines(t *testing.T) {
	s := &Service{RPC: func(context.Context, string, any, bool) (*nodebridge.Answer, bool, error) { return nil, false, nil }}
	reg := router.New("")
	s.Register(reg)
	post := func(body string) { routetest.Obj(t, reg, "POST", "/api/herdr/live", body, 200) }
	post(`{"session_id":"a","message_id":"m1","index":0,"delta":"one\n"}`)
	post(`{"session_id":"a","message_id":"m1","index":1,"delta":"two\n"}`)
	post(`{"session_id":"a","agent_id":"sub","message_id":"m9","index":0,"delta":"not mine"}`)
	if r := s.live.of("a"); r.id != "m1" || r.text != "one\ntwo\n" {
		t.Fatal(r)
	}
	post(`{"session_id":"a","message_id":"m2","index":0,"delta":"next"}`)
	if r := s.live.of("a"); r.id != "m2" || r.text != "next" {
		t.Fatal(r)
	}
}

func TestClaudeArgsKeepTheirOwnSettings(t *testing.T) {
	defer func() { ClaudeSettings = "" }()
	ClaudeSettings = "/s.json"
	if got := claudeArgs([]string{"--model", "opus"}); !slices.Equal(got, []string{"--settings", "/s.json", "--model", "opus"}) {
		t.Fatal(got)
	}
	if got := claudeArgs([]string{"--settings", "/mine"}); !slices.Equal(got, []string{"--settings", "/mine"}) {
		t.Fatal(got)
	}
}
