// Package core is the coding-only Alma server: the agents in Herdr Core,
// their chats, screens and files, and the leads and swarms that split work
// among them. It has no database, no model providers and no child process.
package core

import (
	"bytes"
	"context"
	"errors"
	"log"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"strconv"
	"sync"
	"time"

	"github.com/coder/websocket"
	"github.com/yetone/alma/server-go/internal/herdr"
	"github.com/yetone/alma/server-go/internal/herdrtranscript"
	"github.com/yetone/alma/server-go/internal/httpx"
	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/lead"
	"github.com/yetone/alma/server-go/internal/originguard"
	"github.com/yetone/alma/server-go/internal/router"
	"github.com/yetone/alma/server-go/internal/swarm"
	"github.com/yetone/alma/server-go/internal/worktreedir"
)

// Options is what a Core is made with.
type Options struct {
	DataDir string
	Port    int
	Version string
	// Runtime is herdr's options (tests give a fake herdr).
	Runtime herdr.RuntimeOptions
}

// Core is the server.
type Core struct {
	o      Options
	reg    *router.Registry
	svc    *herdr.Service
	rt     *herdr.Runtime
	leads  *lead.Service
	swarms *swarm.Service
	prefs  *prefs
	gits   gitState
	names  fileNames

	mu    sync.Mutex
	socks map[*socket]bool // the open /ws/herdr sockets
}

// screenBuffered is how much of a screen may wait for a slow client.
const screenBuffered = 1 << 20

// New builds the server; nothing runs until Start.
func New(o Options) *Core {
	c := &Core{o: o, reg: router.New(""), socks: map[*socket]bool{}, prefs: openPrefs(filepath.Join(o.DataDir, "prefs.json"))}
	ro := o.Runtime
	ro.DataDir = filepath.Join(o.DataDir, "herdr")
	if ro.Getenv == nil {
		ro.Getenv = os.Getenv
	}
	if ro.Home == "" {
		ro.Home, _ = os.UserHomeDir()
	}
	if ro.SummarizeTurn == nil {
		// No model names a turn here: what the user asked does.
		ro.SummarizeTurn = func(_ string, done func(string, error)) { done(".", nil) }
	}
	if ro.Session == "" {
		ro.Session = ro.Getenv("ALMA_HERDR_SESSION")
	}
	if ro.Hub.Home == "" {
		ro.Hub.Home = ro.Home
	}
	if ro.Checkpoints == nil {
		ro.Checkpoints = herdr.NewCheckpoints(filepath.Join(ro.DataDir, "checkpoints"), nil, nil)
	}
	if ro.WorktreesDir == nil {
		ro.WorktreesDir = func() string { return worktreedir.Override(c.prefs.get().WorktreesDir) }
	}
	c.svc = &herdr.Service{DataDir: o.DataDir, TrustFolders: true, PreferredAgent: func() string { return c.prefs.get().Agent }}
	ro.Muted = c.svc.Muted
	c.o.Runtime = ro
	rt := herdr.NewRuntime(ro)
	c.rt = rt

	herdrtranscript.SetLenient(true)
	herdrtranscript.KeepScansIn(filepath.Join(ro.DataDir, "scans"))

	host, _ := os.Hostname()
	svc := c.svc
	svc.Runtime = rt
	svc.RPC = rt.PhoneRPC()
	svc.PaneCwd = rt.PaneCwd()
	svc.Transcript = rt.TranscriptFor()
	svc.MutesChanged = herdr.RuntimeMutes
	svc.PinsChanged = rt.RuntimePins()
	svc.GroupsChanged = rt.RuntimeGroups()
	svc.Hub = rt.RuntimeHub(herdr.RuntimeHubOptions{Host: func() any { return host }})
	svc.SweepSleep = func() { rt.Sweeper.Sweep() }

	c.swarms = swarm.New(swarm.Options{
		Dir:     filepath.Join(o.DataDir, "swarms"),
		Host:    func() swarm.Host { return swarmHost{rt, svc} },
		Changed: func(id string) { c.broadcast("swarm_changed", "swarmId", id) },
	})
	svc.Crew = c.swarms.Retire
	c.leads = lead.New(lead.Options{
		File:   filepath.Join(o.DataDir, "leads.json"),
		Host:   &leadHost{c},
		APIURL: func() string { return "http://localhost:" + strconv.Itoa(o.Port) },
	})

	c.swarms.Register(c.reg, herdr.Group)
	c.leads.Register(c.reg, herdr.Group)
	svc.Register(c.reg)
	c.reg.Handle(http.MethodGet, "/api/health", herdr.Group, false, c.health)
	c.registerGit()
	c.registerPrefs()
	c.registerGitRun()
	c.reg.Handle(http.MethodGet, "/api/files/search", herdr.Group, false, c.fileSearch)
	return c
}

// health says which server this is, for a client that finds the port taken.
func (c *Core) health(w http.ResponseWriter, r *http.Request, _ []byte, _ bool) error {
	b := jsonx.NewObject()
	b.Set("status", "ok")
	b.Set("app", "alma-core")
	b.Set("version", c.o.Version)
	b.Set("pid", float64(os.Getpid()))
	httpx.JSON(w, r, http.StatusOK, b)
	return nil
}

