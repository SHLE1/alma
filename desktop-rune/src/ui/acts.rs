//! Renaming, forking, rewinding and searching sessions, and copying what was
//! said in one.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::net;

#[derive(Default)]
pub struct Acts {
    pub rename: Option<Rename>,
    pub rewind: Option<Rewind>,
    /// The session asked about before it is deleted; empty when none is.
    pub deleting: String,
    /// A fork is on its way; the next waits for it.
    pub forking: bool,
    /// The row whose words were just copied.
    pub copied: String,
    copies: u64,
    /// The session the sidebar's menu is of, and where it was asked for.
    pub card: (String, [f32; 4]),
    pub hits: Hits,
    /// The result Enter opens.
    pub at: usize,
    asked: Arc<AtomicU64>,
}

impl Acts {
    /// What belongs to the session on screen goes with it.
    pub fn leave(&mut self) {
        self.rename = None;
        self.rewind = None;
        self.copied.clear();
    }
}

pub struct Rename {
    pub pane: String,
    /// In its row of the sidebar, not in the header.
    pub side: bool,
    pub text: TextEdit,
}

/// A rewind being asked about.
#[derive(Debug, Default, PartialEq)]
pub struct Rewind {
    pub message: String,
    /// What the code would lose, when it can go back too.
    pub code: Option<Lost>,
    pub busy: bool,
}

/// What going back takes out of the working tree, the person's own edits too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lost {
    pub files: i64,
    pub add: i64,
    pub del: i64,
}

impl Lost {
    fn read(v: &Value) -> Option<Lost> {
        let n = |k: &str| v.get(k).and_then(Value::as_f64).map(|n| n as i64);
        Some(Lost { files: n("files")?, add: n("insertions")?, del: n("deletions")? })
    }
}

/// Sessions found by what was said in them: id and the words around it.
#[derive(Debug, Default)]
pub struct Hits {
    pub live: Vec<(String, String)>,
    pub archived: Vec<(String, String)>,
}

pub enum Found<'a> {
    Live(&'a Pane, &'a str),
    Archived(&'a Archived, &'a str),
}

impl Ui {
    // Its name.

    pub fn start_rename(&mut self, pane: &str, side: bool, tx: &mut Tx) {
        self.menu = None;
        let Some(name) = self.pane(pane).map(|p| p.title().to_owned()) else { return };
        self.acts.rename = Some(Rename { pane: pane.to_owned(), side, text: TextEdit::new(name) });
        tx.focus_when_shown("rename", false);
    }

    /// An empty name gives the agent's own title back.
    pub fn commit_rename(&mut self) {
        let Some(r) = self.acts.rename.take() else { return };
        let name = r.text.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let Some(p) = self.pane(&r.pane) else { return };
        if name == p.title() {
            return;
        }
        let (tab, was) = (p.tab_id.clone(), p.label.clone());
        self.label(&tab, &name);
        if let Some(l) = &self.link {
            l.rpc("tab.rename", json!({"tab_id": tab.clone(), "label": name}), move |s, r, _| {
                if r.is_err() {
                    s.label(&tab, &was);
                }
                s.report(r);
            });
        }
    }

    fn label(&mut self, tab: &str, name: &str) {
        for p in self.snap.panes.iter_mut().filter(|p| p.tab_id == tab) {
            name.clone_into(&mut p.label);
        }
    }

    // Its messages.

    pub fn copy(&mut self, row: &str, tx: &mut Tx) {
        let Some(text) = self.chat.rows.iter().find(|r| r.key == row).and_then(|r| match &r.body {
            Body::User { text, .. } | Body::Text { text, .. } => Some(text.clone()),
            _ => None,
        }) else {
            return;
        };
        tx.copy(text);
        row.clone_into(&mut self.acts.copied);
        self.acts.copies += 1;
        let n = self.acts.copies;
        if let Some(l) = &self.link {
            l.run(
                |_| std::thread::sleep(Duration::from_millis(1500)),
                move |s, (), _| {
                    if s.acts.copies == n {
                        s.acts.copied.clear();
                    }
                },
            );
        }
    }

