//! Which model the agent is on, and how hard it thinks.

use super::*;
use crate::agents::{Models, Pick, switch};

impl Ui {
    /// The folder the agent works in: its own settings there count.
    fn folder(&self) -> String {
        match self.current() {
            Some(p) => p.cwd.clone(),
            None => self.workspace(&self.fresh.workspace).map(|w| w.folder.clone()).unwrap_or_default(),
        }
    }

    pub fn load_models(&mut self) {
        let (Some(l), agent) = (self.link.clone(), self.agent().to_owned()) else { return };
        let key = (agent.clone(), self.folder());
        if agent.is_empty() || self.models_of == key {
            return;
        }
        if self.models_of.0 != agent {
            self.models = Models::default();
        }
        self.models_of = key.clone();
        // The quick answer may lack a list its agent takes long to print.
        for fast in ["&fast=1", ""] {
            let key = key.clone();
            l.get(format!("/api/herdr/models?agent={}&cwd={}{fast}", enc(&key.0), enc(&key.1)), move |s, r, _| {
                let Some(m) = r.ok().map(|v| Models::read(&v)) else { return };
                if s.models_of == key && (!m.loading || s.models.list.is_empty()) {
                    s.models = m;
                }
            });
        }
    }

    /// What a new session of `agent` is asked to be on.
    pub(super) fn fresh_pick(&self, agent: &str) -> Pick {
        self.fresh.picks.get(agent).or(self.prefs.models.get(agent)).cloned().unwrap_or_default()
    }

    /// What the agent is on, or will be started on.
    pub fn on(&self) -> Pick {
        let own = &self.models.current;
        let or = |a: &str, b: &str| if a.is_empty() { b.to_owned() } else { a.to_owned() };
        if self.place == Place::New || self.starting.is_some() {
            let p = self.fresh_pick(self.agent());
            return Pick { model: or(&p.model, &own.model), effort: or(&p.effort, &own.effort) };
        }
        let c = &self.chat;
        Pick { model: or(&c.asked.model, &or(&c.on.model, &own.model)), effort: or(&c.asked.effort, &or(&c.on.effort, &own.effort)) }
    }

    pub fn set_model(&mut self, model: &str) {
        let levels = self.models.levels(model);
        let mut p = Pick { model: model.to_owned(), effort: self.on().effort };
        if !levels.contains(&p.effort) {
            p.effort.clear();
        }
        self.set_pick(p);
    }

    pub fn set_effort(&mut self, level: &str) {
        self.set_pick(Pick { effort: level.to_owned(), ..self.on() });
    }

    fn set_pick(&mut self, p: Pick) {
        if self.place == Place::New {
            self.fresh.picks.insert(self.fresh.agent.clone(), p);
            return;
        }
        let (Some(l), pane) = (self.link.clone(), self.sel.clone()) else { return };
        let was = self.on();
        // A list says "opus" where the transcript has the model's full name.
        let listed = |p: Pick| Pick { model: self.models.find(&p.model).map_or(p.model, |m| m.id.clone()), effort: p.effort };
        let say = switch(self.agent(), &listed(was), &listed(p.clone()));
        if say.is_empty() {
            return;
        }
        self.chat.asked = p;
        l.run(
            {
                let pane = pane.clone();
                move |port| say.iter().try_for_each(|text| crate::link::prompt(port, &pane, text))
            },
            move |s, r, _| {
                if r.is_err() && let Some(c) = s.chat_of(&pane) {
                    c.asked = Pick::default();
                }
                s.report(r);
            },
        );
    }

    /// Has the agent sum its context up, to have room again.
    pub fn compact(&mut self) {
        self.menu = None;
        let pane = self.sel.clone();
        if let Some(l) = &self.link {
            l.run(move |port| crate::link::prompt(port, &pane, "/compact"), |s, r, _| s.report(r));
        }
    }
}
