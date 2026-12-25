//! Settings: only what there is to see or do.

use rune::{El, ScrollSpec, col, icon, row, text};

use super::{BAR, button, side_button};
use crate::icons;
use crate::model::agent_name;
use crate::theme::*;
use crate::ui::{Online, Ui};

pub fn view(s: &Ui, t: &'static Theme, lead: f32) -> El {
    // What works says nothing: a word only where something is missing.
    let agents = ["claude", "codex", "pi"].into_iter().map(|a| {
        let have = s.installed.iter().any(|i| i == a);
        line(t, Some(a), agent_name(a), (!have).then(|| text("未安装").font(SMALL).color(t.mute)))
    });
    let core = match &s.online {
        Online::On => None,
        Online::Starting => Some(text("启动中").font(SMALL).color(t.mute)),
        Online::Off(_) => Some(button(t, "install-core", "安装", false).on_press(Ui::install_core)),
    };
    let mut body = col().w_full().max_w(640.0).gap(26.0).child(col().w_full().children(agents));
    body = body.children(core.map(|c| line(t, None, "Herdr Core", Some(c))));
    body = body.children(super::composer::error(s, t));
    col()
        .child(row().w_full().h(BAR).pl(lead + 20.0).gap(8.0).center_y().window_drag().children(side_button(s, t)).child(text("设置").font(STRONG).color(t.fg)))
        .child(col().key("settings-body").w_full().grow(1.0).min_h(0.0).px(20.0).py(20.0).scroll(ScrollSpec::default()).child(body))
}

fn line(t: &'static Theme, agent: Option<&str>, name: &str, right: Option<El>) -> El {
    let mut e = row().w_full().min_h(40.0).gap(12.0).center_y();
    if let Some(a) = agent {
        e = e.child(icon(icons::agent(a), 20.0).color(t.sub));
    }
    e.child(text(name).font(BODY).color(t.fg).grow(1.0)).children(right)
}
