//! Where a message is written, and what asks for the person over it.

use std::borrow::Cow;

use rune::{Align, El, ScrollSpec, Icon, Side, SurfaceFit, Tx, col, el, icon, row, text, text_input};

use super::{Pad, agent_item, item, menu, toggle_menu};
use crate::chat::{Body, Step};
use crate::icons;
use crate::model::{AgentStatus, Prompt};
use crate::notes::Note;
use crate::theme::*;
use crate::ui::{Menu, Online, Permission, Place, Shot, Ui, project_name};

pub fn above(s: &Ui, t: &'static Theme) -> Vec<El> {
    let mut out: Vec<El> = error(s, t).into_iter().chain(super::status::rows(s, t)).collect();
    out.extend(super::queue::rows(s, t));
    out.extend(s.prompt.as_ref().map(|p| ask(s, t, p)));
    out
}

pub fn error(s: &Ui, t: &'static Theme) -> Option<El> {
    (!s.error.is_empty()).then(|| {
        row()
            .key("error")
            .w_full()
            .pl(14.0)
            .pr(8.0)
            .py(9.0)
            .gap(10.0)
            .radius(12.0)
            .fill(t.removed)
            .transition(super::rise(6.0))
            .child(row().h(20.0).center_y().child(icon(&icons::WARN, 16.0).color(t.red)))
            .child(text(s.error.as_str()).font(BODY.lh(20.0)).color(t.fg).grow(1.0).shrink().wrap().selectable(true))
            .child(row().key("dismiss").size(20.0, 20.0).center().radius(6.0).hover(t.hover).label("关闭").child(icon(&icons::CLOSE, 14.0).color(t.mute)).on_press(|s: &mut Ui| s.error.clear()))
    })
}

