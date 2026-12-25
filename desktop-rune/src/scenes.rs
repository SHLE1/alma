//! The window in each of its states, with made-up sessions: what the headless
//! pictures and checks draw.

use std::collections::{BTreeSet, HashMap};

use rune::TextEdit;
use serde_json::{Value, json};

use crate::agents::{Models, Pick};
use crate::chat::Chat;
use crate::link::archived;
use crate::model::{Page, Snapshot, read, read_list};
use crate::theme::TERM;
use crate::ui::prefs::{Command, Page as Tab};
use crate::ui::{Past, Remark, Span, Spans, Deed, Diff, FileText, Git, Lost, Menu, Node, Online, Panel, Permission, Place, Rename, Rewind, TERM_LINE, TERM_SIZE, Ui};

pub const ALL: &[(&str, fn(&mut Ui))] = &[
    ("chat", chat),
    ("busy", busy),
    ("work-open", work_open),
    ("long", long),
    ("question", question),
    ("terminal", terminal),
    ("suggestion", suggestion),
    ("permission", permission),
    ("model", model),
    ("new", new),
    ("home", home),
    ("t3", t3),
    ("home-chat", |s| {
        open(s, "2", json!([{"id": "u", "kind": "user", "text": "列出这里的文件"}, {"id": "a", "kind": "assistant", "text": "一共 12 个。"}]));
        home(s);
        s.sel = "2".into();
        s.place = Place::Chat;
    }),
    ("home-menu", |s| {
        home(s);
        s.menu = Some(Menu::Project);
    }),
    ("new-model", |s| {
        new(s);
        s.menu = Some(Menu::Model);
    }),
    ("new-project", new_project),
    ("add-menu", add_menu),
    ("slash", slash),
    ("mention", mention),
    ("waiting", waiting),
    ("later", later),
    ("lead", lead),
    ("changes", changes),
    ("spans", spans),
    ("remark", remark),
    ("remark-file", remark_file),
    ("git", git),
    ("git-where", git_where),
    ("commit", commit),
    ("pull", pull),
    ("pull-held", pull_held),
    ("worktree", worktree),
    ("worktree-from", worktree_from),
    ("files", files),
    ("file", file),
    ("shelves", shelves),
    ("settings", settings),
    ("settings-select", |s| {
        settings(s);
        s.set.open = Some("mode-select".into());
    }),
    ("settings-agents", settings_agents),
    ("settings-keys", |s| {
        settings(s);
        s.set.page = Tab::Keys;
        s.set.recording = Some(Command::Shell);
        s.prefs.keys.insert("files".into(), "mod+shift+e".into());
    }),
    ("settings-worktrees", settings_worktrees),
    ("settings-archive", |s| {
        settings(s);
        s.set.page = Tab::Archive;
        s.set.sure = "y".into();
    }),
    ("finding", finding),
    ("renaming", renaming),
    ("rewinding", rewinding),
    ("empty", |s| s.online = Online::On),
    ("loading", |s| {
        chat(s);
        s.chat = Chat::new("1");
        s.chat.load = crate::chat::Load::Slow;
        s.prompt = None;
    }),
];

const NOW: f64 = 1_798_160_000_000.0;
const MIN: f64 = 60_000.0;

