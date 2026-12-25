package herdr

// GET /api/herdr/pending?pane=: what an agent's screen is waiting on, for a
// client that does not parse terminal screens itself (desktop-rune): the
// choice on it, as POST /api/herdr/answer takes it, or the next message
// Claude Code suggests on its empty prompt line.

import (
	"net/http"
	"regexp"
	"strings"
	"unicode/utf8"

	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/jsonx"
)

// suggestionRe is the dim text after Claude Code's prompt mark. Herdr Core
// writes a run of dim cells as "\x1b[0;2m", other terminals "\x1b[2m".
var suggestionRe = regexp.MustCompile("^(?:\x1b\\[0m)?\x1b\\[(?:0;)?2m([^\x1b]+)\x1b\\[0m\\s*$")

// claudeSuggestion is the dim text on an empty prompt line of an ANSI
// screen, "" for none (desktop-native herdr.ClaudeSuggestion).
func claudeSuggestion(ansi string) string {
	lines := strings.Split(strings.ReplaceAll(strings.ReplaceAll(ansi, "\r\n", "\n"), "\r", "\n"), "\n")
	for i := len(lines) - 1; i >= 0; i-- {
		rest, ok := strings.CutPrefix(lines[i], "❯")
		if !ok {
			continue
		}
		gap, n := utf8.DecodeRuneInString(rest)
		if gap != ' ' && gap != '\u00a0' {
			continue
		}
		m := suggestionRe.FindStringSubmatch(rest[n:])
		if m == nil {
			return ""
		}
		return strings.TrimSpace(m[1])
	}
	return ""
}

func (s *Service) pending(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	pane := normalizePaneRef(jsTrim(r.URL.Query().Get("pane")))
	if pane == "" {
		rpcError(w, r, http.StatusBadRequest, "bad_request", "expected ?pane=")
		return nil
	}
	h := s.session(r)
	st, err := h.state(false, false, false)
	if err != nil {
		return hubFailed(w, r, err)
	}
	if !st.online {
		offline(w, r, st)
		return nil
	}
	prompt, _, _, err := h.readPrompt(pane)
	if err != nil {
		return hubFailed(w, r, err)
	}
	o := jsonx.NewObject()
	o.Set("prompt", nil)
	o.Set("suggestion", "")
	if prompt != nil {
		o.Set("prompt", prompt.json())
	} else if v, has, err := h.call("pane.read", obj("pane_id", pane, "source", "visible", "format", "ansi"), 3000); err == nil && has {
		if screen, bad := readText(v); !bad {
			o.Set("suggestion", claudeSuggestion(screen))
		}
	}
	httpx.JSON(w, r, http.StatusOK, o)
	return nil
}
