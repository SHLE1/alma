//! Messages that wait: for the agent to be done (alma-core's
//! send_queue.go), or for a time (its sched_send.go).

use super::*;
use crate::clock;
use crate::model::{Later, Waiting};
use crate::net;

/// A waiting message open in the composer.
pub struct Edit {
    /// Its id in the queue; none for the one with a time.
    pub id: Option<String>,
    /// What was being written before.
    kept: TextEdit,
}

impl Ui {
    /// Whether a message sent now waits for the agent, rather than going in.
    pub(super) fn waits(&self) -> bool {
        self.current().is_some_and(|p| p.agent_status == AgentStatus::Working || p.agent_status == AgentStatus::Blocked && self.prompt.is_some() || !p.send_queue.items.is_empty() && !p.send_queue.held)
    }

    pub fn editing(&self) -> Option<&Edit> {
        if self.place == Place::Chat { self.edits.get(&self.sel) } else { None }
    }

    fn queue_op(&mut self, op: &'static str, id: &str, text: &str, then: impl FnOnce(&mut Ui, bool) + Send + 'static) {
        let Some(l) = &self.link else { return };
        let pane = self.sel.clone();
        self.error.clear();
        l.post("/api/herdr/send-queue", json!({"pane_id": pane, "op": op, "id": id, "text": text}), move |s, r, _| {
            let ok = r.is_ok();
            match r {
                Ok(mut v) => {
                    if let Some(p) = s.snap.panes.iter_mut().find(|p| p.pane_id == pane) {
                        p.send_queue = v.get_mut("result").map(Value::take).and_then(read).unwrap_or_default();
                    }
                }
                // The agent has it already: the row goes with the next snapshot.
                Err(e) if e.code == "not_waiting" => {}
                Err(e) => s.report::<()>(Err(e)),
            }
            then(s, ok);
        });
    }

    pub(super) fn enqueue(&mut self, text: String) {
        self.draft().clear();
        self.suggestion.clear();
        self.queue_text(text);
    }

    fn queue_text(&mut self, text: String) {
        let pane = self.sel.clone();
        self.queue_op("add", "", &text.clone(), move |s, ok| {
            let d = s.drafts.entry(pane).or_default();
            if !ok && d.text.is_empty() {
                *d = TextEdit::new(text);
            }
        });
    }

    pub fn unqueue(&mut self, id: &str) {
        self.queue_op("remove", id, "", |_, _| {});
    }

    pub fn queue_up(&mut self, id: &str) {
        self.queue_op("up", id, "", |_, _| {});
    }

    pub fn send_waiting(&mut self, id: &str) {
        self.queue_op("send", id, "", |_, _| {});
    }

    /// ⌘⇧↩: the first one goes now.
    pub(super) fn send_first(&mut self) -> bool {
        let first = self.current().and_then(|p| p.send_queue.items.first()).filter(|q| !q.editing).map(|q| q.id.clone());
        first.inspect(|id| self.send_waiting(id)).is_some()
    }

    pub(super) fn stopped(&mut self) {
        if self.current().is_some_and(|p| !p.send_queue.items.is_empty()) {
            self.queue_op("stopped", "", "", |_, _| {});
        }
    }

    // Editing.

    /// ⌥↑: the last one comes back.
    pub(super) fn edit_last(&mut self, tx: &mut Tx) -> bool {
        let last = self.current().and_then(|p| p.send_queue.items.last()).map(|q| (q.id.clone(), q.text.clone()));
        let Some((id, text)) = last.filter(|_| self.editing().is_none()) else { return false };
        self.edit_waiting(Some(&id), &text, tx);
        true
    }

    /// Opens a waiting message in the composer; what was there comes back after.
    pub fn edit_waiting(&mut self, id: Option<&str>, text: &str, tx: &mut Tx) {
        self.leave_edit(tx);
        let kept = std::mem::replace(self.draft(), TextEdit::new(text));
        self.edits.insert(self.sel.clone(), Edit { id: id.map(str::to_owned), kept });
        if let Some(id) = id {
            let pane = self.sel.clone();
            // Gone to the agent meanwhile: there is nothing to edit.
            self.queue_op("edit", id, "", move |s, ok| {
                if !ok && let Some(e) = s.edits.remove(&pane) {
                    s.drafts.insert(pane, e.kept);
                }
            });
        }
        tx.focus("composer", false);
    }

