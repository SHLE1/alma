//! The person's settings: what alma-core keeps of them, and what the settings
//! page does.

use std::sync::LazyLock;

use rune::{Chord, ChordKey, ChordMod, KeyPlatform};
use serde::Deserialize;

use super::*;

/// GET /api/prefs.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    pub agent: String,
    pub permission: String,
    pub models: HashMap<String, Pick>,
    pub notify: String,
    /// The shortcuts changed from the app's own; "" is none.
    pub keys: HashMap<String, String>,
    pub worktrees_dir: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { agent: String::new(), permission: "ask".into(), models: HashMap::new(), notify: "banner".into(), keys: HashMap::new(), worktrees_dir: String::new() }
    }
}

impl Prefs {
    /// What `agent` starts on, where that was chosen.
    pub fn model(&self, agent: &str) -> Option<&Pick> {
        self.models.get(agent)
    }

    pub fn permission(&self) -> Permission {
        Permission::ALL.into_iter().find(|m| m.wire() == self.permission).unwrap_or_default()
    }

    pub fn chord(&self, c: Command) -> Option<Chord> {
        let spec = self.keys.get(c.id()).map_or(c.preset(), String::as_str);
        Chord::parse(spec).ok()
    }

    fn command(&self, k: &KeyEvent, tx: &Tx) -> Option<Command> {
        COMMANDS.iter().map(|c| c.0).find(|c| self.chord(*c).is_some_and(|h| h.matches_tx(k, tx)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    New,
    Search,
    Find,
    Side,
    Term,
    Files,
    Changes,
    Shell,
    Next,
    Previous,
    Pin,
    Archive,
    Settings,
}

/// Every shortcut: its command, its id in prefs.json, its name, and its keys
/// until others are chosen (T3 Code's, where it has the same).
pub const COMMANDS: &[(Command, &str, &str, &str)] = &[
    (Command::New, "new", "新会话", "mod+n"),
    (Command::Search, "search", "搜索", "mod+k"),
    (Command::Find, "find", "在对话中查找", "mod+f"),
    (Command::Previous, "previous", "上一个会话", "mod+shift+["),
    (Command::Next, "next", "下一个会话", "mod+shift+]"),
    (Command::Term, "term", "切换对话和终端", "mod+j"),
    (Command::Changes, "changes", "改动", "mod+d"),
    (Command::Files, "files", "文件", "mod+p"),
    (Command::Shell, "shell", "新终端", ""),
    (Command::Pin, "pin", "置顶", "mod+shift+p"),
    (Command::Archive, "archive", "标为已处理", "mod+shift+s"),
    (Command::Side, "side", "侧栏", "mod+b"),
    (Command::Settings, "settings", "设置", "mod+,"),
];

impl Command {
    fn row(self) -> &'static (Command, &'static str, &'static str, &'static str) {
        COMMANDS.iter().find(|c| c.0 == self).unwrap_or(&COMMANDS[0])
    }

    pub fn id(self) -> &'static str {
        self.row().1
    }

    fn preset(self) -> &'static str {
        self.row().3
    }
}

/// What the system, text fields and the numbered sessions keep for themselves.
static TAKEN: LazyLock<Vec<Chord>> = LazyLock::new(|| {
    let mut all = Vec::new();
    for k in "qwhmacvxz123456789".chars() {
        all.push(Chord::new(ChordKey::Char(k)).with(ChordMod::Primary));
    }
    all.push(Chord::new(ChordKey::Char('z')).with(ChordMod::Primary).with(ChordMod::Shift));
    all
});

