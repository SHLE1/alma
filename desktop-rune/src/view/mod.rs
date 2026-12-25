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

use rune::{Align, Color, Cx, Cycle, DotCycle, DotCycleDot, El, Icon, Shadow, Side, Transition, Tx, col, el, icon, row, text};

use crate::icons;
use crate::model::AgentStatus;
use crate::theme::*;
use crate::ui::{Menu, Online, Panel, Place, Ui};

/// The top band's height: the window's own buttons sit in it.
pub const BAR: f32 = 56.0;
/// Between the panes and round them.
pub const GAP: f32 = 6.0;
/// A pane's own band, on one line with the window's.
pub const HEAD: f32 = BAR - 2.0 * GAP;

pub fn root(s: &Ui, cx: &mut Cx<Ui>) -> El {
    let t = theme(cx.system_dark());
    let inset = cx.chrome_insets();
    let mut all = row().key("window").w_full().h_full().fill(t.bg).on_paste_content(|s: &mut Ui, c, tx| s.paste(c, tx));
    if !s.hide_side {
        all = all.child(if s.place == Place::Settings { settings::nav(s, t, inset.leading) } else { side::view(s, t, inset.leading) });
    }
    let lead = if s.hide_side { (inset.leading - GAP).max(0.0) } else { 0.0 };
    let body = match s.place {
        Place::New => vec![new(s, t, lead)],
        Place::Settings => vec![pane(t, settings::view(s, t, lead)).grow(1.0).shrink()],
        Place::Chat | Place::Term => session(s, cx, t, lead, inset.trailing),
    };
    if s.menu == Some(Menu::Card) {
        let (pane, at) = &s.acts.card;
        let m = menu(t, "card", Side::Bottom, Align::Start, 140.0).anchored_rect(*at, Side::Bottom, Align::Start, 2.0);
        all = all.child(session_menu(s, t, m, pane, true));
    }
    let all = all.child(
        row()
            .key(match s.place {
                Place::New => "new",
                Place::Settings => "settings",
                _ => "session",
            })
            .grow(1.0)
            .shrink()
            .h_full()
            .gap(GAP)
            .py(GAP)
            .pr(GAP)
            .pl(if s.hide_side { GAP } else { 0.0 })
            .children(body),
    );
    all.children(talk::quote(s, cx, t)).children(message::rewind_dialog(s, t)).children(message::delete_dialog(s, t))
}

/// A sheet on the window.
pub fn pane(t: &'static Theme, e: El) -> El {
    let e = e.h_full().radius(12.0).continuous_corners().clip_rounded(12.0).fill(t.main).border_gradient(1.0, t.edge, t.line);
    if t.dark { e } else { e.shadow(1.0, 3.0, Color { a: 0.05, ..Color::srgb(0) }) }
}

/// What is touched, raised from what it lies on.
pub fn raised(t: &'static Theme, e: El, radius: f32) -> El {
    e.radius(radius).continuous_corners().fill(t.card).border_gradient(1.0, t.edge, t.line).shadow(1.0, 2.0, Color { a: if t.dark { 0.3 } else { 0.05 }, ..Color::srgb(0) })
}

/// What floats over everything: a near shadow for its edge, a far one for its height.
pub fn floating(t: &'static Theme, e: El, radius: f32) -> El {
    let cast = |y: f32, blur: f32, a: f32| Shadow { x: 0.0, y, blur, spread: 0.0, color: Color { a, ..Color::srgb(0) }, inset: false };
    let k = if t.dark { 1.0 } else { 0.35 };
    e.radius(radius).continuous_corners().fill(t.float).border_gradient(1.0, t.edge, t.line).box_shadow(cast(2.0, 6.0, 0.28 * k)).box_shadow(cast(16.0, 40.0, 0.42 * k))
}

/// How a thing that floats comes and goes: from where it was asked for.
pub fn rise(from: f32) -> Transition {
    Transition::opacity().combined(Transition::offset(0.0, from))
}

