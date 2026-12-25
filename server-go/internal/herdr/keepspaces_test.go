package herdr

import "testing"

// alma-core's projects stay listed with no tab, so closing a session's last
// one opens no terminal in its place.
func TestKeepSpacesOpensNoTerminal(t *testing.T) {
	snap := obj("tabs", []any{obj("tab_id", "t1", "workspace_id", "w1")})
	if KeepWorkspaceParams(snap, "t1", "") == nil {
		t.Fatal("without KeepSpaces a terminal keeps the workspace")
	}
	KeepSpaces = true
	defer func() { KeepSpaces = false }()
	if got := KeepWorkspaceParams(snap, "t1", ""); got != nil {
		t.Fatalf("opened %v", got)
	}
}
