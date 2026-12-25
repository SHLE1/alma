package core

// What a person does with a session's repository from the app: where the
// branch stands, committing, pushing, pulling, and its pull request.

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/yetone/alma/server-go/internal/herdr"
	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/jsonx"
)

const (
	// runLimit is the longest a commit with its hooks, or a push, may take.
	runLimit = 10 * time.Minute
	// fetchEvery is how often looking at a repository fetches its branch.
	fetchEvery = 3 * time.Minute
	fetchLimit = 20 * time.Second
	// branchesMost is how many branches a new worktree is offered.
	branchesMost = 200
)

// gitState is what one run needs of the server between requests.
type gitState struct {
	mu      sync.Mutex
	busy    map[string]bool      // repositories (their root) with a run under way
	fetched map[string]time.Time // when each was last fetched
	write   func(ctx context.Context, agent, prompt string) (string, error)
}

func (c *Core) registerGitRun() {
	c.gits.busy, c.gits.fetched = map[string]bool{}, map[string]time.Time{}
	c.gits.write = c.askAgent
	c.svc.UsePRRepo(prRepo)
	g := func(method, path string, body bool, fn func(http.ResponseWriter, *http.Request, []byte, bool) error) {
		c.reg.Handle(method, path, herdr.Group, body, fn)
	}
	g(http.MethodGet, "/api/git/status", false, c.gitStatus)
	g(http.MethodGet, "/api/git/branches", false, c.gitBranches)
	g(http.MethodPost, "/api/git/run", true, c.gitRun)
	g(http.MethodGet, "/api/git/pr", false, c.gitPR)
	g(http.MethodPost, "/api/git/pr/ready", true, c.gitPRReady)
}

// gitProblem is a failure the app has words for (Code), or git's own.
type gitProblem struct{ Code, Message string }

func (e *gitProblem) Error() string { return e.Message }

func problem(code, format string, a ...any) error {
	return &gitProblem{code, fmt.Sprintf(format, a...)}
}

func sayProblem(w http.ResponseWriter, r *http.Request, err error) {
	code, msg := "git_failed", err.Error()
	var g *gitProblem
	var h *herdr.GhProblem
	switch {
	case errors.As(err, &g):
		code = g.Code
	case errors.As(err, &h):
		code = h.Code
	case errors.Is(err, herdr.ErrNoPR):
		code = "no_pr"
	}
	e, o := jsonx.NewObject(), jsonx.NewObject()
	e.Set("code", code)
	e.Set("message", msg)
	o.Set("error", e)
	httpx.JSON(w, r, http.StatusConflict, o)
}

// tail is the end of what a program said: where its reason is.
func tail(s string) string {
	l := strings.Split(strings.TrimSpace(s), "\n")
	return strings.TrimSpace(strings.Join(l[max(0, len(l)-6):], "\n"))
}

// act runs a program that changes something or asks the network, with
// nobody to answer a prompt.
func act(ctx context.Context, dir, stdin, name string, args ...string) (string, error) {
	cmd := exec.CommandContext(ctx, name, args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "GIT_TERMINAL_PROMPT=0", "GIT_ASKPASS=true", "SSH_ASKPASS=true", "GCM_INTERACTIVE=never",
		"GIT_EDITOR=true", "GIT_LITERAL_PATHSPECS=1", "GH_PROMPT_DISABLED=1", "LC_ALL=C.UTF-8")
	cmd.Stdin = strings.NewReader(stdin)
	cmd.WaitDelay = time.Second // a hook's own child may hold the pipes
	var out, errs bytes.Buffer
	cmd.Stdout, cmd.Stderr = &out, &errs
	err := cmd.Run()
	if err == nil || errors.Is(err, exec.ErrWaitDelay) {
		return out.String(), nil
	}
	if ctx.Err() != nil {
		return "", problem("timeout", "%s took too long", name)
	}
	if errors.Is(err, exec.ErrNotFound) {
		return "", problem(name+"_missing", "%s is not installed", name)
	}
	said := tail(errs.String())
	if said == "" {
		said = tail(out.String())
	}
	if said == "" {
		said = err.Error()
	}
	return "", &gitProblem{name + "_failed", said}
}

