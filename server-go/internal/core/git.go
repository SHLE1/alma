package core

import (
	"bytes"
	"context"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"time"

	"github.com/yetone/alma/server-go/internal/herdr"
	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/lead"
)

// diffLimit is the longest diff sent: more than anybody reads in a panel.
const diffLimit = 512 << 10

// untrackedLimit is the largest new file whose lines are counted and shown.
const untrackedLimit = 256 << 10

func (c *Core) registerGit() {
	c.reg.Handle(http.MethodGet, "/api/git/changes", herdr.Group, false, c.gitChanges)
	c.reg.Handle(http.MethodGet, "/api/git/diff", herdr.Group, false, c.gitDiff)
	c.reg.Handle(http.MethodGet, "/api/git/spans", herdr.Group, false, c.gitSpans)
}

// git runs a read of dir's repository: no locks taken from an agent's own
// git, no external diff or text conversion, no prompt.
func git(ctx context.Context, dir string, args ...string) ([]byte, error) {
	return gitIn(ctx, nil, dir, args...)
}

// gitIn is git with env added to the environment.
func gitIn(ctx context.Context, env []string, dir string, args ...string) ([]byte, error) {
	ctx, cancel := context.WithTimeout(ctx, 10*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "git", append([]string{"-c", "core.quotepath=off", "-c", "core.fsmonitor=false"}, args...)...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "GIT_OPTIONAL_LOCKS=0", "GIT_TERMINAL_PROMPT=0", "LC_ALL=C")
	cmd.Env = append(cmd.Env, env...)
	return cmd.Output()
}

// paneFolder is the folder of the request's pane, "" once answered.
func (c *Core) paneFolder(w http.ResponseWriter, r *http.Request) string {
	_, dir := c.pane(r.URL.Query().Get("pane"))
	if dir == "" {
		httpx.Error(w, r, http.StatusNotFound, "no such pane")
	}
	return dir
}

// pane is the pane with this id and its folder, "" for none.
func (c *Core) pane(id string) (lead.Pane, string) {
	for _, p := range (leadHerdr{c.rt, c.svc}).Panes() {
		if p.ID == id && p.Cwd != "" {
			return p, p.Cwd
		}
	}
	return lead.Pane{}, ""
}

// base is what the changes are counted from: HEAD, or the empty tree in a
// repository without a commit.
func base(ctx context.Context, dir string) string {
	if _, err := git(ctx, dir, "rev-parse", "--verify", "-q", "HEAD"); err == nil {
		return "HEAD"
	}
	return emptyTree
}

// change is one changed file; add and del are -1 for a binary one.
type change struct {
	path     string
	add, del int
	fresh    bool // not tracked yet
}

// changes are the files that differ over a span.
func changes(ctx context.Context, sp *span) (list []change, err error) {
	raw, err := sp.diff(ctx, "--numstat", "-z")
	if err != nil {
		return nil, err
	}
	for _, rec := range strings.Split(string(raw), "\x00") {
		f := strings.SplitN(rec, "\t", 3)
		if len(f) != 3 {
			continue
		}
		ch := change{path: f[2], add: -1, del: -1}
		if n, err := strconv.Atoi(f[0]); err == nil {
			ch.add = n
			ch.del, _ = strconv.Atoi(f[1])
		}
		list = append(list, ch)
	}
	if sp.to != "" {
		return list, nil
	}
	raw, err = git(ctx, sp.root, "ls-files", "--others", "--exclude-standard", "-z")
	if err != nil {
		return nil, err
	}
	for _, p := range strings.Split(string(raw), "\x00") {
		if p == "" {
			continue
		}
		ch := change{path: p, add: -1, del: -1, fresh: true}
		if b, ok := readNew(sp.root, p); ok {
			ch.add, ch.del = lines(b), 0
		}
		list = append(list, ch)
	}
	return list, nil
}

