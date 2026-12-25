//! Choosing whose changes to see, and commenting on lines of them.

use rune::{Align, Drag, El, ScrollSpec, Side, Tx, col, el, icon, row, text, text_input};

use super::{Pad, TextStyleExt, button, menu};
use crate::theme::*;
use crate::ui::{Menu, Past, Remark, Span, Ui};
use crate::{clock, icons};

/// The panel's title: what the changes are of.
pub fn title(s: &Ui, t: &'static Theme) -> El {
    row().grow(1.0).shrink().child(
        row()
            .key("span")
            .h(28.0)
            .px(8.0)
            .ml(-8.0)
            .gap(6.0)
            .center_y()
            .shrink()
            .radius(7.0)
            .hover(t.hover)
            .press(t.hover)
            .no_window_drag()
            .child(text(s.git.span.name()).font(STRONG).color(t.fg).shrink().truncate())
            .child(icon(&icons::DOWN, 12.0).color(t.mute))
            .on_press(Ui::span_menu),
    )
}

pub fn spans(s: &Ui, t: &'static Theme) -> Option<El> {
    if s.menu != Some(Menu::Span) {
        return None;
    }
    let now = s.now() as i64;
    let pick = |span: Span, at: f64| {
        let e = row().key(format!("span-{}", span.of)).w_full().h(32.0).px(10.0).gap(12.0).center_y().radius(8.0).hover(t.hover).press(t.hover).role("menuitemradio");
        let e = e.child(text(span.name()).font(TextStyleExt::regular(13.0)).color(t.fg).grow(1.0).shrink().truncate());
        let e = if span == s.git.span { e.child(icon(&icons::CHECK, 14.0).color(t.blue)) } else { e };
        let e = if at > 0.0 { e.child(text(clock::said(at as i64, now)).font(SMALL).color(t.mute)) } else { e };
        e.on_press(move |s: &mut Ui| s.pick_span(span.clone()))
    };
    let part = |name: &'static str, kind: &str, list: &[Past]| {
        let head = (!list.is_empty()).then(|| row().w_full().h(28.0).px(10.0).mt(4.0).center_y().child(text(name).font(LABEL).color(t.mute)));
        let rows: Vec<El> = list.iter().map(|p| pick(Span { of: format!("{kind}:{}", p.id), text: p.text.clone() }, p.at)).collect();
        head.into_iter().chain(rows)
    };
    let all = &s.git.spans;
    Some(
        menu(t, "span", Side::Bottom, Align::Start, 340.0).child(
            col()
                .key("spans")
                .w_full()
                .max_h(420.0)
                .scroll(ScrollSpec::default())
                .child(pick(Span::new(""), 0.0))
                .child(pick(Span::new("branch"), 0.0))
                .children((!all.turns.is_empty()).then(|| pick(Span::new("turn"), 0.0)))
                .children(part("轮次", "turn", &all.turns))
                .children(part("提交", "commit", &all.commits)),
        ),
    )
}

/// A line and its number, which takes the line to comment on. `n` as
/// `numbers` has it; `body` is the line drawn.
pub fn line(s: &Ui, t: &'static Theme, path: &str, file: bool, i: usize, n: i64, body: El) -> El {
    let of = s.git.remark.as_ref().filter(|r| r.on(path, file));
    let on = of.is_some_and(|r| r.has(i));
    let mut number = row().key("n").w(44.0).h(18.0).pr(8.0);
    if n != 0 {
        let p = path.to_owned();
        number = number
            .label("评论")
            .child(row().absolute(22.0, 1.0).size(16.0, 16.0).center().radius(4.0).fill(t.accent).group_opacity(0.0, 1.0).child(icon(&icons::PLUS, 12.0).color(t.on_accent)))
            .child(el().grow(1.0))
            .child(text(n.abs().to_string()).font(CODE).color(if on { t.fg } else { t.mute }).group_opacity(1.0, 0.0))
            .on_drag(move |s: &mut Ui, d: &mut Drag, tx| s.choose_lines(&p, file, i, d, tx));
    }
    let mut r = row().w_full().hover_group_pointer().child(number).child(body);
    if on {
        r = r.fill(t.select);
    }
    if of.is_some_and(|r| r.held) {
        r = r.on_drawn_layout_tx(move |s: &mut Ui, at, tx| {
            s.git.rows.insert(i, at);
            tx.live_only();
        });
    }
    r
}

/// The box under the last line chosen.
pub fn write(s: &Ui, t: &'static Theme, path: &str, file: bool, i: usize) -> Option<El> {
    let r = s.git.remark.as_ref().filter(|r| r.on(path, file) && !r.held && r.to == i)?;
    let off = r.text.text.trim().is_empty();
    Some(
        col()
            .key("remark-box")
            .w_full()
            .p2(8.0, 6.0)
            .child(
                col()
                    .w_full()
                    .p2(12.0, 10.0)
                    .gap(10.0)
                    .radius(12.0)
                    .fill(t.card)
                    .border(1.0, t.line)
                    .child(
                        text_input(&r.text, BODY.lh(20.0))
                            .key("remark")
                            .w_full()
                            .min_h(20.0)
                            .max_h(160.0)
                            .color(t.fg)
                            .caret(t.fg, t.select)
                            .label("评论")
                            .placeholder("写评论", t.mute)
                            .on_edit_opt(|s: &mut Ui| s.git.remark.as_mut().map(|r: &mut Remark| &mut r.text))
                            .on_input_key(|s: &mut Ui, k, tx| s.remark_key(k, tx)),
                    )
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .child(el().grow(1.0))
                            .child(button(t, "remark-off", "取消", false).on_press(Ui::drop_remark))
                            .child(button(t, "remark-add", "评论", true).disabled(off).help(if cfg!(target_os = "macos") { "⌘ Enter" } else { "Ctrl Enter" }).on_press(|s: &mut Ui, tx: &mut Tx| s.add_remark(tx))),
                    ),
            ),
    )
}
