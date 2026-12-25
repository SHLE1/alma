package core

import (
	"context"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/yetone/alma/server-go/internal/herdr"
)

type gitBox struct {
	t         *testing.T
	c         *Core
	dir, home string
	steps     []string
}

// newGitBox is a clone with one commit, its bare remote, and a gh that
// keeps the pull request it is asked for.
func newGitBox(t *testing.T) *gitBox {
	t.Helper()
	home := t.TempDir()
	for k, v := range map[string]string{"HOME": home, "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": filepath.Join(home, "gitconfig"),
		"GH_STATE": home, "PATH": filepath.Join(home, "bin") + string(os.PathListSeparator) + os.Getenv("PATH")} {
		t.Setenv(k, v)
	}
	b := &gitBox{t: t, home: home, dir: filepath.Join(home, "app")}
	b.c = New(Options{DataDir: t.TempDir(), Runtime: herdr.RuntimeOptions{Home: home, Session: "test-none"}})
	b.c.gits.write = func(context.Context, string, string) (string, error) { return "", errors.New("no agent") }
	b.put("gitconfig", "[user]\nname=t\nemail=t@example.com\n[init]\ndefaultBranch=main\n")
	b.put("bin/gh", `#!/bin/sh
echo "$@" >> "$GH_STATE/gh.log"
case "$1 $2" in
"pr create") cat > "$GH_STATE/body"; git branch --show-current > "$GH_STATE/pr"; echo https://github.com/o/app/pull/7 ;;
"pr view") [ -f "$GH_STATE/pr" ] || { echo 'no pull requests found for branch' >&2; exit 1; }
  printf '{"number":7,"url":"https://github.com/o/app/pull/7","title":"T","body":"B","state":"OPEN","headRefName":"%s","baseRefName":"main","mergeable":"MERGEABLE","additions":3,"statusCheckRollup":[{"name":"ci","status":"COMPLETED","conclusion":"SUCCESS","detailsUrl":"https://ci"}]}' "$(cat "$GH_STATE/pr")" ;;
"repo view") echo '{"squashMergeAllowed":false,"mergeCommitAllowed":true,"rebaseMergeAllowed":true}' ;;
esac
`)
	b.sh(home, "init", "-q", "--bare", "remote.git")
	b.sh(home, "clone", "-q", "remote.git", "app")
	b.put("app/a.txt", "one\n")
	b.sh(b.dir, "add", ".")
	b.sh(b.dir, "commit", "-qm", "first")
	b.sh(b.dir, "push", "-q", "-u", "origin", "main")
	b.sh(b.dir, "remote", "set-head", "origin", "main")
	return b
}

func (b *gitBox) put(name, text string) {
	b.t.Helper()
	p := filepath.Join(b.home, name)
	if err := errors.Join(os.MkdirAll(filepath.Dir(p), 0o755), os.WriteFile(p, []byte(text), 0o755)); err != nil {
		b.t.Fatal(err)
	}
}

func (b *gitBox) sh(dir string, args ...string) string {
	b.t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	out, err := cmd.CombinedOutput()
	if err != nil {
		b.t.Fatalf("git %v: %v\n%s", args, err, out)
	}
	return strings.TrimSpace(string(out))
}

func (b *gitBox) run(q gitAsk) error {
	b.t.Helper()
	b.steps = nil
	_, err := b.c.runGit(context.Background(), b.dir, "claude", q, func(s string) { b.steps = append(b.steps, s) })
	return err
}

func code(err error) string {
	var p *gitProblem
	if errors.As(err, &p) {
		return p.Code
	}
	return ""
}

