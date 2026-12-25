//! One agent's conversation as this window holds it, and the rows it draws.
//!
//! The rules are those of Alma's other clients (CLAUDE.md, "Thread Message
//! State"): a page fetched from the server is the only thing that may remove
//! an item, everything live is upserted by id, and a sent message keeps one
//! identity from the moment it is sent, so its row never leaves and returns.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::agents::Pick;
use crate::model::{Item, Kind, Page, Queued, Todo, Tool, read};
use crate::notes::{self, Note};
use crate::shots;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Load {
    #[default]
    Loading,
    /// Loading for long enough to show it.
    Slow,
    Ready,
    /// Nothing to show, and why.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sent {
    /// The row's identity, which the agent's own item takes over.
    pub key: String,
    pub text: String,
    pub at: f64,
    /// The last user item there was when it was sent: its own comes later.
    after: Option<String>,
}

/// What an agent is on, and since when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub since: f64,
    pub thinking: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Chat {
    pub pane: String,
    pub load: Load,
    pub items: Vec<Item>,
    pub start: i64,
    pub end: i64,
    pub queued: Vec<Queued>,
    pub todos: Vec<Todo>,
    pub sent: Vec<Sent>,
    /// A reply being written, by its own id: the transcript has it later, and
    /// then its item takes the row over.
    live: Option<(String, String)>,
    /// What its last reply came from, and what was asked for since.
    pub on: Pick,
    pub asked: Pick,
    /// How many tokens the agent holds.
    pub context: u64,
    /// Row identity of user items this window sent, by item id.
    keys: HashMap<String, String>,
    sends: u64,
    /// The pictures that went with them, by row key.
    shots: HashMap<String, Vec<String>>,
    session: String,
    /// The session a rewind left: until the agent is known to be in the new
    /// one, pages still come from it, with what was taken back.
    left: String,
    /// Folded rows opened by the person, by row key.
    pub open: HashSet<String>,
    /// Changes with every change to `rows`.
    pub rev: u64,
    pub rows: Vec<Row>,
    pub older: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: String,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    User { text: String, images: Vec<String>, notes: Vec<Note> },
    Text { text: String, streaming: bool },
    Note(String),
    /// Work between two messages, folded to one line.
    Work { line: String, running: bool, steps: Vec<Step> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub key: String,
    pub name: String,
    pub what: String,
    pub detail: String,
    /// What an edit took out and put in, as a diff's lines.
    pub diff: Vec<String>,
    pub failed: bool,
    /// The call that sent a subagent out.
    pub agent: String,
}

impl Chat {
    pub fn new(pane: &str) -> Chat {
        Chat { pane: pane.to_owned(), ..Chat::default() }
    }

    /// A page fetched just now: the truth for everything from its start on.
    pub fn replace(&mut self, page: Page) {
        if !page.session.is_empty() {
            if page.session == self.left {
                return;
            }
            self.left.clear();
            self.session.clone_from(&page.session);
        }
        // What was scrolled back to stays, when the page continues it.
        let kept = if self.start < page.start {
            page.items.first().and_then(|f| self.items.iter().position(|i| i.id == f.id))
        } else {
            None
        };
        match kept {
            Some(n) => self.items.truncate(n),
            None => {
                self.items.clear();
                self.start = page.start;
            }
        }
        self.items.extend(page.items);
        self.end = page.end;
        self.queued = own(page.queued);
        self.load = Load::Ready;
        self.older = self.start > 0;
        self.settle();
    }

    pub fn prepend(&mut self, page: Page) {
        let have: HashSet<&str> = self.items.iter().map(|i| i.id.as_str()).collect();
        let mut older: Vec<Item> = page.items.into_iter().filter(|i| !have.contains(i.id.as_str())).collect();
        older.append(&mut self.items);
        self.items = older;
        self.start = page.start;
        self.older = page.start > 0;
        self.settle();
    }

    pub fn upsert(&mut self, items: Vec<Item>, end: i64) {
        for mut it in items {
            it.unpaste();
            match self.items.iter_mut().rev().find(|i| i.id == it.id) {
                Some(i) => *i = it,
                None => self.items.push(it),
            }
        }
        self.end = self.end.max(end);
        self.settle();
    }

    pub fn set_queued(&mut self, queued: Vec<Queued>) {
        self.queued = own(queued);
        self.settle();
    }

    /// A message leaves the composer. Its row's key, to take it back with.
    pub fn send(&mut self, text: &str, now: f64) -> String {
        self.sends += 1;
        let key = format!("sent-{}", self.sends);
        let after = self.items.iter().rev().find(|i| i.said()).map(|i| i.id.clone());
        let shots: Vec<String> = shots::split(text).0.iter().map(|p| shots::url(p)).collect();
        if !shots.is_empty() {
            self.shots.insert(key.clone(), shots);
        }
        self.sent.push(Sent { key: key.clone(), text: text.to_owned(), at: now, after });
        self.settle();
        key
    }

    pub fn unsend(&mut self, key: &str) {
        self.sent.retain(|s| s.key != key);
        self.settle();
    }

    /// The agent's own item behind a row of words, once there is one.
    pub fn item_of(&self, row: &str) -> Option<&Item> {
        self.items.iter().rev().find(|i| self.keys.get(&i.id).unwrap_or(&i.id) == row)
    }

    /// Rewound to before the item `id`: it and all after it are gone.
    pub fn cut(&mut self, id: &str) {
        if let Some(at) = self.items.iter().position(|i| i.id == id) {
            self.items.truncate(at);
            self.sent.clear();
            self.live = None;
            self.left = std::mem::take(&mut self.session);
            self.settle();
        }
    }

    /// Rewound, and nothing said since: a new session has no chat to read yet.
    pub fn rewound(&self) -> bool {
        !self.left.is_empty()
    }

    pub fn set_on(&mut self, v: &Value) {
        let on: Pick = read(v.clone()).unwrap_or_default();
        if on != self.on {
            self.on = on;
            self.asked = Pick::default();
        }
        self.context = v.get("contextTokens").and_then(Value::as_u64).unwrap_or_default();
    }

    /// A message that never reached the agent.
    pub fn take_back(&mut self, text: &str) {
        self.sent.retain(|s| !same(&s.text, text));
        self.settle();
    }

    pub fn set_live(&mut self, id: String, text: String) {
        self.live = Some((id, text));
        self.settle();
    }

    /// The turn that runs, when one does: from the message that began it.
    pub fn turn(&self) -> Turn {
        let last = self.items.iter().rposition(Item::said);
        let since = self.sent.last().map(|s| s.at).or_else(|| self.items.get(last?)?.at());
        let done = &self.items[last.map_or(0, |n| n + 1)..];
        Turn {
            since: since.unwrap_or_default(),
            thinking: !self.sent.is_empty() || (self.live.is_none() && done.last().is_none_or(|i| i.kind == Kind::Thinking)),
        }
    }

    pub fn fail(&mut self, why: &str) {
        if self.items.is_empty() {
            self.load = Load::Failed(why.to_owned());
        }
    }

    pub fn toggle(&mut self, key: &str) {
        if !self.open.remove(key) {
            self.open.insert(key.to_owned());
        }
        self.rev += 1;
    }

    pub fn pictures(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().flat_map(|r| match &r.body {
            Body::User { images, .. } => images.as_slice(),
            _ => &[],
        }).map(String::as_str)
    }

    /// What Claude Code says of an option of its question: the screen's choice
    /// leaves it out.
    pub fn option_detail(&self, question: &str, label: &str) -> &str {
        let find = || {
            let t = self.items.iter().rev().map(|i| &i.tool).find(|t| t.name == "AskUserQuestion")?;
            let of = |v: &'_ Value, key: &str, is: &str| v.get(key).and_then(Value::as_str).is_some_and(|s| s.split_whitespace().eq(is.split_whitespace()));
            let q = t.input.get("questions")?.as_array()?.iter().find(|q| of(q, "question", question))?;
            q.get("options")?.as_array()?.iter().find(|o| of(o, "label", label))?.get("description")?.as_str()
        };
        find().unwrap_or_default()
    }

    /// The agent's last words, when the turn ended with them.
    pub fn last_reply(&self) -> &str {
        match self.items.iter().rev().find(|i| matches!(i.kind, Kind::User | Kind::Assistant)) {
            Some(i) if i.kind == Kind::Assistant => &i.text,
            _ => "",
        }
    }

    /// Matches what was sent to the items that came of it, then lays the rows.
    fn settle(&mut self) {
        let (items, keys, queued) = (&self.items, &mut self.keys, &self.queued);
        self.sent.retain(|s| {
            let from = s.after.as_ref().and_then(|a| items.iter().position(|i| i.id == *a)).map_or(0, |n| n + 1);
            let own = items[from..].iter().find(|i| i.said() && !keys.contains_key(&i.id) && same(&i.text, &s.text));
            if let Some(i) = own {
                keys.insert(i.id.clone(), s.key.clone());
                return false;
            }
            !queued.iter().any(|q| same(&q.text, &s.text))
        });
        if let Some((id, text)) = &self.live {
            let key = format!("live-{id}");
            // An earlier turn's reply may begin the same.
            let own = items.iter().rev().take_while(|i| !i.said()).find(|i| i.kind == Kind::Assistant && i.text.trim().starts_with(text.trim()));
            if let Some(i) = own {
                keys.entry(i.id.clone()).or_insert(key);
                self.live = None;
            }
        }
        self.rows = self.lay();
        self.rev += 1;
    }

    fn lay(&self) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        let mut work: Vec<&Item> = Vec::new();
        for i in &self.items {
            match i.kind {
                Kind::Thinking if i.text.trim().is_empty() => {}
                Kind::Thinking => work.push(i),
                Kind::Tool => work.push(i),
                _ if i.text.trim().is_empty() && i.images.is_empty() => {}
                _ => {
                    out.extend(fold(&mut work));
                    let key = self.keys.get(&i.id).unwrap_or(&i.id).clone();
                    let text = i.text.trim().to_owned();
                    out.push(Row {
                        body: match i.kind {
                            _ if i.said() => self.mine(&key, i),
                            Kind::Assistant => Body::Text { text, streaming: i.streaming },
                            _ => Body::Note(text),
                        },
                        key,
                    });
                }
            }
        }
        out.extend(fold(&mut work));
        if let Some((id, text)) = self.live.as_ref().filter(|(_, t)| !t.trim().is_empty()) {
            out.push(Row { key: format!("live-{id}"), body: Body::Text { text: text.trim().to_owned(), streaming: true } });
        }
        out.extend(self.sent.iter().map(|s| Row { key: s.key.clone(), body: said(shots::split(&s.text).1, self.shots.get(&s.key).cloned().unwrap_or_default()) }));
        out
    }

    /// One sent from here keeps the pictures it was drawn with.
    fn mine(&self, key: &str, i: &Item) -> Body {
        let (paths, text) = shots::split(&i.text);
        let images = match self.shots.get(key) {
            Some(own) => own.clone(),
            None if i.images.is_empty() => paths.iter().map(|p| shots::url(p)).collect(),
            None => i.images.iter().filter_map(|v| v.get("url")?.as_str().map(str::to_owned)).collect(),
        };
        said(text, images)
    }
}