    /// A new session that goes on from `pane`'s: after `message`, or from its end.
    pub fn fork(&mut self, pane: &str, message: Option<&str>) {
        self.menu = None;
        let Some(l) = &self.link else { return };
        if std::mem::replace(&mut self.acts.forking, true) {
            return;
        }
        let from = self.sel.clone();
        let body = json!({"pane_id": pane, "message_id": message, "mode": "after"});
        l.post("/api/herdr/branch", body, move |s, r, tx| {
            s.acts.forking = false;
            let pane = r.as_ref().ok().and_then(|v| v.get("pane_id")?.as_str().map(str::to_owned));
            s.report(r.map_err(plain));
            // Not when the person went elsewhere meanwhile: it is in the list.
            if let Some(p) = pane.filter(|_| s.sel == from) {
                s.open(&p, tx);
                // The list may not know yet that an agent runs in it.
                s.show_chat(tx);
            }
        });
    }

    pub fn ask_rewind(&mut self, message: &str) {
        self.acts.rewind = Some(Rewind { message: message.to_owned(), ..Rewind::default() });
        let Some(l) = &self.link else { return };
        let (pane, id) = (self.sel.clone(), message.to_owned());
        l.get(format!("/api/herdr/rewind/preview?pane={}&message={}", enc(&pane), enc(message)), move |s, r, _| {
            if let (Some(w), Ok(v)) = (s.acts.rewind.as_mut().filter(|w| w.message == id), r) {
                w.code = v.get("changes").and_then(Lost::read).filter(|c| c.files > 0);
            }
        });
    }

    pub fn close_rewind(&mut self) {
        self.acts.rewind.take_if(|w| !w.busy);
    }

    /// Back to before the message, which returns to the composer.
    pub fn rewind(&mut self, code: bool) {
        let (Some(l), Some(w)) = (self.link.clone(), &mut self.acts.rewind) else { return };
        if std::mem::replace(&mut w.busy, true) {
            return;
        }
        let (pane, id) = (self.sel.clone(), w.message.clone());
        let body = json!({"pane_id": pane, "message_id": id, "mode": if code { "both" } else { "conversation" }});
        l.post("/api/herdr/rewind", body, move |s, r, tx| {
            let here = s.sel == pane;
            if here {
                s.acts.rewind = None;
            }
            let v = match r {
                Ok(v) => v,
                Err(e) => return s.report::<()>(Err(plain(e))),
            };
            let said = &crate::shots::unpasted(v.get("text").and_then(Value::as_str).unwrap_or_default());
            let d = s.drafts.entry(pane.clone()).or_default();
            if d.text.trim().is_empty() {
                s.give_back(&pane, said);
            } else {
                *d = TextEdit::new(format!("{}\n\n{}", crate::notes::split(crate::shots::split(said).1).0, d.text));
            }
            if !here {
                return;
            }
            s.chat.cut(&id);
            s.prompt = None;
            s.suggestion.clear();
            if s.place == Place::Chat {
                // The session is another file now: read from it.
                if let Some(w) = s.watching.take() {
                    w.stop();
                }
                s.show_chat(tx);
            }
        });
    }

    // Finding one.

    /// The words sought changed: names are matched as they are typed, what
    /// was said once typing rests.
    pub fn searched(&mut self) {
        self.acts.at = 0;
        let mine = self.acts.asked.fetch_add(1, Ordering::Relaxed) + 1;
        let q = self.search.as_ref().map(|t| t.text.trim().to_owned()).unwrap_or_default();
        if q.chars().count() < 2 {
            self.acts.hits = Hits::default();
            return;
        }
        let (Some(l), asked) = (&self.link, self.acts.asked.clone()) else { return };
        let latest = move || asked.load(Ordering::Relaxed) == mine;
        let still = latest.clone();
        l.run(
            move |port| {
                std::thread::sleep(Duration::from_millis(250));
                still().then(|| net::get(port, &format!("/api/herdr/search?archived=1&q={}", enc(&q))))
            },
            move |s, r, _| {
                if let (true, Some(Ok(v))) = (latest(), r) {
                    s.acts.hits = Hits::read(&v);
                }
            },
        );
    }