// ask is one line of a git read, "" when it fails.
func ask(ctx context.Context, dir string, args ...string) string {
	b, err := git(ctx, dir, args...)
	if err != nil {
		return ""
	}
	return strings.TrimSpace(string(b))
}

func count(ctx context.Context, dir string, args ...string) int {
	n, _ := strconv.Atoi(ask(ctx, dir, append([]string{"rev-list", "--count"}, args...)...))
	return n
}

// standing is where a work tree's branch stands.
type standing struct {
	root   string
	branch string // "" on a detached HEAD
	def    string // the default branch, "" when not known
	base   string // what the branch's pull request goes into
	remote string // what it is pushed to, "" for none
	dirty  bool

	published     bool // the remote has a branch of this name
	ahead, behind int  // of that, or, unpublished, of base
	overBase      int  // commits base lacks
}

func (s *standing) onDefault() bool { return s.branch != "" && s.branch == s.def }

// remoteOf is the remote the branch is pushed to: as git push picks it,
// but only one that has a name here.
func remoteOf(ctx context.Context, root, branch string) string {
	all := strings.Fields(ask(ctx, root, "remote"))
	for _, k := range []string{"branch." + branch + ".pushRemote", "remote.pushDefault", "branch." + branch + ".remote"} {
		if r := ask(ctx, root, "config", "--get", k); slices.Contains(all, r) {
			return r
		}
	}
	if slices.Contains(all, "origin") {
		return "origin"
	}
	if len(all) == 1 {
		return all[0]
	}
	return ""
}

func hasRef(ctx context.Context, root, ref string) bool {
	return ask(ctx, root, "rev-parse", "--verify", "-q", ref+"^{commit}") != ""
}

func defaultBranch(ctx context.Context, root, remote string) string {
	if remote != "" {
		if d, ok := strings.CutPrefix(ask(ctx, root, "symbolic-ref", "--short", "-q", "refs/remotes/"+remote+"/HEAD"), remote+"/"); ok {
			return d
		}
	}
	for _, b := range []string{"main", "master"} {
		if remote != "" && hasRef(ctx, root, "refs/remotes/"+remote+"/"+b) || remote == "" && hasRef(ctx, root, "refs/heads/"+b) {
			return b
		}
	}
	return ""
}

// startedFrom is the branch another was started from, where git kept it: a
// new worktree's branch follows the one it was made from until it is pushed.
func startedFrom(ctx context.Context, root, branch string) string {
	if b := ask(ctx, root, "config", "--get", "branch."+branch+".gh-merge-base"); b != "" {
		return b
	}
	b, ok := strings.CutPrefix(ask(ctx, root, "config", "--get", "branch."+branch+".merge"), "refs/heads/")
	if ok && b != branch {
		return b
	}
	return ""
}

func stand(ctx context.Context, dir string) (*standing, error) {
	top, err := git(ctx, dir, "rev-parse", "--show-toplevel")
	if err != nil {
		return nil, problem("not_git", "not a git repository")
	}
	s := &standing{root: strings.TrimSuffix(string(top), "\n")}
	status, err := git(ctx, s.root, "status", "--porcelain")
	if err != nil {
		return nil, problem("git_failed", "git status failed")
	}
	s.dirty = len(bytes.TrimSpace(status)) > 0
	s.branch = ask(ctx, s.root, "branch", "--show-current")
	s.remote = remoteOf(ctx, s.root, s.branch)
	s.def = defaultBranch(ctx, s.root, s.remote)
	if s.branch == "" {
		return s, nil
	}
	if s.base = startedFrom(ctx, s.root, s.branch); s.base == "" {
		s.base = s.def
	}
	from := []string{"HEAD", "--not", "--remotes"}
	if s.remote == "" {
		return s, nil
	}
	if s.base != "" && hasRef(ctx, s.root, "refs/remotes/"+s.remote+"/"+s.base) {
		from = []string{"refs/remotes/" + s.remote + "/" + s.base + "..HEAD"}
	}
	s.overBase = count(ctx, s.root, from...)
	s.ahead = s.overBase
	if own := "refs/remotes/" + s.remote + "/" + s.branch; hasRef(ctx, s.root, own) {
		s.published = true
		s.ahead, s.behind = count(ctx, s.root, own+"..HEAD"), count(ctx, s.root, "HEAD.."+own)
	}
	return s, nil
}

