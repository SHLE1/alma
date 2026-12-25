//! Settings: T3 Code's shape, its pages down the side and rows of a name and
//! its control. Only what there is to see or do.

use rune::{Align, Color, El, Icon, ScrollSpec, Side, Tx, col, el, icon, row, text, text_input};

use super::side::{NAME, R, WIDTH, chosen};
use super::{BAR, HEAD, TextStyleExt, button, menu, side_button, tool};
use crate::agents::{effort_name, model_name};
use crate::icons;
use crate::model::{Workspace, agent_name};
use crate::theme::*;
use crate::ui::prefs::{COMMANDS, Command, Install, Page};
use crate::ui::{Online, Permission, Ui, base, project_at, project_name, since};

const PAGES: &[(Page, &str, &Icon)] = &[
    (Page::General, "通用", &icons::SLIDERS),
    (Page::Agents, "Agent", &icons::BOT),
    (Page::Keys, "快捷键", &icons::KEYS),
    (Page::Worktrees, "Worktree", &icons::BRANCH),
    (Page::Archive, "已处理", &icons::DONE),
];

/// Every agent alma-core can start, those of this app's own menus first.
const AGENTS: &[&str] = &["claude", "codex", "pi", "opencode", "amp", "agy", "omp", "grok", "devin"];

/// The settings' pages, where the sessions are otherwise.
pub fn nav(s: &Ui, t: &'static Theme, lead: f32) -> El {
    let line = |key: &'static str, i: &'static Icon, name: &'static str, on: bool| {
        let ink = if on { t.fg } else { t.label };
        row().key(key).w_full().h(32.0).px(8.0).gap(8.0).center_y().radius(R).child(icon(i, 16.0).color(ink)).child(text(name).font(NAME).color(ink))
    };
    let pages = PAGES.iter().map(|(p, name, i)| {
        let e = line(name, i, name, s.set.page == *p).role("tab");
        let e = if s.set.page == *p { chosen(t, e) } else { e.hover(t.over) };
        e.on_press(|s: &mut Ui| s.turn_to(*p))
    });
    col()
        .key("side")
        .w(WIDTH)
        .h_full()
        .px(8.0)
        .pb(10.0)
        .child(
            row().h(BAR).w_full().center_y().justify_end().pl(lead).window_drag().child(tool(t, "hide-side", &icons::SIDE, "收起侧栏", false).on_press(|s: &mut Ui| s.hide_side = true)),
        )
        .child(line("back", &icons::BACK, "返回", false).hover(t.over).on_press(|s: &mut Ui, tx: &mut Tx| s.leave_settings(tx)))
        .child(el().h(8.0))
        .child(col().w_full().gap(2.0).children(pages))
}

pub fn view(s: &Ui, t: &'static Theme, lead: f32) -> El {
    let name = PAGES.iter().find(|p| p.0 == s.set.page).map_or("", |p| p.1);
    let body = col().w_full().max_w(640.0).gap(32.0).children(super::composer::error(s, t)).children(match s.set.page {
        Page::General => general(s, t),
        Page::Agents => agents(s, t),
        Page::Keys => vec![group(t, "", COMMANDS.iter().map(|c| key(s, t, c.0, c.2)))],
        Page::Worktrees => worktrees(s, t),
        Page::Archive => vec![archive(s, t)],
    });
    // A page of its own scrolls from its own top.
    col()
        .child(row().w_full().h(HEAD).pl(if lead > 0.0 { lead + 10.0 } else { 16.0 }).gap(8.0).center_y().window_drag().children(side_button(s, t)).child(text(name).font(STRONG).color(t.fg)))
        .child(col().key(format!("settings-{name}")).w_full().grow(1.0).min_h(0.0).px(20.0).pt(20.0).pb(48.0).items_center().scroll(ScrollSpec::default()).scroll_edge_fade(24.0).child(body))
}

// Parts.

