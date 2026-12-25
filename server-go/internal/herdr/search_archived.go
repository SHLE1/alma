package herdr

// Searching what was said in the archived chats, for GET
// /api/herdr/search?archived=1: the list shows them, so its search finds
// them too.

import (
	"context"
	"os"
	"sync"
	"time"

	"github.com/yetone/alma/server-go/internal/herdrtranscript"
	"github.com/yetone/alma/server-go/internal/jsonx"
)

const (
	// maxArchivedSearched is how many archived chats a search reads, the
	// latest of them.
	maxArchivedSearched = 100
	// archivedTextKept is how long their text outlives the last search.
	archivedTextKept = time.Minute
)

// putAwayText is the archived chats' words. There can be many and they are
// seldom searched, so they are held between keystrokes and then let go.
type putAwayText struct {
	ChatTextIndex
	mu   sync.Mutex
	drop *time.Timer
}

func (x *putAwayText) letGoLater() {
	x.mu.Lock()
	defer x.mu.Unlock()
	if x.drop != nil {
		x.drop.Stop()
	}
	x.drop = time.AfterFunc(archivedTextKept, func() { x.Keep(nil) })
}

// searchArchived is SearchChats for the archived chats; a hit's Pane is the
// archived chat's id. One that can't be read is left out.
func (r *Runtime) searchArchived(ctx context.Context, query string, limit int) []ChatHit {
	var hits []ChatHit
	chats := append(append([]*jsonx.Object{}, r.Archive.List()...), r.PastChats()...)
	defer r.putAway.letGoLater()
	for i, c := range chats {
		if i >= maxArchivedSearched || len(hits) >= limit || ctx.Err() != nil {
			break
		}
		id, _ := c.Val("id").(string)
		session, _ := c.Val("session").(string)
		where, _ := firstTruthy(c.Val("cwd"), c.Val("folder"), "").(string)
		found := r.Transcripts.ForSession(jsonx.ToString(c.Val("agent")), session, where)
		if id == "" || found.Code != "" {
			continue
		}
		t := found.Reader(r.Images)
		st, err := os.Stat(found.Path)
		if t == nil || err != nil {
			continue
		}
		snippet, ok, err := r.putAway.Find(found.Path, st.ModTime().UnixNano(), st.Size(), func() ([]*herdrtranscript.Item, error) {
			page, err := t.ReadBefore(-1, 300)
			if err != nil {
				return nil, err
			}
			return page.Items, nil
		}, query, 90)
		if err == nil && ok {
			hits = append(hits, ChatHit{Pane: id, Snippet: snippet})
		}
	}
	return hits
}