// prRepo is the repository a folder's pull requests are in: the one it is
// pushed to. gh by itself would take a fork's parent, and open one on
// somebody else's project. "" where gh has no choice, or was told.
func prRepo(ctx context.Context, dir string) string {
	if len(strings.Fields(ask(ctx, dir, "remote"))) < 2 || ask(ctx, dir, "config", "--get-regexp", `^remote\..*\.gh-resolved$`) != "" {
		return ""
	}
	r := remoteOf(ctx, dir, ask(ctx, dir, "branch", "--show-current"))
	if r == "" {
		return ""
	}
	return ghRepo(ask(ctx, dir, "remote", "get-url", r))
}

var remoteURL = regexp.MustCompile(`^(?:[a-z+]+://)?(?:[^@/]+@)?([^:/]+\.[^:/]+)(?::\d+)?[:/]+([^/]+)/([^/]+?)(?:\.git)?/?$`)

// ghRepo is a remote's address as gh's -R takes it, "" for one only gh can
// read (a host named in ssh's own settings).
func ghRepo(url string) string {
	m := remoteURL.FindStringSubmatch(url)
	if m == nil {
		return ""
	}
	host := m[1]
	if host == "ssh.github.com" {
		host = "github.com"
	}
	return host + "/" + m[2] + "/" + m[3]
}

func (c *Core) fetch(ctx context.Context, s *standing) {
	if s.remote == "" || s.branch == "" {
		return
	}
	key := ask(ctx, s.root, "rev-parse", "--path-format=absolute", "--git-common-dir") + "\x00" + s.branch
	c.gits.mu.Lock()
	due := time.Since(c.gits.fetched[key]) > fetchEvery
	if due {
		c.gits.fetched[key] = time.Now()
	}
	c.gits.mu.Unlock()
	if !due {
		return
	}
	ctx, cancel := context.WithTimeout(ctx, fetchLimit)
	defer cancel()
	_, _ = act(ctx, s.root, "", "git", "fetch", "--quiet", s.remote)
}

// gitStatus is GET /api/git/status?pane=[&fetch=1][&fresh=1]: where the
// pane's branch stands and its pull request; {repo: false} outside a
// repository. fetch asks the remote first, now and then; fresh asks GitHub
// for the pull request again.
func (c *Core) gitStatus(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	dir := c.paneFolder(w, r)
	if dir == "" {
		return nil
	}
	o := jsonx.NewObject()
	s, err := stand(r.Context(), dir)
	if err == nil && r.URL.Query().Get("fetch") == "1" {
		c.fetch(r.Context(), s)
		s, err = stand(r.Context(), dir)
	}
	if err != nil {
		o.Set("repo", false)
		httpx.JSON(w, r, http.StatusOK, o)
		return nil
	}
	o.Set("repo", true)
	o.Set("branch", s.branch)
	o.Set("default", s.def)
	o.Set("base", s.base)
	o.Set("on_default", s.onDefault())
	o.Set("dirty", s.dirty)
	o.Set("remote", s.remote)
	o.Set("published", s.published)
	o.Set("ahead", float64(s.ahead))
	o.Set("behind", float64(s.behind))
	o.Set("over_base", float64(s.overBase))
	if s.remote != "" {
		if pr := c.svc.PROf(r.Context(), dir, r.URL.Query().Get("fresh") == "1"); pr != nil {
			o.Set("pr", pr)
		}
	}
	httpx.JSON(w, r, http.StatusOK, o)
	return nil
}

