package core

// The person's settings: GET and PUT /api/prefs, kept in prefs.json.

import (
	"bytes"
	"encoding/json"
	"errors"
	"log"
	"maps"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"sync"

	"github.com/yetone/alma/server-go/internal/herdr"
	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/lead"
)

// ModelPick is the model an agent starts on, and how hard it thinks ("": the
// agent's own choice).
type ModelPick struct {
	Model  string `json:"model"`
	Effort string `json:"effort,omitempty"`
}

// Prefs is what new sessions start with, and how the app behaves.
type Prefs struct {
	Agent      string               `json:"agent"` // "": the first one installed
	Permission string               `json:"permission"`
	Models     map[string]ModelPick `json:"models"`
	Notify     string               `json:"notify"` // off, banner or sound
	// Keys are the shortcuts changed from the app's own, by command; "" is none.
	Keys         map[string]string `json:"keys"`
	WorktreesDir string            `json:"worktrees_dir"`
}

func defaultPrefs() Prefs {
	return Prefs{Permission: herdr.PermissionModeAsk, Models: map[string]ModelPick{}, Notify: "banner", Keys: map[string]string{}}
}

type prefs struct {
	file string
	mu   sync.Mutex
	now  Prefs
}

// openPrefs reads file. What it can't use stays the default.
func openPrefs(file string) *prefs {
	p := &prefs{file: file, now: defaultPrefs()}
	raw, err := os.ReadFile(file)
	if err != nil {
		return p
	}
	var fields map[string]json.RawMessage
	if err := json.Unmarshal(raw, &fields); err != nil {
		log.Printf("[core] %s: %v", file, err)
		return p
	}
	for k, v := range fields {
		one, _ := json.Marshal(map[string]json.RawMessage{k: v})
		if next, err := p.now.with(one); err == nil {
			p.now = next
		}
	}
	return p
}

// get is the settings now; its maps are not to be written.
func (p *prefs) get() Prefs {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.now
}

// with is the settings after a change: the fields patch has. In models and
// keys each entry is a change of its own, and null takes one away.
func (p Prefs) with(patch []byte) (Prefs, error) {
	var c struct {
		Agent        *string               `json:"agent"`
		Permission   *string               `json:"permission"`
		Models       map[string]*ModelPick `json:"models"`
		Notify       *string               `json:"notify"`
		Keys         map[string]*string    `json:"keys"`
		WorktreesDir *string               `json:"worktrees_dir"`
	}
	if err := json.Unmarshal(patch, &c); err != nil {
		return p, errors.New("expected an object of settings")
	}
	if c.Agent != nil {
		if *c.Agent != "" && !slices.Contains(lead.CodingAgents, *c.Agent) {
			return p, errors.New("agent is not one that can be started here")
		}
		p.Agent = *c.Agent
	}
	if c.Permission != nil {
		switch *c.Permission {
		case herdr.PermissionModeAsk, herdr.PermissionModeEdits, herdr.PermissionModeAuto, herdr.PermissionModeBypass:
			p.Permission = *c.Permission
		default:
			return p, errors.New("permission is ask, edits, auto or bypass")
		}
	}
	if c.Notify != nil {
		if !slices.Contains([]string{"off", "banner", "sound"}, *c.Notify) {
			return p, errors.New("notify is off, banner or sound")
		}
		p.Notify = *c.Notify
	}
	if c.WorktreesDir != nil {
		if *c.WorktreesDir != "" && !filepath.IsAbs(*c.WorktreesDir) {
			return p, errors.New("worktrees_dir is a full path")
		}
		p.WorktreesDir = *c.WorktreesDir
	}
	p.Models = merged(p.Models, c.Models)
	p.Keys = merged(p.Keys, c.Keys)
	return p, nil
}

func merged[V any](was map[string]V, change map[string]*V) map[string]V {
	if len(change) == 0 {
		return was
	}
	out := maps.Clone(was)
	for k, v := range change {
		if v == nil {
			delete(out, k)
		} else {
			out[k] = *v
		}
	}
	return out
}

// set makes a change and keeps it; what isn't written isn't changed.
func (p *prefs) set(patch []byte) (Prefs, error) {
	p.mu.Lock()
	defer p.mu.Unlock()
	next, err := p.now.with(patch)
	if err != nil {
		return p.now, err
	}
	raw, err := json.MarshalIndent(next, "", "  ")
	if err != nil {
		return p.now, err
	}
	tmp := p.file + ".tmp"
	if err := os.WriteFile(tmp, append(raw, '\n'), 0o600); err != nil {
		return p.now, err
	}
	if err := os.Rename(tmp, p.file); err != nil {
		return p.now, err
	}
	p.now = next
	return next, nil
}

func (c *Core) registerPrefs() {
	c.reg.Handle(http.MethodGet, "/api/prefs", herdr.Group, false, func(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
		httpx.JSON(w, r, http.StatusOK, prefsJS(c.prefs.get()))
		return nil
	})
	c.reg.Handle(http.MethodPut, "/api/prefs", herdr.Group, true, func(w http.ResponseWriter, r *http.Request, body []byte, over bool) error {
		if over || len(bytes.TrimSpace(body)) == 0 {
			httpx.Error(w, r, http.StatusBadRequest, "expected an object of settings")
			return nil
		}
		next, err := c.prefs.set(body)
		if err != nil {
			httpx.Error(w, r, http.StatusBadRequest, err.Error())
			return nil
		}
		js := prefsJS(next)
		c.broadcast("prefs_changed", "prefs", js)
		httpx.JSON(w, r, http.StatusOK, js)
		return nil
	})
}

func prefsJS(p Prefs) any {
	raw, err := json.Marshal(p)
	if err != nil {
		return nil
	}
	v, _ := jsonx.Parse(raw)
	return v
}
