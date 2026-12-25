package core

import (
	"context"
	"errors"
	"net/http"

	"github.com/yetone/alma/server-go/internal/herdr"
	"github.com/yetone/alma/server-go/internal/jsonx"
	"github.com/yetone/alma/server-go/internal/lead"
)

// ChildAsk is what an agent's screen asks its user (lead.ChildAsker).
func (h *leadHost) ChildAsk(ctx context.Context, p *lead.Ref) (*lead.Ask, error) {
	params := jsonx.NewObject()
	params.Set("pane_id", p.Pane)
	params.Set("source", "visible")
	params.Set("format", "text")
	res, err := h.c.rt.Calls.Call("pane.read", params, 0)
	if err != nil {
		return nil, err
	}
	screen, ok := herdr.ScreenText(res)
	if !ok {
		return nil, errors.New("the screen could not be read")
	}
	c := herdr.ReadChoice(screen)
	if c == nil {
		return nil, nil
	}
	return askOfScreen(c), nil
}

// AnswerChild presses the answers on the agent's screen.
func (h *leadHost) AnswerChild(ctx context.Context, p *lead.Ref, a *lead.Ask, answers []lead.AskAnswer) error {
	if len(answers) != len(a.Questions) || len(answers) == 0 {
		return &lead.Error{Status: http.StatusBadRequest, Msg: "one answer for each question is required"}
	}
	for _, step := range screenSteps(&a.Questions[0], answers[0]) {
		step.Set("pane", p.Pane)
		out, ok := h.c.selfCall(ctx, http.MethodPost, "/api/herdr/answer", step)
		if !ok {
			return &lead.Error{Status: http.StatusBadGateway, Msg: "herdr did not answer"}
		}
		if e, ok := jsonx.AsObject(out.Val("error")); ok {
			if e.Val("code") == "no_prompt" {
				return &lead.Error{Status: http.StatusConflict, Msg: "it no longer waits for this answer"}
			}
			msg, _ := e.Val("message").(string)
			return &lead.Error{Status: http.StatusBadGateway, Msg: msg}
		}
	}
	return nil
}

// ChildPR is the pull request of the folder an agent works in.
func (h *leadHost) ChildPR(ctx context.Context, p *lead.Ref) *jsonx.Object {
	for _, pane := range h.Herdr().Panes() {
		if pane.ID == p.Pane {
			return h.c.svc.FolderPR(ctx, pane.Cwd)
		}
	}
	return nil
}

func askOfScreen(c *herdr.ScreenChoice) *lead.Ask {
	q := lead.AskQuestion{Question: c.Question, Multi: c.Multi}
	for _, o := range c.Options {
		if c.Multi && !o.Box {
			continue
		}
		op := lead.AskOption{Label: o.Label, Checked: o.Checked, Num: o.Num}
		if o.Text {
			op.Kind, q.Custom = "text", true
		}
		q.Options = append(q.Options, op)
	}
	a := &lead.Ask{Source: "screen", Title: c.Title, Detail: c.Detail, Code: c.Code, Questions: []lead.AskQuestion{q}}
	a.ID = lead.ScreenAskID(a)
	return a
}

// screenSteps are the answer calls for one question on a screen: the option;
// or, with check boxes, each one that has to change, then Submit.
func screenSteps(q *lead.AskQuestion, an lead.AskAnswer) []*jsonx.Object {
	pick := func(num int, text string) *jsonx.Object {
		o := jsonx.NewObject()
		o.Set("option", float64(num))
		if text != "" {
			o.Set("text", text)
		}
		return o
	}
	chosen := map[int]bool{}
	for _, n := range an.Selected {
		chosen[n-1] = true
	}
	var steps []*jsonx.Object
	if !q.Multi {
		for i, o := range q.Options {
			if o.Kind == "text" && an.Text != "" {
				return []*jsonx.Object{pick(o.Num, an.Text)}
			}
			if chosen[i] && len(steps) == 0 {
				steps = append(steps, pick(o.Num, ""))
			}
		}
		return steps
	}
	for i, o := range q.Options {
		if o.Kind == "text" {
			if an.Text != "" {
				steps = append(steps, pick(o.Num, an.Text))
			}
			continue
		}
		if chosen[i] != o.Checked {
			steps = append(steps, pick(o.Num, ""))
		}
	}
	submit := jsonx.NewObject()
	submit.Set("submit", true)
	return append(steps, submit)
}
