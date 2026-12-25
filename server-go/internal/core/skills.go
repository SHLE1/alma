package core

import (
	_ "embed"
	"fmt"
	"log"
	"os"
	"path/filepath"
	"strconv"
	"strings"

	"github.com/yetone/alma/server-go/internal/cliname"
	"github.com/yetone/alma/server-go/internal/herdr"
)

// The command line and the skills that teach it have names of their own, so
// that they stand beside an installed Alma's.
const (
	cliName        = "alma-code"
	leadSkillName  = "alma-code-lead"
	swarmSkillName = "alma-code-swarm"
	shimMark       = "# written by Alma, which keeps it up to date"
)

//go:embed skills/lead.md
var leadSkill string

//go:embed skills/swarm.md
var swarmSkill string

func init() {
	cliname.Name = cliName
	cliname.SwarmSkill = swarmSkillName
}

// installSkills writes the skills to the agents installed here. ~/.agents is
// left out: its readers have a folder of their own, and would list them twice.
func installSkills(home string, env func(string) string) {
	var dirs []string
	for _, d := range herdr.AgentSkillDirs(home, env) {
		if d != filepath.Join(home, ".agents", "skills") {
			dirs = append(dirs, d)
		}
	}
	for _, s := range [][2]string{{leadSkillName, leadSkill}, {swarmSkillName, swarmSkill}} {
		for _, f := range herdr.InstallManagedSkill(s[0], s[1], dirs) {
			log.Printf("[core] skill written: %s", f)
		}
	}
}

// writeClaudeSettings has the Claude Code sessions started here say their
// replies line by line (herdr/live.go).
func writeClaudeSettings(dir string, port int) error {
	file := filepath.Join(dir, "claude-settings.json")
	hook := fmt.Sprintf(`{"hooks":{"MessageDisplay":[{"hooks":[{"type":"http","url":"http://127.0.0.1:%d/api/herdr/live","timeout":2}]}]}}`, port)
	if err := os.WriteFile(file, []byte(hook+"\n"), 0o600); err != nil {
		return err
	}
	herdr.ClaudeSettings = file
	return nil
}

// installCLI puts alma-code in ~/.local/bin: a script that runs this program,
// wherever the app is now, against this port.
func installCLI(home string, port int) error {
	exe, err := os.Executable()
	if err != nil {
		return err
	}
	file := filepath.Join(home, ".local", "bin", cliName)
	if cur, err := os.ReadFile(file); err == nil && !strings.Contains(string(cur), shimMark) {
		return fmt.Errorf("%s is not Alma's; left as it is", file)
	}
	text := "#!/bin/sh\n" + shimMark + "\n" +
		"ALMA_PORT=${ALMA_PORT:-" + strconv.Itoa(port) + "} exec '" + strings.ReplaceAll(exe, "'", `'\''`) + "' \"$@\"\n"
	if err := os.MkdirAll(filepath.Dir(file), 0o755); err != nil {
		return err
	}
	tmp := file + ".new"
	if err := os.WriteFile(tmp, []byte(text), 0o755); err != nil {
		return err
	}
	return os.Rename(tmp, file)
}
