package cli

import (
	"cmp"
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
	"time"

	"github.com/yetone/alma/server-go/internal/cliname"
)

func leadUsage() string {
	return strings.ReplaceAll(`Usage: $ lead <command> (this conversation is the lead)
  start [--goal "<text>"]
  stop
  goal "<text>"
  spawn [--agent claude|codex|pi] [--workspace WS] [--cwd DIR] [--new-workspace] [--model M] [--effort E]
        "<title>" ("<brief>" | --file <path|->)
  send <thread> ("<text>" | --file <path|->)
  wait [<thread>…] [--any] [--timeout 9m]
  status [--json]
  read <thread> [--limit 20]
  attach <ref>
  archive <thread> | unarchive <thread>
  handoff --to claude|codex|pi [--workspace WS] [--cwd DIR] [--new-workspace] [--model M] [--effort E] ["<note>"]
  all
<thread> is #n, or a ref: herdr:<pane>.
--lead <ref> names the lead when this is not run in it.`, "$", cliname.Name)
}

// child is a thread as the lead's routes answer it.
type child struct {
	N        int
	Ref      string
	Title    string
	Agent    string
	State    string
	Phase    string
	Archived bool
	// UpdatedAt is in Unix milliseconds.
	UpdatedAt float64
	Report    string
	LastReply string
	PR        *struct {
		Number        int
		State, Checks string
		Draft         bool
	}
	Ask *ask
}

type ask struct {
	Title, Detail, Code string
	Questions           []struct {
		Question string
		Options  []struct{ Label, Description string }
	}
}

// onScreen is the choice a chat's agent waits on.
func (c *cmd) onScreen(ref string) []string {
	pane, ok := strings.CutPrefix(ref, "herdr:")
	if !ok {
		return nil
	}
	var o struct {
		Prompt *struct {
			Question string
			Options  []struct{ Number, Label string }
			Context  struct{ Raw string }
		}
	}
	if c.call("GET", "/api/herdr/pending"+query("pane", pane), nil, &o) != nil || o.Prompt == nil {
		return nil
	}
	var out []string
	for _, s := range []string{o.Prompt.Context.Raw, o.Prompt.Question} {
		if s != "" {
			out = append(out, s)
		}
	}
	for _, x := range o.Prompt.Options {
		out = append(out, x.Number+". "+x.Label)
	}
	return out
}

func (t child) running() bool { return t.State == "working" || t.State == "starting" }

func agentName(a string) string {
	switch a {
	case "claude":
		return "Claude Code"
	case "codex":
		return "Codex"
	}
	return a
}

// stands is where a stopped thread's work is: its pull request, or merged.
func (t child) stands() string {
	p := t.PR
	switch {
	case p == nil && t.Phase == "settled":
		return ", merged"
	case p == nil:
		return ""
	case p.State != "OPEN":
		return fmt.Sprintf(", PR #%d %s", p.Number, strings.ToLower(p.State))
	}
	s := fmt.Sprintf(", PR #%d open", p.Number)
	if p.Draft {
		s = fmt.Sprintf(", PR #%d draft", p.Number)
	}
	switch {
	case t.Phase == "ci_failed":
		s += ", CI still fails"
	case p.Checks == "failure":
		s += ", CI fails"
	case p.Checks == "pending":
		s += ", CI running"
	case p.Checks == "success":
		s += ", CI passed"
	}
	if t.Phase == "merging" {
		s += ", merges by itself"
	}
	return s
}

func ago(ms float64) string {
	d := max(0, time.Since(time.UnixMilli(int64(ms))))
	switch {
	case d < time.Minute:
		return fmt.Sprintf("%ds", int(d.Seconds()))
	case d < time.Hour:
		return fmt.Sprintf("%dm", int(d.Minutes()))
	case d < 24*time.Hour:
		return fmt.Sprintf("%dh", int(d.Hours()))
	}
	return fmt.Sprintf("%dd", int(d.Hours()/24))
}

func (t child) line() string {
	s := fmt.Sprintf("#%d %s — %s · %s%s · %s  (%s)", t.N, t.Title, agentName(t.Agent), words(t.State), t.stands(), ago(t.UpdatedAt), t.Ref)
	if t.Archived {
		s += " [archived]"
	}
	return s
}

func words(state string) string { return strings.ReplaceAll(state, "_", " ") }