fn base(s: &mut Ui) {
    let pane = |id: &str, ws: &str, agent: &str, title: &str, status: &str, ago: f64| {
        json!({"pane_id": id, "tab_id": format!("t{id}"), "workspace_id": ws, "agent": agent, "turn_title": title, "agent_status": status, "last_active": NOW - ago * MIN, "cwd": "/src"})
    };
    let with = |mut v: Value, k: &str, x: Value| {
        v[k] = x;
        v
    };
    s.snap = Snapshot::read(&json!({
        "workspaces": [{"workspace_id": "a", "label": "alma", "folder": "/src/alma", "git_repo": true}, {"workspace_id": "r", "label": "relay"}, {"workspace_id": "d", "label": "docs"}],
        "panes": [
            with(pane("1", "a", "claude", "修复断线重连", "blocked", 0.0), "blocked_kind", json!("approve")),
            pane("2", "d", "pi", "整理发布说明", "blocked", 3.0),
            with(pane("3", "a", "claude", "统一错误提示", "done", 6.0), "permission_mode", json!("auto")),
            pane("4", "r", "codex", "升级 Go 依赖", "idle", 125.0),
            pane("5", "d", "pi", "清理旧脚本", "idle", 310.0),
            pane("6", "a", "claude", "迁移设置存储", "working", 0.0),
            pane("7", "r", "codex", "排查内存上涨", "working", 1.0),
            with(pane("8", "a", "codex", "写数据迁移", "working", 1.0), "parent_pane_id", json!("6")),
            with(pane("9", "a", "claude", "改设置页读写", "working", 1.0), "parent_pane_id", json!("6")),
            pane("10", "a", "", "npm run dev", "unknown", 1.0),
        ],
    }));
    s.archived = archived(&json!({"chats": [
        {"id": "x", "title": "修复托盘图标", "cwd": "/src/alma", "archived_at": NOW - 1500.0 * MIN},
        {"id": "y", "title": "压缩日志", "cwd": "/src/relay", "archived_at": NOW - 3000.0 * MIN},
    ]}));
    s.machine = crate::machine::Machine { name: "MacBook Air".into(), laptop: true };
    s.installed = ["claude", "codex", "pi"].map(String::from).to_vec();
    s.models = crate::agents::Models::read(&json!({
        "models": [{"id": "opus", "label": "Opus"}, {"id": "sonnet", "label": "Sonnet"}, {"id": "haiku", "label": "Haiku"}, {"id": "opusplan", "label": "Opus Plan Mode"}, {"id": "sonnet[1m]", "label": "Sonnet (1M context)"}],
        "efforts": ["low", "medium", "high", "xhigh", "max"],
        "current": {"model": "opus", "effort": "high"},
    }));
    s.fresh.agent = "claude".into();
    s.fresh.workspace = "a".into();
    s.online = Online::On;
    s.fixed_now = Some(NOW);
}

fn open(s: &mut Ui, pane: &str, items: Value) {
    base(s);
    s.place = Place::Chat;
    s.sel = pane.into();
    s.chat = Chat::new(pane);
    s.chat.replace(Page::read(&json!({"page": {"items": items, "start": 0, "end": 1}})));
}

fn tool(id: &str, name: &str, path: &str, result: &str) -> Value {
    json!({"id": id, "kind": "tool", "tool": {"name": name, "summary": path, "input": if name == "Bash" { json!({"command": path}) } else { json!({"file_path": path}) }, "result": result, "done": true}})
}

fn chat(s: &mut Ui) {
    open(
        s,
        "1",
        json!([
            {"id": "u", "kind": "user", "text": "合上电脑再打开之后，要等很久才能重新连上。查一下原因并修好。"},
            tool("t1", "Read", "internal/relay/client.go", "package relay"),
            tool("t2", "Read", "internal/relay/backoff.go", "package relay"),
            tool("t3", "Bash", "git log --oneline -5 -- internal/relay", "3f1c2aa relay: cap the wait\n81bd02e relay: first version"),
            {"id": "a1", "kind": "assistant", "text": "找到了。每次断线都会让等待时间翻倍，但重连成功后没有清零，所以睡眠几次后等待时间会一直停在上限。\n\n```go\nfunc (b *Backoff) Reset() {\n\tb.wait = b.min\n}\n```"},
            tool("t4", "Edit", "internal/relay/backoff.go", ""),
            tool("t5", "Edit", "internal/relay/client.go", ""),
            tool("t6", "Write", "internal/relay/backoff_test.go", ""),
            {"id": "a2", "kind": "assistant", "text": "现在连上后会清零，系统唤醒时也会立刻重试一次。改动在 `backoff.go` 和 `client.go`，还加了一条测试：\n\n- **清零**：连接成功后回到最短等待\n- **唤醒**：收到系统唤醒后立刻重试\n\n我想跑一遍测试确认没有问题。"},
        ]),
    );
    s.prompt = read(json!({
        "question": "Do you want to proceed?",
        "options": [{"number": "1", "label": "Yes"}, {"number": "2", "label": "Yes, and don't ask again for go test commands"}, {"number": "3", "label": "No"}],
        "context": {"title": "Bash command", "command": "go test ./internal/relay -run Reconnect"},
    }));
}

