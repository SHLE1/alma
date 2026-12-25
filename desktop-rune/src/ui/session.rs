//! What is done to a session as a whole, and to projects.

use super::*;

impl Ui {
    pub fn pin(&mut self, pane: &str) {
        self.menu = None;
        let Some(tab) = self.pane(pane).map(|p| p.tab_id.clone()) else { return };
        let was = self.pins.len();
        self.pins.retain(|t| *t != tab);
        if self.pins.len() == was {
            self.pins.push(tab);
        }
        if let Some(l) = &self.link {
            l.put("/api/herdr/pins", json!({"tabs": self.pins}));
        }
    }

    /// Done with: off the list, kept in the shelf under it.
    pub fn archive(&mut self, pane: &str, tx: &mut Tx) {
        self.menu = None;
        let Some(l) = self.link.clone() else { return };
        if self.sel == pane {
            self.go(Place::New, tx);
        }
        l.post("/api/herdr/archive", json!({"pane": pane}), |s, r, _| {
            s.report(r);
            s.load_archive();
        });
    }

    /// Gone from Alma for good. What the agent keeps of it stays its own.
    pub fn delete(&mut self, tx: &mut Tx) {
        let pane = std::mem::take(&mut self.acts.deleting);
        let Some(l) = self.link.clone().filter(|_| !pane.is_empty()) else { return };
        if self.sel == pane {
            self.go(Place::New, tx);
        }
        l.post("/api/herdr/delete", json!({"pane": pane}), |s, r, _| {
            s.report(r);
            s.load_archive();
        });
    }

    /// Takes a project without sessions off the list; its folder stays.
    pub fn drop_project(&mut self, id: &str) {
        let Some(l) = &self.link else { return };
        let id = id.to_owned();
        l.rpc("workspace.close", json!({"workspace_id": id}), move |s, r, _| {
            if r.is_ok() {
                s.snap.workspaces.retain(|w| w.workspace_id != id);
                if s.fresh.workspace == id {
                    s.fresh.workspace = s.snap.workspaces.first().map(|w| w.workspace_id.clone()).unwrap_or_default();
                }
            }
            s.report(r);
        });
    }

    pub fn reopen(&mut self, id: &str) {
        let Some(l) = &self.link else { return };
        l.post("/api/herdr/archive/reopen", json!({"id": id}), |s, r, tx| {
            let pane = r.as_ref().ok().and_then(|v| v.get("pane_id").or(v.pointer("/result/pane_id"))?.as_str().map(str::to_owned));
            s.report(r);
            s.load_archive();
            if let Some(p) = pane {
                s.open(&p, tx);
                // The list may not know yet that an agent runs in it.
                s.show_chat(tx);
            }
        });
    }

    pub fn close_shell(&mut self, pane: &str, tx: &mut Tx) {
        self.menu = None;
        let Some(l) = self.link.clone() else { return };
        if self.sel == pane {
            self.go(Place::New, tx);
        }
        l.post("/api/herdr/close", json!({"pane": pane}), |s, r, _| s.report(r));
    }

    pub fn new_shell(&mut self) {
        let (Some(l), Some(p)) = (&self.link, self.current()) else { return };
        l.rpc("tab.create", json!({"workspace_id": p.workspace_id, "cwd": p.cwd, "focus": false}), |s, r, tx| {
            let pane = r.as_ref().ok().and_then(|v| find_pane(v));
            s.report(r);
            if let Some(p) = pane {
                s.leave();
                s.sel = p.clone();
                s.chat = Chat::new(&p);
                s.show_term(tx);
            }
        });
    }

    pub fn add_project(&mut self, tx: &mut Tx) {
        self.menu = None;
        tx.open_folder(FileDialogOptions::default(), |s: &mut Ui, r, tx| {
            let Ok(Some(dir)) = r else { return };
            let dir = dir.display().to_string();
            s.go(Place::New, tx);
            if let Some(w) = s.snap.workspaces.iter().find(|w| w.folder == dir) {
                s.fresh.workspace = w.workspace_id.clone();
                return;
            }
            let Some(l) = &s.link else { return };
            l.rpc("workspace.create", json!({"label": base(&dir), "cwd": dir, "focus": false, "shell": false}), move |s, r, _| {
                if let Some(id) = r.as_ref().ok().and_then(|v| v.pointer("/result/workspace/workspace_id")?.as_str()) {
                    let id = id.to_owned();
                    if s.workspace(&id).is_none() {
                        s.snap.workspaces.push(Workspace { workspace_id: id.clone(), label: base(&dir).to_owned(), folder: dir, ..Workspace::default() });
                    }
                    s.fresh.workspace = id;
                }
                s.report(r);
            });
        });
    }
}