// readNew is an untracked file's text; ok false for a link, a large or a binary one.
func readNew(root, p string) ([]byte, bool) {
	file := filepath.Join(root, filepath.FromSlash(p))
	fi, err := os.Lstat(file)
	if err != nil || !fi.Mode().IsRegular() || fi.Size() > untrackedLimit {
		return nil, false
	}
	b, err := os.ReadFile(file)
	if err != nil || bytes.IndexByte(b, 0) >= 0 {
		return nil, false
	}
	return b, true
}

func lines(b []byte) int {
	n := bytes.Count(b, []byte("\n"))
	if len(b) > 0 && b[len(b)-1] != '\n' {
		n++
	}
	return n
}

// gitChanges is GET /api/git/changes?pane=[&of=]: the branch and the changed
// files of the pane's repository over a span (see span); {files: null}
// outside one.
func (c *Core) gitChanges(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	dir := c.paneFolder(w, r)
	if dir == "" {
		return nil
	}
	out := jsonx.NewObject()
	sp, err := c.span(r.Context(), dir, r.URL.Query())
	if isProblem(err, "not_git") {
		out.Set("files", nil)
		httpx.JSON(w, r, http.StatusOK, out)
		return nil
	}
	var list []change
	if err == nil {
		list, err = changes(r.Context(), sp)
	}
	if err != nil {
		sayProblem(w, r, err)
		return nil
	}
	branch, _ := git(r.Context(), sp.root, "branch", "--show-current")
	files, add, del := []any{}, 0, 0
	for _, ch := range list {
		o := jsonx.NewObject()
		o.Set("path", ch.path)
		o.Set("add", float64(ch.add))
		o.Set("del", float64(ch.del))
		o.Set("new", ch.fresh)
		files = append(files, o)
		add, del = add+max(ch.add, 0), del+max(ch.del, 0)
	}
	out.Set("root", sp.root)
	out.Set("branch", strings.TrimSpace(string(branch)))
	out.Set("add", float64(add))
	out.Set("del", float64(del))
	out.Set("files", files)
	httpx.JSON(w, r, http.StatusOK, out)
	return nil
}

// gitDiff is GET /api/git/diff?pane=&path=[&of=]: one changed file's diff. Only a
// file gitChanges lists is read.
func (c *Core) gitDiff(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	dir := c.paneFolder(w, r)
	if dir == "" {
		return nil
	}
	path := r.URL.Query().Get("path")
	sp, err := c.span(r.Context(), dir, r.URL.Query())
	var list []change
	if err == nil {
		list, err = changes(r.Context(), sp)
	}
	if err != nil {
		sayProblem(w, r, err)
		return nil
	}
	for _, ch := range list {
		if ch.path != path {
			continue
		}
		var text []byte
		if ch.fresh {
			if b, ok := readNew(sp.root, path); ok {
				text = newFileDiff(b)
			}
		} else if text, err = sp.diff(r.Context(), "--no-color", "--", ":(literal)"+path); err != nil {
			httpx.Error(w, r, http.StatusInternalServerError, "git could not read the change")
			return nil
		}
		cut := len(text) > diffLimit
		if cut {
			text = text[:bytes.LastIndexByte(text[:diffLimit], '\n')+1]
		}
		out := jsonx.NewObject()
		out.Set("path", path)
		out.Set("diff", strings.ToValidUTF8(string(text), "\uFFFD"))
		out.Set("truncated", cut)
		httpx.JSON(w, r, http.StatusOK, out)
		return nil
	}
	httpx.Error(w, r, http.StatusNotFound, "the file has no changes")
	return nil
}

func newFileDiff(b []byte) []byte {
	var out bytes.Buffer
	out.WriteString("@@ -0,0 +1," + strconv.Itoa(lines(b)) + " @@\n")
	for _, l := range strings.SplitAfter(string(b), "\n") {
		if l != "" {
			out.WriteString("+" + l)
		}
	}
	return out.Bytes()
}
