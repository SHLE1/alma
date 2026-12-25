package herdr

import (
	"os"
	"runtime"

	"github.com/yetone/alma/server-go/internal/acpsession"
	"github.com/yetone/alma/server-go/internal/providers"
	"github.com/yetone/alma/server-go/internal/workspaces"
)

// The tests run with the full app's parts, as server/herdrparts.go sets them.
func init() {
	ProviderRow = providers.ByID
	RemoteHostOf = workspaces.RemoteHost
	WslFolderHere = workspaces.WslFolderHere
	ParseFetchURL = providers.ParseFetchURL
	AgentPath = func(goos, home string, getenv func(string) string, environ func() []string) (key, value, agy string) {
		h := acpsession.Host{GOOS: goos, Home: home, Getenv: getenv, Environ: environ}
		key, value = h.AugmentedAcpPath()
		return key, value, h.DefaultAgyBinaryPath()
	}
	AgyCli = func(home, path string) string {
		h := acpsession.Host{GOOS: runtime.GOOS, Home: home, Getenv: os.Getenv, Environ: os.Environ}
		return h.ResolveAgyCliPath(path, map[string]string{"AGY_BIN": os.Getenv("AGY_BIN")})
	}
	FolderTree = workspaces.TreeAt
	FilePreview = workspaces.PreviewErr
	ErrIsDir = workspaces.ErrIsDir
	MaxBytesParam = workspaces.MaxBytesParam
}
