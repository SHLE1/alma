//! A diff's lines, wherever one is shown.

use rune::{El, col, row, text};

use crate::theme::*;

/// Enough to read; the rest is the editor's.
const MOST: usize = 600;

pub fn view(t: &'static Theme, path: &str, lines: &[String]) -> El {
    let body = col().w_full().py(6.0).radius(8.0).fill(t.code).children(lines.iter().take(MOST).enumerate().map(|(i, l)| {
        let (c, tint) = match l.as_bytes().first() {
            Some(b'+') => (t.fg, Some(t.green)),
            Some(b'-') => (t.fg, Some(t.red)),
            Some(b'@') => (t.mute, None),
            _ => (t.sub, None),
        };
        let r = row().key(i.to_string()).w_full().px(10.0).child(if l.starts_with('@') { text(l.as_str()) } else { crate::code::line(path, l, 1, t.dark) }.font(CODE).color(c).grow(1.0).shrink().wrap().selectable(true));
        match tint {
            Some(c) => r.fill(rune::Color { a: 0.1, ..c }),
            None => r,
        }
    }));
    if lines.len() > MOST { body.child(row().px(10.0).child(text("…").font(CODE).color(t.mute))) } else { body }
}
