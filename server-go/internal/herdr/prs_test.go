package herdr

import (
	"context"
	"encoding/json"
	"errors"
	"net/http/httptest"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"testing"

	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/router"
	"github.com/yetone/alma/server-go/internal/routetest"
)

// prs.test.ts's cases, run against prs.go (parsePR and rollUpChecks are in
// the b88 golden).

func prJSON(over map[string]any) string {
	d := map[string]any{
		"number": 12, "url": "https://github.com/o/r/pull/12", "title": "Fix it", "state": "OPEN",
		"isDraft": false, "headRefName": "fix-it", "baseRefName": "main", "isCrossRepository": false,
		"mergeable": "MERGEABLE", "reviewDecision": "",
		"statusCheckRollup": []any{map[string]any{"status": "COMPLETED", "conclusion": "SUCCESS"}},
	}
	for k, v := range over {
		d[k] = v
	}
	b, _ := json.Marshal(d)
	return string(b)
}

// fakeGit is prs.test.ts's fake: branches by folder, gh answers by folder
// (a string or a *runError).
type fakeGit struct {
	mu       sync.Mutex
	branches map[string]string
	gh       map[string]any
	repo     string
	merge    error
	calls    []string
	gate     chan struct{}     // when set, gh pr view waits on it
	commits  map[string]string // git rev-parse HEAD by folder; "c0" when unset
}

func (f *fakeGit) run(_ context.Context, cmd string, args []string, cwd string) (string, error) {
	f.mu.Lock()
	f.calls = append(f.calls, cmd+" "+strings.Join(args, " ")+" @"+cwd)
	gate := f.gate
	f.mu.Unlock()
	switch {
	case cmd == "git" && args[0] == "rev-parse" && args[1] == "HEAD":
		f.mu.Lock()
		at, ok := f.commits[cwd]
		f.mu.Unlock()
		if !ok {
			at = "c0"
		}
		return at + "\n", nil
	case cmd == "git" && args[0] == "rev-parse":
		f.mu.Lock()
		b, ok := f.branches[cwd]
		f.mu.Unlock()
		if !ok {
			return "", &runError{message: "fatal: not a git repository"}
		}
		return b + "\n", nil
	case cmd == "git" && args[0] == "symbolic-ref":
		return "origin/main\n", nil
	case cmd == "gh" && args[0] == "pr" && args[1] == "view":
		if gate != nil {
			<-gate
		}
		f.mu.Lock()
		a, ok := f.gh[cwd]
		f.mu.Unlock()
		if !ok {
			return "", &runError{message: "exit 1", stderr: `no pull requests found for branch "x"`}
		}
		if e, ok := a.(*runError); ok {
			return "", e
		}
		return a.(string), nil
	case cmd == "gh" && args[0] == "repo":
		if f.repo != "" {
			return f.repo, nil
		}
		return `{"squashMergeAllowed":true}`, nil
	case cmd == "gh" && args[0] == "pr" && args[1] == "merge":
		return "", f.merge
	}
	return "", errors.New("unexpected " + cmd)
}

func (f *fakeGit) ghCalls() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	var out []string
	for _, c := range f.calls {
		if strings.HasPrefix(c, "gh ") {
			out = append(out, c)
		}
	}
	return out
}

func TestPRsForPanes(t *testing.T) {
	f := &fakeGit{branches: map[string]string{"/a": "fix-it", "/b": "main", "/c": "other"}, gh: map[string]any{"/a": prJSON(nil)}}
	c := &prCache{run: f.run}
	out := c.forPanes(context.Background(), []paneCwd{{"p1", "/a"}, {"p2", "/a"}, {"p3", "/b"}, {"p4", "/c"}, {"p5", "/nope"}, {"p6", ""}})
	wantJSON(t, out.Keys(), `["p1","p2"]`)
	wantJSON(t, out.Val("p1"), `{"number":12,"url":"https://github.com/o/r/pull/12","title":"Fix it","state":"OPEN","draft":false,"branch":"fix-it","base":"main","checks":"success","mergeable":"MERGEABLE","review":null}`)
	// The default branch never asks gh.
	var at []string
	for _, c := range f.ghCalls() {
		at = append(at, c[strings.Index(c, "@")+1:])
	}
	if len(at) != 2 || !(at[0] == "/a" && at[1] == "/c" || at[0] == "/c" && at[1] == "/a") {
		t.Fatalf("gh asked in %v", at)
	}
	if c := f.ghCalls()[0]; !strings.Contains(c, "pr view ") || !strings.Contains(c, "--json "+prFields) {
		t.Fatalf("gh call %q", c)
	}
}

