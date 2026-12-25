//! A conversation: what was said, and the work between it folded to a line.

use std::borrow::Cow;

use rune::{Align, Cx, El, GrowthSpec, ScrollSpec, Side, SurfaceFit, Tx, col, el, icon, row, text};
use rune::text::TextHighlight;
use rune::tok::TextStyle;
use rune_kit_core::markdown::Highlight;
use rune_kit_core::{Markdown, MarkdownStyle};

use super::{Pad, button, message};
use crate::chat::{Body, Chat, Load, Row, Step, Turn};
use crate::icons;
use crate::theme::*;
use crate::ui::{Place, SIDE, Ui, matches};

const WIDTH: f32 = 720.0;
const SAME: f32 = 12.0;

/// The room between two rows, held by the lower one: what the person said
/// stands apart, and an answer reads as one stretch.
fn space(over: &Body, under: &Body) -> f32 {
    match (over, under) {
        (Body::User { .. }, _) | (_, Body::User { .. }) => 32.0,
        (Body::Text { .. }, _) | (_, Body::Text { .. }) => 16.0,
        _ => SAME,
    }
}

pub fn view(s: &Ui, t: &'static Theme) -> El {
    let c = &s.chat;
    let area = col().key("chat").w_full().grow(1.0).min_h(0.0);
    match &c.load {
        Load::Failed(_) if c.rows.is_empty() && !c.rewound() => {
            return area.center().gap(12.0).child(text("没有可显示的对话").font(BODY).color(t.mute)).child(button(t, "to-term", "打开终端", false).on_press(|s: &mut Ui, tx: &mut Tx| s.show_term(tx)));
        }
        Load::Slow if c.rows.is_empty() => return area.pt(20.0).px(24.0).center_y().child(bones(t)),
        _ if c.rows.is_empty() => return area,
        _ => {}
    }
    // The way back to older messages is a row of its own, over the rest.
    let more = usize::from(c.older);
    let list = col()
        .key("rows")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            c.rows.len() + more,
            80.0,
            move |s: &Ui, i| if i < more { Cow::Borrowed("older") } else { s.chat.rows.get(i - more).map_or(Cow::Borrowed(""), |r| Cow::Borrowed(r.key.as_str())) },
            move |s: &Ui, i| {
                let e = if i < more { Some(older(t)) } else { s.chat.rows.get(i - more).map(|r| message::with_buttons(s, t, i - more, line(s, t, r, false))) };
                let over = i.checked_sub(more + 1).and_then(|n| s.chat.rows.get(n)).zip(s.chat.rows.get(i.saturating_sub(more)));
                let over = over.map_or(if i > 0 { SAME } else { 0.0 }, |(a, b)| {
                    // Their buttons stand in this room.
                    let taken = matches!((&a.body, &b.body), (Body::User { .. }, _) | (Body::Text { .. }, Body::User { .. }));
                    space(&a.body, &b.body) - if taken { message::BUTTONS } else { 0.0 }
                });
                row().w_full().px(24.0).pt(over).justify_center().children(e.map(|e| col().grow(1.0).shrink().max_w(WIDTH).child(e)))
            },
        )
        .virtual_rows_version((&c.pane, c.rev, s.pictures_in(), message::version(s), s.find.as_ref().map(|f| (s.sought().to_owned(), f.at))));
    let turn = s.turn().map(|n| row().key("turn").w_full().px(24.0).pt(20.0).justify_center().child(col().grow(1.0).shrink().max_w(WIDTH).child(busy(t, n, s.now()))));
    let area = area.pt(20.0).pb(18.0).scroll(ScrollSpec::stick_bottom()).scroll_edge_fade(24.0).on_scroll_tail_gap(200.0, |s: &mut Ui, away| s.away = away).child(list).children(turn);
    let down = s.away.then(|| {
            super::floating(t, row(), 16.0)
                .key("to-end")
                .anchored("chat", Side::Bottom, Align::Center, -42.0)
                .raise()
                .size(32.0, 32.0)
                .center()
                .press_scale(0.94)
                .transition(super::rise(6.0))
                .label("回到底部")
                .child(icon(&icons::DOWN, 14.0).color(t.sub))
                .on_press(|_: &mut Ui, tx: &mut Tx| tx.scroll_to_bottom("chat"))
    });
    col().w_full().grow(1.0).min_h(0.0).child(area).children(down)
}

