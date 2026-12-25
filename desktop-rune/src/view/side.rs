//! The sidebar: T3 Code's, its sections, order and rows.

use rune::{Color, El, PointerPress, ScrollSpec, Tx, col, el, icon, row, text, text_input};

use super::{BAR, tool};
use crate::icons;
use crate::model::{AgentStatus, Pane};
use crate::theme::*;
use crate::ui::prefs::Command;
use crate::ui::{Found, Menu, Place, Ui, project_at, since};

pub const WIDTH: f32 = 272.0;

pub fn view(s: &Ui, t: &'static Theme, lead: f32) -> El {
    let list = if s.seeking() { results(s, t) } else { sessions(s, t) }.scroll_edge_fade(20.0);
    col()
        .key("side")
        .w(WIDTH)
        .h_full()
        .px(8.0)
        .pb(10.0)
        .child(
            row().h(BAR).w_full().center_y().justify_end().pl(lead).window_drag().child(tool(t, "hide-side", &icons::SIDE, "收起侧栏", false).on_press(|s: &mut Ui| s.hide_side = true)),
        )
        .child(top(s, t))
        .child(list)
        .child(
            row()
                .key("settings")
                .w_full()
                .h(32.0)
                .mt(4.0)
                .px(10.0)
                .gap(10.0)
                .center_y()
                .radius(8.0)
                .hover(t.hover)
                .press(t.row)
                .child(icon(&icons::GEAR, 16.0).color(t.sub))
                .child(text("设置").font(BODY).color(t.sub))
                .on_press(|s: &mut Ui, tx: &mut Tx| s.go(Place::Settings, tx)),
        )
}

fn sessions(s: &Ui, t: &'static Theme) -> El {
    let sec = s.sections();
    let mut list = col().key("sessions").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    list = list.children(sec.active.iter().map(|p| card(s, t, p)));
    list = list.children(sec.shells.iter().map(|p| shell(s, t, p)));
    list = list.child(el().grow(1.0).min_h(8.0));
    // A folded shelf still shows the session that is open.
    let shown = |p: &&&Pane| s.show_working || s.sel == p.pane_id;
    if !sec.working.is_empty() {
        list = list.child(shelf(t, "工作中", sec.working.len(), s.show_working).on_press(|s: &mut Ui| s.show_working = !s.show_working));
        list = list.children(sec.working.iter().filter(shown).map(|p| card(s, t, p)));
    }
    if !s.archived.is_empty() {
        list = list.child(shelf(t, "已处理", s.archived.len(), s.show_done).on_press(|s: &mut Ui| s.show_done = !s.show_done));
        if s.show_done {
            list = list.children(s.archived.iter().take(100).map(|a| {
                let id = a.id.clone();
                slim(t, project_at(&a.cwd), &a.title, &since(s.now() - a.archived_at)).key(format!("done-{id}")).on_press(move |s: &mut Ui| s.reopen(&id))
            }));
        }
    }
    list
}

/// What a search found, one list: a row shows words only where they, not the
/// name, are what was found.
fn results(s: &Ui, t: &'static Theme) -> El {
    let found = s.found();
    let at = s.acts.at.min(found.len().saturating_sub(1));
    let list = col().key("found").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    if found.is_empty() {
        return list.child(row().px(10.0).py(6.0).child(text("没有结果").font(BODY).color(t.mute)));
    }
    list.children(found.iter().enumerate().map(|(i, f)| {
        let (id, e, words) = match f {
            Found::Live(p, words) => (&p.pane_id, slim(t, s.project(p), p.title(), &status(s, t, p).1), words),
            Found::Archived(a, words) => (&a.id, slim(t, project_at(&a.cwd), &a.title, &since(s.now() - a.archived_at)), words),
        };
        let mut r = col().key(id.clone()).w_full().radius(8.0).child(e);
        if !words.is_empty() {
            r = r.child(row().w_full().pl(36.0).pr(10.0).pb(8.0).child(text(*words).font(SMALL).color(t.mute).grow(1.0).truncate()));
        }
        let r = if i == at { r.fill(t.row) } else { r.hover(t.hover) };
        r.on_press(move |s: &mut Ui, tx: &mut Tx| s.open_found(i, tx))
    }))
}

