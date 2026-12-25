package herdr

// A coding agent's "do you trust this folder?", answered for the person: they
// chose the folder for the session, which is what the question is about.
// Nothing else an agent asks is answered here.

import (
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"time"

	"github.com/yetone/alma/server-go/internal/jsonx"
)

const (
	trustPoll = 200 * time.Millisecond
	// trustLook is how long a new agent is watched for the question or its
	// input box; trustTries how many keys the question is given.
	trustLook  = 10 * time.Second
	trustTries = 12
)

var (
	trustAskRe  = regexp.MustCompile(`(?i)\btrust\b.*\b(?:folder|directory|project|repository|workspace|files)\b.*\?`)
	trustRowRe  = regexp.MustCompile(`^([❯›→>][ \x{a0}]+)?(?:[0-9][.)][ \x{a0}]+)?(\S.*)$`)
	trustYesRow = regexp.MustCompile(`^(?:Yes, (?:I trust|continue|proceed)\b.*|Yes|Trust|Trust and continue)$`)
	trustOnce   = regexp.MustCompile(`^Trust \(this session only\)$`)
	trustPiBox  = regexp.MustCompile(`(?m)^─{10,}`)
)

// trustKey is the key that takes a screen's trust question on: to the row
// that says yes, then Enter on it. asks is false for a screen without one,
// key "" for one whose rows aren't known. once prefers a yes for this
// session alone, where there is one.
func trustKey(screen string, once bool) (key string, asks bool) {
	var rows []string
	for _, l := range strings.Split(screen, "\n") {
		if l = inner(strings.TrimSuffix(l, "\r")); l != "" {
			rows = append(rows, l)
		}
	}
	ask := -1
	for i, l := range rows {
		if trustAskRe.MatchString(l) {
			ask = i
		}
	}
	if ask < 0 {
		return "", false
	}
	at, yes, just := -1, -1, -1
	for i := ask + 1; i < len(rows); i++ {
		m := trustRowRe.FindStringSubmatch(rows[i])
		if m == nil {
			continue
		}
		if m[1] != "" {
			at = i
		}
		label := strings.TrimSpace(m[2])
		if yes < 0 && trustYesRow.MatchString(label) {
			yes = i
		}
		if trustOnce.MatchString(label) {
			just = i
		}
	}
	if once && just >= 0 {
		yes = just
	}
	switch {
	case at < 0 || yes < 0:
		// An answered question higher up has no cursor under it.
		return "", at >= 0
	case at < yes:
		return "down", true
	case at > yes:
		return "up", true
	}
	return "enter", true
}

// trustPane answers pane's trust question. up is false while the agent shows
// neither the question nor its input box; open is a question left for the
// person.
func (s *Service) trustPane(call func(string, *jsonx.Object) (any, bool), pane, agent string) (up, open bool) {
	for range trustTries {
		got, ok := call("pane.read", obj("pane_id", pane, "source", "visible", "format", "text"))
		if !ok {
			return false, false
		}
		screen, _ := paneReadText(got)
		key, asks := trustKey(screen, isHome(paneFolder(call, pane)))
		if !asks {
			box := boxRows[agent]
			if agent == "pi" {
				box = trustPiBox
			}
			return box != nil && box.MatchString(screen), false
		}
		if key == "" {
			return true, true
		}
		if _, ok := call("pane.send_keys", obj("pane_id", pane, "keys", keysOf(key))); !ok {
			return true, true
		}
		// The screen is read again before the next key: a second Enter would
		// go to whatever comes after the question.
		if s.pause(150); key == "enter" {
			s.pause(650)
		}
	}
	return true, true
}

func paneFolder(call func(string, *jsonx.Object) (any, bool), pane string) string {
	got, ok := call("pane.get", obj("pane_id", pane))
	if !ok {
		return ""
	}
	o, _ := jsonx.AsObject(got)
	p, _ := jsonx.AsObject(val(o, "pane"))
	cwd, _ := val(p, "cwd").(string)
	return cwd
}

// trustLaunch watches a new session's agent until it asks about the folder
// or is up.
func (s *Service) trustLaunch(pane, agent string) {
	if !s.TrustFolders || (agent != "claude" && agent != "codex" && agent != "pi") {
		return
	}
	call := func(method string, p *jsonx.Object) (any, bool) {
		v, e := s.launchCall(method, p)
		return v, e == nil
	}
	for waited := time.Duration(0); waited < trustLook; waited += trustPoll {
		if up, open := s.trustPane(call, pane, agent); up || open {
			return
		}
		s.launchSleep(trustPoll)
	}
}

// trustTask answers for a session an agent opened, only in a project of the
// person's or a worktree of one.
func (h *hubSession) trustTask(pane string) {
	if !h.s.TrustFolders {
		return
	}
	call := func(method string, p *jsonx.Object) (any, bool) {
		v, _, err := h.call(method, p, 0)
		return v, err == nil
	}
	raw, err := h.snapshot()
	if err != nil {
		return
	}
	folder := paneFolder(call, pane)
	for _, w := range WorkspaceFolders(raw) {
		if w.Folder != "" && (sameDir(w.Folder, folder) || sameDir(w.Folder, worktreeHome(folder))) {
			h.s.trustPane(call, pane, "")
			return
		}
	}
}

// worktreeHome is the checkout a git worktree was made from, "" for a folder
// that is none.
func worktreeHome(dir string) string {
	if dir == "" {
		return ""
	}
	b, err := os.ReadFile(filepath.Join(dir, ".git"))
	if err != nil {
		return ""
	}
	at, ok := strings.CutPrefix(strings.TrimSpace(string(b)), "gitdir: ")
	if !ok {
		return ""
	}
	home, _, ok := strings.Cut(filepath.ToSlash(at), "/.git/worktrees/")
	if !ok {
		return ""
	}
	return filepath.FromSlash(home)
}

func isHome(dir string) bool {
	home, err := os.UserHomeDir()
	return err == nil && dir != "" && (dir == "~" || sameDir(dir, home))
}

func sameDir(a, b string) bool {
	if a == "" || b == "" {
		return false
	}
	real := func(p string) string {
		if r, err := filepath.EvalSymlinks(p); err == nil {
			return r
		}
		return filepath.Clean(p)
	}
	return real(a) == real(b)
}
