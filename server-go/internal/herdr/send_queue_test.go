package herdr

import (
	"errors"
	"path/filepath"
	"slices"
	"testing"
	"time"

	"github.com/yetone/alma/server-go/internal/routetest"
)

type sqRig struct {
	*SendQueue
	ft   *ssTimers
	at   time.Time
	busy bool
	fail bool
	sent []string
}

func newSQ(file string) *sqRig {
	r := &sqRig{ft: &ssTimers{}, at: time.UnixMilli(1_800_000_000_000)}
	r.SendQueue = &SendQueue{
		File: file, After: r.ft.after, Now: func() time.Time { return r.at },
		Hold: func(string) bool { return r.busy },
		Send: func(_, text string) error {
			if r.fail {
				return errors.New("no")
			}
			r.sent = append(r.sent, text)
			return nil
		},
	}
	return r
}

func (r *sqRig) texts() (texts, ids []string) {
	if o := r.JSON("p"); o != nil {
		for _, it := range o.Val("items").([]any) {
			texts, ids = append(texts, objOf(it).Val("text").(string)), append(ids, objOf(it).Val("id").(string))
		}
	}
	return
}

func (r *sqRig) want(t *testing.T, what string, sent, waiting []string) {
	t.Helper()
	if got, _ := r.texts(); !slices.Equal(r.sent, sent) || !slices.Equal(got, waiting) {
		t.Fatalf("%s: sent %q, waiting %q; want %q, %q", what, r.sent, got, sent, waiting)
	}
}

func TestSendQueueSendsOneAtATime(t *testing.T) {
	r := newSQ("")
	r.busy = true
	for _, s := range []string{"a", " b ", "c"} {
		if err := r.Add("p", s); err != nil {
			t.Fatal(err)
		}
	}
	r.ft.runLive()
	r.want(t, "at work", nil, []string{"a", "b", "c"})
	r.busy = false
	r.Status("p", "idle")
	r.ft.runLive()
	r.want(t, "idle", []string{"a"}, []string{"b", "c"})
	// The agent has not taken it up yet: idle still, and nothing more goes.
	r.ft.runLive()
	r.want(t, "before it starts", []string{"a"}, []string{"b", "c"})
	r.Status("p", "working")
	r.Status("p", "done")
	r.ft.runLive()
	r.want(t, "the next turn", []string{"a", "b"}, []string{"c"})
	// A message that starts no turn (/clear) doesn't hold the rest for good.
	r.at = r.at.Add(sendQueueStart)
	r.ft.runLive()
	r.want(t, "no turn", []string{"a", "b", "c"}, nil)
}

func TestSendQueueChanges(t *testing.T) {
	r := newSQ("")
	r.busy = true
	for _, s := range []string{"a", "b", "c"} {
		_ = r.Add("p", s)
	}
	_, ids := r.texts()
	_ = r.Up("p", ids[2])
	_ = r.SetText("p", ids[1], "B")
	_ = r.Remove("p", ids[0])
	r.want(t, "changed", nil, []string{"c", "B"})
	if err := r.Remove("p", ids[0]); !errors.Is(err, errQueueGone) {
		t.Fatalf("removed twice: %v", err)
	}
	if r.SetText("p", ids[1], " ") == nil || r.Add("p", "") == nil {
		t.Fatal("a blank message was taken")
	}
	// The one being edited keeps its place and what is behind it.
	_ = r.Edit("p", ids[2], true)
	r.busy = false
	r.Status("p", "idle")
	r.ft.runLive()
	r.want(t, "editing", nil, []string{"c", "B"})
	_ = r.SetText("p", ids[2], "C")
	r.ft.runLive()
	r.want(t, "edited", []string{"C"}, []string{"B"})
	if err := r.SendNow("p", ids[1]); err != nil {
		t.Fatal(err)
	}
	r.want(t, "now", []string{"C", "B"}, nil)
}

func TestSendQueueHoldsAfterAStop(t *testing.T) {
	r := newSQ("")
	r.busy = true
	_ = r.Add("p", "a")
	r.Stopped("p")
	r.busy = false
	r.Status("p", "idle")
	r.ft.runLive()
	r.want(t, "stopped", nil, []string{"a"})
	if r.JSON("p").Val("held") != true {
		t.Fatal("not shown as held")
	}
	r.Status("p", "working")
	r.Status("p", "idle")
	r.ft.runLive()
	r.want(t, "after another turn", []string{"a"}, nil)
}

func TestSendQueueKeepsWhatFails(t *testing.T) {
	r := newSQ("")
	r.fail = true
	_ = r.Add("p", "a")
	for range sendQueueTries + 2 {
		r.ft.runLive()
	}
	r.want(t, "failing", nil, []string{"a"})
	_, ids := r.texts()
	if r.JSON("p").Val("held") != true || r.SendNow("p", ids[0]) == nil {
		t.Fatal("a failing queue should hold, and say why when sent")
	}
	r.want(t, "failed now", nil, []string{"a"})
	r.fail = false
	if err := r.SendNow("p", ids[0]); err != nil {
		t.Fatal(err)
	}
	r.want(t, "sent now", []string{"a"}, nil)
}

func TestSendQueuePersists(t *testing.T) {
	file := filepath.Join(t.TempDir(), "q.json")
	r := newSQ(file)
	r.busy = true
	_ = r.Add("p", "a")
	_ = r.Add("p", "b")
	_, ids := r.texts()
	_ = r.Edit("p", ids[0], true)
	r.StopAll()
	n := newSQ(file)
	n.Load()
	n.want(t, "restored", nil, []string{"a", "b"})
	n.ft.runLive()
	n.want(t, "an edit ends with the app", []string{"a"}, []string{"b"})
}

func TestSendQueueRoutes(t *testing.T) {
	reg, svc := hubReg(newHub())
	q := newSQ("")
	q.busy = true
	svc.Runtime = &Runtime{SendQueue: q.SendQueue}
	post := func(body string, status int) []any {
		o := objOf(routetest.Obj(t, reg, "POST", "/api/herdr/send-queue", body, status).Val("result"))
		if o == nil {
			return nil
		}
		return o.Val("items").([]any)
	}
	if n := len(post(`{"pane_id":"p","op":"add","text":"hi"}`, 200)); n != 1 {
		t.Fatalf("%d waiting", n)
	}
	post(`{"pane_id":"p","op":"dance"}`, 400)
	post(`{"op":"add","text":"hi"}`, 400)
	post(`{"pane_id":"p","op":"remove","id":"x"}`, 409)
	_, ids := q.texts()
	if post(`{"pane_id":"p","op":"remove","id":"`+ids[0]+`"}`, 200) != nil {
		t.Fatal("still waiting")
	}
	if routetest.Obj(t, reg, "GET", "/api/herdr/send-queue?pane_id=p", "", 200).Val("result") != nil {
		t.Fatal("still waiting")
	}
}