/// Over words selected in a reply: takes them into the composer.
pub fn quote(s: &Ui, cx: &Cx<Ui>, t: &'static Theme) -> Option<El> {
    const SIZE: (f32, f32) = (68.0, 30.0);
    s.selected.as_ref().filter(|_| s.place == Place::Chat)?;
    let (at, chat) = (cx.selection_rects(), cx.layout("chat")?);
    let [left, top, _, tall] = chat;
    let end = top + tall;
    let first = at.iter().find(|r| r[1] + r[3] > top && r[1] < end)?;
    let last = at.iter().rfind(|r| r[1] < end)?;
    let y = if first[1] - SIZE.1 - 6.0 >= top { first[1] - SIZE.1 - 6.0 } else { (last[1] + last[3] + 6.0).min(end - SIZE.1) };
    let x = (first[0] + first[2] / 2.0 - SIZE.0 / 2.0).max(left + 8.0);
    Some(
        super::floating(t, row(), 9.0)
            .key("quote")
            .keeps_text_selection()
            .raise()
            .absolute(x, y)
            .size(SIZE.0, SIZE.1)
            .gap(6.0)
            .center()
            .press_scale(0.96)
            .child(icon(&icons::QUOTE, 14.0).color(t.sub))
            .child(text("引用").font(SMALL).color(t.fg))
            .on_press(Ui::quote),
    )
}

/// A subagent's conversation, in the side panel.
pub fn aside(s: &Ui, c: &Chat, t: &'static Theme) -> El {
    let area = col().key(if c.rows.is_empty() { "helper-none" } else { "helper" }).w_full().grow(1.0).min_h(0.0);
    if c.rows.is_empty() {
        return if matches!(c.load, Load::Failed(_)) { area.px(10.0).child(text("还没有内容").font(BODY).color(t.mute)) } else { area };
    }
    // Laid out whole: a second list of virtual rows beside the chat's trips a
    // check in Rune's painter. The server sends 200 entries at most.
    let rows = c.rows.iter().enumerate().map(|(i, r)| {
        let over = i.checked_sub(1).map_or(0.0, |n| match (&c.rows[n].body, &r.body) {
            // No buttons here to stand in it.
            (Body::User { .. }, _) | (_, Body::User { .. }) => 32.0,
            (a, b) => space(a, b),
        });
        col().key(r.key.clone()).w_full().px(8.0).pt(over).child(line(s, t, r, true))
    });
    area.scroll(ScrollSpec::stick_bottom()).children(rows)
}

/// That the agent is at it, and for how long.
fn busy(t: &'static Theme, n: Turn, now: f64) -> El {
    let secs = if n.since > 0.0 { ((now - n.since) / 1000.0).max(0.0) as u64 } else { 0 };
    let took = match (secs / 60, secs % 60) {
        (0, 0) => String::new(),
        (0, s) => format!("{s} 秒"),
        (m, s) => format!("{m} 分 {s} 秒"),
    };
    row()
        .h(22.0)
        .gap(10.0)
        .center_y()
        .child(super::alive(t.mute, 14.0))
        .child(text(if n.thinking { "思考中" } else { "工作中" }).font(BODY).color(t.sub))
        .child(text(took).font(TextStyle { features: "'tnum' 1", ..BODY }).color(t.mute))
}

/// A conversation's outline: a question, an answer.
fn bones(t: &'static Theme) -> El {
    let bar = |w: f32| row().w(w).h(14.0).radius(4.0).fill(t.fill);
    col()
        .w_full()
        .max_w(WIDTH)
        .gap(18.0)
        .child(row().self_end().w(280.0).h(42.0).radius(16.0).fill(t.fill))
        .child(bar(140.0))
        .child(col().gap(10.0).child(bar(560.0)).child(bar(420.0)))
}

fn older(t: &'static Theme) -> El {
    row().self_center().h(28.0).px(10.0).center_y().radius(8.0).hover(t.hover).child(text("更早的消息").font(SMALL).color(t.mute)).on_press(Ui::older)
}

