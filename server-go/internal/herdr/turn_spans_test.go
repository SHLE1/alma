package herdr

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/yetone/alma/server-go/internal/herdrtranscript"
)

func TestTurnSpans(t *testing.T) {
	at := func(v float64) *float64 { return &v }
	list := []Checkpoint{{10, "a"}, {20, "b"}, {25, "b+hand"}, {30, "b+hand"}, {40, "c"}, {50, "c"}, {60, "c"}}
	points := []RewindPoint{
		{ID: "1", ActivityBefore: at(5), ActivityAfter: at(12), ActivityLast: at(18)},
		{ID: "2", ActivityBefore: at(18), ActivityAfter: at(32), ActivityLast: at(38)},
		{ID: "says", ActivityBefore: at(38), ActivityAfter: at(52), ActivityLast: at(58)},
	}
	now := func() string { return "now" }
	show := func(l []TurnSpan) (out string) {
		for _, s := range l {
			out += s.ID + ":" + s.From + ">" + s.To + " "
		}
		return out
	}
	if got := show(turnSpans(points, list, false, now)); got != "1:a>b 2:b+hand>c " {
		t.Error(got)
	}
	// A turn still going ends where the tree is now; so does one whose end was missed.
	if got := show(turnSpans(points, list, true, now)); got != "1:a>b 2:b+hand>c says:c>now " {
		t.Error(got)
	}
	if got := show(turnSpans(points[:2], list[:4], false, now)); got != "1:a>b 2:b+hand>now " {
		t.Error(got)
	}
	// Before its first activity too, once it works.
	if got := show(turnSpans([]RewindPoint{{ID: "1", ActivityBefore: at(5)}}, list[:1], true, now)); got != "1:a>now " {
		t.Error(got)
	}
}

func TestTurnTreesAreReadable(t *testing.T) {
	dir, ctx := t.TempDir(), context.Background()
	run := func(env []string, args ...string) string {
		cmd := exec.Command("git", append([]string{"-c", "user.name=t", "-c", "user.email=t@example.com"}, args...)...)
		cmd.Dir, cmd.Env = dir, append(os.Environ(), env...)
		out, err := cmd.CombinedOutput()
		if err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, out)
		}
		return string(out)
	}
	put := func(name, text string) {
		if err := os.WriteFile(filepath.Join(dir, name), []byte(text), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	run(nil, "init", "-q")
	put("a", "1\n")
	run(nil, "add", ".")
	run(nil, "commit", "-qm", "x")
	cps := NewCheckpoints(t.TempDir(), nil, nil)
	from, err := cps.Snapshot(ctx, dir)
	if err != nil || from == nil {
		t.Fatal(from, err)
	}
	put("b", "2\n")
	to, err := cps.Now(ctx, dir)
	if err != nil || to == nil {
		t.Fatal(to, err)
	}
	if n := len(cps.List(ctx, dir)); n != 1 {
		t.Errorf("Now is not kept: %d", n)
	}
	_, env := cps.Git(ctx, dir)
	if got := run(env, "diff", "--name-only", from.Tree, to.Tree); strings.TrimSpace(got) != "b" {
		t.Error(got)
	}
}

func TestRewindPointsKnowWhenATurnStopped(t *testing.T) {
	file := filepath.Join(t.TempDir(), rewindOld+".jsonl")
	writeRows(t, file, rewindClaudeRows...)
	pts, err := RewindPoints(&herdrtranscript.Transcript{Path: file})
	if err != nil || len(pts) != 2 || *pts[0].ActivityLast != isoMs(t, "2026-11-30T10:00:05.000Z") || *pts[1].ActivityLast != isoMs(t, "2026-11-30T10:01:04.000Z") {
		t.Fatal(pts, err)
	}
}