/// A choice on the agent's screen, brought here: who asks and what for, what
/// it is about, and the answers. A yes or no is a row of buttons, anything
/// else a list.
fn ask(s: &Ui, t: &'static Theme, p: &Prompt) -> El {
    let c = &p.context;
    let free = p.free();
    let kind = s.current().map_or("", |p| p.kind());
    // A question says itself; the rest of its panel is no part of it.
    let what = if !c.command.is_empty() {
        &c.command
    } else if free.is_some() && !p.question.is_empty() {
        ""
    } else {
        &c.raw
    };
    let title = if !c.command.is_empty() {
        "运行这条命令？".into()
    } else if answers(p).is_some() {
        "提交这些回答？".into()
    } else {
        asked(&p.question)
    };
    let mut head = col().w_full().px(14.0).pt(13.0).pb(12.0).gap(10.0);
    if !title.is_empty() {
        head = head.child(
            row().w_full().gap(10.0).child(row().h(22.0).center_y().child(icons::logo(t, kind, 18.0))).child(text(title.clone().into_owned()).font(STRONG.lh(22.0)).color(t.fg).grow(1.0).shrink().wrap()),
        );
    }
    let change = waiting(s).filter(|_| c.command.is_empty() && asked(&p.question) != p.question);
    if let Some(step) = change {
        let path = step.what.lines().next().unwrap_or_default();
        head = head.child(col().key("change").w_full().max_h(260.0).scroll(ScrollSpec::default()).child(super::diff::view(t, path, &step.diff, None)));
    } else if let Some(all) = answers(p) {
        head = head.child(text(all).font(PROSE).color(t.sub).wrap());
    } else if !unruled(what).is_empty() {
        head = head.child(
            row()
                .w_full()
                .px(12.0)
                .py(10.0)
                .gap(10.0)
                .radius(10.0)
                .continuous_corners()
                .fill(t.code)
                .border(1.0, t.line)
                .children((!c.command.is_empty()).then(|| text("$").font(CODE.lh(20.0)).color(t.mute)))
                .child(text(crate::chat::clip(&unruled(what), 12)).font(CODE.lh(20.0)).color(t.fg).grow(1.0).shrink().wrap().selectable(true)),
        );
    } else if !c.detail.is_empty() {
        head = head.child(text(crate::chat::clip(&c.detail.join("\n"), 8)).font(SMALL.lh(18.0)).color(t.mute).wrap());
    }
    let e = super::raised(t, col(), 16.0).key("ask").w_full().transition(super::rise(8.0)).child(head);
    let mut options: Vec<_> = p.options.iter().enumerate().collect();
    // Claude Code puts leaving first; nobody opens a folder to leave it.
    if asked(&p.question) != p.question {
        options.sort_by_key(|(_, o)| o.label.starts_with("No"));
    }
    // Words of one's own go in the composer.
    options.retain(|(_, o)| !o.label.starts_with("Type something"));
    let yes = |o: &str| matches!(&*said(o), "允许" | "信任" | "提交");
    let no = |o: &str| ["拒绝", "不信任", "取消"].iter().any(|w| said(o).starts_with(w));
    let plain = !p.many() && options.len() <= 4 && options.iter().all(|(_, o)| yes(&o.label) || no(&o.label) || said(&o.label).starts_with("始终允许"));
    if plain {
        // What turns it down stands apart from what lets it go on.
        let key = |i: usize| format!("option-{}", p.options[i].number);
        let answer = |i: usize, main: bool| {
            let name = said(&p.options[i].label).into_owned();
            super::button(t, "option", &name, main).key(key(i)).shrink().max_w(280.0).on_press(move |s: &mut Ui| s.answer(i))
        };
        let (out, on): (Vec<_>, Vec<_>) = options.iter().map(|(i, _)| *i).partition(|i| no(&p.options[*i].label));
        let (first, rest): (Vec<_>, Vec<_>) = on.into_iter().partition(|i| yes(&p.options[*i].label));
        let foot = row().w_full().px(10.0).pb(10.0).gap(8.0).children(out.into_iter().map(|i| answer(i, false))).child(el().grow(1.0));
        return e.child(foot.children(rest.into_iter().map(|i| answer(i, false))).children(first.into_iter().map(|i| answer(i, true))));
    }
    let list = options.into_iter().enumerate().map(|(at, (i, o))| {
        let n = o.number.clone();
        let on = s.picked.contains(&n);
        let badge = row().size(22.0, 22.0).radius(11.0).center();
        let badge = if on {
            badge.fill(t.accent).child(icon(&icons::CHECK, 12.0).color(t.on_accent))
        } else {
            badge.fill(t.blue_bg).child(text((at + 1).to_string()).font(LABEL).color(t.blue))
        };
        let r = row()
            .key(format!("option-{n}"))
            .w_full()
            .px(10.0)
            .py(9.0)
            .gap(12.0)
            .radius(10.0)
            .hover(t.hover)
            .press(t.row)
            .child(badge)
            .child(
                col()
                    .grow(1.0)
                    .shrink()
                    .gap(2.0)
                    .child(text(said(&o.label)).font(BODY.lh(22.0)).color(t.fg).wrap())
                    .children(Some(s.chat.option_detail(&p.question, &o.label)).filter(|d| !d.is_empty()).map(|d| text(d).font(SMALL.lh(18.0)).color(t.mute).wrap())),
            );
        if free == Some(i) { r.on_press(|_: &mut Ui, tx: &mut Tx| tx.focus("composer", false)) } else { r.on_press(move |s: &mut Ui| s.answer(i)) }
    });
    let e = e.child(col().w_full().px(6.0).pb(6.0).children(list));
    if !p.many() {
        return e;
    }
    e.child(row().w_full().justify_end().px(10.0).pb(10.0).child(super::button(t, "submit", "提交", true).on_press(Ui::submit_answers)))
}