fn new(s: &Ui, t: &'static Theme, lead: f32) -> El {
    let mut body = col().w_full().max_w(720.0).gap(12.0).child(composer::hero(s, t)).children(composer::error(s, t));
    // Without a project there is nowhere to send a message.
    if s.online != Online::On || !s.snap.workspaces.is_empty() {
        body = body.child(composer::view(s, t));
    }
    pane(
        t,
        col()
            .child(row().h(HEAD).w_full().center_y().pl(lead + 10.0).window_drag().children(side_button(s, t)))
            .child(col().grow(1.0).w_full().px(24.0).pb(HEAD + 56.0).center().child(body)),
    )
    .grow(1.0)
    .shrink()
}

fn session(s: &Ui, cx: &mut Cx<Ui>, t: &'static Theme, lead: f32, trail: f32) -> Vec<El> {
    let shell = s.starting.is_none() && s.current().is_none_or(|p| p.kind().is_empty());
    // The time a turn has taken moves by the second.
    if s.turn().is_some() && s.fixed_now.is_none() {
        cx.wake_at_wall_time(std::time::SystemTime::now() + std::time::Duration::from_secs(1));
    }
    let body = if s.place == Place::Term {
        col().grow(1.0).min_h(0.0).w_full().children(composer::error(s, t).map(|e| row().w_full().px(20.0).pb(8.0).child(e))).child(term::view(s, cx, t))
    } else {
        col().grow(1.0).min_h(0.0).w_full().child(talk::view(s, t)).children(find::bar(s, t)).child(
            row().w_full().px(24.0).pb(16.0).justify_center().child(col().grow(1.0).shrink().max_w(720.0).gap(8.0).children(composer::above(s, t)).child(composer::view(s, t))),
        )
    };
    let mut main = col().child(header(s, t, lead, if s.panel.is_some() { 0.0 } else { trail }, shell)).child(body);
    if s.menu == Some(Menu::Session) {
        main = main.child(session_menu(s, t, menu(t, "session-menu", Side::Bottom, Align::End, 140.0), &s.sel, false));
    }
    let main = pane(t, main.children(git::menus(s, t))).key("main").grow(1.0).shrink().min_w(0.0);
    std::iter::once(main).chain(s.panel.as_ref().map(|p| pane(t, panel::view(s, p, t)).transition(Transition::opacity().combined(Transition::offset(12.0, 0.0))))).collect()
}

