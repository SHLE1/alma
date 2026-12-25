//! The agent's own screen.

use rune::{Cx, El, col, el, grid, row, text};

use crate::ansi;
use crate::theme::*;
use crate::ui::{TERM_LINE, TERM_SIZE, Ui};

const PAD: f32 = 12.0;

pub fn view(s: &Ui, cx: &mut Cx<Ui>, t: &'static Theme) -> El {
    // A cell is as wide as the font makes it: ten of them, laid out unseen.
    let probe = text("0000000000").key("cell").font(ansi::font(TERM_SIZE, TERM_LINE)).absolute(0.0, 0.0).opacity(0.0);
    let cell = cx.layout_size("cell").map_or(0.0, |[w, _]| w / 10.0);
    let term = &s.term;
    let mut area = col()
        .key("term")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(PAD)
        .py(PAD)
        .fill(TERM.bg)
        .focusable(true)
        .on_key(|s: &mut Ui, k, _| s.term_key(k))
        .on_drop_files(|s: &mut Ui, files, _| {
            let paths: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
            s.term_paths(&paths);
        })
        .child(probe);
    if cell > 0.0 {
        area = area.on_layout(move |s: &mut Ui, [_, _, w, h]| s.term_room(w - 2.0 * PAD, h - 2.0 * PAD, cell));
        if !term.rows.is_empty() {
            let mut g = grid(term.cols, cell, TERM_LINE, term.rows.clone()).key("cells").selectable(true);
            if let Some((c, r)) = term.cursor {
                g = g.grid_caret(c, r).ime_cursor().ime_option_as_alt(true);
                area = area.child(el().key("cursor").absolute(PAD + f32::from(c) * cell, PAD + f32::from(r) * TERM_LINE).size(cell, TERM_LINE).fill(TERM.fg).opacity(0.45));
            }
            area = area.child(g);
        }
    }
    if term.closed {
        area = area.child(row().key("over").pt(8.0).child(text("已结束").font(SMALL).color(t.mute)));
    }
    area
}