/// A panel's text without the lines it is ruled off with.
fn unruled(s: &str) -> String {
    let rule = |l: &str| !l.trim().is_empty() && l.trim().chars().all(|c| matches!(c, '─' | '╌' | '━' | '═' | '-' | '┄'));
    s.lines().filter(|l| !rule(l)).map(str::trim_end).collect::<Vec<_>>().join("\n").trim_matches('\n').to_owned()
}

/// Several questions end with their answers, to go over before they are sent.
/// The last one is read off the screen as the question.
fn answers(p: &Prompt) -> Option<String> {
    p.options.first().filter(|o| o.label == "Submit answers")?;
    // Over them stands the row of tabs.
    let all = p.context.raw.split_once("\n\n").map_or("", |v| v.1);
    let lines = all.lines().chain(p.question.lines()).map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "));
    Some(lines.filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"))
}

/// The agents' stock questions in this window's language; others as they are.
fn asked(q: &str) -> Cow<'_, str> {
    let q = q.trim();
    match q {
        "Trust this folder?" => return "信任这个文件夹？".into(),
        "Trust this repository?" => return "信任这个仓库？".into(),
        "Do you want to proceed?" => return "继续？".into(),
        _ => {}
    }
    let of = |head: &str| q.strip_prefix(head).and_then(|r| r.strip_suffix('?'));
    for (head, name) in [("Do you want to make this edit to ", "修改"), ("Do you want to overwrite ", "覆盖"), ("Do you want to create ", "新建")] {
        if let Some(file) = of(head) {
            return format!("{name} {file}？").into();
        }
    }
    q.into()
}

/// The change the agent waits to make: its last step, still running.
fn waiting(s: &Ui) -> Option<&Step> {
    let Body::Work { running: true, steps, .. } = &s.chat.rows.last()?.body else { return None };
    steps.last().filter(|p| !p.diff.is_empty())
}

/// The agents' stock answers in this window's language, with what a lasting
/// one covers; others as they are.
fn said(label: &str) -> Cow<'_, str> {
    let l = label.trim();
    let lasting = l.strip_prefix("Yes, and don't ask again").or_else(|| l.strip_prefix("Yes, and don’t ask again"));
    if let Some(rest) = lasting {
        // "for go test commands in /a/project": the command is what counts.
        let what = rest.trim_start().trim_start_matches("for ").trim_end_matches('.');
        let what = what.split_once(" in /").or(what.split_once(" in ~")).map_or(what, |w| w.0);
        let what = what.strip_suffix(" commands").unwrap_or(what);
        return if what.is_empty() { "始终允许".into() } else { format!("始终允许 {what}").into() };
    }
    match l {
        _ if l.starts_with("Yes, and switch to accept edits") || l.starts_with("Yes, allow all edits") => "始终允许编辑".into(),
        "Yes, I trust this folder" => "信任".into(),
        "No, exit" => "不信任，退出".into(),
        "Yes" | "Yes, proceed" | "Allow" | "Allow once" => "允许".into(),
        "No" | "Deny" | "Reject" => "拒绝".into(),
        "Submit answers" => "提交".into(),
        "Cancel" => "取消".into(),
        "Always allow" | "Allow always" => "始终允许".into(),
        _ if l.starts_with("No, and tell") => "拒绝并说明".into(),
        _ => l.into(),
    }
}

