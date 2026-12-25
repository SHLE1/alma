//! What the window shows, and everything a person can do to it. No drawing.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{FileDialogOptions, GridRow, Key, KeyEvent, TextEdit, Tx};
use serde_json::{Value, json};

use crate::agents::{Models, Pick};
use crate::ansi;
use crate::chat::{Body, Chat, Load, Turn};
use crate::link::{self, Link, Watch};
use crate::model::{AgentStatus, Archived, Changes, Child, Pane, Prompt, Snapshot, Workspace, is_home, read, read_list};
use crate::net::{Failed, enc};
use crate::theme::TERM;

mod acts;
mod complete;
mod compose;
mod files;
mod find;
mod git;
mod helper;
mod keys;
mod notes;
pub mod notify;
pub mod prefs;
mod health;
mod models;
mod pictures;
mod queue;
mod remark;
mod session;
mod shots;

pub use find::{Find, matches};
pub use git::*;
pub use helper::Helper;
pub use acts::{Acts, Found, Rewind};
#[cfg(feature = "dev")]
pub use acts::{Lost, Rename};
pub use keys::Input;
pub use pictures::SIDE;
pub use remark::{Past, Remark, Span, Spans, numbers};
pub use shots::Shot;

pub const TERM_SIZE: f32 = 13.0;
pub const TERM_LINE: f32 = 18.0;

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
    Model,
    Project,
    Handoff,
    /// What there is to do in the repository, and which branch gets it.
    Git,
    GitWhere,
    /// How a pull request is merged.
    Way,
    /// Which changes the panel shows.
    Span,
    /// Where a new session works, and what its worktree starts from.
    Apart,
    From,
    /// A session's in the sidebar, where it was right-clicked.
    Card,
    /// When to send what is written.
    Later,
    /// A session's own, under its header button.
    Session,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Permission {
    #[default]
    Ask,
    /// It edits the project's files, and asks for the rest.
    Edits,
    Auto,
    Bypass,
}

impl Permission {
    pub const ALL: [Permission; 4] = [Permission::Ask, Permission::Edits, Permission::Auto, Permission::Bypass];

    pub fn name(self) -> &'static str {
        match self {
            Permission::Ask => "每次确认",
            Permission::Edits => "允许编辑",
            Permission::Auto => "自动",
            Permission::Bypass => "完全访问",
        }
    }

    pub fn wire(self) -> &'static str {
        match self {
            Permission::Ask => "ask",
            Permission::Edits => "edits",
            Permission::Auto => "auto",
            Permission::Bypass => "bypass",
        }
    }

    pub fn of(p: &Pane) -> Permission {
        match p.permission_mode.as_str() {
            "edits" => Permission::Edits,
            "auto" => Permission::Auto,
            "bypass" => Permission::Bypass,
            "" if matches!(p.kind(), "pi" | "omp") => Permission::Bypass,
            _ => Permission::Ask,
        }
    }

    /// Whether `agent` has this mode: only Claude and Codex tell
    /// some of what they do apart.
    pub fn fits(self, agent: &str) -> bool {
        !matches!(self, Permission::Edits | Permission::Auto) || matches!(agent, "claude" | "codex")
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
    Pull(Option<Pull>),
    Helper(Helper),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    pub lines: Option<Vec<String>>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileText {
    pub lines: Vec<String>,
    /// Each line's colours; none when its language isn't known.
    pub colours: Vec<Vec<rune_kit_core::syntax::Highlight>>,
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
    /// The sessions there were when the one on its way was sent off.
    pub before: Vec<String>,
    pub mode: Permission,
    /// The model chosen for each agent.
    pub picks: HashMap<String, Pick>,
    pub busy: bool,
    /// A worktree of its own, once picked, and what it starts from.
    /// Each with the project it was picked for.
    pub apart: Option<(String, bool)>,
    pub from: Option<(String, String)>,
}

/// A session on its way: shown before herdr lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Starting {
    pub agent: String,
    pub project: String,
    pub title: String,
}

#[derive(Default)]
pub struct Ui {
    pub link: Option<Link>,
    pub online: Online,
    pub snap: Snapshot,
    pub pins: Vec<String>,
    pub archived: Vec<Archived>,
    pub installed: Vec<String>,
    pub prefs: prefs::Prefs,
    pub set: prefs::Settings,
    pub muted_tabs: Vec<String>,
    /// What the agent on screen can be on, and whose this is: agent, folder.
    pub models: Models,
    models_of: (String, String),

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
    /// Words being looked for in the conversation.
    pub find: Option<Find>,
    pub git: Git,