/// A question of the agent's, and what is being written.
fn question(s: &mut Ui) {
    open(
        s,
        "1",
        json!([
            {"id": "u", "kind": "user", "text": crate::notes::join("这两处一起改", &noted())},
            {"id": "a", "kind": "assistant", "text": "可以。先定一下数据放在哪里。"},
            {"id": "t", "kind": "tool", "tool": {"name": "AskUserQuestion", "summary": "数据存在哪里？", "input": {"questions": [{"question": "数据存在哪里？", "options": [{"label": "SQLite", "description": "一个文件，不用另起服务"}, {"label": "Postgres", "description": "要另起服务，多台机器能共用"}]}]}}},
        ]),
    );
    s.prompt = read(json!({"question": "数据存在哪里？", "options": [{"number": "1", "label": "SQLite"}, {"number": "2", "label": "Postgres"}, {"number": "3", "label": "Type something else"}], "context": {"raw": "Ask · 存储"}}));
    s.notes.insert("1".into(), noted());
}

fn noted() -> Vec<crate::notes::Note> {
    let quote = crate::notes::Note { text: "现在连上后会清零，系统唤醒时也会立刻重试一次。".into(), ..Default::default() };
    let on = crate::notes::Note { file: "internal/relay/backoff.go".into(), lines: "12-18".into(), text: "+b.wait = b.min".into(), words: "这里要加锁".into() };
    vec![quote, on]
}

fn busy(s: &mut Ui) {
    open(
        s,
        "6",
        json!([
            {"id": "u", "kind": "user", "text": "这个仓库是做什么的？", "time": "2026-12-25T00:53:08.000Z"},
            {"id": "t1", "kind": "tool", "tool": {"name": "Edit", "input": {"file_path": "relay.go", "old_string": "a := 1\nb := 2", "new_string": "a := 1\nb := 3\nc := 4"}, "done": true}},
        ]),
    );
    s.chat.todos = read_list(Some(&json!([{"content": "读入口", "status": "completed"}, {"content": "看转发怎么做", "status": "in_progress"}, {"content": "写总结", "status": "pending"}])));
    s.show_todos = true;
    s.chat.toggle("work-t1");
    s.chat.toggle("t1");
    s.away = true;
    s.chat.set_live("m".into(), "一个中继服务：手机和电脑都连它，它在两边之间转发消息。\n\n- `cmd/relay` 是入口\n- `internal/relay` 管".into());
}

/// Every kind of block a reply has, one after another.
fn long(s: &mut Ui) {
    open(
        s,
        "3",
        json!([
            {"id": "u", "kind": "user", "text": "错误提示现在有三种写法，看看怎么统一，先说方案再动手。"},
            {"id": "a0", "kind": "assistant", "text": "我先看看现有的写法。"},
            tool("t1", "Grep", "toast\\.", ""),
            tool("t2", "Read", "internal/ui/toast.go", "package ui"),
            {"id": "a1", "kind": "assistant", "text": "## 现状\n\n三种写法都在 `internal/ui` 里，区别只在有没有写日志。界面上看到的文字是一样的，但出错之后只有第一种能在日志里查到原因，另外两种查不到。\n\n1. `toast.Error` 会写日志，用在 12 处\n2. `dialogs.ShowError` 不写日志，用在 5 处，其中 `settings.go` 里的两处会在保存失败时连续弹出两次\n3. 直接拼字符串，用在 3 处\n\n### 方案\n\n全部换成第一种，空消息也给一句兜底：\n\n```go\nfunc Error(msg string) {\n\tif msg == \"\" {\n\t\tmsg = i18n.T(\"unknown\")\n\t}\n\tlog.Print(msg)\n}\n```\n\n这样旧的两个函数就能删掉。\n\n> 保存失败弹两次的问题也会一起消失。"},
            {"id": "u2", "kind": "user", "text": "可以，改吧"},
            tool("t3", "Edit", "internal/ui/toast.go", ""),
            tool("t4", "Bash", "go test ./internal/ui", "ok"),
            {"id": "a2", "kind": "assistant", "text": "改好了，测试全部通过。\n\n| 文件 | 改动 |\n| --- | --- |\n| `toast.go` | 加兜底文字 |\n| `dialogs.go` | 删掉旧函数 |\n\n还没有提交。"},
        ]),
    );
}

fn work_open(s: &mut Ui) {
    chat(s);
    s.prompt = None;
    s.chat.toggle("work-t1");
    s.chat.toggle("t3");
}