pub fn view(s: &Ui, t: &'static Theme) -> El {
    let new = s.place == Place::New;
    let working = s.current().is_some_and(|p| p.agent_status == AgentStatus::Working);
    let empty = rune::TextEdit::default();
    let draft = s.drafts.get(s.draft_key()).unwrap_or(&empty);
    let shots = s.shots();
    let notes = s.notes();
    let blank = draft.text.trim().is_empty() && shots.is_empty() && notes.is_empty();
    let ready = s.message().is_some();
    let answer = s.editing().is_none() && s.prompt.as_ref().is_some_and(|p| p.free().is_some());
    let hint = !new && !answer && notes.is_empty() && shots.is_empty() && !s.suggestion.is_empty() && draft.text.is_empty();
    let field = text_input(draft, BODY.lh(22.0))
        .key("composer")
        .w_full()
        .min_h(22.0)
        .max_h(220.0)
        .color(t.fg)
        .caret(t.fg, t.select)
        .label("消息")
        .placeholder(if hint { s.suggestion.as_str() } else if answer { "输入回答" } else { "输入消息" }, t.mute)
        .on_edit(Ui::draft)
        .on_input_change(|s: &mut Ui, _| s.typing())
        .on_submit(|s: &mut Ui, tx| s.send(tx))
        .on_input_paste(Ui::paste_in)
        .on_input_key(Ui::compose_key);
    let agent = s.agent();
    let mut bar = row().w_full().gap(2.0).center_y();
    bar = bar.child(super::tool(t, "add", &icons::PLUS, "添加", s.menu == Some(Menu::Add)).on_press(|s: &mut Ui| toggle_menu(s, Menu::Add))).child(el().grow(1.0));
    if hint {
        bar = bar.child(row().mr(6.0).child(super::keycap(t, "Tab")));
    }
    if !agent.is_empty() {
        let c = chip(t, "model", Some(icons::logo(t, agent, 16.0)), &super::model::name(s), false);
        let some = !s.models.list.is_empty() || (new && s.installed.len() > 1);
        bar = bar.child(if some && !working { c.hover(t.hover).press(t.hover).on_press(|s: &mut Ui| toggle_menu(s, Menu::Model)) } else { c });
    }
    // The one thing here in full contrast.
    let round = |key: &'static str, i: &'static Icon, name: &'static str, on: bool| {
        let e = row().key(key).size(32.0, 32.0).ml(6.0).radius(16.0).center().press_scale(0.92).label(name);
        if on { e.fill(t.fg).hover_brightness(0.92).child(icon(i, 16.0).color(t.main)) } else { e.fill(t.fill).child(icon(i, 16.0).color(t.mute)) }
    };
    // While the agent works an empty box can only stop it; words queue.
    bar = bar.child(if working && blank {
        round("stop", &icons::STOP, "停止", true).on_press(Ui::stop)
    } else if s.editing().is_some() {
        round("save", &icons::CHECK, "保存", ready).disabled(!ready).on_press(|s: &mut Ui, tx: &mut Tx| s.send(tx))
    } else {
        round("send", &icons::UP, "发送", ready && !s.fresh.busy).disabled(!ready || s.fresh.busy).on_press(|s: &mut Ui, tx: &mut Tx| s.send(tx))
    });
    let e = super::raised(t, col(), 16.0)
        .key("box")
        .w_full()
        .pt(13.0)
        .px(8.0)
        .pb(8.0)
        .gap(if new { 28.0 } else { 14.0 })
        .on_drop_files(|s: &mut Ui, files, tx| s.add_files(files, tx))
        .children((!shots.is_empty()).then(|| row().key("shots").w_full().px(6.0).gap(8.0).flex_wrap().children(shots.iter().map(|x| shot(t, x)))))
        .children((!notes.is_empty()).then(|| col().key("notes").w_full().gap(4.0).children(notes.iter().enumerate().map(|(i, n)| note(t, i, n)))))
        .child(row().w_full().px(6.0).child(field.grow(1.0).shrink()))
        .child(bar);
    let e = e.children(menus(s, t, new, agent)).children(super::complete::view(s, t));
    // The box lies in a tray, whose strip says where the work is done and what it may do.
    col()
        .key("tray")
        .w_full()
        .p2(4.0, 4.0)
        .radius(20.0)
        .continuous_corners()
        .fill(t.tray)
        .border(1.0, t.line)
        .child(e)
        .child(row().key("strip").w_full().h(32.0).px(4.0).pt(4.0).center_y().children(place(s, t, new)).child(el().grow(1.0)).children(permission(s, t, agent)))
}

