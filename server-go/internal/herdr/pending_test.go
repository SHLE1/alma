package herdr

import "testing"

func TestClaudeSuggestion(t *testing.T) {
	for _, c := range []struct{ name, screen, want string }{
		{"herdr core", "done\n❯\u00a0\x1b[0;2mrun the tests\x1b[0m\n", "run the tests"},
		{"plain dim", "❯ \x1b[2m提交并开一个 PR\x1b[0m  ", "提交并开一个 PR"},
		{"typed text is no suggestion", "❯ run the tests", ""},
		{"only the last prompt line counts", "❯ \x1b[2mold\x1b[0m\n❯ typed", ""},
		{"no prompt line", "building...", ""},
	} {
		if got := claudeSuggestion(c.screen); got != c.want {
			t.Errorf("%s: %q, want %q", c.name, got, c.want)
		}
	}
}
