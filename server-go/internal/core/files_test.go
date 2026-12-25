package core

import (
	"context"
	"os"
	"path/filepath"
	"slices"
	"testing"
)

func TestListNames(t *testing.T) {
	put := func(dir string, names ...string) {
		for _, n := range names {
			p := filepath.Join(dir, n)
			if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
				t.Fatal(err)
			}
			if err := os.WriteFile(p, []byte("*.log\n"), 0o600); err != nil {
				t.Fatal(err)
			}
		}
	}
	plain := t.TempDir()
	put(plain, "a/b/c.go", ".hidden/x", "node_modules/y.js", "d.txt")
	if got := listNames(context.Background(), plain); !slices.Equal(got, []string{"a/", "a/b/", "a/b/c.go", "d.txt"}) {
		t.Errorf("a plain folder: %q", got)
	}
	r := repo(t)
	put(r, ".gitignore", "src/新.go", "out.log")
	got := listNames(context.Background(), r)
	for _, n := range []string{"src/", "src/新.go", "a.txt"} {
		if !slices.Contains(got, n) {
			t.Errorf("a repository lacks %q: %q", n, got)
		}
	}
	if slices.Contains(got, "out.log") {
		t.Error("an ignored file is listed")
	}
	// From a folder inside it, paths start there.
	if got := listNames(context.Background(), filepath.Join(r, "src")); !slices.Equal(got, []string{"新.go"}) {
		t.Errorf("a folder of a repository: %q", got)
	}
}

func TestSearchNames(t *testing.T) {
	names := []string{"docs/", "docs/composer/", "docs/composer/notes.md", "src/", "src/view/", "src/view/composer.rs", "src/ui/compose.rs", "README.md"}
	for q, want := range map[string][]string{
		"":         {"README.md", "docs/", "src/"},
		"compos":   {"docs/composer/", "src/ui/compose.rs", "src/view/composer.rs"},
		"src/view": {"src/view/", "src/view/composer.rs"},
		"cmprs":    {"src/ui/compose.rs", "src/view/composer.rs"},
		"READ":     {"README.md"},
		"zzz":      {},
	} {
		if got := searchNames(names, q); !slices.Equal(got[:min(len(got), len(want))], want) || len(want) == 0 && len(got) > 0 {
			t.Errorf("%q: got %q, want %q first", q, got, want)
		}
	}
}
