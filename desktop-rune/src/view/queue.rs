//! Messages that wait, over the composer.

use rune::{Align, El, Icon, Key, Side, Tx, col, icon, row, text, text_input};

use super::{item, menu};
use crate::clock;
use crate::icons;
use crate::theme::*;
use crate::ui::Ui;

/// A longer queue shows its first ones and how many there are.
const SHOWN: usize = 3;

pub fn rows(s: &Ui, t: &'static Theme) -> Vec<El> {
    // What an agent keeps in its own queue goes in at its next step.
    let mut out: Vec<El> = s.chat.queued.iter().map(|q| line(t, format!("queued-{}", q.id), &q.text)).collect();
    let Some((waiting, later)) = s.waiting() else { return out };
    let edit = s.editing();
    let all = &waiting.items;
    let few = all.len() > SHOWN && !s.all_waiting;
    for (i, q) in all.iter().enumerate().take(if few { SHOWN - 1 } else { all.len() }) {
        let r = line(t, format!("waiting-{}", q.id), &q.text);
        if edit.is_some_and(|e| e.id.as_deref() == Some(&q.id)) {
            out.push(open(t, r));
            continue;
        }
        let act = |key: &'static str, i: &'static Icon, name: &'static str, f: fn(&mut Ui, &str)| {
            let id = q.id.clone();
            tool(t, key, i, name).on_press(move |s: &mut Ui, tx: &mut Tx| {
                f(s, &id);
                tx.focus("composer", false);
            })
        };
        let (id, words) = (q.id.clone(), q.text.clone());
        let mut r = r;
        if waiting.held && i == 0 {
            r = r.child(text("已暂停").font(SMALL).color(t.mute));
        }
        if i > 0 {
            r = r.child(act("up", &icons::ABOVE, "上移", Ui::queue_up));
        }
        r = r.child(act("send", &icons::UP, "立即发送", Ui::send_waiting));
        r = r.child(tool(t, "edit", &icons::EDIT, "编辑").on_press(move |s: &mut Ui, tx: &mut Tx| s.edit_waiting(Some(&id), &words, tx)));
        out.push(r.child(act("remove", &icons::CLOSE, "删除", Ui::unqueue)));
    }
    if all.len() > SHOWN {
        let name = if few { format!("全部 {} 条", all.len()) } else { "收起".to_owned() };
        out.push(row().key("all-waiting").self_end().h(24.0).px(8.0).center_y().radius(6.0).hover(t.hover).child(text(name).font(SMALL).color(t.mute)).on_press(|s: &mut Ui| s.all_waiting = !s.all_waiting));
    }
    if !later.text.is_empty() {
        let r = line(t, "scheduled".into(), &later.text);
        out.push(if edit.is_some_and(|e| e.id.is_none()) {
            open(t, r)
        } else {
            let words = later.text.clone();
            let when = clock::said(later.at as i64, s.now() as i64);
            r.child(row().key("when").h(24.0).px(6.0).center_y().radius(6.0).hover(t.hover).label("改时间").child(text(when).font(SMALL).color(t.sub)).on_press(|s: &mut Ui, tx: &mut Tx| s.open_later(tx)))
                .child(tool(t, "send", &icons::UP, "立即发送").on_press(Ui::send_scheduled))
                .child(tool(t, "edit", &icons::EDIT, "编辑").on_press(move |s: &mut Ui, tx: &mut Tx| s.edit_waiting(None, &words, tx)))
                .child(tool(t, "remove", &icons::CLOSE, "删除").on_press(Ui::unschedule))
        });
    }
    out
}

fn line(t: &'static Theme, key: String, said: &str) -> El {
    row()
        .key(key)
        .w_full()
        .h(36.0)
        .pl(14.0)
        .pr(6.0)
        .gap(2.0)
        .center_y()
        .radius(12.0)
        .continuous_corners()
        .fill(t.tray)
        .border(1.0, t.line)
        .child(icon(&icons::CLOCK, 14.0).color(t.mute))
        .child(text(crate::shots::line(said)).font(BODY).color(t.sub).pl(8.0).pr(8.0).grow(1.0).shrink().truncate())
}

/// The one open in the composer.
fn open(t: &'static Theme, r: El) -> El {
    r.child(text("编辑中").font(SMALL).color(t.mute)).child(tool(t, "leave", &icons::CLOSE, "取消编辑").on_press(|s: &mut Ui, tx: &mut Tx| {
        s.leave_edit(tx);
    }))
}

fn tool(t: &'static Theme, key: &'static str, i: &'static Icon, name: &'static str) -> El {
    row().key(key).size(26.0, 26.0).radius(7.0).center().hover(t.hover).press(t.hover).help(name).label(name).child(icon(i, 14.0).color(t.sub))
}

/// When to send: a few common times, or one typed.
pub fn times(s: &Ui, t: &'static Theme) -> El {
    let min = |m: i64| move |now: i64| now + m * 60_000;
    let pick = |key: &'static str, name: &'static str, at: Box<dyn Fn(i64) -> i64>| {
        item(t, key, &icons::CLOCK, name, false).on_press(move |s: &mut Ui| {
            let at = at(s.now() as i64);
            s.send_later(at);
        })
    };
    let ok = clock::next(s.now() as i64, &s.later.text).is_some();
    menu(t, "add", Side::Top, Align::Start, 180.0)
        .child(pick("in-30", "30 分钟后", Box::new(min(30))))
        .child(pick("in-60", "1 小时后", Box::new(min(60))))
        .child(pick("in-180", "3 小时后", Box::new(min(180))))
        .child(pick("morning", "明天 09:00", Box::new(|now| clock::at(now, 1, 9, 0))))
        .child(
            row()
                .w_full()
                .h(34.0)
                .pl(10.0)
                .pr(4.0)
                .gap(10.0)
                .center_y()
                .child(icon(&icons::EDIT, 16.0).color(t.sub))
                .child(
                    col().grow(1.0).shrink().child(
                        text_input(&s.later, super::TextStyleExt::regular(13.0))
                            .key("later-time")
                            .w_full()
                            .color(t.fg)
                            .caret(t.fg, t.select)
                            .label("时间")
                            .placeholder("15:30", t.mute)
                            .on_edit(|s: &mut Ui| &mut s.later)
                            .on_submit(|s: &mut Ui, _| s.send_at_typed())
                            .on_input_key(|s: &mut Ui, k, _| k.key == Key::Escape && s.menu.take().is_some()),
                    ),
                )
                .child(tool(t, "later-ok", &icons::CHECK, "确定").opacity(if ok { 1.0 } else { 0.4 }).disabled(!ok).on_press(Ui::send_at_typed)),
        )
}
