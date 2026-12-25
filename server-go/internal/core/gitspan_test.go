package core

import (
	"context"
	"net/url"
	"testing"
)

func TestSpans(t *testing.T) {
	b, ctx := newGitBox(t), context.Background()
	first := b.sh(b.dir, "rev-parse", "HEAD")
	b.sh(b.dir, "switch", "-qc", "fix")
	b.put("app/b.txt", "two\n")
	b.sh(b.dir, "add", ".")
	b.sh(b.dir, "commit", "-qm", "second")
	second := b.sh(b.dir, "rev-parse", "HEAD")
	b.put("app/a.txt", "one\nmore\n")
	b.put("app/new.txt", "x\n")

	files := func(of string) (out string) {
		t.Helper()
		sp, err := b.c.span(ctx, b.dir, url.Values{"of": {of}})
		if err != nil {
			t.Fatalf("%s: %v", of, err)
		}
		list, err := changes(ctx, sp)
		if err != nil {
			t.Fatalf("%s: %v", of, err)
		}
		for _, c := range list {
			out += c.path + " "
		}
		return out
	}
	for of, want := range map[string]string{
		"":                 "a.txt new.txt ",
		"branch":           "a.txt b.txt new.txt ",
		"commit:" + second: "b.txt ",
		"commit:" + first:  "a.txt ", // the first of all
	} {
		if got := files(of); got != want {
			t.Errorf("%q: got %q, want %q", of, got, want)
		}
	}
	for _, of := range []string{"commit:--output=x", "commit:deadbeef", "turn", "else"} {
		if _, err := b.c.span(ctx, b.dir, url.Values{"of": {of}}); err == nil {
			t.Errorf("%q: no error", of)
		}
	}

	if l := spanLog(ctx, b.dir); len(l) != 1 || l[0].subject != "second" || l[0].id != second || l[0].at == 0 {
		t.Errorf("a branch lists its own commits: %+v", l)
	}
	b.sh(b.dir, "stash", "-qu")
	b.sh(b.dir, "switch", "-q", "main")
	if l := spanLog(ctx, b.dir); len(l) != 1 || l[0].subject != "first" {
		t.Errorf("the base lists what it has: %+v", l)
	}
}