// gitBranches is GET /api/git/branches?workspace=: what a new worktree may
// start from, the latest first.
func (c *Core) gitBranches(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	dir, machine, ok := c.rt.Router.WorkspaceFolder(r.URL.Query().Get("workspace"), nil)
	if !ok || dir == "" || machine != "" {
		httpx.Error(w, r, http.StatusNotFound, "no such project here")
		return nil
	}
	o := jsonx.NewObject()
	list, def := branches(r.Context(), dir)
	names := []any{}
	for _, b := range list {
		names = append(names, b)
	}
	o.Set("default", def)
	o.Set("branches", names)
	httpx.JSON(w, r, http.StatusOK, o)
	return nil
}

func branches(ctx context.Context, dir string) (list []string, def string) {
	remote := remoteOf(ctx, dir, "")
	def = defaultBranch(ctx, dir, remote)
	if def != "" {
		list = append(list, def)
	}
	refs := []string{"for-each-ref", "--sort=-committerdate", "--format=%(refname)", "refs/heads"}
	if remote != "" {
		refs = append(refs, "refs/remotes/"+remote)
	}
	seen := map[string]bool{def: true, "HEAD": true, "": true}
	for _, ref := range strings.Split(ask(ctx, dir, refs...), "\n") {
		b, local := strings.CutPrefix(ref, "refs/heads/")
		if !local {
			b = strings.TrimPrefix(ref, "refs/remotes/"+remote+"/")
		}
		if seen[b] || len(list) >= branchesMost {
			continue
		}
		seen[b] = true
		list = append(list, b)
	}
	return list, def
}

// gitAsk is POST /api/git/run's body.
type gitAsk struct {
	Pane string `json:"pane"`
	// Do is commit, push, pr, commit_push, commit_push_pr or pull. pr
	// pushes first when there is something to push.
	Do string `json:"do"`
	// Message is the commit's; empty, one is written.
	Message string `json:"message"`
	// Files are the changes to commit, from the root; none: all.
	Files []string `json:"files"`
	// NewBranch does it on a new branch from here.
	NewBranch bool `json:"new_branch"`
	// Branch is the one the person was looking at: another agent may have
	// switched since.
	Branch string `json:"branch"`
}

var gitSteps = map[string][]string{
	"commit": {"commit"}, "push": {"push"}, "pr": {"push", "pr"}, "pull": {"pull"},
	"commit_push": {"commit", "push"}, "commit_push_pr": {"commit", "push", "pr"},
}

func (c *Core) gitRun(w http.ResponseWriter, r *http.Request, body []byte, over bool) error {
	var q gitAsk
	if over || json.Unmarshal(body, &q) != nil || gitSteps[q.Do] == nil {
		httpx.Error(w, r, http.StatusBadRequest, "expected {pane, do}")
		return nil
	}
	pane, dir := c.pane(q.Pane)
	if dir == "" {
		httpx.Error(w, r, http.StatusNotFound, "no such pane")
		return nil
	}
	// It goes on should the window close: half a commit helps nobody.
	ctx, cancel := context.WithTimeout(context.WithoutCancel(r.Context()), runLimit)
	defer cancel()
	out, err := c.runGit(ctx, dir, pane.Agent, q, func(step string) {
		at := jsonx.NewObject()
		at.Set("pane", q.Pane)
		at.Set("step", step)
		c.broadcast("git_step", "at", at)
	})
	if err != nil {
		sayProblem(w, r, err)
		return nil
	}
	httpx.JSON(w, r, http.StatusOK, out)
	return nil
}

