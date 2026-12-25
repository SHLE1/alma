package herdr

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/routetest"
)

func TestTrustKey(t *testing.T) {
	claude := "$ claude\n──────\n Trust this folder?\n /src/app\n Files here can run code without asking.\n ❯ No, exit\n   Yes, I trust this folder\n enter to confirm · esc to cancel"
	codex := "  Folder access\n  /src/app\n  Trust this folder? Codex can read, edit, and run files here. Continue only if you trust these files.\n› 1. Trust and continue\n  2. Back to Agent Command Center\n  enter continue · esc back"
	pi := " Trust project folder?\n /src/app\n This allows pi to load .pi settings.\n → Trust\n   Trust parent folder (/src)\n   Trust (this session only)\n   Do not trust\n ↑↓ navigate  enter select"
	for _, tc := range []struct {
		name, screen string
		once         bool
		key          string
		asks         bool
	}{
		{"claude starts on No", claude, false, "down", true},
		{"claude on Yes", strings.NewReplacer("❯ No", "  No", "  Yes", "❯ Yes").Replace(claude), false, "enter", true},
		{"codex", codex, false, "enter", true},
		{"pi", pi, false, "enter", true},
		{"pi at home, this session only", pi, true, "down", true},
		{"claude in a worktree", strings.Replace(claude, "this folder?", "this repository?", 1), false, "down", true},
		{"unknown rows are left", "Trust this folder?\n❯ Maybe\n  Later", false, "", true},
		{"a command to allow", "Do you want to proceed?\n❯ 1. Yes\n  2. No", false, "", false},
		{"answered, box up", "Trust this folder?\n\nWelcome", false, "", false},
	} {
		if key, asks := trustKey(tc.screen, tc.once); key != tc.key || asks != tc.asks {
			t.Errorf("%s: %q %v, want %q %v", tc.name, key, asks, tc.key, tc.asks)
		}
	}
}

// The question is answered and the message goes out, with no one asked. A
// server that doesn't answer for the person still holds the message.
func TestLaunchTrustsTheChosenFolder(t *testing.T) {
	for _, trust := range []bool{true, false} {
		row, gone := 0, false
		f := &launchFake{}
		f.reply = func(method string, p *jsonx.Object, n int) (any, *RPCError) {
			switch method {
			case "tab.create":
				return tabMade("p9"), nil
			case "pane.read":
				text := "Trust this folder?\n❯ No, exit\n  Yes, I trust this folder"
				if gone {
					text = "Welcome\n────\n❯ \n────"
				} else if row == 1 {
					text = "Trust this folder?\n  No, exit\n❯ Yes, I trust this folder"
				}
				return obj("read", obj("text", text)), nil
			case "pane.send_keys":
				if strings.Contains(js(p), "down") {
					row++
				} else if row != 1 {
					t.Error("Enter on No")
				} else {
					gone = true
				}
			case "agent.prompt":
				if !gone {
					return nil, &RPCError{Code: "agent_blocked", Message: "blocked"}
				}
			}
			return jsonx.NewObject(), nil
		}
		reg, s := launchSetup(t, f)
		s.TrustFolders = trust
		want := `{"state":"done","pane_id":"p9"}`
		if !trust {
			want = `{"state":"done","pane_id":"p9","held":true}`
		}
		wantJSON(t, routetest.Obj(t, reg, "POST", "/api/herdr/launch", `{"id":"T1","workspace_id":"w1","agent":"claude","prompt":"hi"}`, 200), want)
		if gone != trust {
			t.Errorf("trust %v, answered %v\n%s", trust, gone, f.log())
		}
	}
}

func TestWorktreeHome(t *testing.T) {
	d := t.TempDir()
	if err := os.WriteFile(filepath.Join(d, ".git"), []byte("gitdir: /src/app/.git/worktrees/x\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if got := worktreeHome(d); got != filepath.FromSlash("/src/app") {
		t.Fatal(got)
	}
	if got := worktreeHome(t.TempDir()); got != "" {
		t.Fatal(got)
	}
}
