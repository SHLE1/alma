package herdr

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/router"
	"github.com/yetone/alma/server-go/internal/routetest"
)

func TestParseWorktreeList(t *testing.T) {
	got := parseWorktreeList("worktree /r/app\nHEAD aa\nbranch refs/heads/main\n\n" +
		"worktree /r/my wt\nHEAD bb\nbranch refs/heads/feat/x\nlocked by me\n\n" +
		"worktree /r/gone\nHEAD cc\ndetached\nprunable gitdir file points to non-existent location\n\n")
	want := []Worktree{
		{Path: "/r/app", Head: "aa", Branch: "main", Main: true},
		{Path: "/r/my wt", Head: "bb", Branch: "feat/x", Locked: true},
		{Path: "/r/gone", Head: "cc", Gone: true},
	}
	if len(got) != len(want) {
		t.Fatal(got)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Errorf("%d: %+v, want %+v", i, got[i], want[i])
		}
	}
}

func TestMainOfGitDir(t *testing.T) {
	for in, want := range map[string]string{
		"/r/app/.git/worktrees/x":         "/r/app",
		"/r/app.git/worktrees/x\n":        "/r/app.git",
		`C:\r\app\.git\worktrees\x`:       `C:\r\app`,
		"C:/r/app/.git/worktrees/x":       "C:/r/app",
		"/r/app/.git":                     "",
		".git":                            "",
		"/r/app/.git/modules/lib":         "",
		"/code/worktrees/app/.git":        "",
		"/w/worktrees/a/.git/worktrees/b": "/w/worktrees/a",
	} {
		if got := mainOfGitDir(in); got != want {
			t.Errorf("%q: %q, want %q", in, got, want)
		}
	}
}

// The repository of a workspace on another machine, from what git says there.
func TestRepoLookOnAMachine(t *testing.T) {
	said := "true\n/srv/app/.git/worktrees/x\n"
	news := 0
	c := NewGitRepoCache(func() { news++ }, func() MachineExec {
		return func(machine, line string, _ int) (MachineResult, error) {
			if machine != "mac2" || !strings.Contains(line, "'/srv/x'") {
				t.Errorf("asked %s: %s", machine, line)
			}
			return MachineResult{Stdout: []byte(said)}, nil
		}
	}, 0, func() float64 { return 1 })
	c.goFn = func(f func()) { f() }
	c.Look("/srv/x", "mac2")
	if repo, main := c.Look("/srv/x", "mac2"); !repo || main != "/srv/app" || news != 1 {
		t.Fatal(repo, main, news)
	}
}

type wtRig struct {
	t         *testing.T
	repo, wt  string
	reg       *router.Registry
	router    *CallRouter
	calls     []string
	snap      *jsonx.Object
	workspace string
}

func (g *wtRig) git(dir string, args ...string) string {
	g.t.Helper()
	cmd := exec.Command("git", append([]string{"-C", dir, "-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"}, args...)...)
	out, err := cmd.CombinedOutput()
	if err != nil {
		g.t.Fatalf("git %v: %v\n%s", args, err, out)
	}
	return string(out)
}