// asked is what a thread that needs the user asks, for the lead to pass on.
func (c *cmd) asked(t child) string {
	if t.State != "needs_you" {
		return ""
	}
	var out []string
	if t.Ask == nil {
		out = c.onScreen(t.Ref)
		t.Ask = &ask{}
	}
	for _, s := range []string{t.Ask.Title, t.Ask.Detail, t.Ask.Code} {
		if s != "" {
			out = append(out, s)
		}
	}
	for _, q := range t.Ask.Questions {
		if q.Question != "" {
			out = append(out, q.Question)
		}
		for i, o := range q.Options {
			s := fmt.Sprintf("%d. %s", i+1, o.Label)
			if o.Description != "" {
				s += " — " + strings.ReplaceAll(o.Description, "\n", " ")
			}
			out = append(out, s)
		}
	}
	if len(out) == 0 {
		return ""
	}
	return "Asks the user:\n" + indent(strings.Join(out, "\n"))
}

func (c *cmd) lead() error {
	f := c.args
	sub := f.shift()
	self := ""
	if p := c.pane(); p != "" {
		self = "herdr:" + p
	}
	lead, ok := f.take("--lead")
	if !ok {
		lead = self
	}
	switch sub {
	case "", "help", "--help", "-h":
		c.say("%s", leadUsage())
		return nil
	case "start", "stop", "goal", "spawn", "status", "attach":
		if lead == "" {
			return fail("run `%s lead` in an agent's chat, or pass --lead <ref>.", cliname.Name)
		}
	}
	switch sub {
	case "start":
		var o struct{ Title, Ref, Goal string }
		if err := c.call("POST", "/api/lead/start", body{"ref": lead, "self": true}.flag(f, "--goal", "goal"), &o); err != nil {
			return err
		}
		c.say("Leading: %s (%s)", o.Title, o.Ref)
		if o.Goal != "" {
			c.say("Goal: %s", o.Goal)
		}
	case "stop":
		if err := c.call("POST", "/api/lead/stop", body{"ref": lead, "self": true}, nil); err != nil {
			return err
		}
		c.say("Lead mode off.")
	case "goal":
		goal, err := c.text()
		if err != nil {
			return err
		}
		if err := c.call("POST", "/api/lead/goal", body{"ref": lead, "goal": goal}, nil); err != nil {
			return err
		}
		c.say("Goal: %s", goal)
	case "spawn":
		b := c.place(body{"lead": lead}).flag(f, "--agent", "agent")
		title := f.title()
		brief, err := c.text()
		if err != nil {
			return err
		}
		if title == "" || strings.TrimSpace(brief) == "" {
			return exit{1, leadUsage()}
		}
		b["title"], b["brief"] = title, brief
		var t child
		if err := c.call("POST", "/api/lead/spawn", b, &t); err != nil {
			return err
		}
		c.say("Started #%d %s — %s (%s)", t.N, t.Title, agentName(t.Agent), t.Ref)
	case "send":
		thread := f.title()
		text, err := c.text()
		if err != nil {
			return err
		}
		if thread == "" || strings.TrimSpace(text) == "" {
			return exit{1, leadUsage()}
		}
		var o struct {
			Warning string
			Steered bool
		}
		if err := c.call("POST", "/api/lead/send", body{"child": thread, "text": text}.put("lead", lead), &o); err != nil {
			return err
		}
		if o.Warning != "" {
			fmt.Fprintln(c.Err, o.Warning)
		}
		if o.Steered {
			c.say("Sent to %s (it was mid-turn: it reads this now).", thread)
		} else {
			c.say("Sent to %s.", thread)
		}
	case "wait":
		return c.leadWait(lead)
	case "status":
		if f.has("--json") {
			var raw any
			if err := c.call("GET", "/api/lead/status"+query("ref", lead), nil, &raw); err != nil {
				return err
			}
			out, err := json.MarshalIndent(raw, "", "  ")
			c.say("%s", out)
			return err
		}
		var o struct {
			Lead struct {
				Title, Goal string
				Active      bool
			}
			Children []child
		}
		if err := c.call("GET", "/api/lead/status"+query("ref", lead), nil, &o); err != nil {
			return err
		}
		c.say("%s", o.Lead.Title)
		if o.Lead.Goal != "" {
			c.say("Goal: %s", o.Lead.Goal)
		}
		if len(o.Children) == 0 {
			c.say("No threads yet (%s lead spawn).", cliname.Name)
		}
		for _, t := range o.Children {
			c.say("%s", t.line())
			if a := c.asked(t); a != "" {
				c.say("%s", indent(a))
			}
		}
	case "read":
		limit, _ := f.take("--limit")
		thread := f.shift()
		if thread == "" {
			return exit{1, leadUsage()}
		}
		var o struct{ Title, Ref, State, Text string }
		if err := c.call("GET", "/api/lead/read"+query("child", thread, "limit", limit, "lead", lead), nil, &o); err != nil {
			return err
		}
		if o.Text == "" {
			o.Text = "(no messages)"
		}
		c.say("%s (%s) · %s\n\n%s", o.Title, o.Ref, words(o.State), o.Text)
	case "attach":
		var t child
		if err := c.call("POST", "/api/lead/attach", body{"lead": lead, "child": f.shift()}, &t); err != nil {
			return err
		}
		c.say("Attached #%d %s — %s (%s)", t.N, t.Title, agentName(t.Agent), t.Ref)
	case "archive", "unarchive":
		var t child
		if err := c.call("POST", "/api/lead/archive", body{"child": f.shift(), "archived": sub == "archive"}.put("lead", lead), &t); err != nil {
			return err
		}
		if sub == "archive" {
			c.say("Archived #%d %s", t.N, t.Title)
		} else {
			c.say("Restored #%d %s", t.N, t.Title)
		}
	case "handoff":
		from, ok := f.take("--from")
		if !ok {
			from = self
		}
		if from == "" {
			return fail("run `%s lead handoff` in the conversation to hand off, or pass --from <ref>.", cliname.Name)
		}
		to := c.place(body{}).flag(f, "--to", "agent")
		if to["agent"] == nil {
			return exit{1, leadUsage()}
		}
		note, err := c.text()
		if err != nil {
			return err
		}
		var o struct{ Target child }
		if err := c.call("POST", "/api/lead/handoff", body{"from": from, "to": to, "note": note}, &o); err != nil {
			return err
		}
		c.say("Handed off to %s: %s (%s)", agentName(o.Target.Agent), o.Target.Title, o.Target.Ref)
	case "all":
		var o struct {
			Leads []struct {
				Title, Ref string
				Counts     struct {
					Total, Working int
					NeedsYou       int `json:"needs_you"`
				}
			}
		}
		if err := c.call(http.MethodGet, "/api/lead/all", nil, &o); err != nil {
			return err
		}
		if len(o.Leads) == 0 {
			c.say("No leads.")
		}
		for _, l := range o.Leads {
			c.say("%s — %d threads, %d working, %d need you  (%s)", l.Title, l.Counts.Total, l.Counts.Working, l.Counts.NeedsYou, l.Ref)
		}
	default:
		return exit{1, "Unknown: " + cliname.Name + " lead " + sub + "\n\n" + leadUsage()}
	}
	return nil
}

