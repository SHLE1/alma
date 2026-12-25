package herdr

// The pull request a folder is on, for alma-core's Git panel: what GET prs
// says of it, all of it, and marking it ready.

import (
	"context"
	"errors"
	"strings"

	"github.com/yetone/alma/server-go/internal/jsonx"
)

// ErrNoPR: the folder's branch has no pull request.
var ErrNoPR = errors.New("no pull request")

const prViewFields = "number,url,title,body,state,isDraft,headRefName,headRefOid,baseRefName,isCrossRepository,mergeable,mergeStateStatus,reviewDecision,statusCheckRollup,additions,deletions,changedFiles"

// withRepo is args for the repository the folder's pull requests are in.
func (c *prCache) withRepo(ctx context.Context, cwd string, args ...string) []string {
	if c.repo != nil {
		if r := c.repo(ctx, cwd); r != "" {
			return append(args, "-R", r)
		}
	}
	return args
}

// UsePRRepo has fn name the repository a folder's pull requests are in, ""
// where gh is to say. Called before the service serves.
func (s *Service) UsePRRepo(fn func(ctx context.Context, cwd string) string) { s.prs.repo = fn }

// PROf is the pull request cwd is on, as GET prs has it, nil for none.
// fresh asks GitHub again.
func (s *Service) PROf(ctx context.Context, cwd string, fresh bool) *jsonx.Object {
	if fresh {
		s.prs.forget(cwd)
	}
	if pr := s.prs.forFolder(ctx, cwd); pr != nil {
		return pr.object()
	}
	return nil
}

// PRView is the folder's pull request with its text, size, checks and the
// ways it may be merged.
func (s *Service) PRView(ctx context.Context, cwd string) (*jsonx.Object, error) {
	c := &s.prs
	c.init()
	branch := c.branchOf(ctx, cwd)
	if branch == "" {
		return nil, ErrNoPR
	}
	out, err := c.run(ctx, "gh", c.withRepo(ctx, cwd, "pr", "view", branch, "--json", prViewFields), cwd)
	if err != nil {
		var e *runError
		if errors.As(err, &e) && !e.enoent && strings.Contains(strings.ToLower(e.stderr), "no pull requests found") {
			return nil, ErrNoPR
		}
		return nil, GhError(err)
	}
	return prView(out, branch, c.mergeWays(ctx, cwd))
}

func prView(text, branch string, ways []any) (*jsonx.Object, error) {
	v, err := jsonx.Parse([]byte(text))
	if err != nil {
		return nil, err
	}
	d, ok := jsonx.AsObject(v)
	if !ok {
		return nil, ErrNoPR
	}
	checks := latestChecks(d.Val("statusCheckRollup"))
	d.Set("statusCheckRollup", checks)
	pr := parsePR(jsonx.MarshalString(d), branch)
	if pr == nil {
		return nil, ErrNoPR
	}
	o := pr.object()
	for _, k := range [][2]string{{"body", "body"}, {"mergeStateStatus", "merge_state"}, {"additions", "add"}, {"deletions", "del"}, {"changedFiles", "files"}} {
		o.Set(k[1], d.Val(k[0]))
	}
	runs := []any{}
	for _, x := range checks {
		if one, ok := jsonx.AsObject(x); ok {
			link, _ := one.Val("detailsUrl").(string)
			if link == "" {
				link, _ = one.Val("targetUrl").(string)
			}
			runs = append(runs, obj("name", checkName(one), "state", checkState(one), "url", link))
		}
	}
	o.Set("runs", runs)
	o.Set("ways", ways)
	return o, nil
}

// mergeWays are the ways the repository lets a pull request be merged, the
// one Merge takes by itself first.
func (c *prCache) mergeWays(ctx context.Context, cwd string) []any {
	args := []string{"repo", "view"}
	if c.repo != nil {
		if r := c.repo(ctx, cwd); r != "" {
			args = append(args, r)
		}
	}
	text, err := c.run(ctx, "gh", append(args, "--json", "squashMergeAllowed,mergeCommitAllowed,rebaseMergeAllowed"), cwd)
	if err != nil {
		return []any{"squash"}
	}
	v, _ := jsonx.Parse([]byte(text))
	repo, _ := jsonx.AsObject(v)
	ways := []any{}
	for _, w := range [][2]string{{"squashMergeAllowed", "squash"}, {"mergeCommitAllowed", "merge"}, {"rebaseMergeAllowed", "rebase"}} {
		if repo == nil || repo.Val(w[0]) != false {
			ways = append(ways, w[1])
		}
	}
	return ways
}

// PRReady takes the folder's pull request out of draft.
func (s *Service) PRReady(ctx context.Context, cwd string) error {
	c := &s.prs
	c.init()
	branch := c.branchOf(ctx, cwd)
	if branch == "" {
		return ErrNoPR
	}
	_, err := c.run(ctx, "gh", c.withRepo(ctx, cwd, "pr", "ready", branch), cwd)
	c.forget(cwd)
	return GhError(err)
}

// GhProblem is why gh could not do something: Code is gh_missing, gh_login
// or gh_failed.
type GhProblem struct{ Code, Message string }

func (e *GhProblem) Error() string { return e.Message }

// GhError reads a failed gh; nil stays nil.
func GhError(err error) error {
	if err == nil {
		return nil
	}
	var e *runError
	if !errors.As(err, &e) {
		return &GhProblem{"gh_failed", err.Error()}
	}
	switch said := strings.TrimSpace(e.stderr); {
	case e.enoent:
		return &GhProblem{"gh_missing", "gh is not installed"}
	case ghAuthRe.MatchString(said):
		return &GhProblem{"gh_login", "gh is not signed in"}
	case said != "":
		return &GhProblem{"gh_failed", said}
	default:
		return &GhProblem{"gh_failed", e.message}
	}
}
