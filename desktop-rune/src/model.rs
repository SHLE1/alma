//! What alma-core sends, as far as this app reads it.

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

/// `v` as a `T`, reading null as absent. `None` when it isn't one.
pub fn read<T: DeserializeOwned>(mut v: Value) -> Option<T> {
    strip(&mut v);
    serde_json::from_value(v).ok()
}

/// A list's readable entries: one odd entry must not cost the others.
pub fn read_list<T: DeserializeOwned>(v: Option<&Value>) -> Vec<T> {
    v.and_then(Value::as_array).into_iter().flatten().filter_map(|x| read(x.clone())).collect()
}

fn strip(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|_, x| !x.is_null());
            o.values_mut().for_each(strip);
        }
        Value::Array(a) => a.iter_mut().for_each(strip),
        _ => {}
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    pub workspaces: Vec<Workspace>,
    pub panes: Vec<Pane>,
}

impl Snapshot {
    pub fn read(v: &Value) -> Snapshot {
        let mut panes: Vec<Pane> = read_list(v.get("panes"));
        // A name given to a session (a thread's title, a swarm member's) is its tab's.
        for t in read_list::<Tab>(v.get("tabs")) {
            // Without a name herdr may say the tab's number; "2026" is a name.
            let number = t.label.bytes().all(|b| b.is_ascii_digit()) && t.number.is_none_or(|n| n.to_string() == t.label);
            if t.label.is_empty() || t.label == "main" || number {
                continue;
            }
            for p in panes.iter_mut().filter(|p| p.tab_id == t.tab_id && p.label.is_empty()) {
                p.label.clone_from(&t.label);
            }
        }
        Snapshot { workspaces: read_list(v.get("workspaces")), panes }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Tab {
    tab_id: String,
    label: String,
    number: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Workspace {
    pub workspace_id: String,
    pub label: String,
    pub folder: String,
    pub git_repo: bool,
    pub worktree_of: String,
    pub worktree_setting: WorktreeSetting,
}

pub fn is_home(path: &str) -> bool {
    static HOME: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| std::env::home_dir().map(|h| h.to_string_lossy().trim_end_matches(['/', '\\']).to_owned()).unwrap_or_default());
    path == "~" || !HOME.is_empty() && path.trim_end_matches(['/', '\\']) == *HOME
}

impl Workspace {
    /// The home folder: where a session without a project runs.
    pub fn is_home(&self) -> bool {
        self.label == "~" || is_home(&self.folder)
    }

    /// A project in git, and not a worktree of another.
    pub fn is_repo(&self) -> bool {
        self.git_repo && self.worktree_of.is_empty()
    }
}

/// Whether a project's new sessions get a worktree each, and from which branch
/// ("": the remote's default; "HEAD": the one checked out).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct WorktreeSetting {
    pub on: bool,
    pub base: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Blocked,
    Working,
    Done,
    Idle,
    #[default]
    #[serde(other)]
    Unknown,
}

impl AgentStatus {
    /// The same state in a thread's words (`Child::state`), "" when not known.
    pub fn word(self) -> &'static str {
        match self {
            Self::Blocked => "needs_you",
            Self::Working => "working",
            Self::Done => "done",
            Self::Idle | Self::Unknown => "",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pane {
    pub pane_id: String,
    pub workspace_id: String,
    pub tab_id: String,
    pub cwd: String,
    pub agent: String,
    pub terminal_title_stripped: String,
    pub turn_title: String,
    pub label: String,
    pub agent_status: AgentStatus,
    pub agent_session: Session,
    pub last_active: f64,
    pub sleeping: bool,
    pub parent_pane_id: String,
    pub blocked_kind: String,
    pub permission_mode: String,
    pub usage_limit: Option<Limit>,
    pub disconnected: Option<Gone>,
    pub scheduled_resume: Option<Resume>,
    pub send_queue: Waiting,
    pub scheduled_send: Later,
}

/// The account's allowance is used up.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Limit {
    pub message: String,
    pub reset_text: String,
    pub reset_at: f64,
}

/// The agent quit and left its shell.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Gone {
    pub agent: String,
}

/// When the server has the agent go on.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Resume {
    pub send_at: f64,
    pub reason: String,
}

/// One entry of the agent's own list of what to do.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Todo {
    pub content: String,
    pub status: String,
    pub active_form: String,
}

/// Messages waiting for the agent to be done.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Waiting {
    pub items: Vec<Held>,
    /// None goes until the agent has worked again: it was stopped.
    pub held: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Held {
    pub id: String,
    pub text: String,
    pub editing: bool,
}

/// The message waiting for a time; none when its text is empty.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Later {
    pub text: String,
    pub at: f64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Session {
    pub agent: String,
    pub value: String,
}