fn line(s: &Ui, t: &'static Theme, r: &Row, aside: bool) -> El {
    match &r.body {
        Body::User { text: said, images, notes } => {
            let mut b = col().self_end().max_w(560.0).px(16.0).py(10.0).gap(6.0).radius(18.0).continuous_corners().fill(t.fill);
            if !said.is_empty() {
                let marks = marks(s, r, aside).into_iter().filter_map(|(at, now)| {
                    let h = TextHighlight::new(at.first()?.clone(), t.select);
                    Some(if now { h.ring(t.sub, 1.0).key("find-now") } else { h })
                });
                b = b.child(text(said.as_str()).font(PROSE.lh(24.0)).color(t.fg).wrap().selectable(true).text_highlights(marks));
            }
            if !images.is_empty() {
                b = b.child(row().gap(8.0).flex_wrap().children(images.iter().map(|u| picture(s, t, u))));
            }
            b.children(notes.iter().map(|n| super::composer::noted(t, n)))
        }
        Body::Text { text, streaming } => {
            let key = r.key.clone();
            let e = Markdown::new(text.as_str())
            .streaming(*streaming)
            .streaming_motion(false)
            .selectable(true)
            .wrap_anywhere(true)
            .highlights(marks(s, r, aside).into_iter().map(|(at, now)| (at, if now { Highlight::current().key("find-now") } else { Highlight::new() })))
            .on_link_tx(|s: &mut Ui, url, tx| s.follow(url, tx))
            .render(&prose(t));
            if aside {
                return e;
            }
            e.on_selection_change(move |s: &mut Ui, c, _| s.select(&key, c.selection().filter(|_| !c.dragging()).map(|x| x.text()).as_deref()))
        }
        Body::Note(note) => text(crate::chat::clip(note, 12)).font(SMALL.lh(18.0)).color(t.mute).wrap().selectable(true),
        Body::Work { line, running, steps } => work(s, t, &r.key, line, *running, steps, aside),
    }
}

/// What is looked for in this row, and whether it is the match that is on.
fn marks(s: &Ui, r: &Row, aside: bool) -> Vec<(Vec<std::ops::Range<usize>>, bool)> {
    let (Some(f), false) = (s.find.as_ref().filter(|_| !s.sought().is_empty()), aside) else { return vec![] };
    let mine = matches(r, s.sought());
    if mine.is_empty() {
        return vec![];
    }
    let on = s.hits().get(f.at).filter(|(i, _)| s.chat.rows[*i].key == r.key).map(|h| h.1);
    mine.into_iter().enumerate().map(|(n, m)| (m, on == Some(n))).collect()
}

/// Its room is kept from the start, so that the text under it stays put.
fn picture(s: &Ui, t: &'static Theme, url: &str) -> El {
    let p = s.picture(url);
    let (w, h) = p.and_then(|p| p.intrinsic_size()).map_or((SIDE, SIDE * 0.625), |[w, h]| {
        let k = (SIDE / w.max(h).max(1.0)).min(1.0);
        (w * k, h * k)
    });
    let e = el().size(w, h).radius(8.0).label("图片");
    match p {
        Some(p) => e.pixels_fit(p.pixels(), SurfaceFit::Fit),
        None => e.fill(t.code),
    }
}

pub fn prose(t: &Theme) -> MarkdownStyle {
    MarkdownStyle::neutral(t.dark)
        .text(t.fg)
        .muted(t.mute)
        .link(t.blue)
        .body_font(PROSE)
        .code_block_font(CODE)
        .code_block(t.code, t.line)
        .code_block_radius(10.0)
        .inline_code_bg(t.inline_bg)
        .inline_code_text(t.inline)
        .inline_code_font(0.9, 450.0)
        .heading_font(1, TextStyle::new(20.0, 600.0).lh(28.0))
        .heading_font(2, TextStyle::new(17.0, 600.0).lh(26.0))
        .heading_font(3, TextStyle::new(15.0, 600.0).lh(24.0))
        // One step between blocks, half of it between items, two over a heading.
        .paragraph_margin(0.0, 14.0)
        .list(26.0, 6.0)
        .list_margin(0.0, 14.0)
        .code_margin(14.0, 18.0)
        .quote_margin(14.0, 14.0)
        .rule_margin(24.0, 24.0)
        .heading_margin(1, 32.0, 10.0)
        .heading_margin(2, 28.0, 8.0)
        .heading_margin(3, 24.0, 6.0)
        .selection(t.select)
}