    pub fn leave_edit(&mut self, tx: &mut Tx) -> bool {
        let Some(e) = self.edits.remove(&self.sel) else { return false };
        *self.draft() = e.kept;
        if let Some(id) = e.id {
            self.queue_op("unedit", &id, "", |_, _| {});
        }
        tx.focus("composer", false);
        true
    }

    /// Sending while a waiting message is open puts its new words back in line.
    pub(super) fn save_edit(&mut self, text: &str) -> bool {
        if self.editing().is_none() {
            return false;
        }
        let Some(e) = self.edits.remove(&self.sel) else { return false };
        *self.draft() = e.kept;
        match e.id {
            // Sent meanwhile after all: the new words wait on their own.
            Some(id) => {
                let (new, pane) = (text.to_owned(), self.sel.clone());
                self.queue_op("set", &id, text, move |s, ok| {
                    if ok {
                    } else if s.sel == pane {
                        s.queue_text(new);
                    } else {
                        s.drafts.insert(pane, TextEdit::new(new));
                    }
                });
            }
            None => {
                let at = self.current().map_or(0.0, |p| p.scheduled_send.at);
                self.schedule(text.to_owned(), at as i64);
            }
        }
        true
    }

    // A time.

    pub fn open_later(&mut self, tx: &mut Tx) {
        self.later = TextEdit::default();
        self.menu = Some(Menu::Later);
        tx.focus_when_shown("later-time", false);
    }

    /// A session has one message with a time (alma-core keeps no more): `at`
    /// is for that one, or else for what is written.
    pub fn send_later(&mut self, at: i64) {
        self.menu = None;
        let Some(set) = self.current().map(|p| p.scheduled_send.text.clone()) else { return };
        if !set.is_empty() {
            return self.schedule(set, at);
        }
        let text = self.draft().text.trim().to_owned();
        if !text.is_empty() {
            self.draft().clear();
            self.schedule(text, at);
        }
    }

    pub fn send_at_typed(&mut self) {
        if let Some(at) = clock::next(self.now() as i64, &self.later.text) {
            self.send_later(at);
        }
    }

    fn schedule(&mut self, text: String, at: i64) {
        let Some(l) = &self.link else { return };
        let pane = self.sel.clone();
        self.error.clear();
        let body = json!({"pane_id": pane, "text": text, "at": at});
        l.run(move |port| net::request(port, "PUT", "/api/herdr/scheduled-send", Some(&body), Duration::from_secs(30)), move |s, r, _| match r {
            Ok(mut v) => {
                if let Some(p) = s.snap.panes.iter_mut().find(|p| p.pane_id == pane) {
                    p.scheduled_send = v.get_mut("result").map(Value::take).and_then(read).unwrap_or_default();
                }
            }
            Err(e) => {
                let d = s.drafts.entry(pane).or_default();
                if d.text.is_empty() {
                    *d = TextEdit::new(text);
                }
                s.report::<()>(Err(e));
            }
        });
    }

    pub fn send_scheduled(&mut self) {
        let (now, Some(p)) = (self.now() as i64, self.current()) else { return };
        let text = p.scheduled_send.text.clone();
        self.schedule(text, now);
    }

    pub fn unschedule(&mut self) {
        let Some(l) = &self.link else { return };
        let pane = self.sel.clone();
        let path = format!("/api/herdr/scheduled-send?pane_id={}", enc(&pane));
        l.run(move |port| net::request(port, "DELETE", &path, None, Duration::from_secs(30)), move |s, r, _| {
            if r.is_ok() && let Some(p) = s.snap.panes.iter_mut().find(|p| p.pane_id == pane) {
                p.scheduled_send = Later::default();
            }
            s.report(r);
        });
    }

    pub fn waiting(&self) -> Option<(&Waiting, &Later)> {
        self.current().map(|p| (&p.send_queue, &p.scheduled_send))
    }
}
