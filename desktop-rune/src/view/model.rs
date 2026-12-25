//! The model and how hard it thinks, chosen in one place, as T3 Code has it.

use rune::{Align, El, ScrollSpec, Side, col, icon, row, text};

use super::{TextStyleExt, menu};
use crate::agents::{effort_name, model_name};
use crate::icons;
use crate::theme::*;
use crate::ui::{Place, Ui};

/// What the composer's chip says: "Opus 5.6 · 高".
pub fn name(s: &Ui) -> String {
    let on = s.on();
    let model = match s.models.find(&on.model) {
        // Its alias says less than what is known to run.
        Some(m) if !m.label.is_empty() && !on.model.starts_with("claude-") => m.label.clone(),
        _ if on.model.is_empty() => "默认模型".into(),
        _ => model_name(&on.model),
    };
    if on.effort.is_empty() { model } else { format!("{model} · {}", effort_name(&on.effort)) }
}

pub fn picker(s: &Ui, t: &'static Theme) -> El {
    let on = s.on();
    let now = s.models.find(&on.model).map(|m| m.id.as_str());
    let models = s.models.list.iter().map(|m| {
        let id = m.id.clone();
        let name = if m.label.is_empty() { model_name(&m.id) } else { m.label.clone() };
        choice(t, format!("model-{id}"), &name, now == Some(m.id.as_str())).on_press(move |s: &mut Ui| s.set_model(&id))
    });
    let levels = s.models.levels(&on.model);
    let mut cols = row().w_full().child(col().key("models").grow(1.0).shrink().max_h(320.0).scroll(ScrollSpec::default()).children(models));
    if !levels.is_empty() {
        cols = cols.child(col().w(1.0).mx(5.0).self_stretch().fill(t.line)).child(col().key("levels").w(92.0).children(levels.iter().map(|l| {
            let level = l.clone();
            choice(t, format!("level-{l}"), effort_name(l), *l == on.effort).on_press(move |s: &mut Ui| s.set_effort(&level))
        })));
    }
    let mut m = menu(t, "model", Side::Top, Align::Start, if levels.is_empty() { 220.0 } else { 320.0 }).child(cols);
    if s.place != Place::New && s.chat.context > 0 {
        let used = format!("{}k", s.chat.context.div_ceil(1000));
        m = m.child(row().w_full().h(1.0).my(5.0).fill(t.line)).child(
            choice(t, "compact".into(), "压缩上下文", false).child(text(used).font(SMALL).color(t.mute)).on_press(Ui::compact),
        );
    }
    m
}

fn choice(t: &'static Theme, key: String, name: &str, on: bool) -> El {
    let e = row().key(key).w_full().h(32.0).px(10.0).gap(8.0).center_y().radius(8.0).hover(t.hover).press(t.hover).role("menuitemradio");
    let e = e.child(text(name).font(TextStyleExt::regular(13.0)).color(t.fg).grow(1.0).shrink().truncate());
    if on { e.child(icon(&icons::CHECK, 14.0).color(t.sub)) } else { e }
}
