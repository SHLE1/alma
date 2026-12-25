package herdr

import (
	"context"
	"errors"
	"slices"
)

// TurnSpan is what the working tree was as the agent began on a message
// and as it stopped: trees of the worktree's shadow repository
// (Checkpoints.Git).
type TurnSpan struct {
	ID, Text, Time string
	From, To       string
}

// ErrNoTurns is a chat whose turns can't be told apart: no transcript, or
// one of a kind that isn't read here.
var ErrNoTurns = errors.New("herdr: no turns to tell apart")

// TurnSpans are the turns of a pane's chat that changed files, oldest
// first. Another agent's edits in the same worktree count too: a snapshot
// is of the whole tree.
func (r *Runtime) TurnSpans(ctx context.Context, pane string) ([]TurnSpan, error) {
	cps := r.o.Checkpoints
	p := r.PaneSession(pane)
	if cps == nil || p == nil || r.Router.remoteAddress(pane) != "" {
		return nil, ErrNoTurns
	}
	cwd := rewindCwd(p)
	r.Transcripts.Prepare(pane)
	t := r.Transcripts.For(pane).Reader(r.Images)
	if t == nil || cwd == "" {
		return nil, ErrNoTurns
	}
	points, err := RewindPoints(t)
	if err != nil {
		return nil, ErrNoTurns
	}
	return turnSpans(points, cps.List(ctx, cwd), r.rewindStatus(pane) == "working", func() string {
		if now, err := cps.Now(ctx, cwd); err == nil && now != nil {
			return now.Tree
		}
		return ""
	}), nil
}

// turnSpans finds each turn's two trees among the snapshots. now is the
// tree as it is, for a last turn that is still going or whose end was
// missed.
func turnSpans(points []RewindPoint, list []Checkpoint, working bool, now func() string) []TurnSpan {
	out := []TurnSpan{}
	for i, p := range points {
		last := i == len(points)-1
		if p.ActivityLast == nil && !(last && working) {
			continue
		}
		after, before := CheckpointWindow(p)
		from := CheckpointFor(list, after, before)
		if from == nil {
			continue
		}
		to := ""
		if !(last && working) {
			// The first snapshot since it stopped: a later one has what
			// was done by hand before the next message.
			var next *float64
			if !last {
				next = points[i+1].ActivityAfter
			}
			if at := slices.IndexFunc(list, func(c Checkpoint) bool {
				return c.At >= *p.ActivityLast && (next == nil || c.At < *next)
			}); at >= 0 {
				to = list[at].Tree
			}
		}
		if to == "" && last {
			to = now()
		}
		if to != "" && to != from.Tree {
			out = append(out, TurnSpan{ID: p.ID, Text: p.Text, Time: p.Time, From: from.Tree, To: to})
		}
	}
	return out
}
