package core

import (
	"context"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"testing"

	"github.com/yetone/alma/server-go/internal/herdr"
)

func repo(t *testing.T) string {
	t.Helper()
	dir := t.TempDir()
	run := func(args ...string) {
		cmd := exec.Command("git", append([]string{"-c", "user.name=t", "-c", "user.email=t@example.com"}, args...)...)
		cmd.Dir = dir
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, out)
		}
	}
	write := func(name, text string) {
		if err := os.WriteFile(filepath.Join(dir, name), []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	run("init", "-q", "-b", "main")
	write("a.txt", "one\ntwo\n")
	write("gone.txt", "x\n")
	run("add", ".")
	run("commit", "-qm", "first")
	write("a.txt", "one\nTWO\nthree\n")
	write("新 文件.txt", "p\nq")
	write("bin", "a\x00b")
	if err := os.Remove(filepath.Join(dir, "gone.txt")); err != nil {
		t.Fatal(err)
	}
	return dir
}

func TestChanges(t *testing.T) {
	dir := repo(t)
	list, err := changes(context.Background(), &span{root: dir, from: base(context.Background(), dir)})
	if err != nil {
		t.Fatal(err)
	}
	got := map[string][2]int{}
	for _, c := range list {
		got[c.path] = [2]int{c.add, c.del}
	}
	want := map[string][2]int{"a.txt": {2, 1}, "gone.txt": {0, 1}, "新 文件.txt": {2, 0}, "bin": {-1, -1}}
	if len(got) != len(want) {
		t.Fatalf("got %v", got)
	}
	for k, v := range want {
		if got[k] != v {
			t.Errorf("%s: got %v, want %v", k, got[k], v)
		}
	}
}

func TestReadNewSkipsLinks(t *testing.T) {
	dir := t.TempDir()
	if err := os.Symlink("/etc/passwd", filepath.Join(dir, "l")); err != nil {
		t.Skip(err)
	}
	if _, ok := readNew(dir, "l"); ok {
		t.Fatal("a link was read")
	}
}

func TestServeRefusesPagesAndUnknownPanes(t *testing.T) {
	c := New(Options{DataDir: t.TempDir(), Runtime: herdr.RuntimeOptions{Home: t.TempDir(), Session: "test-none"}})
	do := func(path, origin string) int {
		r := httptest.NewRequest(http.MethodGet, "http://127.0.0.1:23011"+path, nil)
		if origin != "" {
			r.Header.Set("Origin", origin)
		}
		w := httptest.NewRecorder()
		c.ServeHTTP(w, r)
		return w.Code
	}
	for _, x := range []struct {
		path, origin string
		want         int
	}{
		{"/api/health", "", 200},
		{"/api/health", "https://evil.example", 403},
		{"/ws/herdr", "https://evil.example", 403},
		{"/api/git/changes?pane=nope", "", 404},
		{"/api/providers", "", 404},
	} {
		if got := do(x.path, x.origin); got != x.want {
			t.Errorf("%s from %q: %d, want %d", x.path, x.origin, got, x.want)
		}
	}
}
