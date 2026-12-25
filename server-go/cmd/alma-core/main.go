// Command alma-core is the coding-only Alma server: Herdr Core's agents over
// HTTP and WebSocket on this computer, with leads and swarms, and nothing else.
//
// With `lead` or `swarm` first it is the command line those are driven by.
//
//	ALMA_PORT      the port (23011)
//	ALMA_DATA_DIR  where leads, swarms and chat state are kept
package main

import (
	"context"
	"errors"
	"flag"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"path/filepath"
	"runtime/debug"
	"slices"
	"strconv"
	"strings"
	"syscall"
	"time"

	"github.com/yetone/alma/server-go/internal/cli"
	"github.com/yetone/alma/server-go/internal/core"
)

const defaultPort = 23011

var buildVersion = "dev"

func main() {
	if os.Getenv("GOGC") == "" {
		debug.SetGCPercent(40) // small and quiet beats a few milliseconds of collecting
	}
	if os.Getenv("GOMEMLIMIT") == "" {
		debug.SetMemoryLimit(128 << 20)
	}
	port := defaultPort
	if p, err := strconv.Atoi(os.Getenv("ALMA_PORT")); err == nil && p > 0 {
		port = p
	}
	if cli.Is(os.Args[1:]) {
		os.Exit(cli.Run(os.Args[1:], cli.Env{
			Getenv: os.Getenv, Stdin: os.Stdin, Out: os.Stdout, Err: os.Stderr,
			Base: "http://127.0.0.1:" + strconv.Itoa(port),
		}))
	}
	dir := os.Getenv("ALMA_DATA_DIR")
	if dir == "" {
		base, err := os.UserConfigDir()
		if err != nil {
			log.Fatal(err)
		}
		dir = filepath.Join(base, "alma-code")
	}
	flag.IntVar(&port, "port", port, "port to listen on")
	flag.StringVar(&dir, "data-dir", dir, "data folder")
	parent := flag.Bool("with-parent", false, "stop when standard input closes")
	flag.Parse()
	if err := os.MkdirAll(dir, 0o700); err != nil {
		log.Fatal(err)
	}

	l, err := net.Listen("tcp", net.JoinHostPort("127.0.0.1", strconv.Itoa(port)))
	if err != nil {
		log.Fatalf("[core] %v", err)
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	if *parent {
		// The app holds the other end: it is gone when this ends, crash or not.
		go func() {
			b := make([]byte, 1)
			for {
				if _, err := os.Stdin.Read(b); err != nil {
					stop()
					return
				}
			}
		}()
	}
	addToolDirs()
	c := core.New(core.Options{DataDir: dir, Port: port, Version: buildVersion})
	srv := &http.Server{Handler: c, ReadHeaderTimeout: 10 * time.Second}
	log.Printf("[core] listening on %s", l.Addr())
	if err := c.Serve(ctx, srv, func() error { return srv.Serve(l) }); err != nil && !errors.Is(err, http.ErrServerClosed) {
		log.Fatalf("[core] %v", err)
	}
}

// addToolDirs puts where people's tools are at the end of PATH: an app opened
// from the Finder has only the system's, and git and gh are run from here.
func addToolDirs() {
	home, _ := os.UserHomeDir()
	path := filepath.SplitList(os.Getenv("PATH"))
	for _, d := range []string{"/opt/homebrew/bin", "/usr/local/bin", filepath.Join(home, ".local", "bin")} {
		if !slices.Contains(path, d) {
			path = append(path, d)
		}
	}
	os.Setenv("PATH", strings.Join(path, string(os.PathListSeparator)))
}
