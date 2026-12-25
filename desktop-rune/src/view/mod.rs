//! The window, drawn from `Ui`.

mod complete;
mod composer;
mod git;
mod message;
mod diff;
mod find;
mod model;
mod panel;
mod queue;
mod remark;
mod settings;
mod side;
mod status;
mod talk;
mod term;

use rune::{Align, Cx, El, Icon, Side, Tx, col, icon, row, text};

use crate::icons;
use crate::model::AgentStatus;
use crate::theme::*;
use crate::ui::{Menu, Panel, Place, Ui};

/// The top band's height: the window's own buttons sit in it.
pub const BAR: f32 = 52.0;

pub fn root(s: &Ui, cx: &mut Cx<Ui>) -> El {
    let t = theme(cx.system_dark());
    let inset = cx.chrome_insets();
    let mut all = row().key("window").w_full().h_full().fill(t.bg).on_paste_content(|s: &mut Ui, c, tx| s.paste(c, tx));
    if !s.hide_side {
        all = all.child(if s.place == Place::Settings { settings::nav(s, t, inset.leading) } else { side::view(s, t, inset.leading) });
    }
    let lead = if s.hide_side { inset.leading } else { 0.0 };
    let body = match s.place {
        Place::New => new(s, t, lead),
        Place::Settings => settings::view(s, t, lead),
        Place::Chat | Place::Term => session(s, cx, t, lead, inset.trailing),
    };
    if s.menu == Some(Menu::Card) {
        let (pane, at) = &s.acts.card;
        let m = menu(t, "card", Side::Bottom, Align::Start, 140.0).anchored_rect(*at, Side::Bottom, Align::Start, 2.0);
        all = all.child(session_menu(s, t, m, pane, true));
    }
    let all = all.child(body.key(match s.place {
        Place::New => "new",
        Place::Settings => "settings",
        _ => "session",
    }).grow(1.0).shrink().h_full().fill(t.main));
    all.children(talk::quote(s, cx, t)).children(message::rewind_dialog(s, t)).children(message::delete_dialog(s, t))
}

fn new(s: &Ui, t: &'static Theme, lead: f32) -> El {
    col()
        .child(row().h(BAR).w_full().center_y().pl(lead + 12.0).window_drag().children(side_button(s, t)))
        .child(
            col().grow(1.0).w_full().px(24.0).pb(100.0).center().child(col().w_full().max_w(680.0).gap(8.0).children(composer::error(s, t)).child(composer::view(s, t)).children(git::place(s, t))),
        )
}

fn session(s: &Ui, cx: &mut Cx<Ui>, t: &'static Theme, lead: f32, trail: f32) -> El {
    let shell = s.starting.is_none() && s.current().is_none_or(|p| p.kind().is_empty());
    // The time a turn has taken moves by the second.
    if s.turn().is_some() && s.fixed_now.is_none() {
        cx.wake_at_wall_time(std::time::SystemTime::now() + std::time::Duration::from_secs(1));
    }
    let body = if s.place == Place::Term {
        col().grow(1.0).min_h(0.0).w_full().children(composer::error(s, t).map(|e| row().w_full().px(20.0).pb(8.0).child(e))).child(term::view(s, cx, t))
    } else {
        col().grow(1.0).min_h(0.0).w_full().child(talk::view(s, t)).children(find::bar(s, t)).child(
            row().w_full().px(24.0).pb(20.0).justify_center().child(col().grow(1.0).shrink().max_w(760.0).gap(8.0).children(composer::above(s, t)).child(composer::view(s, t))),
        )
    };
    let mut main = col().grow(1.0).shrink().h_full().child(header(s, t, lead, trail, shell)).child(body);
    if s.menu == Some(Menu::Session) {
        main = main.child(session_menu(s, t, menu(t, "session-menu", Side::Bottom, Align::End, 140.0), &s.sel, false));
    }
    let mut both = row().child(main.children(git::menus(s, t)));
    if let Some(p) = &s.panel {
        both = both.child(panel::view(s, p, t));
    }
    both
}

fn header(s: &Ui, t: &'static Theme, lead: f32, trail: f32, shell: bool) -> El {
    let p = s.current();
    let (project, title) = match &s.starting {
        Some(n) => (n.project.clone(), n.title.clone()),
        None => p.map(|p| (s.project(p).to_owned(), p.title().to_owned())).unwrap_or_default(),
    };
    let mut bar = row().h(BAR).w_full().center_y().gap(8.0).pl(if lead > 0.0 { lead + 12.0 } else { 20.0 }).pr(trail + 12.0).window_drag();
    bar = bar
        .children(side_button(s, t))
        .child(text(project).font(BODY).color(t.mute))
        .child(match side::name_field(s, t, &s.sel, false) {
            Some(field) => field.grow(1.0).no_window_drag(),
            None => text(title).font(STRONG).color(t.fg).grow(1.0).truncate(),
        });
    if !s.threads().is_empty() {
        let on = matches!(s.panel, Some(Panel::Children));
        bar = bar.child(tool(t, "children", &icons::BRANCH, "子任务", on).on_press(|s: &mut Ui| {
            s.panel = if matches!(s.panel, Some(Panel::Children)) { None } else { Some(Panel::Children) };
        }));
    }
    if !shell {
        let on = s.place == Place::Term;
        bar = bar.child(
            row()
                .key("mode")
                .p2(2.0, 2.0)
                .radius(8.0)
                .fill(t.fill)
                .no_window_drag()
                .child(segment(t, "对话", !on).on_press(|s: &mut Ui, tx: &mut Tx| s.show_chat(tx)))
                .child(segment(t, "终端", on).on_press(|s: &mut Ui, tx: &mut Tx| s.show_term(tx))),
        );
    }
    bar = bar.children(git::bar(s, t));
    let files = matches!(s.panel, Some(Panel::Files { .. }));
    let changes = matches!(s.panel, Some(Panel::Changes { .. }));
    bar = bar
        .child(tool(t, "files", &icons::FOLDER, "文件", files).on_press(Ui::toggle_files))
        .child(tool(t, "changes", &icons::DIFF, "改动", changes).on_press(Ui::toggle_changes))
        .child(tool(t, "shell", &icons::TERM, "新终端", false).on_press(Ui::new_shell));
    bar.child(tool(t, "session-menu", &icons::DOTS, "更多", s.menu == Some(Menu::Session)).on_press(|s: &mut Ui| toggle_menu(s, Menu::Session)))
}