/// The field a session is renamed in, where its name stands.
pub fn name_field(s: &Ui, t: &'static Theme, pane: &str, side: bool) -> Option<El> {
    let r = s.acts.rename.as_ref().filter(|r| r.pane == pane && r.side == side)?;
    Some(
        text_input(&r.text, if side { BODY } else { STRONG })
            .key("rename")
            .shrink()
            .single_line()
            .color(t.fg)
            .caret(t.fg, t.select)
            .label("名称")
            .select_all_on_focus(true)
            .on_edit_opt(|s: &mut Ui| s.acts.rename.as_mut().map(|r| &mut r.text))
            .on_input_key(|s: &mut Ui, k, _| match k.key {
                rune::Key::Escape => {
                    s.acts.rename = None;
                    true
                }
                rune::Key::Enter => {
                    s.commit_rename();
                    true
                }
                _ => false,
            })
            .on_focus_lost(|s: &mut Ui, _| s.commit_rename()),
    )
}

fn ask_menu(id: String) -> impl Fn(&mut Ui, PointerPress, &mut Tx) {
    move |s, at, _| {
        s.acts.card = (id.clone(), [at.x, at.y, 1.0, 1.0]);
        s.menu = Some(Menu::Card);
    }
}

fn top(s: &Ui, t: &'static Theme) -> El {
    let find = match &s.search {
        Some(q) => row().key("find").grow(1.0).shrink().h(32.0).px(10.0).gap(8.0).center_y().radius(8.0).fill(t.fill).child(icon(&icons::SEARCH, 16.0).color(t.mute)).child(
            text_input(q, BODY)
                .key("search")
                .grow(1.0)
                .shrink()
                .single_line()
                .color(t.fg)
                .caret(t.fg, t.select)
                .placeholder("搜索", t.mute)
                .on_edit(|s: &mut Ui| s.search.get_or_insert_default())
                .on_input_change(|s: &mut Ui, _| s.searched())
                .on_input_key(Ui::search_key)
                .on_focus_lost(|s: &mut Ui, _| {
                    if s.search.as_ref().is_some_and(|q| q.text.is_empty()) {
                        s.search = None;
                    }
                }),
        ),
        None => row()
            .key("find")
            .grow(1.0)
            .h(32.0)
            .px(10.0)
            .gap(8.0)
            .center_y()
            .radius(8.0)
            .fill(t.hover)
            .hover(t.fill)
            .child(icon(&icons::SEARCH, 16.0).color(t.mute))
            .child(text("搜索").font(BODY).color(t.mute).grow(1.0))
            .children(chord(s, Command::Search).map(|k| super::keycap(t, &k)))
            .on_press(|s: &mut Ui, tx: &mut Tx| {
                s.search = Some(Default::default());
                tx.focus_when_shown("search", false);
            }),
    };
    row()
        .w_full()
        .h(32.0)
        .mb(8.0)
        .gap(4.0)
        .center_y()
        .child(find)
        .child(tool(t, "add-project", &icons::ADD_FOLDER, "添加项目", false).on_press(|s: &mut Ui, tx: &mut Tx| s.add_project(tx)))
        .child(tool(t, "new-session", &icons::EDIT, "新会话", s.place == Place::New).on_press(|s: &mut Ui, tx: &mut Tx| s.go(Place::New, tx)))
}

/// A command's keys, as this system writes them.
fn chord(s: &Ui, c: Command) -> Option<String> {
    s.prefs.chord(c).map(|h| rune::Keybind::default().on_chords(rune::KeyPlatform::current(), &[h]).label())
}

fn shelf(t: &'static Theme, name: &'static str, n: usize, open: bool) -> El {
    row()
        .key(name)
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(8.0)
        .hover(t.hover)
        .child(text(name).font(LABEL).color(t.mute).grow(1.0))
        .child(text(n.to_string()).font(SMALL).color(t.mute))
        .child(icon(&icons::RIGHT, 12.0).icon_rotation(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }).color(t.mute))
}

/// A project's two letters, where T3 has its favicon.
pub fn mark(t: &'static Theme, project: &str) -> El {
    let two: String = project.chars().take(2).collect::<String>().to_uppercase();
    let (ink, tint) = hue(t, project);
    row().size(18.0, 18.0).radius(5.0).continuous_corners().fill(tint).center().child(text(two).font(TINY).color(ink))
}

/// A sign that the person is waited for.
pub fn beacon(t: &'static Theme) -> El {
    row().size(14.0, 14.0).radius(7.0).center().fill(rune::Color { a: 0.2, ..t.warm }).child(el().size(6.0, 6.0).radius(3.0).fill(t.warm))
}