// A merged PR goes once the folder has moved past its last commit (a
// long-lived branch kept on after its PR merged); an open one stays.
func TestPRsStaleMerged(t *testing.T) {
	f := &fakeGit{
		branches: map[string]string{"/a": "fix-it", "/b": "fix-it", "/c": "fix-it"},
		gh: map[string]any{
			"/a": prJSON(map[string]any{"state": "MERGED", "headRefOid": "tip"}),
			"/b": prJSON(map[string]any{"state": "MERGED", "headRefOid": "tip"}),
			"/c": prJSON(map[string]any{"state": "OPEN", "headRefOid": "tip"}),
		},
		commits: map[string]string{"/a": "tip", "/b": "later"},
	}
	c := &prCache{run: f.run}
	out := c.forPanes(context.Background(), []paneCwd{{"p1", "/a"}, {"p2", "/b"}, {"p3", "/c"}})
	wantJSON(t, out.Keys(), `["p1","p3"]`)
	wantJSON(t, out.Val("p1"), `{"number":12,"url":"https://github.com/o/r/pull/12","title":"Fix it","state":"MERGED","draft":false,"branch":"fix-it","base":"main","checks":"success","mergeable":"MERGEABLE","review":null}`)
	f.mu.Lock()
	f.commits["/a"] = "next"
	f.mu.Unlock()
	if pr := c.forFolder(context.Background(), "/a"); pr != nil {
		t.Fatalf("still on #%v after a new commit", pr.number)
	}
}

func TestPRsTTL(t *testing.T) {
	var now int64
	f := &fakeGit{branches: map[string]string{"/a": "fix-it"}, gh: map[string]any{"/a": prJSON(map[string]any{"statusCheckRollup": []any{map[string]any{"status": "IN_PROGRESS"}}})}}
	c := &prCache{run: f.run, nowMS: func() int64 { return now }}
	ctx := context.Background()
	if p := c.forFolder(ctx, "/a"); p == nil || p.checks != "pending" {
		t.Fatalf("first: %+v", p)
	}
	now = 20_000
	c.forFolder(ctx, "/a")
	if n := len(f.ghCalls()); n != 1 {
		t.Fatalf("gh calls %d", n)
	}
	f.gh["/a"] = prJSON(nil)
	now = 31_000
	if p := c.forFolder(ctx, "/a"); p == nil || p.checks != "success" {
		t.Fatalf("after 31s: %+v", p)
	}
	now = 80_000
	c.forFolder(ctx, "/a")
	if n := len(f.ghCalls()); n != 2 {
		t.Fatalf("gh calls %d", n)
	}
}

