package core

import (
	"context"
	"io/fs"
	"net/http"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"sync"
	"time"

	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/jsonx"
)

const (
	fileNamesMax  = 50_000           // names kept of one folder
	fileNamesKeep = 10 * time.Second // a word is typed on one reading of the folder
	fileHitsMax   = 50
)

// fileNames is the last folder searched. One is enough: one person types.
type fileNames struct {
	mu    sync.Mutex
	dir   string
	at    time.Time
	names []string // slash paths from dir; a folder's ends in "/"
}

func (f *fileNames) of(ctx context.Context, dir string) []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.dir != dir || time.Since(f.at) > fileNamesKeep {
		f.dir, f.names, f.at = dir, listNames(ctx, dir), time.Now()
	}
	return f.names
}

// listNames is what dir holds, its folders too: what git doesn't ignore, or
// outside a repository all but hidden and dependency folders.
func listNames(ctx context.Context, dir string) []string {
	var files []string
	if raw, err := git(ctx, dir, "ls-files", "--cached", "--others", "--exclude-standard", "--deduplicate", "-z"); err == nil {
		files = strings.Split(strings.TrimSuffix(string(raw), "\x00"), "\x00")
	} else {
		_ = filepath.WalkDir(dir, func(p string, e fs.DirEntry, err error) error {
			switch {
			case ctx.Err() != nil || len(files) >= fileNamesMax:
				return filepath.SkipAll
			case p == dir:
				return nil
			case err != nil:
				return fs.SkipDir
			case e.IsDir() && (strings.HasPrefix(e.Name(), ".") || e.Name() == "node_modules" || e.Name() == "target"):
				return fs.SkipDir
			case !e.IsDir():
				if rel, err := filepath.Rel(dir, p); err == nil {
					files = append(files, filepath.ToSlash(rel))
				}
			}
			return nil
		})
	}
	files = files[:min(len(files), fileNamesMax)]
	var out []string
	seen := map[string]bool{}
	for _, f := range files {
		if f == "" {
			continue
		}
		for i, r := range f {
			if d := f[:i+1]; r == '/' && !seen[d] {
				seen[d] = true
				out = append(out, d)
			}
		}
		out = append(out, f)
	}
	return out
}

// nameRank is how well a path answers a lower-case query, 0 best; -1 not at all.
func nameRank(path, q string) int {
	p := strings.ToLower(strings.TrimSuffix(path, "/"))
	name := p[strings.LastIndexByte(p, '/')+1:]
	switch {
	case q == "":
		return strings.Count(p, "/")
	case name == q || p == q:
		return 0
	case strings.HasPrefix(name, q):
		return 1
	case strings.HasPrefix(p, q):
		return 2
	case strings.Contains(name, q):
		return 3
	case strings.Contains(p, q):
		return 4
	}
	// Its letters in order: "cmpgo" finds "composer.go".
	in := func(s string) bool {
		rest := []rune(q)
		for _, r := range s {
			if len(rest) > 0 && r == rest[0] {
				rest = rest[1:]
			}
		}
		return len(rest) == 0
	}
	if in(name) {
		return 5
	}
	if in(p) {
		return 6
	}
	return -1
}

func searchNames(names []string, q string) []string {
	q = strings.ToLower(strings.TrimPrefix(q, "./"))
	type hit struct {
		path string
		rank int
	}
	var hits []hit
	for _, n := range names {
		if r := nameRank(n, q); r >= 0 {
			hits = append(hits, hit{n, r})
		}
	}
	sort.SliceStable(hits, func(i, j int) bool {
		a, b := hits[i], hits[j]
		if a.rank != b.rank {
			return a.rank < b.rank
		}
		if q != "" && len(a.path) != len(b.path) {
			return len(a.path) < len(b.path)
		}
		return a.path < b.path
	})
	out := make([]string, 0, min(len(hits), fileHitsMax))
	for _, h := range hits[:min(len(hits), fileHitsMax)] {
		out = append(out, h.path)
	}
	return out
}

// fileSearch is GET /api/files/search?q=&pane= (or &cwd=, for a chat not
// started yet): {files: [path]}, best first; a folder's path ends in "/".
func (c *Core) fileSearch(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	q := r.URL.Query()
	dir := q.Get("cwd")
	if q.Get("pane") != "" {
		if dir = c.paneFolder(w, r); dir == "" {
			return nil
		}
	}
	if fi, err := os.Stat(dir); !filepath.IsAbs(dir) || err != nil || !fi.IsDir() {
		httpx.Error(w, r, http.StatusNotFound, "no such folder")
		return nil
	}
	files := []any{}
	// Reading the folder outlives this request: the next letter wants it too.
	for _, f := range searchNames(c.names.of(context.WithoutCancel(r.Context()), dir), q.Get("q")) {
		files = append(files, f)
	}
	out := jsonx.NewObject()
	out.Set("files", files)
	httpx.JSON(w, r, http.StatusOK, out)
	return nil
}