    pub drafts: HashMap<String, TextEdit>,
    pub shots: HashMap<String, Vec<shots::Shot>>,
    pub notes: HashMap<String, Vec<crate::notes::Note>>,
    pub selected: Option<notes::Selected>,
    shot_keys: u64,
    /// Waiting messages open in the composer, by session.
    pub edits: HashMap<String, queue::Edit>,
    pub complete: complete::Complete,
    /// The sent message that was called back, counted from the latest, and its
    /// words: once changed, it is a draft like any other.
    recalled: Option<(usize, String)>,
    /// A time being typed, to send at.
    pub later: TextEdit,
    pub all_waiting: bool,
    pub search: Option<TextEdit>,
    pub fresh: Fresh,
    pub starting: Option<Starting>,
    pictures: pictures::Pictures,
    pub machine: crate::machine::Machine,
    pub menu: Option<Menu>,
    pub show_working: bool,
    pub show_done: bool,
    pub show_todos: bool,
    /// The chat is scrolled away from its end.
    pub away: bool,
    pub hide_side: bool,
    pub error: String,
    pub acts: Acts,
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

    /// The agent the composer writes to.
    pub fn agent(&self) -> &str {
        match (&self.starting, self.place) {
            (_, Place::New) => &self.fresh.agent,
            (Some(n), _) => &n.agent,
            _ => self.current().map_or("", |p| p.kind()),
        }
    }

    pub fn mode(&self) -> Permission {
        if self.place == Place::New || self.starting.is_some() { self.fresh.mode } else { self.current().map(Permission::of).unwrap_or_default() }
    }

    /// The turn that runs on screen, if one does.
    pub fn turn(&self) -> Option<Turn> {
        /// How long a message may take to set an agent to work.
        const TAKE: f64 = 20_000.0;
        let status = self.current().map(|p| p.agent_status);
        let sent = self.starting.is_some() || self.chat.sent.iter().any(|s| self.now() - s.at < TAKE);
        let on = match status {
            Some(AgentStatus::Working) => true,
            Some(AgentStatus::Blocked) => false,
            _ => sent && self.prompt.is_none(),
        };
        (on && self.place == Place::Chat).then(|| self.chat.turn())
    }

    /// herdr lists the session that was started: it speaks for itself.
    fn settled(&mut self) {
        if self.current().is_some_and(|p| !p.kind().is_empty()) {
            self.starting = None;
        }
    }

    pub fn workspace(&self, id: &str) -> Option<&Workspace> {
        self.snap.workspaces.iter().find(|w| w.workspace_id == id)
    }