func TestPRsFailureAndGhDown(t *testing.T) {
	var now int64
	f := &fakeGit{branches: map[string]string{"/a": "fix-it", "/b": "b"}, gh: map[string]any{"/a": prJSON(nil)}}
	c := &prCache{run: f.run, nowMS: func() int64 { return now }}
	ctx := context.Background()
	if p := c.forFolder(ctx, "/a"); p == nil || p.number != 12 {
		t.Fatalf("first: %+v", p)
	}
	f.gh["/a"] = &runError{message: "exit 1", stderr: "HTTP 502"}
	now = 61_000
	if p := c.forFolder(ctx, "/a"); p == nil || p.number != 12 {
		t.Fatalf("through a failure: %+v", p)
	}
	f.gh["/b"] = &runError{enoent: true, message: "spawn gh ENOENT"}
	if p := c.forFolder(ctx, "/b"); p != nil {
		t.Fatalf("gh missing: %+v", p)
	}
	n := len(f.ghCalls())
	now = 200_000
	if p := c.forFolder(ctx, "/a"); p == nil || p.number != 12 {
		t.Fatalf("while gh is down: %+v", p)
	}
	if len(f.ghCalls()) != n {
		t.Fatal("asked gh while it was down")
	}
	// Signed out pauses too; the pause ends after five minutes.
	now = 400_000
	f.gh["/a"] = &runError{message: "Command failed: gh pr view fix-it\n", stderr: "To get started with GitHub CLI, please run:  gh auth login\n"}
	if p := c.forFolder(ctx, "/a"); p != nil {
		t.Fatalf("signed out: %+v", p)
	}
	n = len(f.ghCalls())
	now = 650_000
	c.forFolder(ctx, "/a")
	if len(f.ghCalls()) != n {
		t.Fatal("asked gh while signed out")
	}
	now = 700_001
	f.gh["/a"] = prJSON(nil)
	if p := c.forFolder(ctx, "/a"); p == nil || len(f.ghCalls()) != n+1 {
		t.Fatalf("after the pause: %+v", p)
	}
}

func TestPRsSharedLookup(t *testing.T) {
	f := &fakeGit{branches: map[string]string{"/a": "fix-it"}, gh: map[string]any{"/a": prJSON(nil)}, gate: make(chan struct{})}
	c := &prCache{run: f.run}
	var wg sync.WaitGroup
	got := make([]*herdrPR, 2)
	for i := range got {
		wg.Add(1)
		go func() { defer wg.Done(); got[i] = c.forFolder(context.Background(), "/a") }()
	}
	// Both callers are in: one waits on gh, the other on its lookup.
	for {
		f.mu.Lock()
		n := len(f.calls)
		f.mu.Unlock()
		if n >= 5 { // 2 × rev-parse, 2 × symbolic-ref, 1 × gh
			break
		}
		runtime.Gosched()
	}
	close(f.gate)
	wg.Wait()
	if got[0] == nil || got[1] == nil || got[0].number != 12 || got[1].number != 12 {
		t.Fatalf("got %+v", got)
	}
	if n := len(f.ghCalls()); n != 1 {
		t.Fatalf("gh calls %d", n)
	}
}

func TestPRsLimit(t *testing.T) {
	f := &fakeGit{branches: map[string]string{}, gh: map[string]any{}, gate: make(chan struct{})}
	var panes []paneCwd
	for _, d := range []string{"/1", "/2", "/3", "/4", "/5", "/6"} {
		f.branches[d] = "b" + d[1:]
		panes = append(panes, paneCwd{"p" + d[1:], d})
	}
	c := &prCache{run: f.run, limit: 4}
	done := make(chan *jsonx.Object)
	go func() { done <- c.forPanes(context.Background(), panes) }()
	for {
		f.mu.Lock()
		n := len(f.calls)
		f.mu.Unlock()
		if n >= 12+4 {
			break
		}
		runtime.Gosched()
	}
	if n := len(f.ghCalls()); n != 4 {
		t.Fatalf("%d gh calls at once, want 4", n)
	}
	close(f.gate)
	if out := <-done; out.Len() != 0 {
		t.Fatalf("prs %s", js(out))
	}
	if n := len(f.ghCalls()); n != 6 {
		t.Fatalf("gh calls %d", n)
	}
}