func newWtRig(t *testing.T) *wtRig {
	t.Helper()
	if _, err := exec.LookPath("git"); err != nil {
		t.Skip("no git")
	}
	root, err := filepath.EvalSymlinks(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	g := &wtRig{t: t, repo: filepath.Join(root, "app"), wt: filepath.Join(root, "app-fix")}
	if err := os.MkdirAll(g.repo, 0o755); err != nil {
		t.Fatal(err)
	}
	g.git(g.repo, "init", "-q", "-b", "main")
	if err := os.WriteFile(filepath.Join(g.repo, "a.txt"), []byte("a\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	g.git(g.repo, "add", "a.txt")
	g.git(g.repo, "commit", "-q", "-m", "a")
	g.git(g.repo, "worktree", "add", "-q", "-b", "fix/one", g.wt)
	g.snapshot("idle", "")
	dir := t.TempDir()
	g.router = NewCallRouter(dir, func(method string, params any, _ time.Duration) (any, error) {
		id, _ := strAt(objOf(params), "workspace_id")
		g.calls = append(g.calls, method+" "+id)
		return obj(), nil
	}, nil, func() (bool, bool) { return true, false }, func() *jsonx.Object { return g.snap }, func() {})
	g.reg = router.New("")
	s := &Service{DataDir: dir, Hub: newHub().hub, Runtime: &Runtime{Router: g.router}}
	s.Register(g.reg)
	return g
}

// snapshot: w1 is the main folder's workspace, w2 the worktree's, whose
// agent has status; elsewhere is a folder a pane of w1 is in.
func (g *wtRig) snapshot(status, elsewhere string) {
	if elsewhere == "" {
		elsewhere = g.repo
	}
	pane := func(id, ws, cwd, st string) *jsonx.Object {
		return obj("pane_id", id, "workspace_id", ws, "tab_id", ws+":t1", "cwd", cwd, "agent_status", st)
	}
	g.snap = obj(
		"workspaces", []any{obj("workspace_id", "w1", "label", "app"), obj("workspace_id", "w2", "label", "fix/one")},
		"tabs", []any{},
		"panes", []any{pane("w1:p1", "w1", elsewhere, "idle"), pane("w2:p1", "w2", g.wt, status)},
	)
	if elsewhere != g.repo {
		objOf(asList(g.snap.Val("workspaces"))[0]).Set("folder", g.repo)
	}
}

func (g *wtRig) remove(ws string, status int, code string) {
	g.t.Helper()
	got := routetest.Obj(g.t, g.reg, "POST", "/api/herdr/worktrees/remove", js(obj("workspace", ws)), status)
	if code != "" && !strings.Contains(js(got), `"code":"`+code+`"`) {
		g.t.Fatalf("want %s: %s", code, js(got))
	}
}

func TestWorktreeRoutes(t *testing.T) {
	g := newWtRig(t)
	list := func() string {
		return js(routetest.Obj(t, g.reg, "GET", "/api/herdr/worktrees?workspace=w2", "", 200))
	}
	want := js(obj("worktrees", []any{
		obj("path", g.repo, "branch", "main", "main", true, "here", false, "workspace", "w1"),
		obj("path", g.wt, "branch", "fix/one", "main", false, "here", true, "workspace", "w2"),
	}))
	if got := list(); got != want {
		t.Fatalf("got  %s\nwant %s", got, want)
	}
	routetest.Obj(t, g.reg, "GET", "/api/herdr/worktrees", "", 400)

	// The snapshot says whose worktree a workspace is in.
	panes := g.router.snapshotPanes()
	if got := js(g.router.WorkspaceExtras("w2", panes).Val("worktree_of")); got != js(g.repo) {
		t.Fatal(got)
	}
	if g.router.WorkspaceExtras("w1", panes).Has("worktree_of") {
		t.Fatal("the main folder is no worktree")
	}

	// Each "no" leaves the folder and the workspace as they are.
	still := func() {
		t.Helper()
		if _, err := os.Stat(filepath.Join(g.wt, "a.txt")); err != nil || len(g.calls) > 0 {
			t.Fatal(err, g.calls)
		}
	}
	g.remove("w1", 409, "not_worktree")
	still()
	g.snapshot("working", "")
	g.remove("w2", 409, "busy")
	still()
	g.snapshot("idle", g.wt)
	g.remove("w2", 409, "in_use")
	still()
	g.snapshot("idle", "")
	note := filepath.Join(g.wt, "note.txt")
	if err := os.WriteFile(note, []byte("x"), 0o644); err != nil {
		t.Fatal(err)
	}
	g.remove("w2", 409, "dirty")
	still()
	_ = os.Remove(note)
	g.git(g.repo, "worktree", "lock", g.wt)
	g.remove("w2", 409, "locked")
	still()
	g.git(g.repo, "worktree", "unlock", g.wt)
	g.git(g.wt, "checkout", "-q", "--detach")
	g.git(g.wt, "commit", "-q", "--allow-empty", "-m", "on no branch")
	g.remove("w2", 409, "detached")
	still()
	g.git(g.wt, "checkout", "-q", "fix/one")

	// Clean: the folder goes, the workspace closes, the branch stays.
	g.remove("w2", 200, "")
	if _, err := os.Stat(g.wt); !os.IsNotExist(err) {
		t.Fatal("still there", err)
	}
	if strings.Join(g.calls, ",") != "workspace.close w2" {
		t.Fatal(g.calls)
	}
	if out := g.git(g.repo, "branch", "--list", "fix/one"); !strings.Contains(out, "fix/one") {
		t.Fatal("the branch is gone")
	}
}

// Workspaces the app shows as one (`also`): one of them goes with the
// worktree only when it is all in its folder.
func TestRemoveWorktreeOfAMergedWorkspace(t *testing.T) {
	for _, c := range []struct{ elsewhere, closed string }{
		{"", "workspace.close w2"},
		{"in it", "workspace.close w2,workspace.close w1"},
	} {
		g := newWtRig(t)
		if c.elsewhere != "" {
			g.snapshot("idle", g.wt)
		}
		if _, err := g.router.RemoveWorktree("w2", "w1", "gone"); err != nil {
			t.Fatal(err)
		}
		if got := strings.Join(g.calls, ","); got != c.closed {
			t.Errorf("%q: closed %s, want %s", c.elsewhere, got, c.closed)
		}
	}
}

// One picked from the project's list by its path: open somewhere, or not.
func TestRemoveWorktreeByPath(t *testing.T) {
	g := newWtRig(t)
	remove := func(path string, status int, code string) {
		t.Helper()
		got := js(routetest.Obj(t, g.reg, "POST", "/api/herdr/worktrees/remove", js(obj("workspace", "w1", "path", path)), status))
		if code != "" && !strings.Contains(got, `"code":"`+code+`"`) {
			t.Fatalf("want %s: %s", code, got)
		}
	}
	remove(g.repo, 409, "not_worktree")
	remove(filepath.Dir(g.repo), 409, "not_worktree")
	g.snapshot("working", "")
	remove(g.wt, 409, "busy")
	g.snapshot("idle", "")

	spare := g.wt + "-2"
	g.git(g.repo, "worktree", "add", "-q", "-b", "fix/two", spare)
	remove(spare, 200, "")
	if _, err := os.Stat(spare); !os.IsNotExist(err) || len(g.calls) > 0 {
		t.Fatal("only its folder goes", err, g.calls)
	}
	remove(g.wt, 200, "")
	if got := strings.Join(g.calls, ","); got != "workspace.close w2" {
		t.Fatal(got)
	}
}