    /// The project a session is of, "" for one in the home folder.
    pub fn project<'a>(&'a self, p: &'a Pane) -> &'a str {
        let w = self.workspace(&p.workspace_id);
        match w {
            Some(w) if w.is_home() => "",
            Some(w) if !project_name(w).is_empty() => project_name(w),
            _ => project_at(&p.cwd),
        }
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

    /// A session still being opened: it may ask, and be answered, on its way.
    fn coming(&self, p: &Pane) -> bool {
        self.fresh.busy && p.parent_pane_id.is_empty() && !self.fresh.before.contains(&p.pane_id)
    }

    pub fn sections(&self) -> Sections<'_> {
        let mut s = Sections::default();
        let find = self.search.as_ref().map(|t| t.text.trim().to_lowercase()).unwrap_or_default();
        for p in &self.snap.panes {
            if self.coming(p) || self.snap.panes.iter().any(|q| q.pane_id == p.parent_pane_id) || !find.is_empty() && !p.title().to_lowercase().contains(&find) && !self.project(p).to_lowercase().contains(&find) {
                continue;
            }
            match p.agent_status {
                // A session's shell, before its agent is up in it.
                _ if p.kind().is_empty() && self.starting.is_some() => {}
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
        l.get("/api/herdr/pins".into(), |s, r, _| {
            if let Ok(v) = r {
                s.read_pins(&v);
            }
        });
        self.load_agents();
        self.load_prefs();
        self.load_archive();
        if self.machine.name.is_empty() {
            l.run(|_| crate::machine::read(), |s, m, _| s.machine = m);
        }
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
                let went = self.read_setup(&v);
                std::mem::replace(&mut self.online, next.clone()) != next || went
            }
            Some("prefs_changed") => {
                self.read_prefs(v.get("prefs").cloned().unwrap_or_default());
                true
            }
            Some("pins") => {
                self.read_pins(&v);
                true
            }
            Some("archived") => {
                self.load_archive();
                false
            }
            // A first message held back while the agent asked something.
            Some("prompt_unsent") => {
                let of = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
                self.unsent(of("pane_id"), of("text").to_owned());
                if of("reason") == "agent_gone" {
                    self.give_back(NEW, of("text"));
                    if self.sel == of("pane_id") {
                        self.starting = None;
                        self.go(Place::New, tx);
                    }
                }
                true
            }
            Some("git_step") => self.git_stepped(&v),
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
        l.get("/api/herdr/setup".into(), |s, r, tx| {
            let Some(l) = &s.link else { return };
            let phase = r.ok().and_then(|v| v.get("phase").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default();
            match phase.as_str() {
                "missing" | "not_installed" => s.go(Place::Settings, tx),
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
        self.announce(&snap);
        self.snap = snap;
        self.load_logos();
        self.show_threads(had);
        if self.workspace(&self.fresh.workspace).is_none() {
            self.fresh.workspace = self.snap.workspaces.first().map(|w| w.workspace_id.clone()).unwrap_or_default();
        }
        self.settled();
        self.load_models();
        let after = self.pane(&self.sel).map(|p| (p.agent_status, p.blocked_kind.clone()));
        if self.starting.is_some() {
            return true;
        }
        if after.is_none() && matches!(self.place, Place::Chat | Place::Term) {
            self.leave();
            self.place = Place::New;
            tx.focus_when_shown("composer", false);
        } else if before != after {
            self.ask_pending();
            self.load_git();
            self.see_again();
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
        self.selected = None;
        self.suggestion.clear();
        self.children.clear();
        self.panel = None;
        self.find = None;
        self.git.leave();
        self.menu = None;
        self.error.clear();
        self.acts.leave();
        self.recalled = None;
        self.loading_older = false;
        self.away = false;
        self.starting = None;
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
        self.load_models();
        self.ask_pending();
        self.load_children();
        self.load_git();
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
        if to == Place::Settings {
            if self.place != Place::Settings {
                self.set.from.clone_from(&self.sel);
            }
            self.turn_to(self.set.page);
        }
        self.sel.clear();
        self.place = to;
        if to == Place::New {
            if self.draft().text.is_empty() {
                self.fresh_defaults();
            }
            tx.focus_when_shown("composer", false);
        }
        self.load_models();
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
}

fn find_pane(v: &Value) -> Option<String> {
    ["/result/pane/pane_id", "/result/root_pane/pane_id", "/result/pane_id", "/result/tab/pane_id"]
        .iter()
        .find_map(|p| v.pointer(p)?.as_str().map(str::to_owned))
}

pub fn base(path: &str) -> &str {
    path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The project a folder is, by name: the home folder is none.
pub fn project_at(path: &str) -> &str {
    if is_home(path) { "" } else { base(path) }
}

/// A project's name; the home folder stands for having none, as T3's scratch
/// project does.
pub fn project_name(w: &Workspace) -> &str {
    if w.is_home() { "无项目" } else if w.label.is_empty() { base(&w.folder) } else { &w.label }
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

#[cfg(test)]
mod tests {
    use super::*;
    use super::files::hunks;
    use super::keys::{pasted, term_input};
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
        // What was said counts once a name doesn't.
        u.archived = vec![Archived { id: "x".into(), title: "Fix the tray".into(), ..Archived::default() }];
        u.acts.hits.live = vec![("idle".into(), "a".into()), ("gone".into(), "b".into())];
        u.acts.hits.archived = vec![("x".into(), "c".into())];
        let found = |u: &Ui| u.found().iter().map(|f| match f {
            Found::Live(p, w) => format!("{} {w}", p.pane_id),
            Found::Archived(a, w) => format!("{} {w}", a.id),
        }).collect::<Vec<_>>();
        assert_eq!(found(&u), ["idle a", "x c"]);
        u.search = Some(TextEdit::new("tray"));
        assert_eq!(found(&u), ["x ", "idle a"], "by name first, and once");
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