fn place(s: &Ui, t: &'static Theme, new: bool) -> Vec<El> {
    if new {
        return super::git::place(s, t);
    }
    let Some(p) = s.current() else { return vec![] };
    let word = |i: El, name: &str| row().h(24.0).px(8.0).gap(6.0).center_y().shrink().child(i).child(text(name.to_owned()).font(SMALL).color(t.mute).max_w(220.0).shrink().truncate());
    // The header has the project's name; the branch says more, where there is one.
    vec![match s.standing().filter(|g| !g.branch.is_empty()) {
        Some(g) => word(icon(&icons::BRANCH, 14.0).color(t.mute), &g.branch),
        None if s.project(p).is_empty() => return vec![],
        None => word(icon(&icons::FOLDER_BLUE, 14.0), s.project(p)),
    }]
}

// Pi has no approvals to choose between.
fn permission(s: &Ui, t: &'static Theme, agent: &str) -> Option<El> {
    if agent == "pi" || agent.is_empty() {
        return None;
    }
    let m = s.mode();
    Some(chip(t, "permission", Some(icon(mode_icon(m), 14.0).color(t.mute)), m.name(), true).h(24.0).on_press(|s: &mut Ui| toggle_menu(s, Menu::Mode)))
}

/// Over a new session's box: T3 Code's question, whose project is the one to change.
pub fn hero(s: &Ui, t: &'static Theme) -> El {
    let line = row().key("hero").w_full().h(44.0).mb(12.0).center();
    // Before the projects are in, there is none to ask for.
    if s.online == Online::Starting {
        return line;
    }
    let Some(w) = s.workspace(&s.fresh.workspace) else {
        return col()
            .key("hero")
            .w_full()
            .items_center()
            .gap(18.0)
            .child(icon(&icons::FOLDER_BLUE, 56.0))
            .child(super::button(t, "project", "添加项目", true).on_press(|s: &mut Ui, tx: &mut Tx| s.add_project(tx)));
    };
    let name = project_name(w);
    // Without one the question is whole, and the way to a project under it.
    if w.is_home() {
        return col().key("hero").w_full().items_center().gap(6.0).mb(16.0).child(text("想做什么？").font(HERO).color(t.fg)).child(
            row()
                .key("project")
                .h(28.0)
                .px(8.0)
                .gap(4.0)
                .center_y()
                .radius(8.0)
                .hover(t.hover)
                .press(t.row)
                .child(text("选择项目").font(BODY).color(t.mute))
                .child(icon(&icons::DOWN, 12.0).color(t.mute))
                .on_press(|s: &mut Ui| toggle_menu(s, Menu::Project)),
        );
    }
    let (ink, tint) = hue(t, name);
    let two: String = name.chars().take(2).collect::<String>().to_uppercase();
    line.gap(4.0)
        .child(text("在").font(HERO).color(t.sub))
        .child(
            row()
                .key("project")
                .h(44.0)
                .px(8.0)
                .gap(10.0)
                .center_y()
                .radius(12.0)
                .hover(t.hover)
                .press(t.row)
                .label(format!("项目，{name}"))
                .child(row().size(30.0, 30.0).radius(9.0).continuous_corners().fill(tint).center().child(text(two).font(TextStyle13).color(ink)))
                .child(text(name).font(HERO).color(t.fg).max_w(320.0).truncate())
                .child(icon(&icons::DOWN, 16.0).color(t.mute))
                .on_press(|s: &mut Ui| toggle_menu(s, Menu::Project)),
        )
        .child(text("里做什么？").font(HERO).color(t.sub))
}

/// What a message points at: a quote by its words, a comment by its place too.
pub fn noted(t: &'static Theme, n: &Note) -> El {
    let r = row().gap(8.0).center_y().child(icon(if n.is_quote() { &icons::QUOTE } else { &icons::COMMENT }, 14.0).color(t.mute));
    let r = r.children((!n.is_quote()).then(|| text(n.place()).font(SMALL).color(t.fg)));
    r.child(text(n.line()).font(SMALL).color(t.sub).shrink().truncate())
}

