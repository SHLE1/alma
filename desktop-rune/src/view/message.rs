//! What can be done with a message: its buttons, which show under it when the
//! pointer is there, and the question a rewind asks.

use rune::{El, Tx, col, icon, row, text};

use super::button;
use crate::chat::Body;
use crate::icons;
use crate::model::AgentStatus;
use crate::theme::*;
use crate::ui::{Rewind, Ui};

/// The height they stand in, there whether they show or not.
pub const BUTTONS: f32 = 24.0;

/// What the buttons show besides the rows themselves.
pub fn version(s: &Ui) -> impl std::hash::Hash {
    (s.acts.copied.clone(), s.acts.forking, s.current().map(|p| (p.cuts(), p.agent_status == AgentStatus::Working)))
}

/// `e`, the row at `at`, with its buttons: under what the person said, and
/// under the words an answer ends with.
pub fn with_buttons(s: &Ui, t: &'static Theme, at: usize, e: El) -> El {
    let rows = &s.chat.rows;
    let Some(r) = rows.get(at) else { return e };
    let last = rows.get(at + 1).is_none();
    let user = match &r.body {
        Body::User { .. } => true,
        Body::Text { .. } if last || matches!(rows[at + 1].body, Body::User { .. }) => false,
        _ => return e,
    };
    let (cuts, working) = s.current().map_or((false, false), |p| (p.cuts(), p.agent_status == AgentStatus::Working));
    let mut bar = row().h(BUTTONS).gap(2.0).center_y().group_opacity(0.0, 1.0);
    bar = if user { bar.self_end() } else { bar.ml(-5.0) };
    // An answer still being written has none yet, but has their room.
    if user || !(last && working) {
        let id = s.chat.item_of(&r.key).map(|i| i.id.clone()).filter(|_| cuts);
        if let Some(id) = id.clone().filter(|_| user && !working) {
            bar = bar.child(small(t, "rewind", &icons::PENCIL, "从这里重新编辑").on_press(move |s: &mut Ui| s.ask_rewind(&id)));
        }
        let k = r.key.clone();
        let done = s.acts.copied == r.key;
        bar = bar.child(small(t, "copy", if done { &icons::CHECK } else { &icons::COPY }, if done { "已复制" } else { "复制" }).on_press(move |s: &mut Ui, tx: &mut Tx| s.copy(&k, tx)));
        if let Some(id) = id.filter(|_| !user) {
            let b = small(t, "fork", &icons::FORK, "从这里分叉").disabled(s.acts.forking);
            bar = bar.child(b.on_press(move |s: &mut Ui| {
                let pane = s.sel.clone();
                s.fork(&pane, Some(&id));
            }));
        }
    }
    col().w_full().hover_group().child(e).child(bar)
}

fn small(t: &'static Theme, key: &'static str, i: &'static rune::Icon, name: &'static str) -> El {
    row().key(key).size(24.0, 24.0).radius(6.0).center().hover(t.hover).press(t.hover).help(name).label(name).child(icon(i, 14.0).color(t.mute))
}

/// A question over the whole window, and its buttons.
fn dialog(t: &'static Theme, key: &'static str, title: &str, close: fn(&mut Ui)) -> El {
    col()
        .key(key)
        .w(420.0)
        .px(20.0)
        .py(18.0)
        .gap(8.0)
        .radius(16.0)
        .fill(t.card)
        .border(1.0, t.line)
        .shadow(12.0, 40.0, rune::Color { a: 0.2, ..rune::Color::srgb(0) })
        .role("dialog")
        .label(title.to_owned())
        .modal(true, close)
        .child(text(title.to_owned()).font(STRONG).color(t.fg))
}

fn over(body: El) -> El {
    row().key("dialog-over").absolute(0.0, 0.0).w_full().h_full().center().raise().fill(rune::Color { a: 0.28, ..rune::Color::srgb(0) }).child(body)
}

pub fn delete_dialog(s: &Ui, t: &'static Theme) -> Option<El> {
    let p = s.pane(&s.acts.deleting)?;
    fn close(s: &mut Ui) {
        s.acts.deleting.clear();
    }
    let bar = row()
        .w_full()
        .pt(8.0)
        .gap(8.0)
        .justify_end()
        .child(button(t, "cancel", "取消", false).on_press(close))
        .child(button(t, "delete", "删除", true).autofocus().on_press(|s: &mut Ui, tx: &mut Tx| s.delete(tx)));
    Some(over(dialog(t, "delete-dialog", "删除这个会话？", close).child(text(p.title().to_owned()).font(BODY).color(t.sub).truncate()).child(bar)))
}

pub fn rewind_dialog(s: &Ui, t: &'static Theme) -> Option<El> {
    let Rewind { code, busy, .. } = s.acts.rewind.as_ref()?;
    let mut body = dialog(t, "rewind-dialog", "从这里重新编辑？", Ui::close_rewind)
        .child(text("这条消息回到输入框，之后的对话会移除").font(BODY).color(t.sub));
    // Its room is there before the answer is.
    let lost = code.map(|c| format!("代码有 {} 个文件可以还原，包括你自己的改动  +{} −{}", c.files, c.add, c.del)).unwrap_or_default();
    body = body.child(row().h(18.0).child(text(lost).font(SMALL).color(t.mute)));
    let bar = row()
        .w_full()
        .pt(8.0)
        .gap(8.0)
        .justify_end()
        .child(button(t, "cancel", "取消", false).disabled(*busy).on_press(Ui::close_rewind))
        .child(button(t, "with-code", "连同代码", false).disabled(*busy || code.is_none()).opacity(if code.is_some() { 1.0 } else { 0.4 }).on_press(|s: &mut Ui| s.rewind(true)))
        .child(button(t, "chat-only", if *busy { "回退中" } else { "只回退对话" }, true).disabled(*busy).autofocus().on_press(|s: &mut Ui| s.rewind(false)));
    Some(over(body.child(bar)))
}