// Start reads herdr, and starts an installed Herdr Core that is offline.
func (c *Core) Start() {
	c.rt.Start()
	home, env := c.o.Runtime.Home, c.o.Runtime.Getenv
	herdr.KeepSpaces = true
	if err := writeClaudeSettings(c.o.DataDir, c.o.Port); err != nil {
		log.Printf("[core] claude settings: %v", err)
	}
	go func() {
		if err := installCLI(home, c.o.Port); err != nil {
			log.Printf("[core] command line: %v", err)
		}
		installSkills(home, env)
		herdrtranscript.SyncPiLiveExtensions(true, home)
	}()
	if c.rt.Setup == nil || c.o.Runtime.Session != "" || env("ALMA_HERDR_AUTOSTART") == "0" {
		return
	}
	c.rt.EnableSessionRepair()
	go func() {
		online := c.rt.Hub.Check()
		if !online && c.rt.Setup.Binary() != "" {
			c.rt.EnsureOnline()
		} else if _, core := c.rt.Hub.Backends(); online && core {
			c.rt.RepairCoreSession()
		}
	}()
}

// Stop ends the reads and hands queued messages over; the agents go on.
func (c *Core) Stop() {
	c.mu.Lock()
	for s := range c.socks {
		s.cancel()
	}
	c.mu.Unlock()
	c.rt.Stop()
}

// broadcast sends {type, key: value} to every /ws/herdr client.
func (c *Core) broadcast(typ, key string, value any) {
	m := jsonx.NewObject()
	m.Set("type", typ)
	m.Set(key, value)
	raw := jsonx.Marshal(m)
	c.mu.Lock()
	defer c.mu.Unlock()
	for s := range c.socks {
		s.Send(raw)
	}
}

// ServeHTTP answers one request.
func (c *Core) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	if originguard.Refuse(w, r) {
		return // a web page, not a program of this computer
	}
	switch r.URL.Path {
	case "/ws/herdr", "/ws/herdr/chat", "/ws/herdr/screen":
		c.serveSocket(w, r)
		return
	}
	rt := c.reg.Lookup(r)
	if rt == nil {
		httpx.Error(w, r, http.StatusNotFound, "Route not found")
		return
	}
	var body []byte
	var over bool
	if rt.WantBody {
		var err error
		if body, over, err = httpx.ReadBody(r, httpx.BodyLimit); err != nil {
			httpx.Error(w, r, http.StatusBadRequest, "could not read the request")
			return
		}
	}
	if err := rt.Handler(w, r, body, over); errors.Is(err, httpx.ErrDefer) {
		httpx.Error(w, r, http.StatusBadRequest, "unsupported request")
	} else if err != nil {
		log.Printf("[core] %s %s: %v", r.Method, r.URL.Path, err)
	}
}

// selfCall is a request to this server's own routes.
func (c *Core) selfCall(ctx context.Context, method, path string, body *jsonx.Object) (*jsonx.Object, bool) {
	req, err := http.NewRequestWithContext(ctx, method, "http://localhost"+path, bytes.NewReader(jsonx.Marshal(body)))
	if err != nil {
		return nil, false
	}
	req.RequestURI = path
	req.RemoteAddr = "127.0.0.1:0"
	req.Header.Set("Content-Type", "application/json")
	rec := httptest.NewRecorder()
	c.ServeHTTP(rec, req)
	v, err := jsonx.Parse(rec.Body.Bytes())
	if err != nil {
		return nil, false
	}
	return jsonx.AsObject(v)
}

func (c *Core) serveSocket(w http.ResponseWriter, r *http.Request) {
	q, err := url.ParseQuery(r.URL.RawQuery)
	if err != nil {
		httpx.Error(w, r, http.StatusBadRequest, "bad query")
		return
	}
	// Browsers' pages were refused above.
	conn, err := websocket.Accept(w, r, &websocket.AcceptOptions{InsecureSkipVerify: true, CompressionMode: websocket.CompressionDisabled})
	if err != nil {
		return
	}
	conn.SetReadLimit(1 << 20)
	limit := 0
	switch r.URL.Path {
	case "/ws/herdr":
		limit = -1
	case "/ws/herdr/screen":
		limit = screenBuffered
	}
	sock := newSocket(conn, limit)
	defer sock.end()
	var msgs chan string
	var serve func(ctx context.Context)
	switch r.URL.Path {
	case "/ws/herdr":
		c.mu.Lock()
		c.socks[sock] = true
		c.mu.Unlock()
		defer func() {
			c.mu.Lock()
			delete(c.socks, sock)
			c.mu.Unlock()
		}()
		leave := c.rt.JoinEvents(herdr.EventsOptions{
			Deltas:           q.Get("delta") == "1",
			Send:             sock.q.Send,
			Pins:             c.svc.PinnedTabs,
			PinnedWorkspaces: c.svc.PinnedWorkspaces,
			Groups:           c.svc.TabGroups,
		})
		defer leave()
	case "/ws/herdr/chat":
		serve = func(ctx context.Context) { c.svc.ServeChat(ctx, q.Get("pane"), q.Get("from"), chatSocket{sock}) }
	default:
		msgs = make(chan string)
		serve = func(ctx context.Context) { c.svc.ServeScreen(ctx, q.Get("pane"), sock, msgs) }
	}
	if serve != nil {
		sock.wg.Add(1)
		go func() {
			defer sock.wg.Done()
			serve(sock.ctx)
		}()
	}
	sock.keepAlive()
	for {
		typ, data, err := conn.Read(sock.ctx)
		if err != nil {
			return
		}
		if msgs != nil && typ == websocket.MessageText {
			select {
			case msgs <- string(data):
			case <-sock.ctx.Done():
				return
			}
		}
	}
}

// Serve listens until ctx ends.
func (c *Core) Serve(ctx context.Context, srv *http.Server, run func() error) error {
	c.Start()
	done := make(chan error, 1)
	go func() { done <- run() }()
	select {
	case err := <-done:
		c.Stop()
		return err
	case <-ctx.Done():
	}
	stop, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	c.Stop()
	return srv.Shutdown(stop)
}
