//! What the window shows, and everything a person can do to it. No drawing.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{FileDialogOptions, GridRow, Key, KeyEvent, TextEdit, Tx};
use serde_json::{Value, json};

use crate::ansi;
use crate::chat::{Chat, Load};
use crate::link::{self, Link, Watch};
use crate::model::{AgentStatus, Archived, Changes, Child, Pane, Prompt, Snapshot, Workspace, read, read_list};
use crate::net::{Failed, enc};
use crate::theme::TERM;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Online {
    #[default]
    Starting,
    On,
    Off(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    New,
    Chat,
    Term,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Add,
    Mode,
    Agent,
    Project,
    Handoff,
    /// A session's own, under its header button.
    Session,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Permission {
    #[default]
    Ask,
    Auto,
    Bypass,
}

impl Permission {
    pub const ALL: [Permission; 3] = [Permission::Ask, Permission::Auto, Permission::Bypass];

    pub fn name(self) -> &'static str {
        match self {
            Permission::Ask => "每次确认",
            Permission::Auto => "自动",
            Permission::Bypass => "完全访问",
        }
    }

    pub fn wire(self) -> &'static str {
        match self {
            Permission::Ask => "ask",
            Permission::Auto => "auto",
            Permission::Bypass => "bypass",
        }
    }

    pub fn of(p: &Pane) -> Permission {
        match p.permission_mode.as_str() {
            "auto" => Permission::Auto,
            "bypass" => Permission::Bypass,
            "" if matches!(p.kind(), "pi" | "omp") => Permission::Bypass,
            _ => Permission::Ask,
        }
    }

    /// Whether `agent` has this mode: only Claude and Codex decide by
    /// themselves what needs asking.
    pub fn fits(self, agent: &str) -> bool {
        self != Permission::Auto || matches!(agent, "claude" | "codex")
    }
}

#[derive(Debug, Default)]
pub struct Term {
    pub rows: Vec<Rc<GridRow>>,
    pub cols: u16,
    pub cursor: Option<(u16, u16)>,
    /// What the pane was last asked to be.
    pub size: (u16, u16),
    pub closed: bool,
}

#[derive(Debug)]
pub enum Panel {
    Changes { of: Option<Changes>, open: Option<(String, Diff)> },
    Files { dirs: HashMap<String, Vec<Node>>, open: BTreeSet<String>, file: Option<(String, Option<FileText>)> },
    Children,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    pub lines: Option<Vec<String>>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileText {
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub path: String,
    pub dir: bool,
}

#[derive(Debug, Default)]
pub struct Fresh {
    pub agent: String,
    pub workspace: String,
    pub mode: Permission,
    pub busy: bool,
}

#[derive(Default)]
pub struct Ui {
    pub link: Option<Link>,
    pub online: Online,
    pub snap: Snapshot,
    pub pins: Vec<String>,
    pub archived: Vec<Archived>,
    pub installed: Vec<String>,

    pub place: Place,
    pub sel: String,
    pub chat: Chat,
    pub loading_older: bool,
    pub term: Term,
    pub prompt: Option<Prompt>,
    pub picked: BTreeSet<String>,
    pub suggestion: String,
    pub children: Vec<Child>,
    pub panel: Option<Panel>,

    pub drafts: HashMap<String, TextEdit>,
    pub search: Option<TextEdit>,
    pub fresh: Fresh,
    pub menu: Option<Menu>,
    pub show_working: bool,
    pub show_done: bool,
    pub hide_side: bool,
    pub error: String,
    /// The moment scenes are drawn at; the clock otherwise.
    pub fixed_now: Option<f64>,

    watching: Option<Watch>,
    screen_watch: Option<Watch>,
    setup_asked: bool,
}

/// Where a session stands in the sidebar: T3 Code's sections, in its order.
#[derive(Debug, Default, PartialEq)]
pub struct Sections<'a> {
    pub active: Vec<&'a Pane>,
    pub shells: Vec<&'a Pane>,
    pub working: Vec<&'a Pane>,
}

const NEW: &str = "new";

