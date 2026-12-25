package core

import (
	"context"
	"errors"
	"net/http"
	"net/url"
	"regexp"
	"strconv"
	"strings"

	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/isodate"
	"github.com/yetone/alma/server-go/internal/jsonx"
)

// emptyTree is what a first commit is compared to.
const emptyTree = "4b825dc642cb6eb9a060e54bf8d69288fbee4904"

// spanCommits is how many of a branch's commits are listed.
const spanCommits = 100

// span is what changes are of. A request names it with ?of=:
//
//	(none)       what is not committed yet
//	branch       all the branch has over its base, committed or not
//	commit:<id>  one commit
//	turn         the agent's last turn that changed files
//	turn:<id>    the turn that message began
type span struct {
	root string
	from string
	to   string   // "" is the work tree, untracked files too
	env  []string // where git finds from and to, if not in the repository
}

func (s *span) diff(ctx context.Context, args ...string) ([]byte, error) {
	all := []string{"diff", "--no-ext-diff", "--no-textconv", "--no-renames", s.from}
	if s.to != "" {
		all = append(all, s.to)
	}
	// Options may follow the trees, but not the paths.
	return gitIn(ctx, s.env, s.root, append(all, args...)...)
}

func isProblem(err error, code string) bool {
	var p *gitProblem
	return errors.As(err, &p) && p.Code == code
}

var commitID = regexp.MustCompile(`^[0-9a-f]{7,64}$`)

func (c *Core) span(ctx context.Context, dir string, q url.Values) (*span, error) {
	top, err := git(ctx, dir, "rev-parse", "--show-toplevel")
	if err != nil {
		return nil, problem("not_git", "not a git repository")
	}
	s := &span{root: strings.TrimSuffix(string(top), "\n")}
	kind, id, _ := strings.Cut(q.Get("of"), ":")
	switch kind {
	case "":
		s.from = base(ctx, s.root)
	case "branch":
		if s.from = forked(ctx, s.root); s.from == "" {
			s.from = base(ctx, s.root)
		}
	case "commit":
		if !commitID.MatchString(id) || !hasRef(ctx, s.root, id) {
			return nil, problem("no_span", "no such commit")
		}
		if s.from, s.to = id+"^", id; !hasRef(ctx, s.root, s.from) {
			s.from = emptyTree
		}
	case "turn":
		turns, err := c.rt.TurnSpans(ctx, q.Get("pane"))
		if err != nil {
			return nil, problem("no_span", "no such turn")
		}
		for i := len(turns) - 1; i >= 0; i-- {
			if t := turns[i]; id == "" || t.ID == id {
				s.from, s.to = t.From, t.To
				s.root, s.env = c.o.Runtime.Checkpoints.Git(ctx, dir)
				return s, nil
			}
		}
		return nil, problem("no_span", "no such turn")
	default:
		return nil, problem("bad_request", "unknown span")
	}
	return s, nil
}

// forked is the commit the branch left its base at, "" when it has no base.
func forked(ctx context.Context, root string) string {
	s, err := stand(ctx, root)
	if err != nil || s.base == "" {
		return ""
	}
	for _, ref := range []string{"refs/remotes/" + s.remote + "/" + s.base, "refs/heads/" + s.base} {
		if hasRef(ctx, root, ref) {
			return ask(ctx, root, "merge-base", ref, "HEAD")
		}
	}
	return ""
}

// gitSpans is GET /api/git/spans?pane=: the turns and the commits whose
// changes can be looked at, the latest first.
func (c *Core) gitSpans(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	dir := c.paneFolder(w, r)
	if dir == "" {
		return nil
	}
	turns, commits := []any{}, []any{}
	if list, err := c.rt.TurnSpans(r.Context(), r.URL.Query().Get("pane")); err == nil {
		for i := len(list) - 1; i >= 0; i-- {
			o := jsonx.NewObject()
			o.Set("id", list[i].ID)
			o.Set("text", firstLine(list[i].Text))
			if at, ok := isodate.Parse(list[i].Time); ok {
				o.Set("at", at)
			}
			turns = append(turns, o)
		}
	}
	if root := ask(r.Context(), dir, "rev-parse", "--show-toplevel"); root != "" {
		for _, l := range spanLog(r.Context(), root) {
			o := jsonx.NewObject()
			o.Set("id", l.id)
			o.Set("text", l.subject)
			o.Set("at", l.at)
			commits = append(commits, o)
		}
	}
	o := jsonx.NewObject()
	o.Set("turns", turns)
	o.Set("commits", commits)
	httpx.JSON(w, r, http.StatusOK, o)
	return nil
}

type spanCommit struct {
	id, subject string
	at          float64 // ms
}

// spanLog is the branch's own commits; on its base, the latest there are.
func spanLog(ctx context.Context, root string) []spanCommit {
	args := []string{"log", "-z", "--format=%H%x09%ct%x09%s", "-n", strconv.Itoa(spanCommits)}
	if from := forked(ctx, root); from != "" && from != ask(ctx, root, "rev-parse", "HEAD") {
		args = append(args, from+"..HEAD")
	}
	out := []spanCommit{}
	for _, l := range strings.Split(ask(ctx, root, args...), "\x00") {
		if f := strings.SplitN(l, "\t", 3); len(f) == 3 {
			at, _ := strconv.ParseFloat(f[1], 64)
			out = append(out, spanCommit{f[0], f[2], at * 1000})
		}
	}
	return out
}

func firstLine(s string) string {
	s, _, _ = strings.Cut(strings.TrimSpace(s), "\n")
	if r := []rune(s); len(r) > 120 {
		return string(r[:120])
	}
	return s
}
