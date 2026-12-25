//! What the composer does: sending, starting a session, answers, attachments.

use super::*;

impl Ui {
    /// The agent a new session is for. Its models come after it.
    pub fn use_agent(&mut self, agent: &str) {
        self.fresh.agent = agent.to_owned();
        self.load_models();
        if !self.fresh.mode.fits(agent) {
            self.fresh.mode = Permission::Ask;
        }
    }

    /// ↑ in an empty composer brings back what was sent, ↓ goes on to newer.
    pub(super) fn recall(&mut self, older: bool) -> bool {
        if self.place != Place::Chat || self.editing().is_some() {
            return false;
        }
        let now = self.draft().text.clone();
        let at = self.recalled.as_ref().filter(|r| r.1 == now).map(|r| r.0);
        let next = match (at, older) {
            (None, true) if now.is_empty() => 0,
            (Some(n), true) => n + 1,
            (Some(0), false) => {
                self.recalled = None;
                self.draft().clear();
                return true;
            }
            (Some(n), false) => n - 1,
            _ => return false,
        };
        let sent = self.chat.rows.iter().rev().filter_map(|r| match &r.body {
            crate::chat::Body::User { text, .. } if !text.is_empty() => Some(text.clone()),
            _ => None,
        });
        // At the oldest it stays, rather than moving the caret away.
        let Some(text) = sent.clone().nth(next) else { return at.is_some() };
        *self.draft() = TextEdit::new(text.clone());
        self.recalled = Some((next, text));
        true
    }

    pub fn send(&mut self, tx: &mut Tx) {
        let Some(text) = self.message().filter(|_| !self.draft().is_composing()) else { return };
        if self.place == Place::New {
            return self.launch(text, tx);
        }
        // No pane to send to yet: what is written stays.
        if self.starting.is_some() && self.current().is_none() {
            return;
        }
        if self.save_edit(&text) {
            return;
        }
        if let Some(at) = self.prompt.as_ref().and_then(Prompt::free) {
            return self.answer_with(at, text);
        }
        if self.waits() {
            return self.enqueue(text);
        }
        let (Some(l), pane) = (self.link.clone(), self.sel.clone()) else { return };
        self.sent();
        self.suggestion.clear();
        self.error.clear();
        let key = self.chat.send(&text, self.now());
        tx.scroll_to_bottom("chat");
        l.prompt(&pane.clone(), &text.clone(), move |s, r, _| {
            if r.is_ok() {
                return;
            }
            if let Some(c) = s.chat_of(&pane) {
                c.unsend(&key);
            }
            s.give_back(&pane, &text);
            s.report(r);
        });
    }

    /// Starts a session. It is on screen at once, under a stand-in id until
    /// the agent has a pane.
    pub(super) fn launch(&mut self, text: String, tx: &mut Tx) {
        let Some(l) = self.link.clone() else { return };
        if self.fresh.busy || self.fresh.agent.is_empty() || self.fresh.workspace.is_empty() {
            return;
        }
        self.fresh.busy = true;
        self.fresh.before = self.snap.panes.iter().map(|p| p.pane_id.clone()).collect();
        self.sent();
        self.leave();
        let id = format!("rune-{:.0}", self.now());
        self.sel = id.clone();
        self.chat = Chat::new(&id);
        self.chat.load = Load::Ready;
        self.chat.send(&text, self.now());
        self.place = Place::Chat;
        self.starting = Some(Starting {
            agent: self.fresh.agent.clone(),
            project: self.workspace(&self.fresh.workspace).filter(|w| !w.is_home()).map(|w| project_name(w).to_owned()).unwrap_or_default(),
            title: crate::shots::line(&text),
        });
        tx.focus_when_shown("composer", false);
        let mut body = json!({
            "id": id,
            "workspace_id": self.fresh.workspace,
            "agent": self.fresh.agent,
            "prompt": text,
        });
        if self.fresh.agent != "pi" {
            body["permission_mode"] = self.fresh.mode.wire().into();
        }
        let args = self.models.args(&self.fresh_pick(&self.fresh.agent));
        if !args.is_empty() {
            body["args"] = args.into();
        }
        if let Some(w) = self.workspace(&self.fresh.workspace).filter(|w| !w.folder.is_empty()) {
            body["cwd"] = w.folder.clone().into();
        }
        self.place_in(&mut body);
        l.run(
            move |port| {
                // The same id asks after the same launch.
                for _ in 0..120 {
                    let v = crate::net::post(port, "/api/herdr/launch", &body)?;
                    match v.get("state").and_then(Value::as_str) {
                        Some("running") => std::thread::sleep(Duration::from_millis(500)),
                        _ => return Ok(v),
                    }
                }
                Err(Failed { code: "timeout".into(), message: "启动超时".into() })
            },
            move |s, r, tx| {
                s.fresh.busy = false;
                let here = s.sel == id;
                let said = |v: &Value, at: &str| v.pointer(at).and_then(Value::as_str).filter(|m| !m.is_empty()).map(str::to_owned);
                let got = r.map_err(|e| e.message).and_then(|v| match said(&v, "/pane_id") {
                    Some(p) => Ok((p, said(&v, "/prompt_error"))),
                    None => Err(said(&v, "/error/message").unwrap_or_else(|| "启动失败".into())),
                });
                let (pane, unsent) = match got {
                    Ok(v) => v,
                    Err(why) => {
                        s.give_back(NEW, &text);
                        if here {
                            s.starting = None;
                            s.go(Place::New, tx);
                        }
                        s.error = why;
                        return;
                    }
                };
                if here {
                    s.began(pane.clone());
                }
                if let Some(why) = unsent {
                    s.unsent(&pane, text);
                    s.error = why;
                }
            },
        );
    }