fn chevron(t: &'static Theme, open: bool) -> El {
    icon(&icons::RIGHT, 12.0).icon_rotation(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }).color(t.mute)
}

/// The work between two answers: what it was done with, how much of it, and
/// the steps when opened.
fn work(s: &Ui, t: &'static Theme, key: &str, line: &str, running: bool, steps: &[Step], aside: bool) -> El {
    let open = s.talk(aside).open.contains(key);
    let k = key.to_owned();
    // While it runs, what it is on now says more than how much it has done.
    let now = steps.last().filter(|_| running && !open).map(|l| format!("{} {}", l.name, near(s, l.what.lines().next().unwrap_or_default())));
    let mut kinds: Vec<&'static rune::Icon> = Vec::new();
    for i in steps.iter().map(|p| icons::step(&p.name)) {
        if kinds.len() < 3 && !kinds.iter().any(|k| std::ptr::eq(*k, i)) {
            kinds.push(i);
        }
    }
    let head = row()
        .key("head")
        .self_start()
        .max_w(WIDTH)
        .h(28.0)
        .ml(-8.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .hover(t.hover)
        .child(row().gap(5.0).center_y().children(kinds.into_iter().map(|i| icon(i, 14.0).color(t.mute))))
        .child(text(now.as_deref().unwrap_or(line)).font(super::TextStyleExt::regular(13.0)).color(t.sub).shrink().truncate())
        .child(chevron(t, open))
        .on_press(move |s: &mut Ui| s.toggle_row(aside, &k));
    let mut e = col().w_full().gap(6.0).child(head);
    if open {
        e = e.child(col().w_full().p2(4.0, 4.0).radius(12.0).continuous_corners().fill(t.tray).border(1.0, t.line).children(steps.iter().map(|p| step(s, t, p, aside))));
    }
    e
}

/// A path as seen from the session's folder.
fn near<'a>(s: &Ui, path: &'a str) -> &'a str {
    s.current().and_then(|p| path.strip_prefix(p.cwd.as_str())?.strip_prefix('/')).unwrap_or(path)
}

fn step(s: &Ui, t: &'static Theme, p: &Step, aside: bool) -> El {
    let open = s.talk(aside).open.contains(&p.key);
    let k = p.key.clone();
    let first = p.what.lines().next().unwrap_or_default();
    let ink = if p.failed { t.red } else { t.mute };
    let head = row()
        .key(p.key.clone())
        .w_full()
        .h(30.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(8.0)
        .hover(t.hover)
        .child(icon(icons::step(&p.name), 14.0).color(ink))
        .child(text(p.name.as_str()).font(super::TextStyleExt::medium(13.0)).color(if p.failed { t.red } else { t.sub }))
        .child(text(near(s, first)).font(CODE).color(ink).grow(1.0).shrink().truncate())
        .child(chevron(t, open));
    // A subagent has more to show than its answer; one of its own has no page.
    if !p.agent.is_empty() && !aside {
        let (id, name) = (p.agent.clone(), first.to_owned());
        return head.on_press(move |s: &mut Ui| s.open_helper(&id, &name));
    }
    let head = head.on_press(move |s: &mut Ui| s.toggle_row(aside, &k));
    let mut e = col().w_full().child(head);
    let inside = |body: El| row().w_full().px(4.0).pt(2.0).pb(6.0).child(body);
    if open && !p.diff.is_empty() {
        e = e.child(inside(super::diff::view(t, first, &p.diff, None)));
    }
    if open && (p.diff.is_empty() || p.failed) {
        let whole = if p.what.lines().count() > 1 { format!("{}\n\n{}", p.what, p.detail) } else { p.detail.clone() };
        if !whole.trim().is_empty() {
            e = e.child(inside(col().w_full().px(12.0).py(10.0).radius(8.0).fill(t.code).border(1.0, t.line).child(text(whole).font(CODE).color(t.sub).wrap().selectable(true))));
        }
    }
    e
}
