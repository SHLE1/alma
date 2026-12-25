package core

import (
	"context"
	"sync"
	"time"

	"github.com/coder/websocket"
	"github.com/yetone/alma/server-go/internal/herdr"
)

// wsPing is how often a socket is checked: a client that misses a pong is dropped.
const wsPing = 20 * time.Second

// socket is one herdr socket's sending side: what is sent waits in a
// queue (bufferedAmount) that one writer empties, in turn.
type socket struct {
	conn   *websocket.Conn
	q      *herdr.EventQueue
	ctx    context.Context
	cancel context.CancelFunc
	wg     sync.WaitGroup

	mu     sync.Mutex
	code   websocket.StatusCode
	reason string
	closed bool
}

// newSocket starts the writer; limit is the bytes waiting past which a
// message is skipped (0: never; -1: the events socket's 4 MiB).
func newSocket(conn *websocket.Conn, limit int) *socket {
	q := herdr.NewEventQueue()
	if limit >= 0 {
		q = herdr.NewEventQueueLimit(limit)
	}
	ctx, cancel := context.WithCancel(context.Background())
	k := &socket{conn: conn, q: q, ctx: ctx, cancel: cancel}
	k.wg.Add(1)
	go k.write()
	return k
}

func (k *socket) write() {
	defer k.wg.Done()
	for {
		raw, err := k.q.Next(k.ctx)
		if err != nil {
			break
		}
		if k.conn.Write(k.ctx, websocket.MessageText, raw) != nil {
			k.cancel()
			_ = k.conn.CloseNow()
			return
		}
	}
	k.mu.Lock()
	code, reason, closed := k.code, k.reason, k.closed
	k.mu.Unlock()
	if closed && k.ctx.Err() == nil {
		_ = k.conn.Close(code, reason)
	}
	k.cancel()
}

// Send is ws.send (false: skipped).
func (k *socket) Send(msg []byte) bool { return k.q.Send(msg) }

// Close is ws.close: what was sent before goes out first.
func (k *socket) Close(code int, reason string) {
	k.mu.Lock()
	if !k.closed {
		k.closed, k.code, k.reason = true, websocket.StatusCode(code), reason
	}
	k.mu.Unlock()
	k.q.Drain()
}

// keepAlive is index.ts keepAlive: a client that misses a pong is dropped.
func (k *socket) keepAlive() {
	go func() {
		t := time.NewTicker(wsPing)
		defer t.Stop()
		for {
			select {
			case <-k.ctx.Done():
				return
			case <-t.C:
			}
			pctx, pcancel := context.WithTimeout(k.ctx, wsPing)
			err := k.conn.Ping(pctx)
			pcancel()
			if err != nil && k.ctx.Err() == nil {
				k.cancel()
				_ = k.conn.CloseNow()
				return
			}
		}
	}()
}

// end is the socket gone: the stream stops and the writer with it.
func (k *socket) end() {
	k.mu.Lock()
	closing := k.closed
	k.mu.Unlock()
	if !closing {
		k.cancel()
		_ = k.conn.CloseNow()
	}
	k.wg.Wait()
	k.cancel()
	k.q.Close()
}

// chatSocket is the chat stream's conn: it sends while OPEN, unskipped.
type chatSocket struct{ *socket }

func (c chatSocket) Send(msg []byte) { c.socket.Send(msg) }