fn terminal(s: &mut Ui) {
    chat(s);
    s.prompt = None;
    s.place = Place::Term;
    let screen = "\x1b[2m> 合上电脑再打开之后，要等很久才能重新连上。查一下原因并修好。\x1b[0m\n\n\x1b[32m●\x1b[0m \x1b[1mRead\x1b[0m 4 files\n\x1b[32m●\x1b[0m \x1b[1mBash\x1b[0m(git log --oneline -5 -- internal/relay)\n\n● 找到了。每次断线都会让等待时间翻倍，但重连成功后没有清零。\n\n\x1b[32m●\x1b[0m \x1b[1mUpdate\x1b[0m(relay/backoff.go)\n  \x1b[2m⎿  Added 9 lines, removed 1 line\x1b[0m\n     \x1b[48;2;34;58;44m 12 + func (b *Backoff) Reset() {          \x1b[0m\n     \x1b[48;2;74;38;40m 13 - // never reset                       \x1b[0m\n\n\x1b[2m╭──────────────────────────────────────────────────────────╮\x1b[0m\n\x1b[2m│\x1b[0m \x1b[34mBash command\x1b[0m                                             \x1b[2m│\x1b[0m\n\x1b[2m│\x1b[0m go test ./internal/relay -run Reconnect                  \x1b[2m│\x1b[0m\n\x1b[2m╰──────────────────────────────────────────────────────────╯\x1b[0m\n\nDo you want to proceed?\n\x1b[34m❯ 1. Yes\x1b[0m\n  2. Yes, and don't ask again\n  3. No\n\n\x1b[2mEsc to cancel\x1b[0m";
    s.term.rows = crate::ansi::rows(screen, &TERM, crate::ansi::font(TERM_SIZE, TERM_LINE));
    s.term.cols = 100;
    s.term.cursor = Some((0, 18));
}

fn suggestion(s: &mut Ui) {
    open(
        s,
        "3",
        json!([
            {"id": "u", "kind": "user", "text": "错误提示有三种写法，统一成一种。"},
            tool("t1", "Edit", "a.go", ""),
            tool("t2", "Edit", "b.go", ""),
            tool("t3", "Bash", "go test ./...", "ok"),
            {"id": "a", "kind": "assistant", "text": "都换成 `toast.Error` 了，旧的两个函数已经删掉，测试全部通过。改动还没有提交。"},
        ]),
    );
    s.suggestion = "提交并开一个 PR".into();
}

fn permission(s: &mut Ui) {
    suggestion(s);
    s.menu = Some(Menu::Mode);
}

fn new(s: &mut Ui) {
    base(s);
}

/// Sessions without a project, beside one with.
/// The sessions of a T3 Code sidebar, to lay the two side by side.
fn t3(s: &mut Ui) {
    let pane = |id: &str, ws: &str, agent: &str, title: &str, status: &str, ago: f64| json!({"pane_id": id, "tab_id": format!("t{id}"), "workspace_id": ws, "agent": agent, "turn_title": title, "agent_status": status, "last_active": NOW - ago * MIN, "cwd": "/src"});
    open(s, "1", json!([{"id": "u", "kind": "user", "text": "撰写 Issue"}, {"id": "a", "kind": "assistant", "text": "好了。"}]));
    base(s);
    s.snap = Snapshot::read(&json!({
        "workspaces": [{"workspace_id": "k", "label": "Kettu"}, {"workspace_id": "c", "label": "CCTP"}, {"workspace_id": "t", "label": "trading-terminal"}, {"workspace_id": "h", "label": "~", "folder": "~"}],
        "panes": [
            pane("1", "k", "claude", "kettuai/kettu 撰写 Issue（IMG_2041.png）", "idle", 0.0),
            pane("2", "c", "claude", "液态玻璃下拉框手机端帧率优化", "done", 20.0),
            pane("3", "t", "codex", "前端文字排版优化参考评估", "idle", 190.0),
            pane("4", "h", "claude", "整理下载目录", "idle", 310.0),
            pane("5", "t", "codex", "删除旧的行情表", "blocked", 320.0),
            pane("6", "c", "pi", "升级构建脚本", "working", 0.0),
        ],
    }));
    s.show_working = true;
    s.sel = "1".into();
    s.place = Place::Chat;
}

