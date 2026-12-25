package herdr

// A new chat's first message when the agent asks something before it takes
// one (Claude Code's "Trust this folder?"): kept here, and sent once the
// person has answered and the agent's input box is up.

import (
	"regexp"
	"time"

	"github.com/yetone/alma/server-go/internal/jsonx"
)

const (
	holdPoll = 400 * time.Millisecond
	holdFor  = time.Hour
	// holdSettle is how long an agent whose input box isn't known stays
	// clear of questions before it is written to.
	holdSettle = 1500 * time.Millisecond
)

// boxRows are the input boxes held messages wait for: the prompt mark at the
// start of a row, which a dialog's marked choice has too (WaitsOnPerson).
var boxRows = map[string]*regexp.Regexp{
	"claude": regexp.MustCompile(`(?m)^❯(?:[ \x{a0}]|$)`),
	"codex":  regexp.MustCompile(`(?m)^›(?:[ \x{a0}]|$)`),
}

func askedFirst(e *RPCError) bool { return e.Code == "blocked" || e.Code == "agent_blocked" }

// holdPrompt waits for pane's agent to be asked nothing more, then sends
// text. A message that can't be sent any more goes back to the clients.
func (s *Service) holdPrompt(pane, target, agent, text string) {
	why := "timeout"
	gone, clear := 0, time.Duration(0)
	for waited := time.Duration(0); waited < holdFor; waited += holdPoll {
		s.launchSleep(holdPoll)
		got, e := s.launchCall("pane.get", obj("pane_id", pane))
		o, _ := jsonx.AsObject(got)
		p, _ := jsonx.AsObject(val(o, "pane"))
		if name, _ := val(p, "agent").(string); e != nil || name == "" {
			// It quit ("No, exit"): what is left is a shell, not to be written to.
			if gone++; gone >= 3 {
				why = "agent_gone"
				break
			}
			continue
		}
		gone = 0
		screen, ok := s.launchScreen(pane)
		if !ok || WaitsOnPerson(screen) {
			clear = 0
			continue
		}
		if box := boxRows[agent]; box != nil && !box.MatchString(screen) {
			continue
		}
		if clear += holdPoll; boxRows[agent] == nil && clear < holdSettle {
			continue
		}
		_, e = s.launchCall("agent.prompt", obj("target", target, "text", text))
		if e == nil {
			return
		}
		if !askedFirst(e) && !stillWarming(e) {
			why = e.Message
			break
		}
	}
	s.launchNotify(obj("type", "prompt_unsent", "pane_id", pane, "text", text, "reason", why))
}

func (s *Service) launchScreen(pane string) (string, bool) {
	r, e := s.launchCall("pane.read", obj("pane_id", pane, "source", "visible", "format", "text"))
	if e != nil {
		return "", false
	}
	return paneReadText(r)
}