fn said(text: &str, images: Vec<String>) -> Body {
    let (text, notes) = notes::split(text);
    Body::User { text: text.to_owned(), images, notes }
}

fn own(mut queued: Vec<Queued>) -> Vec<Queued> {
    queued.iter_mut().for_each(|q| q.text = shots::unpasted(&q.text));
    queued
}

fn same(a: &str, b: &str) -> bool {
    let words = |s: &str| shots::split(s).1.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    words(a) == words(b)
}

#[derive(Clone, Copy, PartialEq)]
enum Did {
    Read,
    Search,
    Edit,
    Run,
    Agent,
    Other,
}

fn did(t: &Tool) -> Did {
    match t.name.to_ascii_lowercase().as_str() {
        "read" | "read_file" | "view" | "notebookread" => Did::Read,
        "grep" | "glob" | "ls" | "find" | "list_dir" | "search" | "websearch" | "webfetch" | "web_search" => Did::Search,
        "edit" | "write" | "multiedit" | "notebookedit" | "apply_patch" | "str_replace" | "write_file" => Did::Edit,
        "bash" | "shell" | "exec_command" | "local_shell" | "powershell" | "run_terminal_command" => Did::Run,
        "task" | "agent" | "spawn_agent" => Did::Agent,
        _ => Did::Other,
    }
}