func TestCommitOnlyWhatWasPicked(t *testing.T) {
	b := newGitBox(t)
	b.put("app/a.txt", "two\n")
	b.put("app/[b] 新.txt", "b\n")
	b.put("app/c.txt", "c\n")
	b.sh(b.dir, "add", "c.txt")
	if err := b.run(gitAsk{Do: "commit", Branch: "main", Message: "Pick\n\n# kept", Files: []string{"[b] 新.txt"}}); err != nil {
		t.Fatal(err)
	}
	if got := b.sh(b.dir, "-c", "core.quotepath=off", "show", "--format=%B", "--name-only"); got != "Pick\n\n# kept\n\n\n[b] 新.txt" {
		t.Errorf("commit: %q", got)
	}
	if got := b.sh(b.dir, "status", "--porcelain"); got != "M a.txt\nA  c.txt" {
		t.Errorf("left: %q", got)
	}
	// A picked file that is gone commits its removal.
	if err := os.Remove(filepath.Join(b.dir, "a.txt")); err != nil {
		t.Fatal(err)
	}
	if err := b.run(gitAsk{Do: "commit", Branch: "main", Files: []string{"a.txt"}}); err != nil {
		t.Fatal(err)
	}
	if got := b.sh(b.dir, "show", "--format=%s", "--name-status"); got != "Update a.txt\n\nD\ta.txt" {
		t.Errorf("removal: %q", got)
	}
}

func TestCommitPushAndOpenPRFromMain(t *testing.T) {
	b := newGitBox(t)
	var asked []string
	b.c.gits.write = func(_ context.Context, agent, prompt string) (string, error) {
		asked = append(asked, agent)
		if strings.Contains(prompt, "pull request descriptions") {
			return `{"title":"Greet twice","body":"## Summary"}`, nil
		}
		return "Sure:\n```json\n{\"subject\":\"Say two\",\"body\":\"- more\",\"branch\":\"Say Two!\"}\n```", nil
	}
	b.put("app/a.txt", "two\n")
	if err := b.run(gitAsk{Do: "commit_push_pr", Branch: "main", NewBranch: true}); err != nil {
		t.Fatal(err)
	}
	if want := []string{"writing", "commit", "push", "writing", "pr"}; !slices.Equal(b.steps, want) {
		t.Errorf("steps %v", b.steps)
	}
	if got := b.sh(b.dir, "log", "-1", "--format=%D|%B", "origin/say-two"); got != "HEAD -> say-two, origin/say-two|Say two\n\n- more" {
		t.Errorf("pushed: %q", got)
	}
	log, _ := os.ReadFile(filepath.Join(b.home, "gh.log"))
	if !strings.Contains(string(log), "pr create --base main --head say-two --title Greet twice --body-file -\n") {
		t.Errorf("gh: %s", log)
	}
	if body, _ := os.ReadFile(filepath.Join(b.home, "body")); string(body) != "## Summary" {
		t.Errorf("body %q", body)
	}
	if !slices.Equal(asked, []string{"claude", "claude"}) {
		t.Errorf("asked %v", asked)
	}
	// Again: it is open already, and there is nothing to push.
	if err := b.run(gitAsk{Do: "pr", Branch: "say-two"}); err != nil || len(b.steps) != 0 {
		t.Errorf("again: %v, %v", err, b.steps)
	}
	pr, err := b.c.svc.PRView(context.Background(), b.dir)
	if err != nil {
		t.Fatal(err)
	}
	if ways, _ := pr.Val("ways").([]any); !slices.Equal(ways, []any{"merge", "rebase"}) || pr.Val("checks") != "success" || pr.Val("body") != "B" {
		t.Errorf("view: %v", pr)
	}
}

// A worktree's branch follows the one it was made from: pushing must not go
// there, and its pull request goes into it.
func TestABranchOfAnotherIsPushedAsItself(t *testing.T) {
	b := newGitBox(t)
	b.sh(b.dir, "push", "-q", "origin", "main:dev")
	b.sh(b.dir, "fetch", "-q")
	b.sh(b.dir, "worktree", "add", "-q", "-b", "red-fox", "../fox", "origin/dev")
	b.dir = filepath.Join(b.home, "fox")
	b.put("fox/a.txt", "fox\n")
	if err := b.run(gitAsk{Do: "commit_push", Branch: "red-fox", Message: "Fox"}); err != nil {
		t.Fatal(err)
	}
	if b.sh(b.dir, "rev-parse", "origin/dev") == b.sh(b.dir, "rev-parse", "HEAD") {
		t.Fatal("pushed to the branch it was started from")
	}
	s, err := stand(context.Background(), b.dir)
	if err != nil || s.base != "dev" || !s.published || s.ahead != 0 || s.overBase != 1 {
		t.Fatalf("%+v, %v", s, err)
	}
}