fn note(t: &'static Theme, at: usize, n: &Note) -> El {
    let off = row().key("off").size(20.0, 20.0).radius(6.0).center().hover(t.hover).label("移除").child(icon(&icons::CLOSE, 12.0).color(t.mute));
    noted(t, n).key(format!("note-{at}")).w_full().h(28.0).pl(10.0).pr(4.0).radius(8.0).fill(t.code).child(el().grow(1.0)).child(off.on_press(move |s: &mut Ui, tx: &mut Tx| {
        s.remove_note(at);
        tx.focus("composer", false);
    }))
}

fn shot(t: &'static Theme, x: &Shot) -> El {
    let key = x.key;
    let pic = el().size(56.0, 56.0).radius(8.0).label("图片").opacity(if x.ready() { 1.0 } else { 0.5 });
    let pic = match &x.pic {
        Some(p) => pic.pixels_fit(p.pixels(), SurfaceFit::Fill),
        None => pic.fill(t.code),
    };
    let off = row().key("off").absolute(36.0, 2.0).size(18.0, 18.0).radius(9.0).center().fill(t.card).hover(t.fill).label("移除").child(icon(&icons::CLOSE, 10.0).color(t.fg));
    el().key(format!("shot-{key}")).size(56.0, 56.0).child(pic).child(off.on_press(move |s: &mut Ui, tx: &mut Tx| {
        s.remove_shot(key);
        tx.focus("composer", false);
    }))
}

#[allow(non_upper_case_globals)]
const TextStyle13: rune::tok::TextStyle = rune::tok::TextStyle::new(13.0, 700.0);

fn mode_icon(m: Permission) -> &'static Icon {
    match m {
        Permission::Ask => &icons::SHIELD,
        Permission::Edits => &icons::PENCIL,
        Permission::Auto => &icons::HALF,
        Permission::Bypass => &icons::OPEN,
    }
}

fn chip(t: &'static Theme, key: &'static str, i: Option<El>, name: &str, more: bool) -> El {
    let mut e = row().key(key).h(28.0).px(8.0).gap(6.0).center_y().radius(8.0).children(i);
    if !name.is_empty() {
        e = e.child(text(name).font(super::TextStyleExt::regular(if key == "permission" { 12.0 } else { 13.0 })).color(if key == "permission" { t.mute } else { t.sub }).max_w(180.0).truncate());
    }
    if more {
        e = e.child(icon(&icons::DOWN, 12.0).color(t.mute));
    }
    if more { e.hover(t.hover).press(t.hover) } else { e }
}

