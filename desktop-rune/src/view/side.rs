//! The sidebar: T3 Code's, its sections, order and rows.

use rune::tok::TextStyle;
use rune::{Color, El, PointerPress, ScrollSpec, SurfaceFit, Tx, col, el, icon, row, text, text_input};

use super::{BAR, tool};
use crate::icons;
use crate::model::{AgentStatus, Pane};
use crate::theme::*;
use crate::ui::prefs::Command;
use crate::ui::{Found, Menu, Place, Ui, project_at, since};

pub const WIDTH: f32 = 256.0;

/// A row's corners, and what stands in one.
pub const R: f32 = 6.0;
/// How wide the button that puts a session away is.
const SETTLE: f32 = 56.0;
pub const NAME: TextStyle = TextStyle { line_height: 20.0, ..TextStyle::new(14.0, 500.0) };
const PLAIN: TextStyle = TextStyle { line_height: 20.0, ..BODY };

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
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(R)
                .hover(t.over)
                .child(icon(&icons::GEAR, 16.0).color(t.label))
                .child(text("设置").font(NAME).color(t.label))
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
                slim(s, t, project_at(&a.cwd), &a.title, &since(s.now() - a.archived_at)).key(format!("done-{id}")).on_press(move |s: &mut Ui| s.reopen(&id))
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
            Found::Live(p, words) => (&p.pane_id, slim(s, t, s.project(p), p.title(), &status(s, t, p).2), words),
            Found::Archived(a, words) => (&a.id, slim(s, t, project_at(&a.cwd), &a.title, &since(s.now() - a.archived_at)), words),
        };
        let mut r = col().key(id.clone()).w_full().radius(R).child(e);
        if !words.is_empty() {
            r = r.child(row().w_full().pl(36.0).pr(10.0).pb(8.0).child(text(*words).font(SMALL).color(t.mute).grow(1.0).truncate()));
        }
        let r = if i == at { chosen(t, r) } else { r.hover(t.over) };
        r.on_press(move |s: &mut Ui, tx: &mut Tx| s.open_found(i, tx))
    }))
}

/// The field a session is renamed in, where its name stands.
pub fn name_field(s: &Ui, t: &'static Theme, pane: &str, side: bool) -> Option<El> {
    let r = s.acts.rename.as_ref().filter(|r| r.pane == pane && r.side == side)?;
    Some(
        text_input(&r.text, if side { NAME } else { STRONG })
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
        Some(q) => row().key("find").grow(1.0).shrink().h(32.0).px(8.0).gap(8.0).center_y().radius(R).fill(t.over).child(icon(&icons::FIND, 16.0).color(t.label)).child(
            text_input(q, NAME)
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
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(R)
            .hover(t.over)
            .child(icon(&icons::FIND, 16.0).color(t.label))
            .child(text("搜索").font(NAME).color(t.label).grow(1.0))
            .help(chord(s, Command::Search).unwrap_or_default())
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
        .child(tool(t, "new-session", &icons::WRITE, "新会话", false).on_press(|s: &mut Ui, tx: &mut Tx| s.go(Place::New, tx)))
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
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(R)
        .child(text(name).font(LABEL).color(t.label).grow(1.0))
        .child(text(n.to_string()).font(SMALL).color(t.label))
        .child(icon(&icons::DOWN, 12.0).icon_rotation(if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 }).color(t.label))
}

/// A project's own logo, else its two letters on its colour, as T3 Code has
/// them; a dashed bubble for no project.
pub fn mark(s: &Ui, t: &'static Theme, project: &str, size: f32) -> El {
    let e = row().size(size, size).center();
    if project.is_empty() {
        return e.child(icon(&icons::NO_PROJECT, size).color(t.label));
    }
    match s.project_logo(project) {
        Some(p) => e.radius(size / 4.0).pixels_fit(p.pixels(), SurfaceFit::Fit),
        None => {
            let (ink, tint) = hue(t, project);
            e.radius(size / 4.0).fill(tint).child(text(monogram(project)).font(TextStyle { size: TINY.size * size / 16.0, line_height: size, ..TINY }).color(ink))
        }
    }
}

/// The two letters: a name's first, and its first figure, its last word's
/// first or its own last. One character is enough in Chinese.
fn monogram(name: &str) -> String {
    let mut words = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let Some(first) = words.next() else { return "PR".into() };
    let mut own = first.chars();
    let a = own.next().unwrap_or('P');
    if matches!(a, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}') {
        return a.into();
    }
    let b = own.clone().find(|c| c.is_numeric()).or_else(|| words.last().map_or_else(|| own.next_back(), |w| w.chars().next())).unwrap_or(a);
    [a, b].iter().filter_map(|c| c.to_uppercase().next()).collect()
}

/// What stands where the time otherwise does, in T3 Code's signs and colours.
fn status(s: &Ui, t: &'static Theme, p: &Pane) -> (Option<El>, Color, String) {
    let is = |i, c, w: &str| (Some(i), c, w.to_owned());
    match p.agent_status {
        AgentStatus::Blocked => match p.blocked_kind.as_str() {
            "approve" => is(icons::sign(&icons::SHIELD_SIGN, 14.0, t.amber, t.bg), t.amber, "待批准"),
            "usage_limit" => is(icons::sign(&icons::ALERT_SIGN, 14.0, t.amber, t.bg), t.amber, "额度用完"),
            "disconnected" => is(icons::sign(&icons::ALERT_SIGN, 14.0, t.label, t.bg), t.label, "已断开"),
            _ => is(icons::sign(&icons::ASK_SIGN, 14.0, t.indigo, t.bg), t.indigo, "待输入"),
        },
        AgentStatus::Working => is(icon(&icons::AT_WORK, 14.0).color(t.info), t.info, "工作中"),
        AgentStatus::Done => is(icons::sign(&icons::DONE_SIGN, 14.0, t.green, t.bg), t.green, "完成"),
        _ if p.last_active > 0.0 => (None, t.label, since(s.now() - p.last_active)),
        _ => (None, t.label, String::new()),
    }
}

