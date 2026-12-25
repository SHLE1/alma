package herdr

// The messages waiting for an agent that is at work: what the person sends
// meanwhile is kept here, where it can still be changed, moved or taken
// back, and goes to the agent one message at a time once it is idle. (An
// agent's own queue can do none of that from outside its terminal.)
//
//   - A message being edited holds the ones after it back.
//   - After a stop the queue holds until the agent has worked again: who
//     stops an agent doesn't want the next message to start it at once.
//   - It is kept on disk, so it survives a restart. Panes carry it as
//     send_queue {items: [{id, text, editing}], held}.

import (
	"encoding/json"
	"errors"
	"log"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/yetone/alma/server-go/internal/jsonx"
)

const (
	sendQueueSettle = 400 * time.Millisecond // an agent just idle may only be between two steps
	sendQueueLook   = 3 * time.Second        // a busy agent is looked at again
	sendQueueRetry  = 30 * time.Second       // after a failed send
	sendQueueStart  = 10 * time.Second       // how long a sent message has to set the agent to work
	sendQueueTries  = 5                      // failed sends before the queue holds
	sendQueueMax    = 100                    // messages in one chat's queue
)

var (
	errQueueText = errors.New("text is required")
	errQueueFull = errors.New("too many messages are waiting")
	errQueueGone = errors.New("the message is no longer waiting")
)

// QueuedSend is one waiting message.
type QueuedSend struct {
	ID   string `json:"id"`
	Text string `json:"text"`
	// editing: it is open in a composer. Not kept: a restart ends the edit.
	editing bool
}

type paneQueue struct {
	items []QueuedSend
	held  bool
	stop  func() // the armed look
	// until is when the message sent last has had its time to set the agent
	// to work; zero once it has.
	until time.Time
	tries int
	// sending: the first item is on its way to the agent.
	sending bool
}

// SendQueue holds the chats' waiting messages and sends them.
type SendQueue struct {
	// Send types text into the chat and submits it.
	Send func(paneID, text string) error
	// Hold: the chat cannot take a message now (its agent works or waits on
	// the user, or herdr is offline). Called without the lock held.
	Hold       func(paneID string) bool
	Redecorate func()
	Now        func() time.Time
	// After is time.AfterFunc (tests replace it).
	After func(d time.Duration, f func()) (stop func())
	File  string // persistence; "" keeps them in memory

	mu     sync.Mutex
	saveMu sync.Mutex
	panes  map[string]*paneQueue
	seq    int64
}

func (q *SendQueue) now() time.Time {
	if q.Now != nil {
		return q.Now()
	}
	return time.Now()
}

func (q *SendQueue) after(d time.Duration, f func()) func() {
	if q.After != nil {
		return q.After(d, f)
	}
	t := time.AfterFunc(d, f)
	return func() { t.Stop() }
}

func (q *SendQueue) changed() {
	q.save()
	if q.Redecorate != nil {
		q.Redecorate()
	}
}

// JSON is the pane's queue as panes and the routes carry it, nil for none.
func (q *SendQueue) JSON(paneID string) *jsonx.Object {
	if q == nil || paneID == "" {
		return nil
	}
	q.mu.Lock()
	defer q.mu.Unlock()
	p := q.panes[paneID]
	if p == nil {
		return nil
	}
	items := []any{}
	for i, it := range p.items {
		if i == 0 && p.sending {
			continue // the agent has it already
		}
		items = append(items, obj("id", it.ID, "text", it.Text, "editing", it.editing))
	}
	if len(items) == 0 {
		return nil
	}
	return obj("items", items, "held", p.held)
}

// armLocked looks at the pane's queue after d, instead of when it was to.
func (q *SendQueue) armLocked(paneID string, p *paneQueue, d time.Duration) {
	if p.stop != nil {
		p.stop()
		p.stop = nil
	}
	if len(p.items) == 0 {
		delete(q.panes, paneID)
		return
	}
	if p.held || p.items[0].editing || p.sending {
		return
	}
	p.stop = q.after(d, func() { q.look(paneID, p) })
}

