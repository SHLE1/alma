//! The model and how hard it thinks, chosen in one place, as T3 Code has it.

use rune::{Align, El, ScrollSpec, Side, col, icon, row, text};

use super::{TextStyleExt, menu};
use crate::agents::{effort_name, model_name};
use crate::icons;
use crate::model::agent_name;
use crate::theme::*;
use crate::ui::{Place, Ui};

/// What the composer's chip says: "Opus 5.6 高", beside the agent's mark.
pub fn name(s: &Ui) -> String {
    let on = s.on();
    let model = match s.models.find(&on.model) {
        // Its alias says less than what is known to run.
        Some(m) if !m.label.is_empty() && !on.model.starts_with("claude-") => m.label.clone(),
        _ if on.model.is_empty() => agent_name(s.agent()).to_owned(),
        _ => model_name(&on.model),
    };
    if on.effort.is_empty() { model } else { format!("{model} {}", effort_name(&on.effort)) }
}

pub fn picker(s: &Ui, t: &'static Theme) -> El {
    let on = s.on();
    let now = s.models.find(&on.model).map(|m| m.id.as_str());
    let models = s.models.list.iter().map(|m| {
        let id = m.id.clone();
        let name = if m.label.is_empty() { model_name(&m.id) } else { m.label.clone() };
        choice(t, format!("model-{id}"), &name, now == Some(m.id.as_str())).on_press(move |s: &mut Ui| s.set_model(&id))
    });
    // Without a list there is still the one it runs.
    let only = (s.models.list.is_empty() && !on.model.is_empty()).then(|| choice(t, "model-only".into(), &model_name(&on.model), true));
    let levels = s.models.levels(&on.model);
    let agents = if s.place == Place::New && s.installed.len() > 1 { s.installed.as_slice() } else { &[] };
    let rail = (!agents.is_empty()).then(|| {
        col().key("agents").gap(2.0).children(agents.iter().map(|a| {
            let pick = a.clone();
            let on = *a == s.fresh.agent;
            let e = row().key(format!("use-{a}")).size(36.0, 32.0).radius(8.0).center().label(agent_name(a).to_owned()).role("menuitemradio");
            let e = if on { e.fill(t.fill) } else { e.hover(t.hover).press(t.hover) };
            e.child(icons::logo(t, a, 18.0)).on_press(move |s: &mut Ui| s.use_agent(&pick))
        }))
    });
    let edge = || col().w(1.0).mx(5.0).self_stretch().fill(t.line);
    // One size for every agent, so that the marks stay under the pointer.
    let mut cols = row().w_full();
    if let Some(r) = rail {
        cols = cols.h(256.0).child(r).child(edge());
    }
    cols = cols.child(col().key("models").grow(1.0).shrink().max_h(320.0).scroll(ScrollSpec::default()).children(models).children(only));
    if !levels.is_empty() {
        cols = cols.child(edge()).child(col().key("levels").w(92.0).children(levels.iter().map(|l| {
            let level = l.clone();
            choice(t, format!("level-{l}"), effort_name(l), *l == on.effort).on_press(move |s: &mut Ui| s.set_effort(&level))
        })));
    }
    let mut m = menu(t, "model", Side::Top, Align::End, if !agents.is_empty() { 360.0 } else if levels.is_empty() { 220.0 } else { 320.0 }).child(cols);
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
    if on { e.child(icon(&icons::CHECK, 14.0).color(t.blue)) } else { e }
}