fn group(t: &'static Theme, name: &str, rows: impl IntoIterator<Item = El>) -> El {
    let mut card = super::raised(t, col(), 14.0).w_full().fill(t.tray);
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            card = card.child(row().w_full().px(16.0).child(el().w_full().h(1.0).fill(t.line)));
        }
        card = card.child(r);
    }
    let e = col().w_full().gap(10.0);
    if name.is_empty() { e.child(card) } else { e.child(row().px(4.0).child(text(name).font(TITLE).color(t.fg))).child(card) }
}

fn line(t: &'static Theme, name: &str) -> El {
    row().w_full().min_h(52.0).px(16.0).gap(12.0).center_y().child(text(name).font(BODY).color(t.fg).grow(1.0).truncate())
}

fn word(t: &'static Theme, s: impl Into<String>) -> El {
    text(s.into()).font(SMALL).color(t.mute)
}

/// A button that says what is chosen, and its list while that is down.
fn select<V: Clone + PartialEq + 'static>(s: &Ui, t: &'static Theme, key: String, label: &str, now: &V, all: Vec<(V, String)>, pick: impl Fn(&mut Ui, &V) + Clone + 'static) -> El {
    let shown = all.iter().find(|o| o.0 == *now).map_or("", |o| o.1.as_str()).to_owned();
    let down = s.set.open.as_ref() == Some(&key);
    let at = key.clone();
    let b = row()
        .key(key.clone())
        .h(30.0)
        .max_w(260.0)
        .pl(10.0)
        .pr(8.0)
        .gap(6.0)
        .center_y()
        .radius(8.0)
        .continuous_corners()
        .fill(t.fill)
        .hover(t.row)
        .press(t.row)
        .role("combobox")
        .label(format!("{label}，{shown}"))
        .child(text(shown).font(TextStyleExt::regular(13.0)).color(t.fg).truncate())
        .child(icon(&icons::DOWN, 12.0).color(t.mute))
        .on_press(move |s: &mut Ui| s.set.open = if s.set.open.as_ref() == Some(&at) { None } else { Some(at.clone()) });
    if !down {
        return b;
    }
    let rows = all.into_iter().enumerate().map(|(i, (v, name))| {
        let (on, pick) = (v == *now, pick.clone());
        let e = row()
            .key(format!("option-{i}"))
            .w_full()
            .h(32.0)
            .px(10.0)
            .gap(10.0)
            .center_y()
            .radius(8.0)
            .hover(t.hover)
            .press(t.hover)
            .role("option")
            .child(text(name).font(TextStyleExt::regular(13.0)).color(t.fg).grow(1.0).truncate());
        let e = if on { e.child(icon(&icons::CHECK, 14.0).color(t.sub)) } else { e };
        e.on_press(move |s: &mut Ui| pick(s, &v))
    });
    let list = col().key("options").w_full().max_h(320.0).scroll(ScrollSpec::default()).children(rows);
    row().child(b).child(menu(t, key, Side::Bottom, Align::End, 220.0).modal(true, |s: &mut Ui| s.set.open = None).child(list))
}

fn switch(t: &'static Theme, on: bool) -> El {
    let e = row().size(36.0, 22.0).px(2.0).center_y().radius(11.0);
    let knob = el().size(18.0, 18.0).radius(9.0).fill(Color::WHITE).shadow(1.0, 2.0, Color { a: 0.25, ..Color::srgb(0) });
    if on { e.fill(t.accent).justify_end().child(knob) } else { e.fill(t.edge).child(knob) }
}

/// A whole row that turns something on or off.
fn toggle(t: &'static Theme, key: String, name: &str, on: bool) -> El {
    line(t, name).key(key).role("switch").label(format!("{name}，{}", if on { "开" } else { "关" })).child(switch(t, on))
}

