package cli

import (
	"encoding/json"
	"fmt"
	"slices"
	"strconv"
	"strings"

	"github.com/yetone/alma/server-go/internal/cliname"
)

func swarmUsage() string {
	return strings.ReplaceAll(`Usage: $ swarm <command> (run in an agent's chat)
  add <name> --brief "<everything it needs>" [--n K | --task "…" …] [--agent claude|codex|pi] [--model M]
             [--workspace inherit|share|branch] [--channel C …] [--cwd DIR] [--title "…"]
  post "<text with @name>" [--channel C]
  read [--since N] [--mentions]
  wait [--since N] [--all] [--timeout SECONDS]
  status
  title "<title>"
  plan '<json {goal, tasks, threads}>'
  model <name> <model>
  kill <name>
  channel list | create <name> [--member M …] | subscribe <name> [--member M] | unsubscribe <name> [--member M] | archive <name>`, "$", cliname.Name)
}

func at(names []string) string {
	var b strings.Builder
	for _, n := range names {
		b.WriteString(" @" + n)
	}
	return b.String()
}

func (c *cmd) swarm() error {
	f := c.args
	sub := f.shift()
	if sub == "" || sub == "help" || sub == "--help" || sub == "-h" {
		c.say("%s", swarmUsage())
		return nil
	}
	pane := c.pane()
	if pane == "" {
		return fail("`%s swarm` runs in an agent's chat (neither HERDR_PANE_ID nor HC_TERMINAL_ID is set).", cliname.Name)
	}
	post := func(op string, b body, out any) error {
		b["pane"] = pane
		return c.call("POST", "/api/herdr/swarm/"+op, b, out)
	}
	show := func(op string, kv ...string) error {
		var o struct {
			Text     string
			TimedOut bool
		}
		if err := c.call("GET", "/api/herdr/swarm/"+op+query(append(kv, "pane", pane)...), nil, &o); err != nil {
			return err
		}
		if o.TimedOut && strings.HasPrefix(o.Text, "(") {
			o.Text += " — timed out"
		}
		c.say("%s", o.Text)
		return nil
	}
	words := func() string { return strings.TrimSpace(strings.Join(f.rest, " ")) }
	switch sub {
	case "add":
		b := body{}.flag(f, "--brief", "brief").flag(f, "--agent", "agent").flag(f, "--model", "model").
			flag(f, "--workspace", "workspace").flag(f, "--title", "title")
		cwd, _ := f.take("--cwd")
		b.put("cwd", absolute(cwd))
		if v, ok := f.take("--n"); ok {
			n, err := strconv.Atoi(v)
			if err != nil {
				return fail("--n takes a number")
			}
			b["n"] = n
		}
		if t := f.all("--task"); len(t) > 0 {
			b["tasks"] = t
		}
		if ch := f.all("--channel"); len(ch) > 0 {
			b["channels"] = ch
		}
		b.put("name", f.shift())
		if b["name"] == nil || b["brief"] == nil {
			return exit{1, swarmUsage()}
		}
		var o struct {
			Added        []struct{ Name, Pane string }
			Errors       []string
			Title, Swarm string
		}
		if err := post("add", b, &o); err != nil {
			return err
		}
		for _, a := range o.Added {
			c.say("@%s started (%s)", a.Name, a.Pane)
		}
		for _, e := range o.Errors {
			c.say("Not started: %s", e)
		}
		c.say("Swarm %q (%s)", o.Title, o.Swarm)
	case "post", "say":
		b := body{}.flag(f, "--channel", "channel")
		b["text"] = words()
		if b["text"] == "" {
			return exit{1, swarmUsage()}
		}
		var o struct {
			Post struct {
				Seq int
				To  []string
			}
		}
		if err := post("post", b, &o); err != nil {
			return err
		}
		if len(o.Post.To) == 0 {
			c.say("#%d posted (it names nobody, so nobody is woken)", o.Post.Seq)
		} else {
			c.say("#%d posted →%s", o.Post.Seq, at(o.Post.To))
		}
	case "read":
		since, _ := f.take("--since")
		mentions := ""
		if f.has("--mentions") {
			mentions = "1"
		}
		return show("read", "since", since, "mentions", mentions)
	case "wait":
		since, _ := f.take("--since")
		timeout, _ := f.take("--timeout")
		mentions := ""
		if f.has("--all") {
			mentions = "0"
		}
		return show("wait", "since", since, "mentions", mentions, "timeout", timeout)
	case "status":
		return show("status")
	case "title":
		var o struct{ Title string }
		if err := post("title", body{"title": words()}, &o); err != nil {
			return err
		}
		c.say("Swarm %q", o.Title)
	case "plan":
		var plan any
		if err := json.Unmarshal([]byte(words()), &plan); err != nil {
			return fail("the plan is JSON: %v", err)
		}
		if err := post("plan", body{"plan": plan}, nil); err != nil {
			return err
		}
		c.say("Plan saved")
	case "model":
		name, model := f.shift(), f.shift()
		if err := post("model", body{"name": name, "model": model}, nil); err != nil {
			return err
		}
		c.say("@%s now runs %s", name, model)
	case "kill":
		var o struct{ Killed []string }
		if err := post("kill", body{"name": f.shift()}, &o); err != nil {
			return err
		}
		c.say("Killed%s", at(o.Killed))
	case "channel", "channels":
		members := f.all("--member")
		op := f.shift()
		if op == "" {
			op = "list"
		}
		b := body{"op": op}.put("name", f.shift())
		if len(members) > 0 {
			b["member"], b["members"] = members[0], members
		}
		var o struct {
			Channels []struct {
				Name     string
				Archived bool
			}
			Yours []string
		}
		if err := post("channel", b, &o); err != nil {
			return err
		}
		for _, ch := range o.Channels {
			s := fmt.Sprintf("#%s", ch.Name)
			if ch.Archived {
				s += " (archived)"
			}
			if slices.Contains(o.Yours, ch.Name) {
				s += " ✓"
			}
			c.say("%s", s)
		}
	default:
		return exit{1, swarmUsage()}
	}
	return nil
}