/// The keys pressed, as a shortcut that can be kept: with ⌘, ⌃ or ⌥ held, or
/// a function key.
fn chord_of(k: &KeyEvent, base: Option<char>) -> Option<Chord> {
    let key = match &k.key {
        Key::Command(c) => ChordKey::Char(base.unwrap_or(*c)),
        Key::Text(t) => ChordKey::Char(base.or_else(|| t.chars().next())?),
        Key::Function(n) => ChordKey::Function(*n),
        Key::Enter => ChordKey::Enter,
        Key::Tab => ChordKey::Tab,
        Key::Backspace => ChordKey::Backspace,
        Key::Delete => ChordKey::Delete,
        Key::Left => ChordKey::Left,
        Key::Right => ChordKey::Right,
        Key::Up => ChordKey::Up,
        Key::Down => ChordKey::Down,
        Key::Home => ChordKey::Home,
        Key::End => ChordKey::End,
        Key::PageUp => ChordKey::PageUp,
        Key::PageDown => ChordKey::PageDown,
        _ => return None,
    };
    let m = k.mods;
    // Off macOS Ctrl is `cmd` too, and is written once.
    let ctrl = m.ctrl && (cfg!(target_os = "macos") || !m.cmd);
    if !(m.cmd || ctrl || m.alt || matches!(key, ChordKey::Function(_))) {
        return None;
    }
    let mut c = Chord::new(key);
    for (on, held) in [(m.cmd, ChordMod::Primary), (ctrl, ChordMod::Ctrl), (m.alt, ChordMod::Alt), (m.shift, ChordMod::Shift)] {
        if on {
            c = c.with(held);
        }
    }
    Some(c)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    General,
    Agents,
    Keys,
    Worktrees,
    Archive,
}

/// An agent, or Herdr Core, being installed.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Install {
    pub kind: String,
    pub phase: String,
    pub progress: Option<f64>,
    pub error: String,
}