fn header(s: &Ui, t: &'static Theme, lead: f32, trail: f32, shell: bool) -> El {
    let p = s.current();
    let (project, title) = match &s.starting {
        Some(n) => (n.project.clone(), n.title.clone()),
        None => p.map(|p| (s.project(p).to_owned(), p.title().to_owned())).unwrap_or_default(),
    };
    let mut bar = row().h(HEAD).w_full().center_y().gap(4.0).pl(if lead > 0.0 { lead + 10.0 } else { 16.0 }).pr(trail + 8.0).window_drag();
    bar = bar
        .children(side_button(s, t))
        .children((!project.is_empty()).then(|| row().gap(8.0).center_y().child(side::mark(s, t, &project, 16.0)).child(text(project.clone()).font(BODY).color(t.mute)).child(text("/").font(BODY).color(t.mute).opacity(0.6))))
        .child(match side::name_field(s, t, &s.sel, false) {
            Some(field) => field.grow(1.0).no_window_drag(),
            None => text(title).font(STRONG).color(t.fg).pl(4.0).grow(1.0).shrink().truncate(),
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
                .mx(6.0)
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
    let b = row().key(key).size(28.0, 28.0).radius(8.0).center().hover(t.hover).press(t.row).press_scale(0.94).no_window_drag().help(name).label(name);
    if on { b.fill(t.row).child(icon(i, 16.0).color(t.fg)) } else { b.child(icon(i, 16.0).color(t.sub)) }
}

fn segment(t: &'static Theme, name: &'static str, on: bool) -> El {
    let e = row().key(name).h(26.0).px(12.0).center_y().radius(6.0).role("tab").child(text(name).font(TextStyleExt::medium(13.0)).color(if on { t.fg } else { t.sub }));
    if on { e.fill(if t.dark { t.edge } else { t.card }).shadow(1.0, 2.0, Color { a: if t.dark { 0.25 } else { 0.10 }, ..Color::srgb(0) }) } else { e }
}

pub fn button(t: &'static Theme, key: &'static str, name: &str, main: bool) -> El {
    let e = row().key(key).h(30.0).px(12.0).center().radius(8.0).continuous_corners().press_scale(0.97);
    let name = text(name).font(TextStyleExt::medium(13.0));
    let red = key == "delete";
    if main {
        // Lit from above, like the panes.
        e.fill(if red { Color::srgb(0xd0382f) } else { t.accent }).gradient(Color { a: 0.10, ..Color::WHITE }, Color { a: 0.0, ..Color::WHITE }).border_gradient(1.0, Color { a: 0.28, ..Color::WHITE }, Color { a: 0.08, ..Color::WHITE }).hover_brightness(1.08).child(name.color(t.on_accent))
    } else {
        e.fill(t.fill).hover(t.row).press(t.row).child(name.color(t.fg))
    }
}

/// A menu hung on the element keyed `on`.
pub fn menu(t: &'static Theme, on: impl Into<String>, side: Side, align: Align, w: f32) -> El {
    let on = on.into();
    floating(t, col(), 12.0)
        .key(format!("{on}-menu"))
        .anchored(on, side, align, 6.0)
        .w(w)
        .p2(5.0, 5.0)
        .transition(rise(if matches!(side, Side::Top) { 6.0 } else { -6.0 }))
        .role("menu")
        .raise()
        .modal(true, |s: &mut Ui| s.menu = None)
}

pub fn item(t: &'static Theme, key: impl Into<String>, i: &'static Icon, name: &str, on: bool) -> El {
    let e = row().key(key.into()).w_full().h(34.0).px(10.0).gap(10.0).center_y().radius(8.0).hover(t.hover).press(t.hover).role("menuitem");
    let e = e.child(icon(i, 16.0).color(t.sub)).child(text(name).font(TextStyleExt::regular(13.0)).color(t.fg).grow(1.0).truncate());
    if on { e.child(icon(&icons::CHECK, 14.0).color(t.sub)) } else { e }
}

/// `item` for an agent, by its own mark.
pub fn agent_item(t: &'static Theme, key: String, kind: &str, on: bool) -> El {
    let e = row().key(key).w_full().h(34.0).px(10.0).gap(10.0).center_y().radius(8.0).hover(t.hover).press(t.hover).role("menuitem");
    let e = e.child(icons::logo(t, kind, 16.0)).child(text(crate::model::agent_name(kind)).font(TextStyleExt::regular(13.0)).color(t.fg).grow(1.0).truncate());
    if on { e.child(icon(&icons::CHECK, 14.0).color(t.sub)) } else { e }
}

/// Nine dots a wave goes through: something is at work. One element, drawn a
/// few times a second at most.
pub fn alive(c: Color, size: f32) -> El {
    const fn dot(x: f32, y: f32, phase: f32) -> DotCycleDot {
        DotCycleDot { x, y, size: 2.6, radius: 1.3, still: 0.7, cycle: Some(Cycle { period: 1.2, phase, stops: &[(0.0, 1.0), (0.45, 0.18), (0.8, 0.18), (1.0, 1.0)], still: 0.7, fps: 10.0 }) }
    }
    const DOTS: &[DotCycleDot] = &[
        dot(0.0, 0.0, 0.0),
        dot(4.7, 0.0, 0.15),
        dot(9.4, 0.0, 0.3),
        dot(0.0, 4.7, 0.15),
        dot(4.7, 4.7, 0.3),
        dot(9.4, 4.7, 0.45),
        dot(0.0, 9.4, 0.3),
        dot(4.7, 9.4, 0.45),
        dot(9.4, 9.4, 0.6),
    ];
    el().size(size, size).dot_cycle(DotCycle { view: 12.0, color: c, fps: 10.0, dots: DOTS, essential: false })
}

pub fn keycap(t: &'static Theme, name: &str) -> El {
    row().h(18.0).min_w(18.0).px(5.0).center().radius(5.0).fill(t.hover).border(1.0, t.line).child(text(name).font(TextStyleExt::medium(11.0)).color(t.mute))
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