func (q *SendQueue) pane(paneID string) *paneQueue {
	if q.panes == nil {
		q.panes = map[string]*paneQueue{}
	}
	p := q.panes[paneID]
	if p == nil {
		p = &paneQueue{}
		q.panes[paneID] = p
	}
	return p
}

// Add puts text last in the chat's queue.
func (q *SendQueue) Add(paneID, text string) error {
	if text = strings.TrimSpace(text); text == "" {
		return errQueueText
	}
	q.mu.Lock()
	p := q.pane(paneID)
	if len(p.items) >= sendQueueMax {
		q.mu.Unlock()
		return errQueueFull
	}
	q.seq++
	id := strconv.FormatInt(q.now().UnixMilli(), 36) + "-" + strconv.FormatInt(q.seq, 36)
	p.items = append(p.items, QueuedSend{ID: id, Text: text})
	if len(p.items) == 1 {
		q.armLocked(paneID, p, sendQueueSettle)
	}
	q.mu.Unlock()
	q.changed()
	return nil
}

// change does f to the message's queue at its place there.
func (q *SendQueue) change(paneID, id string, f func(p *paneQueue, i int)) error {
	q.mu.Lock()
	p := q.panes[paneID]
	i := -1
	if p != nil {
		i = slices.IndexFunc(p.items, func(it QueuedSend) bool { return it.ID == id })
	}
	if i < 0 || i == 0 && p.sending {
		q.mu.Unlock()
		return errQueueGone
	}
	f(p, i)
	q.armLocked(paneID, p, sendQueueSettle)
	q.mu.Unlock()
	q.changed()
	return nil
}

// Edit takes the message to a composer, or (on false) back unchanged.
func (q *SendQueue) Edit(paneID, id string, on bool) error {
	return q.change(paneID, id, func(p *paneQueue, i int) { p.items[i].editing = on })
}

// SetText is the message's new words, which end its edit.
func (q *SendQueue) SetText(paneID, id, text string) error {
	if text = strings.TrimSpace(text); text == "" {
		return errQueueText
	}
	return q.change(paneID, id, func(p *paneQueue, i int) { p.items[i].Text, p.items[i].editing = text, false })
}

// Up moves the message before the one ahead of it.
func (q *SendQueue) Up(paneID, id string) error {
	return q.change(paneID, id, func(p *paneQueue, i int) {
		if i > 1 || i == 1 && !p.sending {
			p.items[i-1], p.items[i] = p.items[i], p.items[i-1]
		}
	})
}

// Remove takes the message back.
func (q *SendQueue) Remove(paneID, id string) error {
	return q.change(paneID, id, func(p *paneQueue, i int) { p.items = slices.Delete(p.items, i, i+1) })
}

// SendNow gives the message to the agent whatever it is doing. One that
// fails is back where it was.
func (q *SendQueue) SendNow(paneID, id string) error {
	var it QueuedSend
	at := 0
	if err := q.change(paneID, id, func(p *paneQueue, i int) {
		it, at = p.items[i], i
		p.items = slices.Delete(p.items, i, i+1)
		p.held, p.tries = false, 0
		p.until = q.now().Add(sendQueueStart)
	}); err != nil {
		return err
	}
	err := q.Send(paneID, it.Text)
	if err != nil {
		q.mu.Lock()
		p := q.pane(paneID)
		it.editing = false
		p.items = slices.Insert(p.items, min(at, len(p.items)), it)
		p.held = true
		q.armLocked(paneID, p, 0)
		q.mu.Unlock()
		q.changed()
	}
	return err
}

// Stopped: the person stopped the agent.
func (q *SendQueue) Stopped(paneID string) {
	q.mu.Lock()
	p := q.panes[paneID]
	if p == nil || p.held {
		q.mu.Unlock()
		return
	}
	p.held = true
	q.armLocked(paneID, p, 0)
	q.mu.Unlock()
	q.changed()
}