// runGit does what q asks for in dir, saying each step as it starts:
// writing, commit, push, pr or pull.
func (c *Core) runGit(ctx context.Context, dir, agent string, q gitAsk, say func(string)) (*jsonx.Object, error) {
	s, err := stand(ctx, dir)
	if err != nil {
		return nil, err
	}
	c.gits.mu.Lock()
	busy := c.gits.busy[s.root]
	c.gits.busy[s.root] = true
	c.gits.mu.Unlock()
	if busy {
		return nil, problem("busy", "another git action is running here")
	}
	defer func() {
		c.gits.mu.Lock()
		delete(c.gits.busy, s.root)
		c.gits.mu.Unlock()
	}()
	if q.Branch != s.branch {
		return nil, problem("branch_changed", "the folder is on %s now", s.branch)
	}
	steps := gitSteps[q.Do]
	if s.branch == "" && !q.NewBranch && q.Do != "commit" {
		return nil, problem("detached", "no branch is checked out")
	}
	if s.remote == "" && q.Do != "commit" {
		return nil, problem("no_remote", "the repository has no remote")
	}
	if s.behind > 0 && slices.Contains(steps, "push") && !q.NewBranch {
		return nil, problem("behind", "the remote branch has commits this one lacks")
	}
	out := jsonx.NewObject()
	name := ""
	if slices.Contains(steps, "commit") {
		say("writing")
		words, err := c.stage(ctx, s, agent, q)
		if err != nil {
			return nil, err
		}
		name = words.Branch
		if q.NewBranch {
			if err := c.leaveFor(ctx, s, name); err != nil {
				return nil, err
			}
		}
		say("commit")
		if err := commit(ctx, s.root, words.message(), q.Files); err != nil {
			return nil, err
		}
		out.Set("subject", words.Subject)
	} else if q.NewBranch {
		if err := c.leaveFor(ctx, s, slug(ask(ctx, s.root, "log", "-1", "--format=%s"))); err != nil {
			return nil, err
		}
	}
	if s, err = stand(ctx, dir); err != nil {
		return nil, err
	}
	out.Set("branch", s.branch)
	for _, step := range steps {
		switch step {
		case "push":
			if q.Do == "pr" && s.published && s.ahead == 0 {
				continue // it is all there
			}
			say(step)
			if err := push(ctx, s); err != nil {
				return nil, err
			}
		case "pr":
			url, err := c.openPR(ctx, dir, agent, say)
			if err != nil {
				return nil, err
			}
			out.Set("url", url)
		case "pull":
			say(step)
			if _, err := act(ctx, s.root, "", "git", "pull", "--ff-only", "--quiet", s.remote, s.branch); err != nil {
				return nil, err
			}
		}
	}
	return out, nil
}

// leaveFor makes a new branch named like name from here and goes on it.
func (c *Core) leaveFor(ctx context.Context, s *standing, name string) error {
	if name == "" {
		name = "changes"
	}
	free := name
	for i := 2; hasRef(ctx, s.root, "refs/heads/"+free) || s.remote != "" && hasRef(ctx, s.root, "refs/remotes/"+s.remote+"/"+free); i++ {
		free = name + "-" + strconv.Itoa(i)
	}
	if _, err := act(ctx, s.root, "", "git", "switch", "--quiet", "--no-track", "-c", free); err != nil {
		return err
	}
	if s.branch != "" && s.branch != s.def {
		_, _ = act(ctx, s.root, "", "git", "config", "branch."+free+".gh-merge-base", s.branch)
	}
	return nil
}

// stage puts the changes to commit in the index and finds their words.
func (c *Core) stage(ctx context.Context, s *standing, agent string, q gitAsk) (words, error) {
	args, in := []string{"add", "-A"}, ""
	diff := []string{"diff", "--cached", "--no-ext-diff", "--no-textconv", "--no-color"}
	if len(q.Files) > 0 {
		in = strings.Join(q.Files, "\x00")
		args = append(args, "--pathspec-from-file=-", "--pathspec-file-nul")
	}
	if _, err := act(ctx, s.root, in, "git", args...); err != nil {
		return words{}, err
	}
	only := []string{}
	if len(q.Files) > 0 {
		only = append(only, "--")
		for _, f := range q.Files {
			only = append(only, ":(literal)"+f)
		}
	}
	names := ask(ctx, s.root, slices.Concat(diff, []string{"--name-only"}, only)...)
	if names == "" {
		return words{}, problem("nothing", "there is nothing to commit")
	}
	if m := strings.TrimSpace(q.Message); m != "" {
		subject, body, _ := strings.Cut(m, "\n")
		return words{Subject: strings.TrimSpace(subject), Body: strings.TrimSpace(body), Branch: slug(subject)}, nil
	}
	stat := ask(ctx, s.root, slices.Concat(diff, []string{"--stat=120"}, only)...)
	return c.commitWords(ctx, agent, s, strings.Split(names, "\n"), stat, ask(ctx, s.root, slices.Concat(diff, only)...)), nil
}