impl Pane {
    pub fn kind(&self) -> &str {
        if self.agent.is_empty() { &self.agent_session.agent } else { &self.agent }
    }

    /// Whether its conversation can be cut and forked: the agent opens a
    /// session file again.
    pub fn cuts(&self) -> bool {
        matches!(self.kind(), "claude" | "codex" | "pi" | "omp")
    }

    pub fn title(&self) -> &str {
        // Claude names its session on its own; Codex and Pi put the folder there.
        let own = if self.kind() == "claude" && self.terminal_title_stripped != "Claude Code" { self.terminal_title_stripped.as_str() } else { "" };
        [&self.label, own, &self.turn_title, &self.terminal_title_stripped]
            .into_iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            // What Claude calls a session it has no name for yet.
            .map(|s| if s == "Claude Code" { "新会话" } else { s })
            .unwrap_or_else(|| if self.kind().is_empty() { "终端" } else { "新会话" })
    }
}

pub fn agent_name(kind: &str) -> &str {
    match kind {
        "claude" => "Claude",
        "codex" => "Codex",
        "pi" => "Pi",
        "opencode" => "OpenCode",
        "grok" => "Grok",
        "amp" => "Amp",
        "devin" => "Devin",
        "agy" => "Antigravity",
        k => k,
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    User,
    Assistant,
    Thinking,
    Tool,
    Recap,
    Teammate,
    #[default]
    #[serde(other)]
    Notice,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub text: String,
    pub summary: String,
    pub tool: Tool,
    pub images: Vec<Value>,
    pub streaming: bool,
    /// Set on what a slash command was given or printed.
    pub command: String,
    /// When, as the transcript has it: ISO 8601, UTC.
    pub time: String,
}

impl Item {
    /// Something the person sent. A command is a notice to the server.
    pub fn said(&self) -> bool {
        self.kind == Kind::User && self.command != "output" || self.command == "input"
    }

    /// Leaves the person's words as they wrote them.
    pub fn unpaste(&mut self) {
        if self.kind == Kind::User {
            self.text = crate::shots::unpasted(&self.text);
        }
    }

    /// `time` in milliseconds since the epoch.
    pub fn at(&self) -> Option<f64> {
        let n = |r: std::ops::Range<usize>| self.time.get(r)?.parse::<i64>().ok();
        let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
        // Days since the epoch, in years that start in March.
        let y = if m <= 2 { y - 1 } else { y };
        let days = 365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * ((m + 9) % 12) + 2) / 5 + d - 1 - 719_468;
        let secs = ((days * 24 + n(11..13)?) * 60 + n(14..16)?) * 60 + n(17..19)?;
        Some((secs * 1000 + n(20..23).unwrap_or(0)) as f64)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tool {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub input: Map<String, Value>,
    pub result: Value,
    pub is_error: bool,
    pub done: bool,
}

impl Tool {
    /// The result as text, whichever shape the agent keeps it in.
    pub fn output(&self) -> String {
        fn text(v: &Value) -> String {
            match v {
                Value::String(s) => s.clone(),
                Value::Array(a) => a.iter().map(text).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"),
                Value::Object(o) => o.get("text").or(o.get("content")).map(text).unwrap_or_default(),
                _ => String::new(),
            }
        }
        text(&self.result)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Queued {
    pub id: String,
    pub text: String,
}

/// GET /api/herdr/chat.
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub items: Vec<Item>,
    pub start: i64,
    pub end: i64,
    pub queued: Vec<Queued>,
    /// The agent's session it was read from.
    pub session: String,
}

impl Page {
    pub fn read(v: &Value) -> Page {
        let p = v.get("page").unwrap_or(&Value::Null);
        let n = |k: &str| p.get(k).and_then(Value::as_f64).unwrap_or(0.0) as i64;
        let mut items: Vec<Item> = read_list(p.get("items"));
        items.iter_mut().for_each(Item::unpaste);
        Page { items, start: n("start"), end: n("end"), queued: read_list(v.get("queued")), session: v.get("session_id").and_then(Value::as_str).unwrap_or_default().to_owned() }
    }
}

/// The choice an agent's screen waits on.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prompt {
    pub question: String,
    pub options: Vec<Choice>,
    pub context: Context,
    pub submit: Value,
}

impl Prompt {
    /// Options are ticked, then sent together.
    pub fn many(&self) -> bool {
        self.options.iter().any(|o| o.checked.is_some())
    }

    /// The option that takes one's own words (`isFreeText` in alma-core's
    /// prompt.go): by its name, or the last of those to tick, whose name is
    /// what was written there.
    pub fn free(&self) -> Option<usize> {
        let named = self.options.iter().position(|o| o.label.starts_with("Type something"));
        named.or_else(|| self.options.iter().rposition(|o| o.checked.is_some()).filter(|_| !self.submit.is_null()))
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Choice {
    pub number: String,
    pub label: String,
    pub checked: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Context {
    pub title: String,
    pub detail: Vec<String>,
    pub command: String,
    /// The panel as it stands, where its parts could not be told apart.
    pub raw: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Archived {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub archived_at: f64,
}

/// GET /api/git/changes.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Changes {
    pub root: String,
    pub branch: String,
    pub add: i64,
    pub del: i64,
    pub files: Vec<Changed>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Changed {
    pub path: String,
    /// -1 for a binary file, as `del`.
    pub add: i64,
    pub del: i64,
    pub new: bool,
}

/// One thread of a lead (docs/lead.md, `Child`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Child {
    #[serde(rename = "ref")]
    pub reference: String,
    pub agent: String,
    pub title: String,
    pub state: String,
    pub archived: bool,
}

impl Child {
    /// The pane it runs in, when that is on this computer.
    pub fn pane(&self) -> Option<&str> {
        self.reference.strip_prefix("herdr:").filter(|p| !p.contains('/'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_question_knows_where_ones_own_words_go() {
        let p = |o: Value, submit: Value| read::<Prompt>(json!({"options": o, "submit": submit})).unwrap().free();
        assert_eq!(p(json!([{"label": "Go"}, {"label": "Type something else"}, {"label": "Chat about this"}]), Value::Null), Some(1));
        assert_eq!(p(json!([{"label": "Yes"}, {"label": "No"}]), Value::Null), None);
        // Ticked, it is called what was written there.
        assert_eq!(p(json!([{"label": "Go", "checked": false}, {"label": "zig", "checked": true}]), json!({"label": "Submit", "row": 2})), Some(1));
        assert_eq!(p(json!([{"label": "Go", "checked": false}]), Value::Null), None);
    }

    #[test]
    fn nulls_and_unknown_values_read_as_defaults() {
        let s = Snapshot::read(&json!({
            "workspaces": [{"workspace_id": "w1", "label": null, "folder": "/a"}],
            "panes": [
                {"pane_id": "p1", "agent": null, "agent_status": "napping", "agent_session": null, "last_active": 12},
                {"pane_id": 7},
                {"pane_id": "p2", "agent": "claude", "agent_status": "blocked", "terminal_title_stripped": " 修复 "},
            ],
        }));
        assert_eq!(s.workspaces[0].label, "");
        assert_eq!(s.panes.len(), 2, "one unreadable pane doesn't cost the others");
        assert_eq!(s.panes[0].agent_status, AgentStatus::Unknown);
        assert_eq!(s.panes[1].title(), "修复");
    }

    #[test]
    fn a_session_goes_by_its_tabs_name() {
        let s = Snapshot::read(&json!({
            "tabs": [{"tab_id": "a", "label": "verifier"}, {"tab_id": "b", "label": "2", "number": 2}, {"tab_id": "c", "label": "2026", "number": 3}],
            "panes": [{"pane_id": "p", "tab_id": "a", "turn_title": "x"}, {"pane_id": "q", "tab_id": "b", "turn_title": "y"}, {"pane_id": "r", "tab_id": "c", "turn_title": "z"}],
        }));
        assert_eq!((s.panes[0].title(), s.panes[1].title(), s.panes[2].title()), ("verifier", "y", "2026"));
    }

    /// GET /api/herdr/pending's, as alma-core writes it.
    #[test]
    fn a_choice_reads_as_the_server_sends_it() {
        let p: Prompt = read(json!({
            "question": "Do you want to proceed?",
            "options": [{"number": "1", "label": "Yes", "selected": true, "checked": null}],
            "context": {"title": "", "detail": ["Run tests"], "command": null, "notes": [], "raw": "go test ./..."},
            "submit": null, "cursor": 0, "hints": "Esc to cancel",
        }))
        .unwrap();
        assert_eq!((p.options[0].number.as_str(), p.context.raw.as_str()), ("1", "go test ./..."));
        assert!(!p.many());
    }

    #[test]
    fn tool_output_reads_blocks_and_text() {
        let t: Item = read(json!({"id": "a", "kind": "tool", "tool": {"name": "Bash", "result": [{"type": "text", "text": "ok"}, {"text": "2"}]}})).unwrap();
        assert_eq!(t.tool.output(), "ok\n2");
        let u: Item = read(json!({"id": "b", "kind": "something_new"})).unwrap();
        assert_eq!(u.kind, Kind::Notice);
    }
}