fn own<const N: usize>(all: [(&'static str, &str); N]) -> Vec<(String, String)> {
    all.map(|(v, n)| (v.to_owned(), n.to_owned())).to_vec()
}

// Pages.

fn general(s: &Ui, t: &'static Theme) -> Vec<El> {
    let mut agents = own([("", "自动")]);
    agents.extend(s.installed.iter().map(|a| (a.clone(), agent_name(a).to_owned())));
    let modes = Permission::ALL.map(|m| (m, m.name().to_owned())).to_vec();
    let mut sleeps: Vec<(u32, String)> = [(0, "从不"), (10, "10 分钟"), (30, "30 分钟"), (60, "1 小时"), (240, "4 小时")].map(|(n, w)| (n, w.to_owned())).to_vec();
    if !sleeps.iter().any(|x| x.0 == s.set.sleep) {
        sleeps.push((s.set.sleep, format!("{} 分钟", s.set.sleep)));
    }
    let core = match &s.online {
        Online::On => None,
        Online::Starting => Some(word(t, "启动中")),
        Online::Off(_) if s.set.core.busy() => Some(progress(t, &s.set.core)),
        Online::Off(_) => Some(button(t, "install-core", "安装", false).on_press(Ui::install_core)),
    };
    let mut out: Vec<El> = core.map(|c| group(t, "", [line(t, "Herdr Core").child(c)])).into_iter().collect();
    out.push(group(
        t,
        "新会话",
        [
            line(t, "Agent").child(select(s, t, "agent-select".into(), "Agent", &s.prefs.agent, agents, |s, v: &String| s.set_agent(v))),
            line(t, "权限").child(select(s, t, "mode-select".into(), "权限", &s.prefs.permission(), modes, |s, v| s.set_permission(*v))),
        ],
    ));
    out.push(group(
        t,
        "会话",
        [
            line(t, "完成或待处理时通知").child(select(s, t, "notify-select".into(), "通知", &s.prefs.notify, own([("off", "关闭"), ("banner", "通知"), ("sound", "通知和声音")]), |s, v: &String| s.set_notify(v))),
            line(t, "闲置后休眠").child(select(s, t, "sleep-select".into(), "休眠", &s.set.sleep, sleeps, |s, v| s.set_sleep(*v))),
        ],
    ));
    if s.prefs.notify != "off" && !s.snap.workspaces.is_empty() {
        out.push(group(
            t,
            "项目通知",
            s.snap.workspaces.iter().map(|w| {
                let id = w.workspace_id.clone();
                toggle(t, format!("mute-{id}"), project_name(w), !s.set.muted.contains(&id)).on_press(move |s: &mut Ui| s.mute(&id))
            }),
        ));
    }
    out
}

fn progress(t: &'static Theme, i: &Install) -> El {
    word(t, i.progress.map_or("安装中".to_owned(), |p| format!("安装中 {:.0}%", p * 100.0)))
}

fn agents(s: &Ui, t: &'static Theme) -> Vec<El> {
    let have = |a: &str| s.installed.iter().any(|i| i == a);
    let shown = AGENTS.iter().filter(|a| have(a) || s.set.installable.iter().any(|i| i == *a) || matches!(**a, "claude" | "codex" | "pi"));
    let (mut here, mut rest) = (Vec::new(), Vec::new());
    for a in shown {
        let mut r = row()
            .key(format!("agent-{a}"))
            .w_full()
            .min_h(52.0)
            .px(16.0)
            .gap(12.0)
            .center_y()
            .child(if have(a) { icons::logo(t, a, 20.0) } else { icons::quiet(t, a, 20.0) })
            .child(text(agent_name(a)).font(BODY).color(t.fg).grow(1.0).truncate());
        if have(a) {
            here.push(r.children(models(s, t, a)));
            continue;
        }
        let job = s.set.installs.iter().find(|i| i.kind == **a);
        r = match job {
            Some(i) if i.busy() => r.child(progress(t, i)),
            _ if s.set.installable.iter().any(|i| i == *a) => r.child(button(t, "install", if job.is_some_and(|i| i.phase == "failed") { "重试" } else { "安装" }, false).on_press(|s: &mut Ui| s.install(a))),
            _ => r,
        };
        let why = job.filter(|i| i.phase == "failed" && !i.error.is_empty());
        rest.push(col().w_full().child(r).children(why.map(|i| row().w_full().pl(44.0).pr(14.0).pb(12.0).child(text(i.error.as_str()).font(SMALL.lh(18.0)).color(t.red).wrap().selectable(true)))));
    }
    let mut out = Vec::new();
    if !here.is_empty() {
        out.push(group(t, "默认模型", here));
    }
    if !rest.is_empty() {
        out.push(group(t, "未安装", rest));
    }
    out
}

/// The model an agent starts on, and how hard it thinks.
fn models(s: &Ui, t: &'static Theme, a: &&'static str) -> Vec<El> {
    let a = *a;
    let Some(m) = s.set.models.get(a) else { return Vec::new() };
    let none = Default::default();
    let now = s.prefs.model(a).unwrap_or(&none);
    let mut out = Vec::new();
    if !m.list.is_empty() || !now.model.is_empty() {
        let mut all = own([("", "默认")]);
        all.extend(m.list.iter().map(|m| (m.id.clone(), if m.label.is_empty() { model_name(&m.id) } else { m.label.clone() })));
        if !all.iter().any(|x| x.0 == now.model) {
            all.push((now.model.clone(), model_name(&now.model)));
        }
        out.push(select(s, t, format!("model-{a}"), "模型", &now.model, all, move |s, v: &String| s.prefer_model(a, v)));
    }
    let levels = m.levels(&now.model);
    if !levels.is_empty() {
        let mut all = own([("", "默认强度")]);
        all.extend(levels.iter().map(|l| (l.clone(), effort_name(l).to_owned())));
        out.push(select(s, t, format!("effort-{a}"), "思考强度", &now.effort, all, move |s, v: &String| s.prefer_effort(a, v)));
    }
    out
}

fn key(s: &Ui, t: &'static Theme, c: Command, name: &str) -> El {
    let on = s.set.recording == Some(c);
    let chord = s.prefs.chord(c).map(|h| rune::Keybind::default().on_chords(rune::KeyPlatform::current(), &[h]).label());
    let said = if on { "按下快捷键".to_owned() } else { chord.unwrap_or_else(|| "未设置".into()) };
    let quiet = on || s.prefs.chord(c).is_none();
    let mut e = line(t, name).key(c.id()).hover(t.hover).radius(8.0).label(format!("{name}，{said}"));
    if s.prefs.keys.contains_key(c.id()) {
        e = e.child(tool(t, "reset", &icons::UNDO, "恢复默认", false).on_press(move |s: &mut Ui| s.reset_key(c)));
    }
    let pill = row().h(26.0).min_w(48.0).px(9.0).center().radius(6.0).child(text(said).font(TextStyleExt::medium(12.0)).color(if quiet { t.mute } else { t.fg }));
    e.child(if on { pill.border(1.0, t.sub) } else { pill.fill(t.fill) })
        .on_press(move |s: &mut Ui| s.set.recording = if s.set.recording == Some(c) { None } else { Some(c) })
}

fn worktrees(s: &Ui, t: &'static Theme) -> Vec<El> {
    let dir = &s.prefs.worktrees_dir;
    let mut place = line(t, "文件夹").child(word(t, if dir.is_empty() { "~/alma/worktrees" } else { dir }).max_w(300.0).truncate());
    if !dir.is_empty() {
        place = place.child(tool(t, "reset-dir", &icons::UNDO, "恢复默认", false).on_press(|s: &mut Ui| s.set_worktrees_dir("")));
    }
    place = place.child(button(t, "pick-dir", "更改", false).on_press(|s: &mut Ui, tx: &mut Tx| s.pick_worktrees_dir(tx)));
    let mut out = vec![group(t, "", [place])];
    out.extend(s.snap.workspaces.iter().filter(|w| w.is_repo()).map(|w| project(s, t, w)));
    out
}

fn project(s: &Ui, t: &'static Theme, w: &Workspace) -> El {
    let (id, on, from) = (w.workspace_id.clone(), w.worktree_setting.on, w.worktree_setting.base.clone());
    let kept = (!from.is_empty()).then(|| from.clone());
    let flip = id.clone();
    let mut rows = vec![toggle(t, format!("worktree-{id}"), "新会话使用独立 worktree", on).on_press(move |s: &mut Ui| s.set_worktree(&flip, !on, kept.as_deref()))];
    if on {
        let mut all = own([("", "远程默认分支"), ("HEAD", "当前分支")]);
        if !all.iter().any(|x| x.0 == from) {
            all.push((from.clone(), from.clone()));
        }
        let ws = id.clone();
        rows.push(line(t, "起点").child(select(s, t, format!("base-{id}"), "起点", &from, all, move |s, v: &String| s.set_worktree(&ws, true, (!v.is_empty()).then_some(v)))));
    }
    rows.extend(s.set.worktrees.get(&id).into_iter().flatten().map(|x| {
        let (ws, path) = (id.clone(), x.path.clone());
        let (dir, name) = (base(&x.path), if x.branch.is_empty() { base(&x.path) } else { &x.branch });
        let folder = (dir != name).then(|| word(t, dir).max_w(220.0).truncate());
        line(t, name).key(path.clone()).pr(8.0).children(folder).child(delete(s, t, &x.path).on_press(move |s: &mut Ui| s.remove_worktree(&ws, &path)))
    }));
    group(t, project_name(w), rows).key(format!("project-{id}"))
}

/// Pressed twice to delete: the second time it says so.
fn delete(s: &Ui, t: &'static Theme, what: &str) -> El {
    let sure = s.set.sure == what;
    let e = row().key("delete").h(28.0).w(64.0).center().radius(7.0).hover(t.hover).press(t.hover).label(if sure { "确认删除" } else { "删除" });
    e.child(text(if sure { "确认" } else { "删除" }).font(TextStyleExt::medium(12.0)).color(if sure { t.red } else { t.sub }))
}

fn archive(s: &Ui, t: &'static Theme) -> El {
    let find = row().key("find-archived").w_full().h(34.0).px(10.0).gap(8.0).center_y().radius(8.0).fill(t.fill).child(icon(&icons::SEARCH, 16.0).color(t.mute)).child(
        text_input(&s.set.find, BODY).key("archive-search").grow(1.0).shrink().single_line().color(t.fg).caret(t.fg, t.select).label("搜索").placeholder("搜索", t.mute).on_edit(|s: &mut Ui| &mut s.set.find),
    );
    let found = s.archive_found();
    if s.archived.is_empty() {
        return row().w_full().py(40.0).justify_center().child(word(t, "没有已处理的会话"));
    }
    // More than anyone scrolls through; the search reaches the rest.
    let rows = found.iter().take(200).map(|a| {
        let (open, gone) = (a.id.clone(), a.id.clone());
        row()
            .key(a.id.clone())
            .w_full()
            .h(48.0)
            .pl(14.0)
            .pr(8.0)
            .gap(4.0)
            .center_y()
            .child(col().grow(1.0).shrink().min_w(0.0).child(text(a.title.as_str()).font(BODY).color(t.fg).truncate()).child(word(t, project_at(&a.cwd)).truncate()))
            .child(word(t, since(s.now() - a.archived_at)))
            .child(el().w(6.0))
            .child(
                row().key("reopen").h(28.0).w(48.0).center().radius(7.0).hover(t.hover).press(t.hover).child(text("恢复").font(TextStyleExt::medium(12.0)).color(t.sub)).on_press(move |s: &mut Ui| s.reopen(&open)),
            )
            .child(delete(s, t, &a.id).on_press(move |s: &mut Ui| s.forget(&gone)))
    });
    let list = if found.is_empty() { row().w_full().py(24.0).justify_center().child(word(t, "没有结果")) } else { group(t, "", rows) };
    col().w_full().gap(12.0).child(find).child(list)
}
