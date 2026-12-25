package server

import (
	"os"
	"runtime"

	"github.com/yetone/alma/server-go/internal/acpsession"
	"github.com/yetone/alma/server-go/internal/herdr"
	"github.com/yetone/alma/server-go/internal/providers"
	"github.com/yetone/alma/server-go/internal/workspaces"
)

// herdr's parts that only the full app has.
func init() {
	herdr.ProviderRow = providers.ByID
	herdr.RemoteHostOf = workspaces.RemoteHost
	herdr.WslFolderHere = workspaces.WslFolderHere
	herdr.ParseFetchURL = providers.ParseFetchURL
	herdr.AgentPath = func(goos, home string, getenv func(string) string, environ func() []string) (key, value, agy string) {
		h := acpsession.Host{GOOS: goos, Home: home, Getenv: getenv, Environ: environ}
		key, value = h.AugmentedAcpPath()
		return key, value, h.DefaultAgyBinaryPath()
	}
	herdr.AgyCli = func(home, path string) string {
		h := acpsession.Host{GOOS: runtime.GOOS, Home: home, Getenv: os.Getenv, Environ: os.Environ}
		return h.ResolveAgyCliPath(path, map[string]string{"AGY_BIN": os.Getenv("AGY_BIN")})
	}
	herdr.FolderTree = workspaces.TreeAt
	herdr.FilePreview = workspaces.PreviewErr
	herdr.ErrIsDir = workspaces.ErrIsDir
	herdr.MaxBytesParam = workspaces.MaxBytesParam
}