fn file(t: &Tool) -> &str {
    ["file_path", "path", "notebook_path"].iter().find_map(|k| t.input.get(*k)?.as_str()).unwrap_or(&t.summary)
}

fn fold(work: &mut Vec<&Item>) -> Option<Row> {
    let items = std::mem::take(work);
    let key = format!("work-{}", items.first()?.id);
    let mut parts = Vec::new();
    // In the order they first happened.
    let mut kinds: Vec<Did> = Vec::new();
    for i in items.iter().filter(|i| i.kind == Kind::Tool) {
        let d = did(&i.tool);
        if !kinds.contains(&d) {
            kinds.push(d);
        }
    }
    for d in kinds {
        let of: Vec<&Tool> = items.iter().filter(|i| i.kind == Kind::Tool).map(|i| &i.tool).filter(|t| did(t) == d).collect();
        let files = of.iter().map(|t| file(t)).collect::<HashSet<_>>().len();
        parts.push(match d {
            Did::Read => format!("读了 {files} 个文件"),
            Did::Edit => format!("改了 {files} 个文件"),
            Did::Search => format!("搜索了 {} 次", of.len()),
            Did::Run => format!("运行了 {} 条命令", of.len()),
            Did::Agent => format!("派出 {} 个子任务", of.len()),
            Did::Other => format!("用了 {} 次工具", of.len()),
        });
    }
    if parts.is_empty() {
        parts.push("思考".into());
    }
    let steps = items
        .iter()
        .map(|i| {
            if i.kind == Kind::Thinking {
                return Step { key: i.id.clone(), name: "思考".into(), what: i.text.trim().to_owned(), detail: String::new(), diff: vec![], failed: false, agent: String::new() };
            }
            let t = &i.tool;
            let what = t.input.get("command").and_then(|c| c.as_str()).map_or_else(|| t.summary.clone(), str::to_owned);
            Step {
                key: i.id.clone(),
                name: t.name.clone(),
                what: if what.is_empty() { file(t).to_owned() } else { what },
                detail: clip(&t.output(), 60),
                diff: edited(t),
                failed: t.is_error,
                agent: if did(t) == Did::Agent { t.id.clone() } else { String::new() },
            }
        })
        .collect();
    Some(Row { key, body: Body::Work { line: parts.join("，"), running: items.iter().any(|i| i.kind == Kind::Tool && !i.tool.done), steps } })
}