    /// The session on screen has its pane.
    fn began(&mut self, pane: String) {
        let written = self.take_written(&self.sel.clone());
        self.put_written(pane.clone(), written);
        self.chat.pane.clone_from(&pane);
        self.chat.asked = self.fresh.picks.get(self.agent()).cloned().unwrap_or_default();
        self.sel = pane;
        if self.place == Place::Chat {
            self.watching = self.link.as_ref().map(|l| l.watch_chat(&self.sel));
        }
        self.settled();
        self.ask_pending();
        self.load_git();
    }

    pub(super) fn unsent(&mut self, pane: &str, text: String) {
        if let Some(c) = self.chat_of(pane) {
            c.take_back(&text);
        }
        self.give_back(pane, &text);
    }

    /// Esc to the agent, as its own terminal takes it.
    pub fn stop(&mut self) {
        self.key("esc");
        self.stopped();
    }

    pub(super) fn key(&self, key: &str) {
        if let Some(l) = &self.link {
            l.type_at(&self.sel, Input::Key(key.into()));
        }
    }

    pub(super) fn type_in(&self, text: &str) {
        if let Some(l) = &self.link {
            l.type_at(&self.sel, Input::Text(text.into()));
        }
    }

    /// Chooses the option at `at`, by the label it was shown under: the
    /// agent may have moved on to another question since.
    pub fn answer(&mut self, at: usize) {
        let Some(p) = &self.prompt else { return };
        let Some(o) = p.options.get(at) else { return };
        let (n, label) = (o.number.clone(), o.label.clone());
        if p.many() && !self.picked.remove(&n) {
            self.picked.insert(n);
        }
        let many = p.many();
        self.reply(json!({"pane": self.sel, "option": at + 1, "label": label}), !many);
    }

    /// Answers in one's own words, with whatever else is ticked.
    fn answer_with(&mut self, at: usize, text: String) {
        let (Some(l), Some(p)) = (self.link.clone(), self.prompt.take()) else { return };
        let (pane, many) = (self.sel.clone(), p.many());
        self.sent();
        self.suggestion.clear();
        self.error.clear();
        let body = json!({"pane": pane, "option": at + 1, "label": p.options[at].label, "text": text});
        l.post("/api/herdr/answer", body, move |s, r, _| {
            let ok = r.is_ok();
            if !ok {
                s.give_back(&pane, &text);
            }
            if s.sel != pane {
                if ok && many && let Some(l) = &s.link {
                    l.post("/api/herdr/answer", json!({"pane": pane, "submit": true}), |s, r, _| s.report(r));
                }
                return;
            }
            if ok && many {
                return s.submit_answers();
            }
            if !matches!(&r, Err(e) if e.code == "prompt_changed") {
                s.report(r);
            }
            s.fetch_pending(Duration::from_millis(400));
        });
    }

    pub fn submit_answers(&mut self) {
        self.reply(json!({"pane": self.sel, "submit": true}), true);
    }

    pub(super) fn reply(&mut self, body: Value, done: bool) {
        if done {
            self.prompt = None;
        }
        let Some(l) = &self.link else { return };
        l.post("/api/herdr/answer", body, |s, r, _| {
            // Another question is up: showing it says enough.
            if !matches!(&r, Err(e) if e.code == "prompt_changed") {
                s.report(r);
            }
            s.fetch_pending(Duration::from_millis(400));
        });
    }

    pub fn take_suggestion(&mut self, tx: &mut Tx) -> bool {
        if self.suggestion.is_empty() || !self.draft().text.is_empty() {
            return false;
        }
        let s = std::mem::take(&mut self.suggestion);
        *self.draft() = TextEdit::new(s);
        tx.focus("composer", false);
        true
    }

    pub fn set_mode(&mut self, m: Permission) {
        self.menu = None;
        if self.place == Place::New {
            self.fresh.mode = m;
            return;
        }
        let (Some(l), Some(p)) = (&self.link, self.current()) else { return };
        if Permission::of(p) == m {
            return;
        }
        l.post(
            "/api/herdr/permission-mode",
            json!({"pane_id": p.pane_id, "mode": m.wire(), "agent": p.kind(), "session_id": p.agent_session.value}),
            |s, r, _| s.report(r),
        );
    }

    pub fn attach(&mut self, tx: &mut Tx) {
        self.menu = None;
        tx.open_files(FileDialogOptions::default(), |s: &mut Ui, r, tx| {
            if let Ok(Some(files)) = r {
                s.add_files(&files, tx);
            }
        });
    }

    /// Delegation and swarms are skills of the agent: named first in a message,
    /// each agent's own way, they start.
    pub fn use_skill(&mut self, skill: &str, tx: &mut Tx) {
        self.menu = None;
        let agent = self.agent().to_owned();
        let call = match agent.as_str() {
            "codex" => format!("${skill}"),
            "pi" => format!("/skill:{skill}"),
            _ => format!("/{skill}"),
        };
        let d = self.draft();
        *d = TextEdit::new(format!("{call} {}", d.text));
        tx.focus_when_shown("composer", false);
    }

    pub fn handoff(&mut self, agent: &str) {
        self.menu = None;
        let Some(l) = &self.link else { return };
        l.post("/api/lead/handoff", json!({"from": format!("herdr:{}", self.sel), "to": {"agent": agent}}), |s, r, tx| match r {
            Ok(v) => {
                if let Some(p) = v.pointer("/target/open/pane").and_then(Value::as_str) {
                    s.open(p, tx);
                }
            }
            Err(e) => s.report::<()>(Err(e)),
        });
    }
}
