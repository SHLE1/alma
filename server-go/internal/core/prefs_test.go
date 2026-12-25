package core

import (
	"os"
	"path/filepath"
	"testing"
)

func TestPrefsKeepWhatIsSet(t *testing.T) {
	file := filepath.Join(t.TempDir(), "prefs.json")
	p := openPrefs(file)
	if got := p.get(); got.Permission != "ask" || got.Notify != "banner" || got.Agent != "" {
		t.Fatalf("defaults: %+v", got)
	}
	for _, patch := range []string{
		`{"agent":"codex","models":{"claude":{"model":"opus","effort":"high"},"codex":{"model":"x"}}}`,
		`{"keys":{"new":"mod+t","search":""}}`,
		`{"models":{"codex":null},"keys":{"new":null}}`,
	} {
		if _, err := p.set([]byte(patch)); err != nil {
			t.Fatalf("%s: %v", patch, err)
		}
	}
	got := openPrefs(file).get()
	if got.Agent != "codex" || len(got.Models) != 1 || got.Models["claude"] != (ModelPick{"opus", "high"}) {
		t.Errorf("read back %+v", got)
	}
	if k, has := got.Keys["search"]; len(got.Keys) != 1 || !has || k != "" {
		t.Errorf("a shortcut taken away is kept as none: %v", got.Keys)
	}
}

func TestPrefsRefuseWhatNothingUnderstands(t *testing.T) {
	file := filepath.Join(t.TempDir(), "prefs.json")
	p := openPrefs(file)
	for _, patch := range []string{`[]`, `{"agent":"nobody"}`, `{"permission":"yolo"}`, `{"notify":true}`, `{"worktrees_dir":"here"}`} {
		if _, err := p.set([]byte(patch)); err == nil {
			t.Errorf("%s was taken", patch)
		}
	}
	if _, err := os.Stat(file); err == nil {
		t.Error("a refused change was written")
	}
	// One bad field of a file edited by hand doesn't cost the others.
	if err := os.WriteFile(file, []byte(`{"agent":"pi","permission":"yolo"}`), 0o600); err != nil {
		t.Fatal(err)
	}
	if got := openPrefs(file).get(); got.Agent != "pi" || got.Permission != "ask" {
		t.Errorf("read %+v", got)
	}
}