impl Ui {
    pub fn now(&self) -> f64 {
        self.fixed_now.unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as f64)
    }

    pub fn pane(&self, id: &str) -> Option<&Pane> {
        self.snap.panes.iter().find(|p| p.pane_id == id)
    }

    pub fn current(&self) -> Option<&Pane> {
        self.pane(&self.sel).filter(|_| matches!(self.place, Place::Chat | Place::Term))
    }

    pub fn workspace(&self, id: &str) -> Option<&Workspace> {
        self.snap.workspaces.iter().find(|w| w.workspace_id == id)
    }

    pub fn project<'a>(&'a self, p: &'a Pane) -> &'a str {
        let w = self.workspace(&p.workspace_id);
        w.map(project_name).filter(|n| !n.is_empty()).unwrap_or_else(|| base(&p.cwd))
    }

    pub fn helpers(&self, id: &str) -> usize {
        self.snap.panes.iter().filter(|p| p.parent_pane_id == id).count()
    }

    /// What the open session handed out: a lead's threads, and the sessions
    /// started under it, as they are now.
    pub fn threads(&self) -> Vec<Child> {
        let mut all = self.children.clone();
        for c in &mut all {
            let now = c.pane().and_then(|id| self.pane(id)).map(|p| p.agent_status.word());
            if let Some(now) = now.filter(|w| !w.is_empty()) {
                c.state = now.to_owned();
            }
        }
        for p in self.snap.panes.iter().filter(|p| !self.sel.is_empty() && p.parent_pane_id == self.sel) {
            if !all.iter().any(|c| c.pane() == Some(p.pane_id.as_str())) {
                all.push(Child {
                    reference: format!("herdr:{}", p.pane_id),
                    agent: p.kind().to_owned(),
                    title: p.title().to_owned(),
                    state: if p.agent_status == AgentStatus::Idle { "idle" } else { p.agent_status.word() }.to_owned(),
                    archived: false,
                });
            }
        }
        all
    }

    /// The first thread of the open session brings its panel up.
    fn show_threads(&mut self, had: bool) {
        if !had && self.panel.is_none() && !self.threads().is_empty() {
            self.panel = Some(Panel::Children);
        }
    }

    pub fn sections(&self) -> Sections<'_> {
        let mut s = Sections::default();
        let find = self.search.as_ref().map(|t| t.text.trim().to_lowercase()).unwrap_or_default();
        for p in &self.snap.panes {
            if self.snap.panes.iter().any(|q| q.pane_id == p.parent_pane_id) || !find.is_empty() && !p.title().to_lowercase().contains(&find) && !self.project(p).to_lowercase().contains(&find) {
                continue;
            }
            match p.agent_status {
                _ if p.kind().is_empty() => s.shells.push(p),
                AgentStatus::Working if !self.pinned(p) => s.working.push(p),
                _ => s.active.push(p),
            }
        }
        // Pinned first, then what waits for the person, then the latest.
        s.active.sort_by(|a, b| {
            let rank = |p: &Pane| (!self.pinned(p), p.agent_status != AgentStatus::Blocked);
            rank(a).cmp(&rank(b)).then(b.last_active.total_cmp(&a.last_active))
        });
        s.working.sort_by(|a, b| b.last_active.total_cmp(&a.last_active));
        s
    }

    pub fn pinned(&self, p: &Pane) -> bool {
        self.pins.contains(&p.tab_id)
    }

    pub fn draft_key(&self) -> &str {
        if self.place == Place::New { NEW } else { &self.sel }
    }

    pub fn draft(&mut self) -> &mut TextEdit {
        let k = self.draft_key().to_owned();
        self.drafts.entry(k).or_default()
    }

    pub fn chat_of(&mut self, pane: &str) -> Option<&mut Chat> {
        (self.chat.pane == pane).then_some(&mut self.chat)
    }

    pub fn report<T>(&mut self, r: Result<T, Failed>) {
        if let Err(e) = r {
            self.error = if e.message.is_empty() { e.code } else { e.message };
        }
    }

    // What arrives.

    pub fn connected(&mut self) {
        let Some(l) = &self.link else { return };
        l.get("/api/herdr/agents".into(), |s, r, _| {
            if let Ok(v) = r {
                s.installed = v
                    .get("installed")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a.as_str().or_else(|| a.get("kind").or(a.get("agent")).or(a.get("id"))?.as_str()).map(str::to_owned))
                    .collect();
                if !s.installed.contains(&s.fresh.agent) {
                    s.fresh.agent = ["claude", "codex", "pi"].iter().map(|a| (*a).to_owned()).find(|a| s.installed.contains(a)).unwrap_or_default();
                }
            }
        });
        l.get("/api/herdr/pins".into(), |s, r, _| {
            if let Ok(v) = r {
                s.read_pins(&v);
            }
        });
        self.load_archive();
    }

    fn load_archive(&self) {
        if let Some(l) = &self.link {
            l.get("/api/herdr/archive".into(), |s, r, _| {
                if let Ok(v) = r {
                    s.archived = link::archived(&v);
                }
            });
        }
    }

    fn read_pins(&mut self, v: &Value) {
        self.pins = read_list(v.get("tabs"));
    }

    /// One message of /ws/herdr. Whether it changed anything on screen.
    pub fn event(&mut self, v: Value, tx: &mut Tx) -> bool {
        match v.get("type").and_then(Value::as_str) {
            Some("snapshot") => {
                let snap = Snapshot::read(v.get("snapshot").unwrap_or(&Value::Null));
                self.online = Online::On;
                self.snapshot(snap, tx)
            }
            Some("herdr") => {
                let on = v.get("online").and_then(Value::as_bool).unwrap_or(false);
                let next = if on { Online::On } else { Online::Off(v.get("reason").and_then(Value::as_str).unwrap_or_default().to_owned()) };
                if !on {
                    self.setup();
                }
                std::mem::replace(&mut self.online, next.clone()) != next
            }
            Some("pins") => {
                self.read_pins(&v);
                true
            }
            Some("archived") => {
                self.load_archive();
                false
            }
            Some("lead_changed") => {
                self.load_children();
                false
            }
            _ => false,
        }
    }

    /// herdr's daemon is this app's to install and start: asked for once.
    fn setup(&mut self) {
        if std::mem::replace(&mut self.setup_asked, true) {
            return;
        }
        let Some(l) = &self.link else { return };
        l.get("/api/herdr/setup".into(), |s, r, _| {
            let Some(l) = &s.link else { return };
            let phase = r.ok().and_then(|v| v.get("phase").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default();
            match phase.as_str() {
                "missing" | "not_installed" => s.place = Place::Settings,
                "stopped" | "installed" => l.post("/api/herdr/setup/start", json!({}), |s, r, _| s.report(r)),
                _ => {}
            }
        });
    }

    pub fn install_core(&mut self) {
        if let Some(l) = &self.link {
            l.post("/api/herdr/setup/install", json!({}), |s, r, _| s.report(r));
        }
    }

    pub fn snapshot(&mut self, snap: Snapshot, tx: &mut Tx) -> bool {
        if snap == self.snap {
            return false;
        }
        let before = self.pane(&self.sel).map(|p| (p.agent_status, p.blocked_kind.clone()));
        let had = !self.threads().is_empty();
        self.snap = snap;
        self.show_threads(had);
        if self.workspace(&self.fresh.workspace).is_none() {
            self.fresh.workspace = self.snap.workspaces.first().map(|w| w.workspace_id.clone()).unwrap_or_default();
        }
        let after = self.pane(&self.sel).map(|p| (p.agent_status, p.blocked_kind.clone()));
        if after.is_none() && matches!(self.place, Place::Chat | Place::Term) {
            self.leave();
            self.place = Place::New;
            tx.focus_when_shown("composer", false);
        } else if before != after {
            self.ask_pending();
        }
        true
    }

    /// What the agent on screen waits on, or suggests to say next.
    fn ask_pending(&mut self) {
        let Some(status) = self.current().filter(|p| !p.kind().is_empty()).map(|p| p.agent_status) else { return };
        if status == AgentStatus::Working {
            self.prompt = None;
            self.suggestion.clear();
            return;
        }
        // Claude Code writes its suggestion a moment after the turn ends.
        let waits: &[u64] = if status == AgentStatus::Blocked { &[0, 1500] } else { &[0, 4000, 9000] };
        for w in waits {
            self.fetch_pending(Duration::from_millis(*w));
        }
    }

    fn fetch_pending(&self, wait: Duration) {
        let Some(l) = &self.link else { return };
        let pane = self.sel.clone();
        l.get_after(wait, format!("/api/herdr/pending?pane={}", enc(&pane)), move |s, r, _| {
            let (Ok(mut v), true) = (r, s.sel == pane) else { return };
            if s.pane(&pane).is_some_and(|p| p.agent_status == AgentStatus::Working) {
                return;
            }
            let next: Option<Prompt> = v.get_mut("prompt").map(Value::take).filter(|p| !p.is_null()).and_then(read);
            if next != s.prompt {
                s.picked = next.iter().flat_map(|p| &p.options).filter(|o| o.checked == Some(true)).map(|o| o.number.clone()).collect();
                s.prompt = next;
            }
            let said = v.get("suggestion").and_then(Value::as_str).unwrap_or_default();
            if !said.is_empty() {
                s.suggestion = said.to_owned();
            } else if s.prompt.is_none() && s.suggestion.is_empty() {
                s.ask_offer();
            }
        });
    }

    /// What the agent's last reply offered to do.
    fn ask_offer(&self) {
        let (Some(l), text) = (&self.link, self.chat.last_reply()) else { return };
        if text.is_empty() || self.chat.pane != self.sel {
            return;
        }
        let pane = self.sel.clone();
        l.post("/api/herdr/offers", json!({"text": text}), move |s, r, _| {
            if let (Ok(v), true) = (r, s.sel == pane && s.suggestion.is_empty()) {
                s.suggestion = v.pointer("/offers/0").and_then(Value::as_str).unwrap_or_default().to_owned();
            }
        });
    }

    fn load_children(&mut self) {
        let (Some(l), true) = (&self.link, self.current().is_some()) else { return };
        let pane = self.sel.clone();
        l.get(format!("/api/lead/links?ref={}", enc(&format!("herdr:{pane}"))), move |s, r, _| {
            if let (Ok(v), true) = (r, s.sel == pane) {
                let all: Vec<Child> = read_list(v.get("children"));
                let had = !s.threads().is_empty();
                s.children = all.into_iter().filter(|c| !c.archived).collect();
                s.show_threads(had);
            }
        });
    }

    pub fn screen(&mut self, pane: &str, v: Value) -> bool {
        if self.sel != pane || self.place != Place::Term {
            return false;
        }
        match v.get("type").and_then(Value::as_str) {
            Some("screen") => {
                let text = v.pointer("/read/text").and_then(Value::as_str).unwrap_or_default();
                self.term.rows = ansi::rows(text, &TERM, ansi::font(TERM_SIZE, TERM_LINE));
                self.term.cols = v.get("cols").and_then(Value::as_u64).unwrap_or(80) as u16;
                let c = v.get("cursor");
                let at = |k: &str| c.and_then(|c| c.get(k)).and_then(Value::as_u64).map(|n| n as u16);
                let shown = c.and_then(|c| c.get("visible")).and_then(Value::as_bool).unwrap_or(false);
                self.term.cursor = at("col").zip(at("row")).filter(|_| shown);
                self.term.closed = false;
                true
            }
            Some("closed") => {
                self.term.closed = true;
                true
            }
            _ => false,
        }
    }

    // What the person does.

    fn leave(&mut self) {
        self.unwatch();
        self.prompt = None;
        self.picked.clear();
        self.suggestion.clear();
        self.children.clear();
        self.panel = None;
        self.menu = None;
        self.error.clear();
        self.loading_older = false;
        self.term = Term::default();
    }

    pub fn open(&mut self, pane: &str, tx: &mut Tx) {
        let shell = self.pane(pane).is_some_and(|p| p.kind().is_empty());
        if self.sel == pane && self.place == Place::Chat {
            return;
        }
        self.leave();
        self.sel = pane.to_owned();
        self.chat = Chat::new(pane);
        let slow = pane.to_owned();
        if let Some(l) = &self.link {
            l.run(
                |_| std::thread::sleep(Duration::from_millis(200)),
                move |s, (), _| {
                    if s.chat.pane == slow && s.chat.load == Load::Loading {
                        s.chat.load = Load::Slow;
                    }
                },
            );
        }
        if shell {
            self.show_term(tx);
        } else {
            self.show_chat(tx);
        }
        self.ask_pending();
        self.load_children();
    }

    pub fn show_chat(&mut self, tx: &mut Tx) {
        if let Some(w) = self.screen_watch.take() {
            w.stop();
        }
        self.place = Place::Chat;
        if self.watching.is_none() {
            self.watching = self.link.as_ref().map(|l| l.watch_chat(&self.sel));
        }
        tx.focus_when_shown("composer", false);
    }

    /// The agent's own screen. The chat's socket goes: one view, one feed.
    pub fn show_term(&mut self, tx: &mut Tx) {
        if let Some(w) = self.watching.take() {
            w.stop();
        }
        self.place = Place::Term;
        self.menu = None;
        self.term = Term::default();
        tx.focus_when_shown("term", false);
    }

    pub fn toggle_term(&mut self, tx: &mut Tx) {
        match self.place {
            Place::Term if self.current().is_some_and(|p| !p.kind().is_empty()) => self.show_chat(tx),
            Place::Chat => self.show_term(tx),
            _ => {}
        }
    }

    /// The terminal's room, in points, of cells `cw` wide.
    pub fn term_room(&mut self, w: f32, h: f32, cw: f32) {
        let fit = |room: f32, cell: f32| (room / cell).floor().clamp(2.0, 1000.0) as u16;
        let size = (fit(w, cw), fit(h, TERM_LINE));
        if self.place != Place::Term || size == self.term.size {
            return;
        }
        self.term.size = size;
        match (&self.screen_watch, &self.link) {
            (Some(s), _) => s.resize(size.0, size.1),
            (None, Some(l)) => self.screen_watch = Some(l.watch_screen(&self.sel, size.0, size.1)),
            _ => {}
        }
    }

    /// Out of sight, a conversation or an agent's screen has no reader: its
    /// feed stops, and starts again when the window shows.
    pub fn seen(&mut self, seen: bool) {
        if !seen {
            self.unwatch();
            return;
        }
        let Some(l) = &self.link else { return };
        let (cols, rows) = self.term.size;
        match self.place {
            Place::Chat if self.watching.is_none() => self.watching = Some(l.watch_chat(&self.sel)),
            Place::Term if self.screen_watch.is_none() && cols > 0 => self.screen_watch = Some(l.watch_screen(&self.sel, cols, rows)),
            _ => {}
        }
    }

    fn unwatch(&mut self) {
        for w in [self.watching.take(), self.screen_watch.take()].into_iter().flatten() {
            w.stop();
        }
    }

    pub fn go(&mut self, to: Place, tx: &mut Tx) {
        self.leave();
        self.sel.clear();
        self.place = to;
        if to == Place::New {
            tx.focus_when_shown("composer", false);
        }
    }

    pub fn send(&mut self, tx: &mut Tx) {
        let text = self.draft().text.trim().to_owned();
        if text.is_empty() || self.draft().is_composing() {
            return;
        }
        if self.place == Place::New {
            return self.launch(text, tx);
        }
        let (Some(l), pane) = (self.link.clone(), self.sel.clone()) else { return };
        self.draft().clear();
        self.suggestion.clear();
        self.error.clear();
        let key = self.chat.send(&text);
        tx.scroll_to_bottom("chat");
        l.prompt(&pane.clone(), &text.clone(), move |s, r, _| {
            if r.is_ok() {
                return;
            }
            if let Some(c) = s.chat_of(&pane) {
                c.unsend(&key);
            }
            // The words come back, unless new ones were typed meanwhile.
            let d = s.drafts.entry(pane).or_default();
            if d.text.is_empty() {
                *d = TextEdit::new(text);
            }
            s.report(r);
        });
    }

    fn launch(&mut self, text: String, _: &mut Tx) {
        let Some(l) = self.link.clone() else { return };
        if self.fresh.busy || self.fresh.agent.is_empty() || self.fresh.workspace.is_empty() {
            return;
        }
        self.fresh.busy = true;
        self.error.clear();
        let mut body = json!({
            "id": format!("rune-{:.0}", self.now()),
            "workspace_id": self.fresh.workspace,
            "agent": self.fresh.agent,
            "prompt": text,
        });
        if self.fresh.agent != "pi" {
            body["permission_mode"] = self.fresh.mode.wire().into();
        }
        if let Some(w) = self.workspace(&self.fresh.workspace).filter(|w| !w.folder.is_empty()) {
            body["cwd"] = w.folder.clone().into();
        }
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
            |s, r, tx| {
                s.fresh.busy = false;
                let v = match r {
                    Ok(v) => v,
                    Err(e) => return s.report::<()>(Err(e)),
                };
                match v.get("pane_id").and_then(Value::as_str) {
                    Some(p) => {
                        s.drafts.remove(NEW);
                        if s.place == Place::New {
                            s.open(p, tx);
                        }
                    }
                    None => s.error = v.get("reason").or(v.get("message")).and_then(Value::as_str).unwrap_or("启动失败").to_owned(),
                }
            },
        );
    }

    /// Esc to the agent, as its own terminal takes it.
    pub fn stop(&mut self) {
        self.key("esc");
    }

    fn key(&self, key: &str) {
        if let Some(l) = &self.link {
            l.type_at(&self.sel, Input::Key(key.into()));
        }
    }

    fn type_in(&self, text: &str) {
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

    pub fn submit_answers(&mut self) {
        self.reply(json!({"pane": self.sel, "submit": true}), true);
    }

    fn reply(&mut self, body: Value, done: bool) {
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

    /// The agents run here, so a file goes in by its path.
    pub fn add_files(&mut self, files: &[std::path::PathBuf], tx: &mut Tx) {
        let paths: Vec<String> = files
            .iter()
            .map(|f| {
                let p = f.display().to_string();
                if p.contains(char::is_whitespace) { format!("\"{p}\"") } else { p }
            })
            .collect();
        let d = self.draft();
        let gap = if d.text.is_empty() || d.text.ends_with(char::is_whitespace) { "" } else { " " };
        *d = TextEdit::new(format!("{}{gap}{} ", d.text, paths.join(" ")));
        tx.focus_when_shown("composer", false);
    }

    /// Delegation and swarms are skills of the agent: named first in a message,
    /// each agent's own way, they start.
    pub fn use_skill(&mut self, skill: &str, tx: &mut Tx) {
        self.menu = None;
        let agent = if self.place == Place::New { self.fresh.agent.clone() } else { self.current().map(|p| p.kind().to_owned()).unwrap_or_default() };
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

    pub fn pin(&mut self) {
        self.menu = None;
        let Some(tab) = self.current().map(|p| p.tab_id.clone()) else { return };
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
    pub fn archive(&mut self, tx: &mut Tx) {
        self.menu = None;
        let (Some(l), pane) = (self.link.clone(), self.sel.clone()) else { return };
        self.go(Place::New, tx);
        l.post("/api/herdr/archive", json!({"pane": pane}), |s, r, _| {
            s.report(r);
            s.load_archive();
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
            }
        });
    }

    pub fn close_shell(&mut self, tx: &mut Tx) {
        self.menu = None;
        let (Some(l), pane) = (self.link.clone(), self.sel.clone()) else { return };
        self.go(Place::New, tx);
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
                        s.snap.workspaces.push(Workspace { workspace_id: id.clone(), label: base(&dir).to_owned(), folder: dir });
                    }
                    s.fresh.workspace = id;
                }
                s.report(r);
            });
        });
    }

    // The side panel.

    pub fn toggle_changes(&mut self) {
        if matches!(self.panel, Some(Panel::Changes { .. })) {
            self.panel = None;
            return;
        }
        self.panel = Some(Panel::Changes { of: None, open: None });
        let Some(l) = &self.link else { return };
        let pane = self.sel.clone();
        l.get(format!("/api/git/changes?pane={}", enc(&pane)), move |s, r, _| {
            if let (true, Some(Panel::Changes { of, .. })) = (s.sel == pane, &mut s.panel) {
                *of = Some(r.ok().and_then(read).unwrap_or_default());
            }
        });
    }

    pub fn open_diff(&mut self, path: &str) {
        let Some(Panel::Changes { open, .. }) = &mut self.panel else { return };
        if open.as_ref().is_some_and(|o| o.0 == path) {
            *open = None;
            return;
        }
        *open = Some((path.to_owned(), Diff::default()));
        let Some(l) = &self.link else { return };
        let want = path.to_owned();
        l.get(format!("/api/git/diff?pane={}&path={}", enc(&self.sel), enc(path)), move |s, r, _| {
            if let Some(Panel::Changes { open: Some((p, d)), .. }) = &mut s.panel
                && *p == want
            {
                let v = r.unwrap_or_default();
                d.lines = Some(hunks(v.get("diff").and_then(Value::as_str).unwrap_or_default()));
                d.truncated = v.get("truncated").and_then(Value::as_bool).unwrap_or(false);
            }
        });
    }

    pub fn toggle_files(&mut self) {
        if matches!(self.panel, Some(Panel::Files { .. })) {
            self.panel = None;
            return;
        }
        self.panel = Some(Panel::Files { dirs: HashMap::new(), open: BTreeSet::new(), file: None });
        self.load_dir("");
    }

    pub fn toggle_dir(&mut self, path: &str) {
        let Some(Panel::Files { dirs, open, .. }) = &mut self.panel else { return };
        if open.remove(path) {
            return;
        }
        open.insert(path.to_owned());
        if !dirs.contains_key(path) {
            self.load_dir(path);
        }
    }

    fn load_dir(&self, dir: &str) {
        let Some(l) = &self.link else { return };
        let want = dir.to_owned();
        l.get(format!("/api/herdr/files?pane={}&dir={}", enc(&self.sel), enc(dir)), move |s, r, _| {
            let (Some(Panel::Files { dirs, .. }), Ok(v)) = (&mut s.panel, r) else { return };
            dirs.insert(want, nodes(v.get("files")));
        });
    }

    pub fn open_file(&mut self, path: Option<&str>) {
        let Some(Panel::Files { file, .. }) = &mut self.panel else { return };
        let Some(path) = path else {
            *file = None;
            return;
        };
        *file = Some((path.to_owned(), None));
        let Some(l) = &self.link else { return };
        let want = path.to_owned();
        l.get(format!("/api/herdr/files/content?pane={}&path={}", enc(&self.sel), enc(path)), move |s, r, _| {
            if let Some(Panel::Files { file: Some((p, t)), .. }) = &mut s.panel
                && *p == want
            {
                let text = r.ok().and_then(|v| v.get("content").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default();
                *t = Some(FileText { lines: text.lines().map(str::to_owned).collect() });
            }
        });
    }

    pub fn older(&mut self) {
        if self.chat.older && !self.loading_older {
            self.loading_older = true;
            if let Some(l) = &self.link {
                l.older(&self.sel, self.chat.start);
            }
        }
    }

    // Keys.

    /// The window's own shortcuts, before anything with focus.
    pub fn shortcut(&mut self, k: &KeyEvent, tx: &mut Tx) -> bool {
        if k.key == Key::Escape && self.menu.take().is_some() {
            return true;
        }
        if !k.mods.cmd || k.mods.alt || k.mods.shift {
            return false;
        }
        // Off macOS ⌘ is Ctrl, which the terminal needs for itself.
        if self.place == Place::Term && !cfg!(target_os = "macos") {
            return false;
        }
        match k.key {
            Key::Command('n') => self.go(Place::New, tx),
            Key::Command('k') => {
                self.search = Some(TextEdit::default());
                self.hide_side = false;
                tx.focus_when_shown("search", false);
            }
            Key::Command('b') => self.hide_side = !self.hide_side,
            Key::Command('j') => self.toggle_term(tx),
            Key::Command(',') => self.go(Place::Settings, tx),
            Key::Command(c @ '1'..='9') => {
                let n = c as usize - '1' as usize;
                let Some(id) = self.sections().active.get(n).map(|p| p.pane_id.clone()) else { return true };
                self.open(&id, tx);
            }
            _ => return false,
        }
        true
    }

    pub fn term_key(&mut self, k: &KeyEvent) -> bool {
        match term_input(k) {
            Some(Input::Text(t)) => self.type_in(&t),
            Some(Input::Key(n)) => self.key(&n),
            None => return false,
        }
        true
    }

    pub fn term_paths(&self, paths: &[String]) {
        let quoted: Vec<String> = paths.iter().map(|p| if p.contains(' ') { format!("'{p}'") } else { p.clone() }).collect();
        self.type_in(&format!("{} ", quoted.join(" ")));
    }

    pub fn paste(&mut self, text: &str, tx: &mut Tx) {
        match self.place {
            Place::Term => self.type_in(&pasted(text)),
            Place::Chat | Place::New => {
                let d = self.draft();
                *d = TextEdit::new(format!("{}{text}", d.text));
                tx.focus_when_shown("composer", false);
            }
            Place::Settings => {}
        }
    }
}

