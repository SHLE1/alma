//! A diff's lines, wherever one is shown.

use rune::{El, col, row, text};

use crate::theme::*;
use crate::ui::Ui;

/// Enough to read; the rest is the editor's.
const MOST: usize = 600;

/// `on` is the panel's, whose lines can be commented on.
pub fn view(t: &'static Theme, path: &str, lines: &[String], on: Option<&Ui>) -> El {
    let at = if on.is_some() { crate::ui::numbers(lines) } else { vec![] };
    let body = col().w_full().py(6.0).radius(10.0).continuous_corners().clip_rounded(10.0).fill(t.code).border(1.0, t.line).children(lines.iter().take(MOST).enumerate().map(|(i, l)| {
        let (c, tint) = match l.as_bytes().first() {
            Some(b'+') => (t.fg, Some(t.added)),
            Some(b'-') => (t.fg, Some(t.removed)),
            Some(b'@') => (t.mute, None),
            _ => (t.sub, None),
        };
        let code = (if l.starts_with('@') { text(l.as_str()) } else { crate::code::line(path, l, 1, t.dark) }).font(CODE).color(c).grow(1.0).shrink().wrap().selectable(true);
        let r = match on {
            Some(s) => super::remark::line(s, t, path, false, i, at[i], code).pr(10.0),
            None => row().w_full().px(10.0).child(code),
        };
        let r = match tint {
            // The lines chosen are filled already.
            Some(c) if !on.is_some_and(|s| s.git.remark.as_ref().is_some_and(|m| m.on(path, false) && m.has(i))) => r.fill(c),
            _ => r,
        };
        col().key(i.to_string()).w_full().child(r).children(on.and_then(|s| super::remark::write(s, t, path, false, i)))
    }));
    if lines.len() > MOST { body.child(row().px(10.0).child(text("…").font(CODE).color(t.mute))) } else { body }
}