fn menus(s: &Ui, t: &'static Theme, new: bool, agent: &str) -> Option<El> {
    let up = |on: &'static str, w: f32| menu(t, on, Side::Top, if on == "add" { Align::Start } else { Align::End }, w);
    Some(match s.menu? {
        Menu::Add => {
            let mut m = up("add", 140.0)
                .child(item(t, "attach", &icons::CLIP, "附件", false).on_press(|s: &mut Ui, tx: &mut Tx| s.attach(tx)))
                .child(row().h(8.0))
                .child(item(t, "delegate", &icons::BRANCH, "委派", false).on_press(|s: &mut Ui, tx: &mut Tx| s.use_skill("alma-code-lead", tx)));
            if !new {
                m = m.child(item(t, "handoff", &icons::SWAP, "交接", false).on_press(|s: &mut Ui| s.menu = Some(Menu::Handoff)));
            }
            m = m.child(item(t, "swarm", &icons::BOARD, "蜂群", false).on_press(|s: &mut Ui, tx: &mut Tx| s.use_skill("alma-code-swarm", tx)));
            if !new {
                let on = s.message().is_some() && s.editing().is_none() && s.current().is_some_and(|p| p.scheduled_send.text.is_empty());
                m = m.child(row().h(8.0)).child(item(t, "later", &icons::CLOCK, "定时发送", false).opacity(if on { 1.0 } else { 0.4 }).disabled(!on).on_press(|s: &mut Ui, tx: &mut Tx| s.open_later(tx)));
            }
            m
        }
        Menu::Handoff => {
            let to = s.installed.iter().filter(|a| *a != agent);
            up("add", 160.0).children(to.map(|a| {
                let to = a.clone();
                agent_item(t, format!("to-{a}"), a, false).on_press(move |s: &mut Ui| s.handoff(&to))
            }))
        }
        Menu::Later => super::queue::times(s, t),
        Menu::Project => menu(t, "project", Side::Bottom, Align::Center, 240.0)
            .children(s.snap.workspaces.iter().map(|w| {
                let id = w.workspace_id.clone();
                let e = item(t, format!("in-{id}"), if w.is_home() { &icons::CHAT } else { &icons::FOLDER_BLUE }, project_name(w), id == s.fresh.workspace);
                // One with sessions stays: closing it would close them.
                let bare = !w.is_home() && !s.snap.panes.iter().any(|p| p.workspace_id == id);
                let e = e.hover_group().children(bare.then(|| {
                    let id = id.clone();
                    row().key("drop").size(24.0, 24.0).radius(6.0).center().hover(t.fill).group_opacity(0.0, 1.0).help("移除").label("移除").child(icon(&icons::CLOSE, 14.0).color(t.mute)).on_press(move |s: &mut Ui| s.drop_project(&id))
                }));
                e.on_press(move |s: &mut Ui| {
                    s.fresh.workspace = id.clone();
                    s.load_models();
                    s.menu = None;
                })
            }))
            .child(item(t, "in-new", &icons::ADD_FOLDER, "添加项目", false).on_press(|s: &mut Ui, tx: &mut Tx| s.add_project(tx))),
        Menu::Mode => {
            let now = s.mode();
            up("permission", 170.0).children(
                Permission::ALL.into_iter().filter(|m| m.fits(agent)).map(|m| item(t, m.wire(), mode_icon(m), m.name(), m == now).on_press(move |s: &mut Ui| s.set_mode(m))),
            )
        }
        Menu::Model => super::model::picker(s, t),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_lasting_yes_says_what_it_covers() {
        assert_eq!(super::said("Yes, and don't ask again for go test commands in /a/project"), "始终允许 go test");
        assert_eq!(super::said("Yes, and don't ask again"), "始终允许");
        assert_eq!(super::said("用 SQLite"), "用 SQLite");
        assert_eq!(super::said("Yes, and switch to accept edits (auto-approve file edits) for this session (shift+tab)"), "始终允许编辑");
    }

    #[test]
    fn a_change_is_asked_about_by_its_file() {
        assert_eq!(super::asked("Do you want to overwrite new.txt?"), "覆盖 new.txt？");
        assert_eq!(super::asked("数据存在哪里？"), "数据存在哪里？");
        assert_eq!(super::unruled(" Overwrite file\n new.txt\n\n╌╌╌╌\n╌╌╌╌"), " Overwrite file\n new.txt");
    }

    #[test]
    fn the_answers_are_gone_over_without_the_tabs() {
        let p = |label: &str| {
            crate::model::read::<crate::model::Prompt>(serde_json::json!({
                "question": "语言:  zig",
                "options": [{"label": label}, {"label": "Cancel"}],
                "context": {"raw": "Ask  存储 ✔   语言 ✔   Submit\n\n存储:  first own"},
            }))
            .unwrap()
        };
        assert_eq!(super::answers(&p("Submit answers")).as_deref(), Some("存储: first own\n语言: zig"));
        assert_eq!(super::answers(&p("Go")), None);
    }
}