fn status(s: &Ui, t: &'static Theme, p: &Pane) -> (Option<El>, String) {
    match p.agent_status {
        AgentStatus::Blocked => match p.blocked_kind.as_str() {
            "approve" => (Some(beacon(t)), "待批准".into()),
            "usage_limit" => (Some(icon(&icons::WARN, 14.0).color(t.mute)), "额度用完".into()),
            "disconnected" => (Some(icon(&icons::WARN, 14.0).color(t.mute)), "已断开".into()),
            _ => (Some(beacon(t)), "待输入".into()),
        },
        AgentStatus::Working => (Some(super::alive(t.mute, 12.0)), "工作中".into()),
        AgentStatus::Done => (Some(icon(&icons::DONE, 14.0).color(t.mute)), "完成".into()),
        _ if p.last_active > 0.0 => (None, since(s.now() - p.last_active)),
        _ => (None, String::new()),
    }
}

fn card(s: &Ui, t: &'static Theme, p: &Pane) -> El {
    // A thread has no card of its own: the session it belongs to stands for it.
    let on = s.sel == p.pane_id || s.current().is_some_and(|c| c.parent_pane_id == p.pane_id);
    let quiet = !on && matches!(p.agent_status, AgentStatus::Working | AgentStatus::Idle | AgentStatus::Unknown);
    let (sign, word) = status(s, t, p);
    let id = p.pane_id.clone();
    let project = s.project(p);
    let name = match name_field(s, t, &p.pane_id, true) {
        Some(field) => field.grow(1.0),
        None => text(p.title()).font(BODY).color(if quiet { t.sub } else { t.fg }).grow(1.0).truncate(),
    };
    let logo = if quiet && p.agent_status != AgentStatus::Working { icons::quiet(t, p.kind(), 15.0) } else { icons::logo(t, p.kind(), 15.0) };
    let mut signs = row().gap(8.0).center_y();
    if s.pinned(p) {
        signs = signs.child(icon(&icons::PIN, 12.0).color(t.mute));
    }
    let helpers = s.helpers(&p.pane_id);
    if helpers > 0 {
        signs = signs.child(row().gap(3.0).center_y().child(icon(&icons::BOT, 14.0).color(t.mute)).child(text(helpers.to_string()).font(SMALL).color(t.mute)));
    }
    if let Some(i) = sign {
        signs = signs.child(row().gap(6.0).center_y().child(i).child(text(word).font(LABEL).color(t.mute)));
    } else if !word.is_empty() {
        signs = signs.child(text(word).font(SMALL).color(t.mute));
    }
    let line = || row().w_full().h(20.0).gap(8.0).center_y();
    let body = col().w_full().px(10.0).py(8.0).gap(3.0).radius(10.0).continuous_corners().border(1.0, Color::TRANSPARENT);
    // Without a project there is nothing for a line of its own.
    let body = if project.is_empty() {
        body.child(line().child(name).child(signs).child(logo))
    } else {
        body.child(line().child(mark(t, project)).child(text(project).font(SMALL).color(t.mute).grow(1.0).truncate()).child(signs)).child(line().child(name).child(logo))
    };
    // Each stands on a ground of its own, so that where one ends is plain.
    let body = if on { super::raised(t, body, 10.0) } else { body.fill(t.hover).hover(t.row).press(t.row) };
    col().key(p.pane_id.clone()).w_full().pb(4.0).child(body.key("card").label(p.title().to_owned()).on_press(move |s: &mut Ui, tx: &mut Tx| s.open(&id, tx)).on_secondary_press(ask_menu(p.pane_id.clone())))
}

fn slim(t: &'static Theme, project: &str, title: &str, when: &str) -> El {
    row()
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .hover(t.hover)
        .child(if project.is_empty() { row().size(18.0, 18.0).center().child(icon(&icons::CHAT, 15.0).color(t.mute)) } else { mark(t, project) })
        .child(text(title).font(BODY).color(t.mute).grow(1.0).truncate())
        .child(text(when).font(SMALL).color(t.mute))
}

fn shell(s: &Ui, t: &'static Theme, p: &Pane) -> El {
    let id = p.pane_id.clone();
    let e = row()
        .key(p.pane_id.clone())
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .child(icon(&icons::TERM, 16.0).color(t.mute))
        .child(match name_field(s, t, &p.pane_id, true) {
            Some(field) => field.grow(1.0),
            None => text(p.title()).font(BODY).color(t.sub).grow(1.0).truncate(),
        })
        .child(text(s.project(p)).font(SMALL).color(t.mute))
        .on_press(move |s: &mut Ui, tx: &mut Tx| s.open(&id, tx))
        .on_secondary_press(ask_menu(p.pane_id.clone()));
    if s.sel == p.pane_id { e.fill(t.row) } else { e.hover(t.hover) }
}