/// The lines an edit changed, with what it kept around them.
fn edited(t: &Tool) -> Vec<String> {
    let said = |v: &Value, keys: &[&str]| keys.iter().find_map(|k| v.get(*k)?.as_str()).unwrap_or_default().to_owned();
    let mut out = Vec::new();
    let mut change = |old: &str, new: &str| {
        let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
        let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
        out.extend(a[head.saturating_sub(3)..head].iter().map(|l| format!(" {l}")));
        out.extend(a[head..a.len() - tail].iter().map(|l| format!("-{l}")));
        out.extend(b[head..b.len() - tail].iter().map(|l| format!("+{l}")));
        out.extend(a[a.len() - tail..].iter().take(3).map(|l| format!(" {l}")));
    };
    if did(t) != Did::Edit {
        return out;
    }
    let whole = Value::Object(t.input.clone());
    let each = match t.input.get("edits").and_then(Value::as_array) {
        Some(e) => e.iter().collect(),
        None => vec![&whole],
    };
    for e in each {
        change(&said(e, &["old_string", "oldText", "old_str"]), &said(e, &["new_string", "newText", "new_str", "content"]));
    }
    if out.is_empty() {
        // Codex hands over the patch itself.
        out = said(&whole, &["patch", "input"]).lines().filter(|l| !l.starts_with("*** ")).map(str::to_owned).collect();
    }
    out
}