/// What can be done to a session: in the header, or on its row (`side`).
fn session_menu(s: &Ui, t: &'static Theme, m: El, pane: &str, side: bool) -> El {
    let Some(p) = s.pane(pane) else { return m };
    let id = || pane.to_owned();
    let of = id();
    let m = m.child(item(t, "rename", &icons::PENCIL, "重命名", false).on_press(move |s: &mut Ui, tx: &mut Tx| s.start_rename(&of, side, tx)));
    let of = id();
    if p.kind().is_empty() {
        return m.child(item(t, "close", &icons::CLOSE, "关闭", false).on_press(move |s: &mut Ui, tx: &mut Tx| s.close_shell(&of, tx)));
    }
    let mut m = m.child(item(t, "pin", &icons::PIN, if s.pinned(p) { "取消置顶" } else { "置顶" }, false).on_press(move |s: &mut Ui| s.pin(&of)));
    if p.cuts() && p.agent_status != AgentStatus::Working {
        let of = id();
        m = m.child(item(t, "fork", &icons::FORK, "分叉", false).on_press(move |s: &mut Ui| s.fork(&of, None)));
    }
    let of = id();
    m = m.child(item(t, "archive", &icons::DONE, "已处理", false).on_press(move |s: &mut Ui, tx: &mut Tx| s.archive(&of, tx)));
    let of = id();
    m.child(item(t, "delete", &icons::TRASH, "删除", false).on_press(move |s: &mut Ui| {
        s.menu = None;
        s.acts.deleting = of.clone();
    }))
}

/// Shown where the sidebar would have it, when the sidebar is away.
fn side_button(s: &Ui, t: &'static Theme) -> Option<El> {
    s.hide_side.then(|| tool(t, "show-side", &icons::SIDE, "侧栏", false).on_press(|s: &mut Ui| s.hide_side = false))
}

// Parts used all over.

pub fn toggle_menu(s: &mut Ui, m: Menu) {
    s.menu = if s.menu == Some(m) { None } else { Some(m) };
}

pub fn tool(t: &'static Theme, key: &'static str, i: &'static Icon, name: &'static str, on: bool) -> El {
    let b = row().key(key).size(28.0, 28.0).radius(7.0).center().hover(t.hover).press(t.hover).no_window_drag().help(name).label(name).child(icon(i, 16.0).color(t.sub));
    if on { b.fill(t.fill) } else { b }
}

fn segment(t: &'static Theme, name: &'static str, on: bool) -> El {
    let e = row().key(name).h(26.0).px(12.0).center_y().radius(6.0).role("tab").child(text(name).font(TextStyleExt::medium(13.0)).color(if on { t.fg } else { t.sub }));
    if on { e.fill(if t.dark { t.line } else { t.card }) } else { e }
}

pub fn button(t: &'static Theme, key: &'static str, name: &str, main: bool) -> El {
    let e = row().key(key).h(32.0).px(14.0).center().radius(8.0).hover(t.hover).press(t.hover);
    let name = text(name).font(TextStyleExt::medium(13.0));
    if main { e.fill(t.accent).child(name.color(t.on_accent)) } else { e.fill(t.fill).child(name.color(t.fg)) }
}

/// A menu hung on the element keyed `on`.
pub fn menu(t: &'static Theme, on: impl Into<String>, side: Side, align: Align, w: f32) -> El {
    let on = on.into();
    col()
        .key(format!("{on}-menu"))
        .anchored(on, side, align, 6.0)
        .w(w)
        .p2(5.0, 5.0)
        .radius(12.0)
        .fill(t.card)
        .border(1.0, t.line)
        .shadow(8.0, 24.0, rune::Color { a: 0.16, ..rune::Color::srgb(0) })
        .role("menu")
        .raise()
        .modal(true, |s: &mut Ui| s.menu = None)
}

pub fn item(t: &'static Theme, key: impl Into<String>, i: &'static Icon, name: &str, on: bool) -> El {
    let e = row().key(key.into()).w_full().h(34.0).px(10.0).gap(10.0).center_y().radius(8.0).hover(t.hover).press(t.hover).role("menuitem");
    let e = e.child(icon(i, 16.0).color(t.sub)).child(text(name).font(TextStyleExt::regular(13.0)).color(t.fg).grow(1.0).truncate());
    if on { e.child(icon(&icons::CHECK, 14.0).color(t.sub)) } else { e }
}

pub struct TextStyleExt;

impl TextStyleExt {
    pub const fn regular(size: f32) -> rune::tok::TextStyle {
        rune::tok::TextStyle::new(size, 400.0)
    }
    pub const fn medium(size: f32) -> rune::tok::TextStyle {
        rune::tok::TextStyle::new(size, 500.0)
    }
}

trait Pad {
    fn p2(self, x: f32, y: f32) -> Self;
}

impl Pad for El {
    fn p2(self, x: f32, y: f32) -> El {
        self.px(x).py(y)
    }
}