fn home(s: &mut Ui) {
    base(s);
    let pane = |id: &str, ws: &str, title: &str, status: &str, ago: f64| json!({"pane_id": id, "tab_id": format!("t{id}"), "workspace_id": ws, "agent": "claude", "terminal_title_stripped": title, "agent_status": status, "last_active": NOW - ago * MIN, "cwd": "~"});
    s.snap = Snapshot::read(&json!({
        "workspaces": [{"workspace_id": "h", "label": "~", "folder": "~"}, {"workspace_id": "a", "label": "alma", "folder": "/src/alma", "git_repo": true}],
        "panes": [
            pane("1", "h", "Claude Code", "idle", 0.0),
            pane("2", "h", "文件夹文件列表", "idle", 1.0),
            pane("3", "a", "统一错误提示", "done", 6.0),
            pane("4", "h", "测试测试", "done", 6.0),
            pane("5", "h", "整理下载目录", "blocked", 6.0),
            {"pane_id": "9", "tab_id": "t9", "workspace_id": "h", "agent": "", "cwd": "~"},
        ],
    }));
    s.fresh.workspace = "h".into();
}

fn model(s: &mut Ui) {
    suggestion(s);
    s.chat.set_on(&json!({"model": "claude-opus-5-6", "effort": "medium", "contextTokens": 45_200}));
    s.menu = Some(Menu::Model);
}

fn new_project(s: &mut Ui) {
    base(s);
    s.fresh.mode = Permission::Bypass;
    s.menu = Some(Menu::Project);
    s.drafts.insert("new".into(), TextEdit::new("把日志按天切分，超过三十天的自动删除。\n保留压缩后的旧文件。"));
}

fn add_menu(s: &mut Ui) {
    suggestion(s);
    s.menu = Some(Menu::Add);
}

fn write(s: &mut Ui, text: &str) {
    let mut d = TextEdit::new(text);
    d.set_caret(text.len());
    s.drafts.insert(s.sel.clone(), d);
}

fn slash(s: &mut Ui) {
    suggestion(s);
    write(s, "/re");
    let c = |name: &str, description: &str, source: &str| crate::complete::Command { name: name.into(), description: description.into(), source: source.into(), ..Default::default() };
    s.complete.commands = vec![c("release", "升版本号、打标签并核对线上", "command"), c("react-check", "", "command"), c("team:review-pr", "按团队清单审查，逐条给出文件和行号，最后汇总成一段可以直接贴到 PR 里的评论", "skill")];
}

fn mention(s: &mut Ui) {
    suggestion(s);
    write(s, "看一下@back");
    s.complete.files = ["internal/relay/backoff.go", "internal/relay/backoff_test.go", "docs/backend/", "docs/backend/notes.md"].map(String::from).to_vec();
    s.complete.at = 1;
}

fn waiting(s: &mut Ui) {
    suggestion(s);
    s.suggestion.clear();
    if let Some(p) = s.snap.panes.iter_mut().find(|p| p.pane_id == "3") {
        p.agent_status = crate::model::AgentStatus::Working;
        p.send_queue = read(json!({"items": [{"id": "a", "text": "再把旧函数的文档删掉"}, {"id": "b", "text": "跑一遍全部测试"}]})).unwrap_or_default();
        p.scheduled_send = read(json!({"text": "继续", "at": NOW + 180.0 * MIN})).unwrap_or_default();
    }
}

fn later(s: &mut Ui) {
    suggestion(s);
    write(s, "继续");
    s.menu = Some(Menu::Later);
}

fn lead(s: &mut Ui) {
    open(
        s,
        "6",
        json!([
            {"id": "u", "kind": "user", "text": "可以，就这么拆。每部分写完先给我看改动。"},
            {"id": "a", "kind": "assistant", "text": "5 个子任务已经分好。格式和备份要先定下来，迁移和设置页可以同时做，测试等迁移写完再开始。"},
        ]),
    );
    s.children = read_list(Some(&json!([
        {"ref": "herdr:11", "agent": "codex", "title": "定出新的存储格式", "state": "done"},
        {"ref": "herdr:12", "agent": "claude", "title": "加上旧数据备份", "state": "done"},
        {"ref": "herdr:8", "agent": "codex", "title": "写数据迁移", "state": "working"},
        {"ref": "herdr:9", "agent": "claude", "title": "改设置页读写", "state": "needs_you"},
        {"ref": "herdr:13", "agent": "pi", "title": "补迁移测试", "state": "starting"},
    ])));
    s.panel = Some(Panel::Children);
}