// place reads where a new chat goes and what runs in it.
func (c *cmd) place(b body) body {
	f := c.args
	cwd, _ := f.take("--cwd")
	b.put("cwd", absolute(cwd)).flag(f, "--workspace", "workspace").flag(f, "--model", "model").flag(f, "--effort", "effort")
	if f.has("--new-workspace") {
		b["newWorkspace"] = true
	}
	return b
}

func (c *cmd) leadWait(lead string) error {
	f := c.args
	total := 9 * time.Minute
	if v, ok := f.take("--timeout"); ok {
		d, err := span(v)
		if err != nil {
			return err
		}
		total = d
	}
	anyOne := f.has("--any")
	deadline := time.Now().Add(total)
	children := append([]string{}, f.rest...)
	var o struct {
		TimedOut bool
		Children []child
	}
	for {
		left := min(max(time.Until(deadline), time.Second), 280*time.Second)
		o.TimedOut, o.Children = false, nil
		if err := c.call("POST", "/api/lead/wait", body{"children": children, "any": anyOne, "timeoutMs": left.Milliseconds()}.put("lead", lead), &o); err != nil {
			return err
		}
		if !o.TimedOut || time.Until(deadline) <= time.Second {
			break
		}
	}
	if len(o.Children) == 0 {
		c.say("No thread is running.")
		return nil
	}
	var still []string
	for _, t := range o.Children {
		c.say("%s", t.line())
		if t.running() {
			still = append(still, fmt.Sprintf("#%d", t.N))
		} else if said := cmp.Or(t.Report, t.LastReply); said != "" {
			c.say("%s", indent(said))
		}
		if a := c.asked(t); a != "" {
			c.say("%s", indent(a))
		}
	}
	if o.TimedOut {
		c.say("(timed out; still running: %s)", strings.Join(still, " "))
		return exit{2, ""}
	}
	return nil
}
