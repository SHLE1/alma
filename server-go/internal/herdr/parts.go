package herdr

import (
	"context"
	"database/sql"
	"errors"
	"io"
	"io/fs"
	"net/url"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"

	"github.com/yetone/alma/server-go/internal/fsbrowse"
	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/jsonx"
)

// What this package borrows from the rest of the full app, which sets these
// before serving (server/herdrparts.go). Left alone they are what alma-core
// needs, so that it links neither the providers nor their models.
var (
	// ProviderRow is a provider by its id; without providers there is none.
	ProviderRow = func(context.Context, *sql.DB, string) (*jsonx.Object, error) { return nil, nil }
	// RemoteHostOf is the remote host a folder's workspace is on, "" here.
	RemoteHostOf = func(context.Context, *sql.DB, string) (string, error) { return "", nil }
	// WslFolderHere is a WSL folder as Windows names it, "" elsewhere.
	WslFolderHere = func(string) string { return "" }
	// ParseFetchURL is a plain http(s) address; ok=false for any other.
	ParseFetchURL = parseWebURL
	// AgentPath is PATH with the folders agents are installed in (its name,
	// its value) and where agy's installer puts it.
	AgentPath = agentPath
	// AgyCli is agy's command, "" when it is not in path.
	AgyCli = func(home, path string) string { return "" }
	// FolderTree is the tree under root/start, depth levels of it (-1: all).
	FolderTree = folderTree
	// FilePreview is a text file's content, at most maxBytes of it (-1: a
	// file over 2 MB is only said to be too large).
	FilePreview = filePreview
	// ErrIsDir is FilePreview's answer for a folder.
	ErrIsDir = errors.New("path is a directory")
	// MaxBytesParam reads a preview's maxBytes, -1 when it is unset;
	// ok=false for a value that is none.
	MaxBytesParam = maxBytesParam
)

func parseWebURL(raw string) (*url.URL, bool) {
	u, err := url.Parse(raw)
	if err != nil || u.Scheme != "http" && u.Scheme != "https" || u.Host == "" || u.User != nil || u.Opaque != "" {
		return nil, false
	}
	return u, true
}

func agentPath(goos, home string, getenv func(string) string, _ func() []string) (key, value, agy string) {
	sep := ":"
	if goos == "windows" {
		sep = ";"
	}
	dirs := strings.Split(getenv("PATH"), sep)
	for _, d := range []string{
		filepath.Join(home, ".local", "bin"), filepath.Join(home, ".claude", "local"), "/opt/homebrew/bin", "/usr/local/bin",
		filepath.Join(home, ".bun", "bin"), filepath.Join(home, ".cargo", "bin"), filepath.Join(home, ".npm-global", "bin"),
	} {
		if !slices.Contains(dirs, d) {
			dirs = append(dirs, d)
		}
	}
	return "PATH", strings.Join(dirs, sep), filepath.Join(home, ".local", "bin", "agy")
}

// treeEntries bounds a tree: past it, folders deeper down are left out.
const treeEntries = 20_000

var treeSkips = map[string]bool{"node_modules": true, "dist": true, "build": true, ".next": true, ".cache": true, ".git": true}

func folderTree(root, start string, hidden bool, depth int) ([]any, error) {
	left := treeEntries
	var walk func(rel string, depth int) ([]any, error)
	walk = func(rel string, depth int) ([]any, error) {
		ents, err := os.ReadDir(filepath.Join(root, filepath.FromSlash(rel)))
		if err != nil {
			return nil, err
		}
		var dirs, files []string
		infos := map[string]fs.DirEntry{}
		for _, e := range ents {
			name := e.Name()
			if treeSkips[name] || !hidden && strings.HasPrefix(name, ".") {
				continue
			}
			switch {
			case e.IsDir():
				dirs = append(dirs, name)
			case e.Type().IsRegular():
				files = append(files, name)
				infos[name] = e
			}
		}
		fsbrowse.SortNamesLoose(dirs)
		fsbrowse.SortNamesLoose(files)
		out := []any{}
		in := func(name string) string {
			if rel == "" {
				return name
			}
			return rel + "/" + name
		}
		for _, name := range dirs {
			if left--; left < 0 {
				return out, nil
			}
			children := []any{}
			if depth != 1 {
				if c, err := walk(in(name), depth-1); err == nil {
					children = c
				}
			}
			out = append(out, obj("name", name, "path", in(name), "type", "directory", "children", children))
		}
		for _, name := range files {
			if left--; left < 0 {
				return out, nil
			}
			o := obj("name", name, "path", in(name), "type", "file")
			if st, err := infos[name].Info(); err == nil {
				o.Set("size", st.Size())
				o.Set("modifiedAt", st.ModTime().UTC().Format("2006-01-02T15:04:05.000Z"))
			}
			out = append(out, o)
		}
		return out, nil
	}
	return walk(start, depth)
}

func maxBytesParam(q url.Values) (int, bool) {
	v := q.Get("maxBytes")
	if v == "" {
		return -1, true
	}
	n, err := strconv.Atoi(v)
	return n, err == nil && n >= 0
}

const (
	previewLimit = 2 << 20
	previewCap   = 5 << 20
)

func filePreview(file string, maxBytes int) (*jsonx.Object, error) {
	st, err := os.Stat(file)
	switch {
	case err != nil:
		return nil, err
	case st.IsDir():
		return nil, ErrIsDir
	case !st.Mode().IsRegular():
		return nil, httpx.ErrDefer
	}
	f, err := os.Open(file) // only now: opening a pipe would wait for its writer
	if err != nil {
		return nil, err
	}
	defer f.Close()
	size, n := st.Size(), int64(previewLimit)
	if maxBytes >= 0 {
		n = int64(min(maxBytes, previewCap))
	}
	res := obj("content", "", "size", size, "tooLarge", maxBytes < 0 && size > n, "truncated", maxBytes >= 0 && size > n)
	if maxBytes < 0 && size > n {
		return res, nil
	}
	b, err := io.ReadAll(io.LimitReader(f, n))
	if err != nil {
		return nil, err
	}
	res.Set("content", jsonx.DecodeUTF8(b))
	return res, nil
}