fn changes(s: &mut Ui) {
    suggestion(s);
    let of = read(json!({"root": "/src/alma", "branch": "fix/errors", "add": 53, "del": 18, "files": [
        {"path": "internal/ui/toast.go", "add": 9, "del": 1},
        {"path": "internal/ui/errors_test.go", "add": 44, "del": 0, "new": true},
        {"path": "internal/app/dialogs.go", "add": 0, "del": 17},
        {"path": "assets/icon.png", "add": -1, "del": -1},
    ]}));
    let lines = ["@@ -10,4 +10,5 @@ func Error(", " \tif msg == \"\" {", "-\t\treturn", "+\t\tmsg = i18n.T(\"unknown\")", "+\t\tlog.Print(err)", " \t}"].map(String::from).to_vec();
    s.panel = Some(Panel::Changes { of, open: Some(("internal/ui/toast.go".into(), Diff { lines: Some(lines), truncated: false })) });
}

fn spans(s: &mut Ui) {
    changes(s);
    let ago = |m: f64| s.now() - m * 60_000.0;
    s.git.spans = Spans {
        turns: vec![Past { id: "b".into(), text: "再补一个测试".into(), at: ago(4.0) }, Past { id: "a".into(), text: "错误提示有三种写法，统一成一种。".into(), at: ago(22.0) }],
        commits: vec![Past { id: "c1".into(), text: "Say what failed, not only that it did".into(), at: ago(51.0) }, Past { id: "c2".into(), text: "One toast for every error".into(), at: ago(70.0) }],
    };
    s.git.span = Span { of: "turn:a".into(), text: s.git.spans.turns[1].text.clone() };
    s.menu = Some(Menu::Span);
}

fn remark(s: &mut Ui) {
    commit(s);
    s.git.remark = Some(Remark { path: "internal/ui/toast.go".into(), from: 3, to: 4, text: TextEdit::new("日志里带上 msg"), ..Remark::default() });
}

fn remark_file(s: &mut Ui) {
    file(s);
    s.git.remark = Some(Remark { path: "internal/relay/backoff.go".into(), file: true, from: 5, to: 6, ..Remark::default() });
}

fn git(s: &mut Ui) {
    suggestion(s);
    s.git = Git::of("3", read(json!({"repo": true, "branch": "fix/errors", "base": "main", "remote": "origin", "dirty": true, "published": true, "ahead": 1, "over_base": 2})).unwrap());
    s.menu = Some(Menu::Git);
}

fn git_where(s: &mut Ui) {
    git(s);
    s.git.at.branch = "main".into();
    s.git.at.on_default = true;
    s.git.ask = Some((Deed::CommitPush, "git"));
    s.menu = Some(Menu::GitWhere);
}

fn commit(s: &mut Ui) {
    changes(s);
    let panel = s.panel.take();
    git(s);
    s.menu = None;
    s.panel = panel;
    s.git.skip.insert("assets/icon.png".into());
}

fn pull(s: &mut Ui) {
    git(s);
    s.menu = None;
    s.git.at.dirty = false;
    s.panel = Some(Panel::Pull(read(json!({"number": 128, "url": "https://github.com/o/alma/pull/128", "title": "统一错误提示", "state": "OPEN", "branch": "fix/errors", "base": "main", "add": 53, "del": 18,
        "body": "## Summary\n\n- 错误都走 `toast.Error`\n- 删掉两个旧函数\n\n## Testing\n\n- `go test ./...`", "mergeable": "MERGEABLE", "merge_state": "CLEAN", "ways": ["squash", "merge", "rebase"],
        "runs": [{"name": "Unit tests", "state": "success", "url": "https://x"}, {"name": "Native-runtime tests", "state": "pending", "url": "https://x"}, {"name": "Lint", "state": "success"}]}))));
}

fn pull_held(s: &mut Ui) {
    pull(s);
    if let Some(Panel::Pull(Some(p))) = &mut s.panel {
        p.merge_state = "BLOCKED".into();
        p.checks = "failure".into();
        p.runs[1].state = "failure".into();
    }
}