/// The ground of the one that is open; no other row has any.
pub fn chosen(t: &'static Theme, e: El) -> El {
    let e = e.fill(t.on);
    if t.dark { e } else { e.border(1.0, t.line) }
}

/// T3 Code's three lines: where it belongs and how it stands, its name, and
/// the machine and the agent it runs on.
fn card(s: &Ui, t: &'static Theme, p: &Pane) -> El {
    // A thread has no card of its own: the session it belongs to stands for it.
    let on = s.sel == p.pane_id || s.current().is_some_and(|c| c.parent_pane_id == p.pane_id);
    let working = p.agent_status == AgentStatus::Working;
    // What asks nothing of the person steps back.
    let recede = !on && (working || matches!(p.agent_status, AgentStatus::Idle | AgentStatus::Unknown));
    let (sign, ink, word) = status(s, t, p);
    let project = s.project(p);

    // Under the pointer its place is the button's.
    let mut stands = row().min_w(SETTLE).gap(4.0).center_y().justify_end().group_opacity(1.0, 0.0);
    if let Some(i) = sign {
        stands = stands.child(i).child(text(word).font(LABEL).color(ink));
    } else {
        stands = stands.child(text(word).font(TextStyle { features: "'tnum' 1", ..SMALL }).color(ink));
    }
    let of = p.pane_id.clone();
    let done = row()
        .key("settle")
        .absolute(WIDTH - 36.0 - SETTLE, 0.0)
        .w(SETTLE)
        .justify_end()
        .group_opacity(0.0, 1.0)
        .h(20.0)
        .gap(4.0)
        .center_y()
        .child(icon(&icons::CHECK, 14.0).color(t.label))
        .child(text("已处理").font(SMALL).color(t.label))
        .on_press(move |s: &mut Ui, tx: &mut Tx| s.archive(&of, tx));
    let top = row()
        .w_full()
        .h(20.0)
        .gap(6.0)
        .center_y()
        .child(mark(s, t, project, 16.0))
        .child(text(if project.is_empty() { "无项目" } else { project }).font(SMALL).color(t.label).shrink().truncate())
        .children(s.pinned(p).then(|| icon(&icons::PINNED, 12.0).color(t.label).opacity(0.65)))
        .child(el().grow(1.0))
        .child(stands)
        .child(done);

    let name = match name_field(s, t, &p.pane_id, true) {
        Some(field) => field.grow(1.0),
        None => text(p.title()).font(if recede { PLAIN } else { NAME }).color(if recede { Color { a: 0.75, ..t.fg } } else { t.fg }).grow(1.0).truncate(),
    };

    let mut last = row().w_full().h(16.0).mt(2.0).gap(6.0).center_y();
    if !s.machine.name.is_empty() {
        last = last.child(icon(if s.machine.laptop { &icons::LAPTOP } else { &icons::MONITOR }, 14.0).color(t.label)).child(text(s.machine.name.as_str()).font(SMALL).color(t.label).shrink().truncate());
    }
    last = last.child(el().grow(1.0));
    let helpers = s.helpers(&p.pane_id);
    if helpers > 0 {
        last = last.child(row().gap(4.0).center_y().child(icon(&icons::HELPERS, 14.0).color(t.label)).child(text(helpers.to_string()).font(SMALL).color(t.label)));
    }
    last = last.child(icons::logo(t, p.kind(), 14.0).opacity(0.6));

    let id = p.pane_id.clone();
    let body = col().key("card").hover_group_pointer().w_full().h(78.0).px(10.0).py(8.0).radius(R).child(top).child(row().w_full().h(20.0).mt(4.0).center_y().child(name)).child(last);
    let body = if on { chosen(t, body) } else { body.hover(t.over).opacity(if working { 0.7 } else { 1.0 }) };
    col()
        .key(p.pane_id.clone())
        .w_full()
        .pt(2.0)
        .pb(3.0)
        .child(body.label(p.title().to_owned()).on_press(move |s: &mut Ui, tx: &mut Tx| s.open(&id, tx)).on_secondary_press(ask_menu(p.pane_id.clone())))
}

fn slim(s: &Ui, t: &'static Theme, project: &str, title: &str, when: &str) -> El {
    row()
        .w_full()
        .h(36.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(R)
        .hover(t.over)
        .child(mark(s, t, project, 16.0).opacity(0.4))
        .child(text(title).font(PLAIN).color(t.label).grow(1.0).truncate())
        .child(text(when).font(SMALL).color(t.label))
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
        .radius(R)
        .child(icon(&icons::TERM, 16.0).color(t.label))
        .child(match name_field(s, t, &p.pane_id, true) {
            Some(field) => field.grow(1.0),
            None => text(p.title()).font(PLAIN).color(Color { a: 0.75, ..t.fg }).grow(1.0).truncate(),
        })
        .child(text(s.project(p)).font(SMALL).color(t.label))
        .on_press(move |s: &mut Ui, tx: &mut Tx| s.open(&id, tx))
        .on_secondary_press(ask_menu(p.pane_id.clone()));
    if s.sel == p.pane_id { chosen(t, e) } else { e.hover(t.over) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn letters() {
        for (name, want) in [("alma", "AA"), ("trading-terminal", "TT"), ("t3code", "T3"), ("终端", "终"), ("a", "AA"), ("--", "PR")] {
            assert_eq!(super::monogram(name), want, "{name}");
        }
    }
}