// Status hears that a chat's agent went to status.
func (q *SendQueue) Status(paneID, status string) {
	if q == nil {
		return
	}
	q.mu.Lock()
	p := q.panes[paneID]
	if p == nil {
		q.mu.Unlock()
		return
	}
	freed := false
	if status == "working" {
		p.until = time.Time{}
		freed, p.held = p.held, false
	}
	q.armLocked(paneID, p, sendQueueSettle)
	q.mu.Unlock()
	if freed {
		q.changed()
	}
}

// look sends the chat's first message if its agent can take it.
func (q *SendQueue) look(paneID string, p *paneQueue) {
	hold := q.Hold != nil && q.Hold(paneID)
	q.mu.Lock()
	if q.panes[paneID] != p || len(p.items) == 0 || p.held || p.sending || p.items[0].editing {
		q.mu.Unlock()
		return
	}
	if wait := p.until.Sub(q.now()); hold || wait > 0 {
		q.armLocked(paneID, p, sendQueueLook)
		q.mu.Unlock()
		return
	}
	it := p.items[0]
	p.sending = true
	p.until = q.now().Add(sendQueueStart)
	q.mu.Unlock()
	if q.Redecorate != nil {
		q.Redecorate()
	}

	err := q.Send(paneID, it.Text)

	q.mu.Lock()
	p.sending = false
	next := sendQueueLook
	if err == nil {
		p.items = p.items[1:]
		p.tries = 0
	} else {
		log.Printf("[herdr] queued message for %s: %v", paneID, err)
		p.until = time.Time{}
		next = sendQueueRetry
		if p.tries++; p.tries >= sendQueueTries {
			p.held, p.tries = true, 0 // the person sees it wait, and sends it
		}
	}
	if q.panes[paneID] == p {
		q.armLocked(paneID, p, next)
	}
	q.mu.Unlock()
	q.changed()
}

type persistedQueue struct {
	PaneID string       `json:"pane_id"`
	Items  []QueuedSend `json:"items"`
	Held   bool         `json:"held,omitempty"`
}

func (q *SendQueue) save() {
	if q.File == "" {
		return
	}
	q.saveMu.Lock()
	defer q.saveMu.Unlock()
	q.mu.Lock()
	doc := []persistedQueue{}
	for id, p := range q.panes {
		doc = append(doc, persistedQueue{PaneID: id, Items: p.items, Held: p.held})
	}
	data, err := json.Marshal(doc)
	q.mu.Unlock()
	if err != nil || os.MkdirAll(filepath.Dir(q.File), 0o755) != nil {
		return
	}
	tmp := q.File + ".tmp"
	if err := os.WriteFile(tmp, data, 0o600); err != nil {
		log.Printf("[herdr] message queue not saved: %v", err)
		return
	}
	_ = os.Rename(tmp, q.File)
}

// Load restores the queues kept in File, and looks at them once herdr has
// had a moment to come up.
func (q *SendQueue) Load() {
	if q.File == "" {
		return
	}
	raw, err := os.ReadFile(q.File)
	if err != nil {
		return
	}
	var doc []persistedQueue
	if json.Unmarshal(raw, &doc) != nil {
		return
	}
	q.mu.Lock()
	defer q.mu.Unlock()
	for _, d := range doc {
		if d.PaneID == "" || len(d.Items) == 0 {
			continue
		}
		p := q.pane(d.PaneID)
		p.items, p.held = d.Items, d.Held
		q.armLocked(d.PaneID, p, schedSendBootDelay)
	}
}

// StopAll stops every timer; the messages stay on disk for the next start.
func (q *SendQueue) StopAll() {
	if q == nil {
		return
	}
	q.mu.Lock()
	defer q.mu.Unlock()
	for _, p := range q.panes {
		if p.stop != nil {
			p.stop()
			p.stop = nil
		}
	}
}