func commit(ctx context.Context, root, message string, files []string) error {
	// The message from a file of its own: standard input is the names'.
	f, err := os.CreateTemp("", "alma-commit-*")
	if err != nil {
		return err
	}
	defer os.Remove(f.Name())
	_, err = f.WriteString(message)
	if err = errors.Join(err, f.Close()); err != nil {
		return err
	}
	args := []string{"commit", "--quiet", "--cleanup=whitespace", "-F", f.Name()}
	if len(files) > 0 {
		// Only these: what else was staged stays so.
		args = append(args, "--only", "--pathspec-from-file=-", "--pathspec-file-nul")
	}
	_, err = act(ctx, root, strings.Join(files, "\x00"), "git", args...)
	return err
}

func push(ctx context.Context, s *standing) error {
	args := []string{"push", "--quiet"}
	if ask(ctx, s.root, "config", "--get", "branch."+s.branch+".merge") != "refs/heads/"+s.branch || !s.published {
		// Following its own branch, it no longer says what it was started from.
		if from := startedFrom(ctx, s.root, s.branch); from != "" {
			_, _ = act(ctx, s.root, "", "git", "config", "branch."+s.branch+".gh-merge-base", from)
		}
		args = append(args, "-u")
	}
	_, err := act(ctx, s.root, "", "git", append(args, s.remote, "refs/heads/"+s.branch+":refs/heads/"+s.branch)...)
	return err
}

// openPR opens the branch's pull request; its address. One that is open
// already is that.
func (c *Core) openPR(ctx context.Context, dir, agent string, say func(string)) (string, error) {
	s, err := stand(ctx, dir)
	if err != nil {
		return "", err
	}
	if s.onDefault() || s.base == "" || s.base == s.branch {
		return "", problem("on_default", "a pull request needs a branch of its own")
	}
	if pr := c.svc.PROf(ctx, dir, true); pr != nil && pr.Val("state") == "OPEN" {
		url, _ := pr.Val("url").(string)
		return url, nil
	}
	if s.overBase == 0 {
		return "", problem("nothing_new", "%s has everything already", s.base)
	}
	say("writing")
	title, text := c.prWords(ctx, agent, s)
	say("pr")
	args := []string{"pr", "create", "--base", s.base, "--head", s.branch, "--title", title, "--body-file", "-"}
	if repo := prRepo(ctx, dir); repo != "" {
		args = append(args, "-R", repo)
	}
	out, err := act(ctx, s.root, text, "gh", args...)
	c.svc.PROf(ctx, dir, true)
	if err != nil {
		var p *gitProblem
		if errors.As(err, &p) && strings.Contains(p.Message, "gh auth login") {
			p.Code = "gh_login"
		}
		return "", err
	}
	lines := strings.Fields(out)
	if len(lines) == 0 {
		return "", nil
	}
	return lines[len(lines)-1], nil
}

// gitPR is GET /api/git/pr?pane=: the pull request of the pane's branch.
func (c *Core) gitPR(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	dir := c.paneFolder(w, r)
	if dir == "" {
		return nil
	}
	pr, err := c.svc.PRView(r.Context(), dir)
	if err != nil {
		sayProblem(w, r, err)
		return nil
	}
	httpx.JSON(w, r, http.StatusOK, pr)
	return nil
}

// gitPRReady is POST /api/git/pr/ready {pane}: out of draft.
func (c *Core) gitPRReady(w http.ResponseWriter, r *http.Request, body []byte, _ bool) error {
	var q struct{ Pane string }
	_ = json.Unmarshal(body, &q)
	_, dir := c.pane(q.Pane)
	if dir == "" {
		httpx.Error(w, r, http.StatusNotFound, "no such pane")
		return nil
	}
	if err := c.svc.PRReady(r.Context(), dir); err != nil {
		sayProblem(w, r, err)
		return nil
	}
	o := jsonx.NewObject()
	o.Set("ok", true)
	httpx.JSON(w, r, http.StatusOK, o)
	return nil
}