pub const TERM_SIZE: f32 = 13.0;
pub const TERM_LINE: f32 = 18.0;

fn find_pane(v: &Value) -> Option<String> {
    ["/result/pane/pane_id", "/result/root_pane/pane_id", "/result/pane_id", "/result/tab/pane_id"]
        .iter()
        .find_map(|p| v.pointer(p)?.as_str().map(str::to_owned))
}

fn nodes(v: Option<&Value>) -> Vec<Node> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|n| {
            let s = |k: &str| n.get(k).and_then(Value::as_str);
            let path = s("path")?;
            let dir = n.get("isDirectory").and_then(Value::as_bool).unwrap_or(false)
                || matches!(s("type"), Some("directory" | "folder"))
                || n.get("children").is_some_and(Value::is_array);
            Some(Node { name: s("name").unwrap_or_else(|| base(path)).to_owned(), path: path.to_owned(), dir })
        })
        .collect()
}

/// A diff from its first hunk on: the panel names the file already.
fn hunks(diff: &str) -> Vec<String> {
    diff.lines().skip_while(|l| !l.starts_with("@@")).map(str::to_owned).collect()
}

pub fn base(path: &str) -> &str {
    path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path)
}

pub fn project_name(w: &Workspace) -> &str {
    if w.label.is_empty() { base(&w.folder) } else { &w.label }
}