func TestPRsMerge(t *testing.T) {
	f := &fakeGit{branches: map[string]string{"/a": "fix-it"}, gh: map[string]any{"/a": prJSON(nil)}}
	c := &prCache{run: f.run}
	ctx := context.Background()
	wantJSON(t, c.merge(ctx, "/a", 13, ""), `{"ok":false,"error":"This folder is no longer on PR #13."}`)
	wantJSON(t, c.merge(ctx, "/a", 12, ""), `{"ok":true}`)
	if !strings.Contains(strings.Join(f.calls, "|"), "gh pr merge 12 --squash @/a") {
		t.Fatalf("calls %v", f.calls)
	}
	f.gh["/a"] = prJSON(map[string]any{"state": "MERGED"})
	wantJSON(t, c.merge(ctx, "/a", 12, ""), `{"ok":false,"error":"PR #12 is already merged."}`)

	// The repository's merge method: squash, then a merge commit, then rebase.
	f.gh["/a"] = prJSON(nil)
	for _, tc := range []struct{ repo, want string }{
		{`{"squashMergeAllowed":false,"mergeCommitAllowed":true}`, "--merge"},
		{`{"squashMergeAllowed":false}`, "--merge"},
		{`{"squashMergeAllowed":false,"mergeCommitAllowed":false}`, "--rebase"},
		{`null`, "--squash"},
		{`not json`, "--squash"},
	} {
		f.calls, f.repo = nil, tc.repo
		wantJSON(t, c.merge(ctx, "/a", 12, ""), `{"ok":true}`)
		if !strings.Contains(strings.Join(f.calls, "|"), "gh pr merge 12 "+tc.want+" @/a") {
			t.Fatalf("%s: calls %v", tc.repo, f.calls)
		}
	}
	f.repo = ""

	// gh's error: stderr's last three lines, else the message.
	f.merge = &runError{message: "Command failed: gh pr merge 12 --squash\nx", stderr: "a\nb\nc\nd\n\n"}
	wantJSON(t, c.merge(ctx, "/a", 12, ""), `{"ok":false,"error":"b\nc\nd"}`)
	f.merge = &runError{enoent: true, message: "spawn gh ENOENT"}
	wantJSON(t, c.merge(ctx, "/a", 12, ""), `{"ok":false,"error":"spawn gh ENOENT"}`)
	f.merge = nil
	// A merge forgets the folder: the next list asks gh again.
	n := len(f.ghCalls())
	c.forFolder(ctx, "/a")
	if len(f.ghCalls()) != n+1 {
		t.Fatal("the merge left its answer cached")
	}
}

// execRun against stand-ins for git and gh: execFile's messages.
func TestPRsExecRun(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("shell stand-ins")
	}
	dir := t.TempDir()
	script := "#!/bin/sh\necho \"prompt=$GH_PROMPT_DISABLED/$GIT_TERMINAL_PROMPT pwd=$(pwd)\"\n[ \"$1\" = fail ] && { echo 'oops' >&2; echo 'last' >&2; exit 3; }\nexit 0\n"
	if err := os.WriteFile(filepath.Join(dir, "fakegh"), []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()
	work, _ := filepath.EvalSymlinks(t.TempDir())
	out, err := execRun(ctx, filepath.Join(dir, "fakegh"), []string{"ok"}, work)
	if err != nil || out != "prompt=1/0 pwd="+work+"\n" {
		t.Fatalf("ok: %q %v", out, err)
	}
	_, err = execRun(ctx, filepath.Join(dir, "fakegh"), []string{"fail", "x"}, work)
	var e *runError
	if !errors.As(err, &e) || e.enoent || e.stderr != "oops\nlast\n" || e.message != "Command failed: "+filepath.Join(dir, "fakegh")+" fail x\noops\nlast\n" {
		t.Fatalf("fail: %#v", err)
	}
	_, err = execRun(ctx, "alma-no-such-gh", nil, work)
	if !errors.As(err, &e) || !e.enoent || e.message != "spawn alma-no-such-gh ENOENT" {
		t.Fatalf("missing: %#v", err)
	}
	_, err = execRun(ctx, filepath.Join(dir, "fakegh"), nil, filepath.Join(work, "gone"))
	if !errors.As(err, &e) || !e.enoent {
		t.Fatalf("missing cwd: %#v", err)
	}
}

// prsHub is the b88 bridge's local-panes and local-cwd ops.
type prsHub struct {
	found bool
	fail  error
	panes string // the panes array, as JSON
	cwds  map[string]string
	log   []string
}