/// The first `n` lines, each no longer than a screen shows.
pub fn clip(s: &str, n: usize) -> String {
    let s = s.trim_end();
    let mut out: Vec<String> = s.lines().take(n).map(|l| l.chars().take(400).collect()).collect();
    if s.lines().count() > n {
        out.push("…".into());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::read;
    use serde_json::json;

    fn user(id: &str, text: &str) -> Item {
        read(json!({"id": id, "kind": "user", "text": text})).unwrap()
    }
    fn says(id: &str, text: &str) -> Item {
        read(json!({"id": id, "kind": "assistant", "text": text})).unwrap()
    }
    fn tool(id: &str, name: &str, path: &str, done: bool) -> Item {
        read(json!({"id": id, "kind": "tool", "tool": {"name": name, "input": {"file_path": path}, "done": done}})).unwrap()
    }
    fn page(items: Vec<Item>, start: i64, end: i64) -> Page {
        Page { items, start, end, ..Page::default() }
    }
    fn keys(c: &Chat) -> Vec<&str> {
        c.rows.iter().map(|r| r.key.as_str()).collect()
    }

    #[test]
    fn a_sent_message_keeps_its_row_when_the_agent_records_it() {
        let mut c = Chat::new("p");
        c.replace(page(vec![user("u1", "继续"), says("a1", "好")], 0, 10));
        let k = c.send("继续", 0.0);
        assert_eq!(keys(&c), ["u1", "a1", &k], "an older message with the same words is not it");
        c.upsert(vec![user("u2", "继续\n")], 12);
        assert_eq!(keys(&c), ["u1", "a1", &k]);
        assert!(c.sent.is_empty());
        c.replace(page(vec![user("u1", "继续"), says("a1", "好"), user("u2", "继续"), says("a2", "在做")], 0, 20));
        assert_eq!(keys(&c), ["u1", "a1", &k, "a2"], "and keeps it through a reload");
    }

    #[test]
    fn a_command_sent_is_a_message_of_mine() {
        let mut c = Chat::new("p");
        c.replace(page(vec![says("a1", "好")], 0, 10));
        let k = c.send("/deploy", 0.0);
        c.upsert(vec![Item { kind: Kind::Notice, command: "input".into(), ..user("n1", "/deploy") }, says("a2", "好了")], 12);
        assert_eq!(keys(&c), ["a1", &k, "a2"]);
        assert!(matches!(&c.rows[1].body, Body::User { text, .. } if text == "/deploy"));
    }

    #[test]
    fn a_message_with_a_quote_takes_the_row_it_was_sent_in() {
        let mut c = Chat::new("p");
        let note = Note { text: "一段话".into(), ..Note::default() };
        let text = notes::join("改这里", std::slice::from_ref(&note));
        let key = c.send(&text, 1.0);
        c.upsert(vec![Item { id: "u".into(), kind: Kind::User, text: format!("\n\n<pasted_content id=\"1a\">\n{text}\n</pasted_content id=\"1a\">\n"), ..Item::default() }], 1);
        assert_eq!(c.rows, [Row { key, body: Body::User { text: "改这里".into(), images: vec![], notes: vec![note] } }]);
    }

    #[test]
    fn a_picture_sent_stays_the_one_drawn() {
        let mut c = Chat::new("p");
        c.replace(page(vec![], 0, 0));
        let k = c.send("/a/herdr/uploads/1.png 看看", 0.0);
        let mine = Body::User { text: "看看".into(), images: vec![shots::url("/a/herdr/uploads/1.png")], notes: vec![] };
        assert_eq!(c.rows, [Row { key: k.clone(), body: mine.clone() }]);
        c.upsert(vec![Item { images: vec![json!({"url": "/api/herdr/image/x.png"})], ..user("u1", "[Image #1] 看看") }], 1);
        assert_eq!(c.rows, [Row { key: k, body: mine }]);
    }

    #[test]
    fn a_stale_page_does_not_drop_a_message_just_sent() {
        let mut c = Chat::new("p");
        c.replace(page(vec![says("a1", "好")], 0, 10));
        let k = c.send("跑一下测试", 0.0);
        c.replace(page(vec![says("a1", "好")], 0, 10));
        assert_eq!(keys(&c), ["a1", &k]);
        c.set_queued(vec![Queued { id: "q".into(), text: "跑一下测试".into() }]);
        assert_eq!(keys(&c), ["a1"], "the queue shows it now");
    }

    #[test]
    fn a_rewound_message_goes_with_all_after_it() {
        let mut c = Chat::new("p");
        let of = |s: &str, items| Page { session: s.into(), ..page(items, 0, 10) };
        c.replace(of("old", vec![user("u1", "一"), says("a1", "好")]));
        let k = c.send("二", 0.0);
        assert_eq!(c.item_of(&k), None, "nothing to rewind to until the agent has it");
        c.upsert(vec![user("u2", "二"), says("a2", "好")], 20);
        assert_eq!(c.item_of(&k).unwrap().id, "u2");
        c.cut("u2");
        assert_eq!(keys(&c), ["u1", "a1"]);
        c.replace(of("old", vec![user("u1", "一"), says("a1", "好"), user("u2", "二"), says("a2", "好")]));
        assert_eq!(keys(&c), ["u1", "a1"], "the old session's page brings nothing back");
        c.replace(of("new", vec![user("u1", "一"), says("a1", "好"), user("u3", "三")]));
        assert_eq!(keys(&c), ["u1", "a1", "u3"]);
        c.cut("gone");
        assert_eq!(keys(&c).len(), 3);
    }

    #[test]
    fn a_reply_being_written_becomes_its_item_in_place() {
        let mut c = Chat::new("p");
        c.replace(page(vec![user("u1", "hi")], 0, 1));
        assert!(c.turn().thinking);
        c.set_live("m1".into(), "你好\n".into());
        c.set_live("m1".into(), "你好\n世界\n".into());
        assert_eq!(keys(&c), ["u1", "live-m1"]);
        assert!(!c.turn().thinking);
        c.upsert(vec![says("a1", "你好\n世界\n完")], 2);
        assert_eq!(keys(&c), ["u1", "live-m1"]);
        c.set_live("m1".into(), "你好\n世界\n完".into());
        assert_eq!(keys(&c), ["u1", "live-m1"], "a late line of a reply that is in shows nothing");
        assert_eq!(c.rows[1].body, Body::Text { text: "你好\n世界\n完".into(), streaming: false });
    }

    #[test]
    fn a_turn_runs_from_its_message() {
        let mut c = Chat::new("p");
        let mut u = user("u1", "hi");
        u.time = "2026-12-25T07:14:51.705Z".into();
        c.replace(page(vec![u, tool("t", "Read", "/a", false)], 0, 1));
        assert_eq!(c.turn(), Turn { since: 1_798_182_891_705.0, thinking: false });
        c.send("再来", 5.0);
        assert_eq!(c.turn(), Turn { since: 5.0, thinking: true });
    }

    #[test]
    fn two_equal_messages_are_two_rows() {
        let mut c = Chat::new("p");
        c.replace(page(vec![], 0, 0));
        let (a, b) = (c.send("ok", 0.0), c.send("ok", 0.0));
        c.upsert(vec![user("u1", "ok")], 1);
        assert_eq!(keys(&c), [&a, &b]);
        c.upsert(vec![user("u2", "ok")], 2);
        assert_eq!(keys(&c), [&a, &b]);
    }

    #[test]
    fn a_new_page_keeps_what_was_scrolled_back_to() {
        let mut c = Chat::new("p");
        c.replace(page(vec![says("a3", "3")], 200, 300));
        assert!(c.older);
        c.prepend(page(vec![says("a1", "1"), says("a2", "2")], 0, 200));
        c.replace(page(vec![says("a3", "3!"), says("a4", "4")], 200, 400));
        assert_eq!(keys(&c), ["a1", "a2", "a3", "a4"]);
        c.replace(page(vec![says("b1", "1")], 500, 600));
        assert_eq!(keys(&c), ["b1"], "a page that doesn't join replaces all");
    }

    #[test]
    fn an_edit_shows_the_lines_it_changed() {
        let of = |input| edited(&read(json!({"name": "Edit", "input": input})).unwrap());
        assert_eq!(of(json!({"old_string": "a\nb\nc", "new_string": "a\nB\nB2\nc"})), [" a", "-b", "+B", "+B2", " c"]);
        assert_eq!(of(json!({"content": "x\ny"})), ["+x", "+y"]);
        assert_eq!(of(json!({"edits": [{"oldText": "a", "newText": "b"}, {"oldText": "c", "newText": ""}]})), ["-a", "+b", "-c"]);
        assert_eq!(of(json!({"input": "*** Begin Patch\n@@\n-a\n+b\n*** End Patch"})), ["@@", "-a", "+b"]);
    }

    #[test]
    fn work_folds_to_one_line_between_messages() {
        let mut c = Chat::new("p");
        c.replace(page(
            vec![
                user("u", "看看"),
                tool("t1", "Read", "/a", true),
                tool("t2", "Read", "/a", true),
                tool("t3", "Bash", "", true),
                says("a", "好了"),
                tool("t4", "Edit", "/b", false),
            ],
            0,
            1,
        ));
        let lines: Vec<_> = c
            .rows
            .iter()
            .filter_map(|r| if let Body::Work { line, running, .. } = &r.body { Some((line.as_str(), *running)) } else { None })
            .collect();
        assert_eq!(lines, [("读了 1 个文件，运行了 1 条命令", false), ("改了 1 个文件", true)]);
        assert_eq!(c.last_reply(), "好了");
    }
}
