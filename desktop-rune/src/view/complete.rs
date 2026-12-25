//! The list over the composer while a name is typed.

use rune::{Align, El, ScrollSpec, Side, Tx, col, icon, row, text};

use crate::complete::Choice;
use crate::icons;
use crate::theme::*;
use crate::ui::{Ui, base};

pub fn view(s: &Ui, t: &'static Theme) -> Option<El> {
    if s.menu.is_some() {
        return None;
    }
    let (_, all) = s.choices()?;
    let at = s.complete.at.min(all.len() - 1);
    let list = col().w_full().px(5.0).children(all.iter().enumerate().map(|(i, c)| line(t, i, c, i == at)));
    Some(
        col()
            .key("choices")
            .anchored_fit("box", Side::Top, Align::Start, 6.0)
            .w_full()
            .py(5.0)
            .radius(12.0)
            .fill(t.card)
            .border(1.0, t.line)
            .shadow(8.0, 24.0, rune::Color { a: 0.16, ..rune::Color::srgb(0) })
            .role("listbox")
            .raise()
            .child(col().key("choice-list").w_full().max_h(306.0).min_h(0.0).shrink().scroll(ScrollSpec::default()).child(list)),
    )
}

fn line(t: &'static Theme, i: usize, c: &Choice, on: bool) -> El {
    let (mark, name, about) = match c {
        Choice::Command(c) => (if c.source == "skill" { &icons::SPARK } else { &icons::SLASH }, c.name.as_str(), if c.description.is_empty() { &c.hint } else { &c.description }.as_str()),
        Choice::Skill(c) => (&icons::SPARK, c.name.as_str(), c.description.as_str()),
        Choice::Subagent(c) => (&icons::BOT, c.name.as_str(), c.description.as_str()),
        Choice::File(p) => {
            let dir = p.trim_end_matches('/').rsplit_once('/').map_or("", |d| d.0);
            (if p.ends_with('/') { &icons::FOLDER } else { &icons::FILE }, base(p), dir)
        }
    };
    let e = row()
        .key(format!("choice-{i}"))
        .w_full()
        .h(34.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(8.0)
        .role("option")
        .on_hover_change(move |s: &mut Ui, over, _| {
            if over {
                s.complete.at = i;
            }
        })
        .child(icon(mark, 16.0).color(t.sub))
        .child(text(name.to_owned()).font(super::TextStyleExt::regular(13.0)).color(t.fg).max_w(300.0).truncate())
        .child(text(about.lines().next().unwrap_or_default().to_owned()).font(SMALL).color(t.mute).grow(1.0).shrink().truncate());
    let e = if on { e.fill(t.hover) } else { e };
    e.on_press(move |s: &mut Ui, tx: &mut Tx| s.choose(i, tx))
}