func TestGitRunRefuses(t *testing.T) {
	b := newGitBox(t)
	for _, x := range []struct {
		q    gitAsk
		want string
	}{
		{gitAsk{Do: "commit", Branch: "main"}, "nothing"},
		{gitAsk{Do: "commit", Branch: "other"}, "branch_changed"},
		{gitAsk{Do: "pr", Branch: "main"}, "on_default"},
	} {
		if err := b.run(x.q); code(err) != x.want {
			t.Errorf("%+v: %v", x.q, err)
		}
	}
	// Somebody else pushed: pull first, and only then push.
	b.sh(b.home, "clone", "-q", "remote.git", "other")
	b.put("other/z.txt", "z\n")
	b.sh(filepath.Join(b.home, "other"), "add", ".")
	b.sh(filepath.Join(b.home, "other"), "commit", "-qm", "theirs")
	b.sh(filepath.Join(b.home, "other"), "push", "-q")
	b.sh(b.dir, "fetch", "-q")
	if err := b.run(gitAsk{Do: "push", Branch: "main"}); code(err) != "behind" {
		t.Errorf("push: %v", err)
	}
	if err := b.run(gitAsk{Do: "pull", Branch: "main"}); err != nil {
		t.Error(err)
	}
	b.sh(b.dir, "checkout", "-q", "--detach")
	if err := b.run(gitAsk{Do: "push"}); code(err) != "detached" {
		t.Errorf("detached: %v", err)
	}
	b.sh(b.dir, "checkout", "-q", "main")
	b.sh(b.dir, "remote", "remove", "origin")
	if err := b.run(gitAsk{Do: "push", Branch: "main"}); code(err) != "no_remote" {
		t.Errorf("no remote: %v", err)
	}
}

func TestAFailedHookSaysWhy(t *testing.T) {
	b := newGitBox(t)
	b.put("app/.git/hooks/pre-commit", "#!/bin/sh\necho lint: a.txt is wrong >&2\nexit 1\n")
	b.put("app/a.txt", "two\n")
	if err := b.run(gitAsk{Do: "commit", Branch: "main", Message: "x"}); err == nil || err.Error() != "lint: a.txt is wrong" {
		t.Errorf("got %v", err)
	}
}

func TestPRRepoIsTheOnePushedTo(t *testing.T) {
	b := newGitBox(t)
	ctx := context.Background()
	b.sh(b.dir, "remote", "set-url", "origin", "git@github.com:me/app.git")
	if got := prRepo(ctx, b.dir); got != "" {
		t.Errorf("one remote: %q", got)
	}
	b.sh(b.dir, "remote", "add", "upstream", "https://github.com/them/app")
	if got := prRepo(ctx, b.dir); got != "github.com/me/app" {
		t.Errorf("a fork: %q", got)
	}
	b.sh(b.dir, "config", "remote.upstream.gh-resolved", "base")
	if got := prRepo(ctx, b.dir); got != "" {
		t.Errorf("gh was told: %q", got)
	}
	for url, want := range map[string]string{
		"https://x:y@github.com/a/b.git":       "github.com/a/b",
		"ssh://git@ssh.github.com:443/a/b.git": "github.com/a/b",
		"git@work:a/b.git":                     "",
		"/srv/a/b":                             "",
	} {
		if got := ghRepo(url); got != want {
			t.Errorf("%s: %q", url, got)
		}
	}
}

func TestBranchesForAWorktree(t *testing.T) {
	b := newGitBox(t)
	b.sh(b.dir, "push", "-q", "origin", "main:release/1")
	b.sh(b.dir, "fetch", "-q")
	b.sh(b.dir, "branch", "mine")
	list, def := branches(context.Background(), b.dir)
	slices.Sort(list)
	if def != "main" || !slices.Equal(list, []string{"main", "mine", "release/1"}) {
		t.Errorf("%v, %s", list, def)
	}
}