fn worktree(s: &mut Ui) {
    base(s);
    s.fresh.apart = Some(("a".into(), true));
}

fn worktree_from(s: &mut Ui) {
    worktree(s);
    s.fresh.from = Some(("a".into(), "main".into()));
    s.git.branches = ["main", "release/0.5", "fix/errors", "dev"].map(String::from).to_vec();
    s.menu = Some(Menu::From);
}

fn files(s: &mut Ui) {
    suggestion(s);
    let node = |path: &str, dir: bool| Node { name: crate::ui::base(path).into(), path: path.into(), dir };
    let dirs = HashMap::from([
        (String::new(), vec![node("cmd", true), node("internal", true), node("go.mod", false), node("README.md", false)]),
        ("internal".into(), vec![node("internal/relay", true), node("internal/ui", true), node("internal/doc.go", false)]),
    ]);
    s.panel = Some(Panel::Files { dirs, open: BTreeSet::from(["internal".into()]), file: None });
}

fn file(s: &mut Ui) {
    files(s);
    let text = "package relay\n\nimport \"time\"\n\n// Backoff waits longer after each failure.\ntype Backoff struct {\n\tmin, max, wait time.Duration\n}\n";
    if let Some(Panel::Files { file, .. }) = &mut s.panel {
        *file = Some(("internal/relay/backoff.go".into(), Some(FileText { colours: crate::code::colours("a.go", text), lines: text.lines().map(str::to_owned).collect() })));
    }
}

fn shelves(s: &mut Ui) {
    chat(s);
    s.show_working = true;
    s.show_done = true;
    s.pins = vec!["t4".into()];
}

fn settings(s: &mut Ui) {
    base(s);
    s.place = Place::Settings;
    s.set.sleep = 30;
    s.set.muted = vec!["d".into()];
}

fn settings_agents(s: &mut Ui) {
    settings(s);
    s.set.page = Tab::Agents;
    s.set.installable = ["claude", "codex", "opencode", "amp", "agy"].map(String::from).to_vec();
    s.set.installs = read_list(Some(&json!([
        {"kind": "opencode", "phase": "installing", "progress": 0.42},
        {"kind": "amp", "phase": "failed", "error": "ampcode.com: connection refused"},
    ])));
    let models = [
        ("claude", json!({"models": [{"id": "opus", "label": "Opus"}, {"id": "sonnet", "label": "Sonnet"}], "efforts": ["low", "medium", "high"]})),
        ("codex", json!({"models": [{"id": "gpt", "label": "GPT"}], "efforts": ["low", "high"]})),
        ("pi", json!({"models": [{"id": "a/b", "label": "b", "efforts": []}], "efforts": ["off", "high"]})),
    ];
    s.set.models = models.into_iter().map(|(a, m)| (a.to_owned(), Models::read(&m))).collect();
    s.prefs.models = HashMap::from([("claude".into(), Pick { model: "opus".into(), effort: "high".into() })]);
}

fn settings_worktrees(s: &mut Ui) {
    settings(s);
    s.set.page = Tab::Worktrees;
    for w in &mut s.snap.workspaces {
        w.git_repo = true;
        w.worktree_setting.on = w.workspace_id == "a";
    }
    s.set.worktrees = HashMap::from([(
        "a".into(),
        read_list(Some(&json!([
            {"path": "/home/u/alma/worktrees/alma/brave-otter", "branch": "brave-otter"},
            {"path": "/home/u/alma/worktrees/alma/calm-lynx", "branch": "fix/reconnect"},
        ]))),
    )]);
}

fn finding(s: &mut Ui) {
    chat(s);
    s.search = Some(TextEdit::new("迁移"));
    s.acts.hits.live = vec![("4".into(), "…升级之后要重新跑一次迁移，不然旧表里没有新列…".into())];
    s.acts.hits.archived = vec![("y".into(), "…日志迁移到新目录之后再压缩…".into())];
}

fn renaming(s: &mut Ui) {
    suggestion(s);
    s.acts.rename = Some(Rename { pane: "3".into(), side: false, text: TextEdit::new("统一错误提示") });
}

fn rewinding(s: &mut Ui) {
    suggestion(s);
    s.acts.rewind = Some(Rewind { message: "u".into(), code: Some(Lost { files: 3, add: 53, del: 18 }), busy: false });
}