    pub fn seeking(&self) -> bool {
        self.search.as_ref().is_some_and(|t| !t.text.trim().is_empty())
    }

    pub fn end_search(&mut self) {
        self.search = None;
        self.acts.hits = Hits::default();
        self.acts.asked.fetch_add(1, Ordering::Relaxed);
    }

    /// Those named so first, in the list's order, then those it was said in.
    pub fn found(&self) -> Vec<Found<'_>> {
        let q = self.search.as_ref().map(|t| t.text.trim().to_lowercase()).unwrap_or_default();
        let named = self.sections();
        let live: Vec<&Pane> = named.active.into_iter().chain(named.working).chain(named.shells).collect();
        let shelved: Vec<&Archived> =
            self.archived.iter().filter(|a| a.title.to_lowercase().contains(&q) || base(&a.cwd).to_lowercase().contains(&q)).take(50).collect();
        let said = self.acts.hits.live.iter().filter(|h| !live.iter().any(|p| p.pane_id == h.0));
        let said: Vec<Found> = said.filter_map(|(id, w)| Some(Found::Live(self.pane(id)?, w))).collect();
        let kept = self.acts.hits.archived.iter().filter(|h| !shelved.iter().any(|a| a.id == h.0));
        let kept: Vec<Found> = kept.filter_map(|(id, w)| Some(Found::Archived(self.archived.iter().find(|a| a.id == *id)?, w))).collect();
        let named = live.into_iter().map(|p| Found::Live(p, "")).chain(shelved.into_iter().map(|a| Found::Archived(a, "")));
        named.chain(said).chain(kept).collect()
    }

    pub fn open_found(&mut self, at: usize, tx: &mut Tx) {
        let (id, shelved) = match self.found().get(at) {
            Some(Found::Live(p, _)) => (p.pane_id.clone(), false),
            Some(Found::Archived(a, _)) => (a.id.clone(), true),
            None => return,
        };
        self.end_search();
        if shelved { self.reopen(&id) } else { self.open(&id, tx) }
    }

    pub fn search_key(&mut self, k: &KeyEvent, tx: &mut Tx) -> bool {
        let last = self.found().len().saturating_sub(1);
        match k.key {
            Key::Escape => self.end_search(),
            Key::Enter if self.seeking() => self.open_found(self.acts.at, tx),
            Key::Down => self.acts.at = (self.acts.at + 1).min(last),
            Key::Up => self.acts.at = self.acts.at.min(last).saturating_sub(1),
            _ => return false,
        }
        true
    }
}

impl Hits {
    fn read(v: &Value) -> Hits {
        let mut h = Hits::default();
        for x in v.get("hits").and_then(Value::as_array).into_iter().flatten() {
            let s = |k: &str| x.get(k).and_then(Value::as_str).map(str::to_owned);
            let Some(words) = s("snippet") else { continue };
            if let Some(id) = s("pane") {
                h.live.push((id, words));
            } else if let Some(id) = s("archived") {
                h.archived.push((id, words));
            }
        }
        h
    }
}

/// What the server refuses, in this window's words.
fn plain(e: Failed) -> Failed {
    let message = match e.code.as_str() {
        "agent_busy" => "先停止，再回退",
        "message_not_found" => "这条消息已经不在对话里",
        "no_checkpoint" => "没有那时的代码快照",
        _ => return e,
    };
    Failed { message: message.into(), ..e }
}
