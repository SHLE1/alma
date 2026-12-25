//! The bar that finds words in the conversation.

use rune::{Align, El, Key, Side, Tx, row, text, text_input};

use super::tool;
use crate::icons;
use crate::theme::*;
use crate::ui::Ui;

pub fn bar(s: &Ui, t: &'static Theme) -> Option<El> {
    let f = s.find.as_ref()?;
    let n = s.hits().len();
    let count = if s.sought().is_empty() { String::new() } else { format!("{}/{n}", if n == 0 { 0 } else { f.at + 1 }) };
    Some(
        row()
            .key("find-bar")
            .anchored("chat", Side::Top, Align::End, -52.0)
            .raise()
            .mr(16.0)
            .w(320.0)
            .h(40.0)
            .pl(12.0)
            .pr(6.0)
            .gap(2.0)
            .center_y()
            .radius(10.0)
            .fill(t.card)
            .border(1.0, t.line)
            .shadow(6.0, 18.0, rune::Color { a: 0.14, ..rune::Color::srgb(0) })
            .child(
                text_input(&f.text, BODY)
                    .key("find-text")
                    .grow(1.0)
                    .shrink()
                    .single_line()
                    .color(t.fg)
                    .caret(t.fg, t.select)
                    .placeholder("在对话中查找", t.mute)
                    .label("在对话中查找")
                    .on_edit_opt(|s: &mut Ui| s.find.as_mut().map(|f| &mut f.text))
                    .on_input_change(|s: &mut Ui, tx| s.find_changed(tx))
                    .on_input_key(|s: &mut Ui, k, tx| match k.key {
                        Key::Escape => {
                            s.close_find(tx);
                            true
                        }
                        // The latest is on first: Enter goes back from it.
                        Key::Enter => {
                            s.find_next(!k.mods.shift, tx);
                            true
                        }
                        _ => false,
                    }),
            )
            .child(text(count).font(SMALL).color(t.mute).pr(6.0))
            .child(tool(t, "find-up", &icons::ABOVE, "上一个", false).on_press(|s: &mut Ui, tx: &mut Tx| s.find_next(true, tx)))
            .child(tool(t, "find-down", &icons::DOWN, "下一个", false).on_press(|s: &mut Ui, tx: &mut Tx| s.find_next(false, tx)))
            .child(tool(t, "find-close", &icons::CLOSE, "关闭", false).on_press(|s: &mut Ui, tx: &mut Tx| s.close_find(tx))),
    )
}