/// How long ago, as the sidebar says it. `ago` in milliseconds.
pub fn since(ago: f64) -> String {
    let m = (ago / 60_000.0).max(0.0) as i64;
    match m {
        0 => "刚刚".into(),
        1..=59 => format!("{m} 分"),
        60..=1439 => format!("{} 小时", m / 60),
        _ => format!("{} 天", m / 1440),
    }
}

#[derive(Debug, PartialEq)]
pub enum Input {
    Text(String),
    Key(String),
}

/// What a key sends to an agent's terminal (desktop-native's
/// `TerminalKeyInput`): by name where herdr has one, so that it encodes it for
/// the program's own modes, else as xterm's bytes.
pub fn term_input(k: &KeyEvent) -> Option<Input> {
    let m = k.mods;
    let mac_cmd = cfg!(target_os = "macos") && m.cmd;
    if mac_cmd {
        if m.ctrl || m.alt {
            return None;
        }
        return match k.key {
            Key::Left => Some(Input::Key("ctrl+a".into())),
            Key::Right => Some(Input::Key("ctrl+e".into())),
            Key::Backspace => Some(Input::Key("ctrl+u".into())),
            _ => None,
        };
    }
    let code = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl);
    let csi = |end: &str| {
        Some(Input::Text(match end.parse::<u8>() {
            Ok(n) if code > 1 => format!("\x1b[{n};{code}~"),
            Ok(n) => format!("\x1b[{n}~"),
            Err(_) if code > 1 => format!("\x1b[1;{code}{end}"),
            Err(_) => format!("\x1b[{end}"),
        }))
    };
    let mut held = String::new();
    for (on, name) in [(m.ctrl, "ctrl+"), (m.alt, "alt+"), (m.shift, "shift+")] {
        if on {
            held.push_str(name);
        }
    }
    let named = |n: &str| Some(Input::Key(format!("{held}{n}")));
    match &k.key {
        Key::Home => csi("H"),
        Key::End => csi("F"),
        Key::Insert => csi("2"),
        Key::Delete => csi("3"),
        Key::PageUp => csi("5"),
        Key::PageDown => csi("6"),
        Key::Enter => named("enter"),
        Key::Tab => named("tab"),
        Key::Escape => named("esc"),
        Key::Backspace => named("backspace"),
        Key::Up => named("up"),
        Key::Down => named("down"),
        Key::Left => named("left"),
        Key::Right => named("right"),
        Key::Function(n @ 1..=12) => named(&format!("f{n}")),
        Key::Command(' ') => named("space"),
        Key::Command(c) => named(&c.to_string()),
        Key::Text(t) if m.ctrl || m.alt => {
            let t = t.to_lowercase();
            if t == " " { named("space") } else { named(&t) }
        }
        Key::Text(t) => Some(Input::Text(t.clone())),
        _ => None,
    }
}