func (h *prsHub) hub(_ context.Context, op string, args *jsonx.Object) (*jsonx.Object, bool, error) {
	h.log = append(h.log, op)
	if h.fail != nil {
		return nil, false, h.fail
	}
	if !h.found {
		return nil, false, nil
	}
	o := jsonx.NewObject()
	switch op {
	case "local-panes":
		v, _ := jsonx.Parse([]byte(h.panes))
		o.Set("panes", v)
	case "local-cwd":
		if c, ok := h.cwds[args.Val("pane").(string)]; ok {
			o.Set("cwd", c)
		} else {
			o.Set("cwd", nil)
		}
	}
	return o, true, nil
}

func prsReg(t *testing.T, h *prsHub, f *fakeGit) *router.Registry {
	t.Helper()
	reg := router.New("")
	s := &Service{DataDir: "unused", Hub: h.hub}
	s.prs.run = f.run
	s.Register(reg)
	return reg
}

func TestPRsRoutes(t *testing.T) {
	f := &fakeGit{branches: map[string]string{"/a": "fix-it"}, gh: map[string]any{"/a": prJSON(nil)}}
	h := &prsHub{found: true, panes: `[{"pane":"p1","cwd":"/a"},{"pane":"p2","cwd":"/b"}]`, cwds: map[string]string{"p1": "/a", "p2": "/b", "p3": ""}}
	reg := prsReg(t, h, f)
	got := routetest.Obj(t, reg, "GET", "/api/herdr/prs", "", 200)
	wantJSON(t, got.Val("prs").(*jsonx.Object).Keys(), `["p1"]`)

	for _, bad := range []string{`{}`, `{"pane":"p"}`, `{"pane":"p","number":0}`, `{"pane":1,"number":2}`, `{"pane":"p","number":1.5}`, `{"pane":"p","number":-3}`, `{"pane":"p","number":"1"}`, `[1]`} {
		if bad == `[1]` {
			wantDefer(t, reg, "POST", "/api/herdr/pr/merge", bad) // express.json reads an array; Node answers it
			continue
		}
		r := routetest.Obj(t, reg, "POST", "/api/herdr/pr/merge", bad, 400)
		wantJSON(t, r, `{"error":{"code":"bad_request","message":"pane and number are required"}}`)
	}
	wantJSON(t, routetest.Obj(t, reg, "POST", "/api/herdr/pr/merge", `{"pane":"zz","number":1}`, 404), `{"error":{"code":"not_found","message":"no folder for this pane"}}`)
	wantJSON(t, routetest.Obj(t, reg, "POST", "/api/herdr/pr/merge", `{"pane":"p3","number":1}`, 404), `{"error":{"code":"not_found","message":"no folder for this pane"}}`)
	wantJSON(t, routetest.Obj(t, reg, "POST", "/api/herdr/pr/merge", `{"pane":"p1","number":12}`, 200), `{"ok":true}`)
	wantJSON(t, routetest.Obj(t, reg, "POST", "/api/herdr/pr/merge", `{"pane":"p1","number":1e21}`, 200), `{"ok":false,"error":"This folder is no longer on PR #1e+21."}`)
	wantDefer(t, reg, "POST", "/api/herdr/pr/merge", `{"pane":"\ud800","number":1}`)

	// Before Node's herdr routes, and with the bridge down: Node answers.
	h.found = false
	wantDefer(t, reg, "GET", "/api/herdr/prs", "")
	wantDefer(t, reg, "POST", "/api/herdr/pr/merge", `{"pane":"p1","number":12}`)
	h.found, h.fail = true, dialErr
	wantDefer(t, reg, "GET", "/api/herdr/prs", "")
	h.fail = nil
	h.panes = `[{"pane":"p1"}]`
	wantDefer(t, reg, "GET", "/api/herdr/prs", "")
}

func TestPRsKillSwitch(t *testing.T) {
	t.Setenv("ALMA_NODE_HERDR_PRS", "1")
	reg := prsReg(t, &prsHub{found: true, panes: `[]`}, &fakeGit{})
	if reg.Lookup(httptest.NewRequest("GET", "/api/herdr/prs", nil)) != nil {
		t.Fatal("prs registered under ALMA_NODE_HERDR_PRS=1")
	}
}
