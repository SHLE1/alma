//! Settings: only what there is to see or do.

use rune::{El, ScrollSpec, col, icon, row, text};

use super::{BAR, button, rule, side_button};
use crate::icons;
use crate::model::agent_name;
use crate::theme::*;
use crate::ui::{Online, Ui};

pub fn view(s: &Ui, t: &'static Theme, lead: f32) -> El {
    let agents = ["claude", "codex", "pi"].into_iter().map(|a| {
        let have = s.installed.iter().any(|i| i == a);
        line(t, Some(a), agent_name(a), text(if have { "已安装" } else { "未安装" }).font(SMALL).color(t.mute))
    });
    let core = match &s.online {
        Online::On => text("运行中").font(SMALL).color(t.mute),
        Online::Starting => text("启动中").font(SMALL).color(t.mute),
        Online::Off(_) => button(t, "install-core", "安装", false).on_press(Ui::install_core),
    };
    let mut body = col().w_full().max_w(640.0).gap(26.0).child(group(t, "Agent", agents)).child(group(t, "后台", [line(t, None, "Herdr Core", core)]));
    body = body.children(super::composer::error(s, t));
    col()
        .child(row().w_full().h(BAR).pl(lead + 20.0).gap(8.0).center_y().window_drag().children(side_button(s, t)).child(text("设置").font(STRONG).color(t.fg)))
        .child(col().key("settings-body").w_full().grow(1.0).min_h(0.0).px(20.0).py(20.0).scroll(ScrollSpec::default()).child(body))
}

fn group(t: &'static Theme, name: &'static str, lines: impl IntoIterator<Item = El>) -> El {
    let mut e = col().w_full().child(text(name).font(LABEL).color(t.mute).mb(4.0));
    for (i, l) in lines.into_iter().enumerate() {
        if i > 0 {
            e = e.child(rule(t));
        }
        e = e.child(l);
    }
    e
}

fn line(t: &'static Theme, agent: Option<&str>, name: &str, right: El) -> El {
    let mut e = row().w_full().min_h(52.0).gap(12.0).center_y();
    if let Some(a) = agent {
        e = e.child(icon(icons::agent(a), 20.0).color(t.sub));
    }
    e.child(text(name).font(BODY).color(t.fg).grow(1.0)).child(right)
}