/// Lines pasted into a terminal, marked so that none of them is submitted.
fn pasted(text: &str) -> String {
    let t = text.replace("\r\n", "\r").replace('\n', "\r");
    if t.contains('\r') { format!("\x1b[200~{t}\x1b[201~") } else { t }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn key(key: Key, mods: Mods) -> Option<Input> {
        term_input(&KeyEvent { key, mods })
    }

    fn pane(id: &str, status: AgentStatus, at: f64) -> Pane {
        Pane { pane_id: id.into(), tab_id: format!("t-{id}"), agent: "claude".into(), agent_status: status, last_active: at, ..Pane::default() }
    }

    #[test]
    fn sessions_group_as_t3_does() {
        let mut u = Ui {
            snap: Snapshot {
                panes: vec![
                    pane("idle", AgentStatus::Idle, 5.0),
                    pane("asks", AgentStatus::Blocked, 1.0),
                    pane("busy", AgentStatus::Working, 9.0),
                    pane("pinned", AgentStatus::Working, 0.0),
                    Pane { parent_pane_id: "busy".into(), ..pane("helper", AgentStatus::Working, 9.0) },
                    Pane { agent: String::new(), ..pane("sh", AgentStatus::Unknown, 3.0) },
                ],
                ..Snapshot::default()
            },
            pins: vec!["t-pinned".into()],
            ..Ui::default()
        };
        let ids = |v: &[&Pane]| v.iter().map(|p| p.pane_id.clone()).collect::<Vec<_>>();
        let s = u.sections();
        assert_eq!(ids(&s.active), ["pinned", "asks", "idle"]);
        assert_eq!(ids(&s.working), ["busy"]);
        assert_eq!(ids(&s.shells), ["sh"]);
        assert_eq!(u.helpers("busy"), 1);
        u.search = Some(TextEdit::new("nothing like it"));
        assert_eq!(u.sections(), Sections::default());
    }

    #[test]
    fn keys_reach_the_terminal() {
        let none = Mods::NONE;
        let ctrl = Mods { ctrl: true, ..none };
        assert_eq!(key(Key::Text("a".into()), none), Some(Input::Text("a".into())));
        assert_eq!(key(Key::Text("c".into()), ctrl), Some(Input::Key("ctrl+c".into())));
        assert_eq!(key(Key::Enter, Mods { shift: true, ..none }), Some(Input::Key("shift+enter".into())));
        assert_eq!(key(Key::Home, none), Some(Input::Text("\x1b[H".into())));
        assert_eq!(key(Key::PageUp, ctrl), Some(Input::Text("\x1b[5;5~".into())));
        assert_eq!(key(Key::CapsLock, none), None);
    }

    #[test]
    fn pasted_lines_are_not_submitted() {
        assert_eq!(pasted("a"), "a");
        assert_eq!(pasted("a\r\nb\n"), "\x1b[200~a\rb\r\x1b[201~");
    }

    #[test]
    fn a_diff_starts_at_its_hunks() {
        assert_eq!(hunks("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b"), ["@@ -1 +1 @@", "-a", "+b"]);
    }
}
