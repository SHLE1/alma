package herdr

// The message queue's routes (send_queue.go). Each answers {result: queue}
// as panes carry it, null when nothing waits:
//
//	GET  /api/herdr/send-queue?pane_id=
//	POST /api/herdr/send-queue {pane_id, op, id, text}
//
// op: add {text}, set {id, text}, edit, unedit, up, remove, send {id}, stopped.

import (
	"errors"
	"net/http"

	"github.com/yetone/alma/server-go/internal/httpx"
)

func (s *Service) sendQueue() *SendQueue {
	if s.Runtime == nil {
		return nil
	}
	return s.Runtime.SendQueue
}

func (s *Service) getSendQueueRoute(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	q := s.sendQueue()
	if q == nil {
		return httpx.ErrDefer
	}
	return queueAnswer(w, r, q, schedSendPane(r, nil))
}

func queueAnswer(w http.ResponseWriter, r *http.Request, q *SendQueue, pane string) error {
	var result any
	if o := q.JSON(pane); o != nil {
		result = o
	}
	httpx.JSON(w, r, http.StatusOK, obj("result", result))
	return nil
}

func (s *Service) postSendQueueRoute(w http.ResponseWriter, r *http.Request, body []byte, over bool) error {
	b, ok := b88Body(r, body, over)
	q := s.sendQueue()
	if !ok || q == nil {
		return httpx.ErrDefer
	}
	pane := schedSendPane(r, b)
	if pane == "" {
		rpcError(w, r, http.StatusBadRequest, "bad_request", "expected {pane_id, op}")
		return nil
	}
	id, _ := b.Val("id").(string)
	text, _ := b.Val("text").(string)
	var err error
	switch b.Val("op") {
	case "add":
		err = q.Add(pane, text)
	case "set":
		err = q.SetText(pane, id, text)
	case "edit":
		err = q.Edit(pane, id, true)
	case "unedit":
		err = q.Edit(pane, id, false)
	case "up":
		err = q.Up(pane, id)
	case "remove":
		err = q.Remove(pane, id)
	case "send":
		err = q.SendNow(pane, id)
	case "stopped":
		q.Stopped(pane)
	default:
		err = errors.New("unknown op")
	}
	switch {
	case errors.Is(err, errQueueGone):
		rpcError(w, r, http.StatusConflict, "not_waiting", err.Error())
	case err != nil:
		rpcError(w, r, http.StatusBadRequest, "bad_request", err.Error())
	default:
		return queueAnswer(w, r, q, pane)
	}
	return nil
}