impl Install {
    pub fn busy(&self) -> bool {
        matches!(self.phase.as_str(), "queued" | "installing" | "starting")
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Worktree {
    pub path: String,
    pub branch: String,
    pub main: bool,
}

/// The settings page, while it is open.
#[derive(Debug, Default)]
pub struct Settings {
    pub page: Page,
    /// The session it was opened over.
    pub from: String,
    /// The list that is down, by the key of its button.
    pub open: Option<String>,
    pub recording: Option<Command>,
    /// What a second press deletes: a chat's id, a worktree's path.
    pub sure: String,
    pub find: TextEdit,
    pub core: Install,
    pub installs: Vec<Install>,
    pub installable: Vec<String>,
    pub models: HashMap<String, Models>,
    pub worktrees: HashMap<String, Vec<Worktree>>,
    /// Minutes until an idle agent sleeps; 0 for never.
    pub sleep: u32,
    pub muted: Vec<String>,
}

impl Ui {
    pub(super) fn load_prefs(&self) {
        let Some(l) = &self.link else { return };
        l.get("/api/prefs".into(), |s, r, _| {
            if let Ok(v) = r {
                s.read_prefs(v);
            }
        });
        l.get("/api/herdr/mutes".into(), |s, r, _| {
            if let Ok(v) = r {
                s.set.muted = read_list(v.get("workspaces"));
                s.muted_tabs = read_list(v.get("tabs"));
            }
        });
    }

    pub(super) fn read_prefs(&mut self, v: Value) {
        let Some(p) = read(v) else { return };
        // What was picked for the next session outlives news of no change.
        if self.prefs != p || self.fresh.agent.is_empty() {
            self.prefs = p;
            self.fresh_defaults();
        }
    }

    /// A new session starts as the settings say.
    pub(super) fn fresh_defaults(&mut self) {
        let has = |a: &str| self.installed.iter().any(|i| i == a);
        // With no default, the last one chosen by hand stays.
        let mine = if self.prefs.agent.is_empty() { &self.fresh.agent } else { &self.prefs.agent };
        let first = [mine.as_str(), "claude", "codex", "pi"].into_iter().find(|a| has(a));
        self.fresh.agent = first.or(self.installed.first().map(String::as_str)).unwrap_or_default().to_owned();
        let mode = self.prefs.permission();
        self.fresh.mode = if mode.fits(&self.fresh.agent) { mode } else { Permission::Ask };
        self.load_models();
    }

    /// Changes settings here at once and in alma-core, which has the last word.
    fn prefer(&mut self, change: Value) {
        self.set.open = None;
        let Some(l) = &self.link else { return };
        l.run(
            move |port| crate::net::request(port, "PUT", "/api/prefs", Some(&change), Duration::from_secs(30)),
            |s, r, _| match r {
                Ok(v) => s.read_prefs(v),
                Err(e) => {
                    s.report::<()>(Err(e));
                    s.load_prefs();
                }
            },
        );
    }

    pub fn set_agent(&mut self, agent: &str) {
        self.prefs.agent = agent.to_owned();
        self.fresh_defaults();
        self.prefer(json!({"agent": agent}));
    }

    pub fn set_permission(&mut self, m: Permission) {
        self.prefs.permission = m.wire().to_owned();
        self.fresh_defaults();
        self.prefer(json!({"permission": m.wire()}));
    }

    pub fn set_notify(&mut self, how: &str) {
        if how != "off" {
            rune_notify::request_permission(|_| {});
        }
        self.prefs.notify = how.to_owned();
        self.prefer(json!({"notify": how}));
    }

    pub fn prefer_model(&mut self, agent: &str, model: &str) {
        let mut p = self.prefs.models.get(agent).cloned().unwrap_or_default();
        model.clone_into(&mut p.model);
        // A level the new model doesn't take goes back to its own.
        if !self.set.models.get(agent).is_some_and(|m| m.levels(model).contains(&p.effort)) {
            p.effort.clear();
        }
        self.keep_model(agent, p);
    }

    pub fn prefer_effort(&mut self, agent: &str, effort: &str) {
        let p = self.prefs.models.get(agent).cloned().unwrap_or_default();
        self.keep_model(agent, Pick { effort: effort.to_owned(), ..p });
    }

    fn keep_model(&mut self, agent: &str, p: Pick) {
        self.fresh.picks.remove(agent);
        let wire = if p == Pick::default() { Value::Null } else { json!({"model": p.model, "effort": p.effort}) };
        if wire.is_null() {
            self.prefs.models.remove(agent);
        } else {
            self.prefs.models.insert(agent.to_owned(), p);
        }
        self.prefer(json!({"models": {agent: wire}}));
    }

    // Shortcuts.

    pub(super) fn command_for(&mut self, k: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(c) = self.prefs.command(k, tx) else { return false };
        self.run(c, tx);
        true
    }

    fn run(&mut self, c: Command, tx: &mut Tx) {
        let open = self.current().map(|p| p.kind().is_empty());
        match (c, open) {
            (Command::New, _) => self.go(Place::New, tx),
            (Command::Search, _) => {
                if self.place == Place::Settings {
                    self.go(Place::New, tx);
                }
                self.search = Some(TextEdit::default());
                self.hide_side = false;
                tx.focus_when_shown("search", false);
            }
            (Command::Find, _) => self.open_find(tx),
            (Command::Side, _) => self.hide_side = !self.hide_side,
            (Command::Settings, _) => self.go(Place::Settings, tx),
            (Command::Next, _) => self.step(1, tx),
            (Command::Previous, _) => self.step(-1, tx),
            (Command::Term, Some(_)) => self.toggle_term(tx),
            (Command::Files, Some(_)) => self.toggle_files(),
            (Command::Changes, Some(_)) => self.toggle_changes(),
            (Command::Shell, Some(_)) => self.new_shell(),
            (Command::Pin, Some(false)) => self.pin(&self.sel.clone()),
            (Command::Archive, Some(false)) => self.archive(&self.sel.clone(), tx),
            _ => {}
        }
    }

    /// The session `by` places down the sidebar, around its ends.
    fn step(&mut self, by: isize, tx: &mut Tx) {
        let s = self.sections();
        let all: Vec<&str> = s.active.iter().chain(&s.shells).chain(&s.working).map(|p| p.pane_id.as_str()).collect();
        if all.is_empty() {
            return;
        }
        let at = all.iter().position(|id| *id == self.sel);
        let to = match at {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by > 0 => 0,
            None => all.len() - 1,
        };
        let id = all[to].to_owned();
        self.open(&id, tx);
    }

    /// While a shortcut is being chosen, the keys pressed are the answer.
    pub(super) fn record_key(&mut self, k: &KeyEvent, tx: &Tx) -> bool {
        let Some(c) = self.set.recording else { return false };
        if k.key == Key::Escape {
            self.set.recording = None;
            return true;
        }
        let here = KeyPlatform::current();
        if let Some(chord) = chord_of(k, tx.key_base()).filter(|h| !TAKEN.iter().any(|t| t.same_keys(h, here))) {
            self.bind(c, chord);
        }
        true
    }

    /// One set of keys does one thing: another command that had them loses them.
    fn bind(&mut self, c: Command, chord: Chord) {
        let mut change = self.losing(c, &chord);
        change.insert(c.id().into(), chord.to_string().into());
        self.set.recording = None;
        self.rebind(change);
    }

    pub fn reset_key(&mut self, c: Command) {
        let mut change = Chord::parse(c.preset()).map(|h| self.losing(c, &h)).unwrap_or_default();
        change.insert(c.id().into(), Value::Null);
        self.set.recording = None;
        self.rebind(change);
    }

    fn losing(&self, c: Command, chord: &Chord) -> serde_json::Map<String, Value> {
        let had = |o: &Command| *o != c && self.prefs.chord(*o).is_some_and(|h| h.same_keys(chord, KeyPlatform::current()));
        COMMANDS.iter().filter(|o| had(&o.0)).map(|o| (o.1.to_owned(), "".into())).collect()
    }

    fn rebind(&mut self, change: serde_json::Map<String, Value>) {
        for (id, keys) in &change {
            match keys.as_str() {
                Some(k) => self.prefs.keys.insert(id.clone(), k.to_owned()),
                None => self.prefs.keys.remove(id),
            };
        }
        self.prefer(json!({"keys": change}));
    }

    // The page.

    pub fn turn_to(&mut self, page: Page) {
        self.set.page = page;
        self.set.open = None;
        self.set.recording = None;
        self.set.sure.clear();
        self.error.clear();
        let Some(l) = &self.link else { return };
        match page {
            Page::General => l.get("/api/herdr/archive".into(), |s, r, _| {
                if let Ok(v) = r {
                    s.read_sleep(&v);
                }
            }),
            Page::Agents => {
                self.load_agents();
                self.load_all_models();
            }
            Page::Worktrees => self.load_worktrees(),
            Page::Archive => self.load_archive(),
            Page::Keys => {}
        }
    }

    /// Back to the session the settings were opened over.
    pub fn leave_settings(&mut self, tx: &mut Tx) {
        let from = std::mem::take(&mut self.set.from);
        if self.pane(&from).is_some() { self.open(&from, tx) } else { self.go(Place::New, tx) }
    }

    fn read_sleep(&mut self, v: &Value) {
        let Some(v) = v.get("settings") else { return };
        let on = v.get("sleep_enabled").and_then(Value::as_bool).unwrap_or(true);
        self.set.sleep = if on { v.get("sleep_minutes").and_then(Value::as_f64).unwrap_or(30.0) as u32 } else { 0 };
    }

    pub fn set_sleep(&mut self, minutes: u32) {
        self.set.open = None;
        self.set.sleep = minutes;
        let Some(l) = &self.link else { return };
        // Never is never, for the sessions a lead or a swarm started too.
        let mut change = json!({"sleep_enabled": minutes > 0, "reap_enabled": minutes > 0});
        if minutes > 0 {
            change["sleep_minutes"] = minutes.into();
        }
        l.put("/api/herdr/archive/settings", change);
    }

    pub fn mute(&mut self, workspace: &str) {
        let had = self.set.muted.len();
        self.set.muted.retain(|w| w != workspace);
        let muted = self.set.muted.len() == had;
        if muted {
            self.set.muted.push(workspace.to_owned());
        }
        if let Some(l) = &self.link {
            l.put("/api/herdr/mutes", json!({"workspace": workspace, "muted": muted}));
        }
    }

    // Agents.

    pub(super) fn load_agents(&self) {
        let Some(l) = &self.link else { return };
        l.get("/api/herdr/agents".into(), |s, r, _| {
            let Ok(v) = r else { return };
            s.set.installable = read_list(v.get("installable"));
            let now: Vec<String> = read_list(v.get("installed"));
            if now != s.installed {
                s.installed = now;
                s.fresh_defaults();
                if s.set.page == Page::Agents && s.place == Place::Settings {
                    s.load_all_models();
                }
            }
        });
    }

    fn load_all_models(&self) {
        let Some(l) = &self.link else { return };
        for a in &self.installed {
            let agent = a.clone();
            l.get(format!("/api/herdr/models?agent={}", enc(a)), move |s, r, _| {
                if let Some(m) = r.ok().map(|v| Models::read(&v)) {
                    s.set.models.insert(agent, m);
                }
            });
        }
    }

    /// How installs go: what /ws/herdr says with each step.
    pub(super) fn read_setup(&mut self, v: &Value) -> bool {
        let core = if v.get("online").and_then(Value::as_bool).unwrap_or(false) { Install::default() } else { v.get("setup").cloned().and_then(read).unwrap_or_default() };
        let installs = read_list(v.pointer("/setup/agents"));
        let same = core == self.set.core && installs == self.set.installs;
        self.set.core = core;
        self.set.installs = installs;
        !same
    }

    pub fn install(&mut self, kind: &str) {
        let Some(l) = &self.link else { return };
        self.set.installs.retain(|i| i.kind != kind);
        self.set.installs.push(Install { kind: kind.to_owned(), phase: "queued".into(), ..Install::default() });
        let body = json!({"kind": kind});
        l.run(
            // A download may take many minutes.
            move |port| crate::net::request(port, "POST", "/api/herdr/agents/install", Some(&body), Duration::from_secs(3600)),
            |s, _, _| s.load_agents(),
        );
    }

    // Worktrees.

    fn load_worktrees(&self) {
        let Some(l) = &self.link else { return };
        for w in self.snap.workspaces.iter().filter(|w| w.is_repo()) {
            let id = w.workspace_id.clone();
            l.get(format!("/api/herdr/worktrees?workspace={}", enc(&id)), move |s, r, _| {
                if let Ok(v) = r {
                    let all: Vec<Worktree> = read_list(v.get("worktrees"));
                    s.set.worktrees.insert(id, all.into_iter().filter(|w| !w.main).collect());
                }
            });
        }
    }

    pub fn set_worktree(&mut self, workspace: &str, on: bool, base: Option<&str>) {
        self.set.open = None;
        if let Some(w) = self.snap.workspaces.iter_mut().find(|w| w.workspace_id == workspace) {
            w.worktree_setting.on = on;
            w.worktree_setting.base = base.unwrap_or_default().to_owned();
        }
        if let Some(l) = &self.link {
            l.put("/api/herdr/worktree-settings", json!({"workspace": workspace, "on": on, "base": base}));
        }
    }

    pub fn pick_worktrees_dir(&mut self, tx: &mut Tx) {
        tx.open_folder(FileDialogOptions::default(), |s: &mut Ui, r, _| {
            if let Ok(Some(dir)) = r {
                s.set_worktrees_dir(&dir.display().to_string());
            }
        });
    }

    pub fn set_worktrees_dir(&mut self, dir: &str) {
        self.prefs.worktrees_dir = dir.to_owned();
        self.prefer(json!({"worktrees_dir": dir}));
    }

    /// Whether this is the second press on the same thing.
    fn sure_of(&mut self, what: &str) -> bool {
        if self.set.sure == what {
            self.set.sure.clear();
            return true;
        }
        what.clone_into(&mut self.set.sure);
        false
    }

    pub fn remove_worktree(&mut self, workspace: &str, path: &str) {
        if !self.sure_of(path) {
            return;
        }
        self.error.clear();
        let Some(l) = &self.link else { return };
        l.post("/api/herdr/worktrees/remove", json!({"workspace": workspace, "path": path}), |s, r, _| {
            if let Err(e) = r {
                s.error = match e.code.as_str() {
                    "dirty" => "这个 worktree 有未提交的改动".into(),
                    "busy" => "有 agent 正在这个 worktree 里工作".into(),
                    "in_use" => "有会话开在这个 worktree 里".into(),
                    "locked" => "这个 worktree 已锁定".into(),
                    "detached" => "这个 worktree 有不属于任何分支的提交".into(),
                    _ => e.message,
                };
            }
            s.load_worktrees();
        });
    }

    // Archived chats.

    pub fn archive_found(&self) -> Vec<&Archived> {
        let q = self.set.find.text.trim().to_lowercase();
        self.archived.iter().filter(|a| q.is_empty() || a.title.to_lowercase().contains(&q) || base(&a.cwd).to_lowercase().contains(&q)).collect()
    }

    pub fn forget(&mut self, id: &str) {
        if !self.sure_of(id) {
            return;
        }
        self.archived.retain(|a| a.id != id);
        let Some(l) = &self.link else { return };
        let path = format!("/api/herdr/archive/{}", enc(id));
        l.run(
            move |port| crate::net::request(port, "DELETE", &path, None, Duration::from_secs(30)),
            |s, r, _| {
                s.report(r);
                s.load_archive();
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn keys(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn every_shortcut_reads_and_none_is_shared() {
        let p = Prefs::default();
        let all: Vec<Chord> = COMMANDS.iter().filter(|c| !c.3.is_empty()).map(|c| p.chord(c.0).expect(c.1)).collect();
        let here = KeyPlatform::current();
        for (i, a) in all.iter().enumerate() {
            assert!(!all[..i].iter().chain(TAKEN.iter()).any(|b| a.same_keys(b, here)), "{a}");
        }
    }

    #[test]
    fn keys_pressed_become_a_shortcut() {
        let held = Mods { shift: true, ..Mods::CMD };
        assert_eq!(chord_of(&keys(Key::Command('{'), held), Some('[')).unwrap().to_string(), "mod+shift+[");
        assert_eq!(chord_of(&keys(Key::Text("∫".into()), Mods::ALT), Some('b')).unwrap().to_string(), "alt+b");
        assert_eq!(chord_of(&keys(Key::Function(5), Mods::NONE), None).unwrap().to_string(), "f5");
        assert!(chord_of(&keys(Key::Text("b".into()), Mods::SHIFT), Some('b')).is_none(), "typing is not a shortcut");
    }

    #[test]
    fn keys_taken_from_another_command_leave_it() {
        let mut u = Ui::default();
        u.bind(Command::Shell, Chord::parse("mod+n").unwrap());
        assert_eq!(u.prefs.chord(Command::New), None);
        assert_eq!(u.prefs.chord(Command::Shell), Chord::parse("mod+n").ok());
        u.reset_key(Command::New);
        assert_eq!(u.prefs.chord(Command::New), Chord::parse("mod+n").ok());
        assert_eq!(u.prefs.chord(Command::Shell), None);
        assert!(!u.prefs.keys.contains_key("new"));
    }

    #[test]
    fn a_new_session_starts_as_the_settings_say() {
        let mut u = Ui { installed: vec!["claude".into(), "pi".into()], ..Ui::default() };
        u.read_prefs(json!({"agent": "pi", "permission": "auto", "models": {"pi": {"model": "a/b"}}}));
        // Pi has no "auto".
        assert_eq!((u.fresh.agent.as_str(), u.fresh.mode), ("pi", Permission::Ask));
        assert_eq!(u.prefs.model("pi").map(|m| m.model.as_str()), Some("a/b"));
        u.read_prefs(json!({"agent": "codex", "permission": "auto"}));
        assert_eq!((u.fresh.agent.as_str(), u.fresh.mode), ("claude", Permission::Auto), "codex isn't installed");
    }
}
