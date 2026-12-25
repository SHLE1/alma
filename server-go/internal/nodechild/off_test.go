package nodechild

import (
	"context"
	"errors"
	"testing"
	"time"
)

// A server that runs without Node never starts one, and nothing waits for it.
func TestOff(t *testing.T) {
	s := New(Config{Node: "/does/not/exist", Off: true, Logf: t.Logf})
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan error, 1)
	go func() { done <- s.Run(ctx) }()
	s.Demand("a test")
	start := time.Now()
	if err := s.Need(ctx, "another"); !errors.Is(err, ErrOff) {
		t.Fatalf("Need = %v, want ErrOff", err)
	}
	if d := time.Since(start); d > time.Second {
		t.Fatalf("waited %v", d)
	}
	if !s.Lazy() || !s.Idle() || s.Starts() != 0 {
		t.Fatalf("lazy %v idle %v starts %d", s.Lazy(), s.Idle(), s.Starts())
	}
	cancel()
	if err := <-done; err != nil {
		t.Fatal(err)
	}
}
