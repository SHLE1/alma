//! Over the composer: what the agent has to do, and what stops it.

use rune::{El, LocalTime, col, icon, row, text};

use crate::icons;
use crate::model::agent_name;
use crate::theme::*;
use crate::ui::Ui;

pub fn rows(s: &Ui, t: &'static Theme) -> Vec<El> {
    let Some(p) = s.current() else { return vec![] };
    let mut out = Vec::new();
    if let Some(g) = &p.disconnected {
        let who = if g.agent.is_empty() { p.kind() } else { &g.agent };
        out.push(line(t, "gone", &format!("{} 已退出", agent_name(who))).child(act(t, "restart", "重新打开").on_press(Ui::restart)));
    } else if let Some(r) = &p.scheduled_resume {
        out.push(line(t, "resume", &format!("额度用完，{} 继续", clock(r.send_at))).child(act(t, "stay", "取消").on_press(Ui::dont_resume)));
    } else if let Some(u) = &p.usage_limit {
        let back = if u.reset_at > 0.0 { clock(u.reset_at) } else { u.reset_text.clone() };
        let e = line(t, "limit", &if back.is_empty() { "额度用完".into() } else { format!("额度用完，{back} 恢复") });
        out.push(if u.reset_at > 0.0 { e.child(act(t, "later", "恢复后继续").on_press(Ui::resume_later)) } else { e });
    }
    out.extend(todos(s, t));
    out
}

/// "14:30", with the day when it isn't today.
fn clock(ms: f64) -> String {
    let at = LocalTime::at(ms as i64);
    let now = LocalTime::at(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as i64);
    let time = format!("{:02}:{:02}", at.hour, at.minute);
    if (at.year, at.month, at.day) == (now.year, now.month, now.day) { time } else { format!("{} 月 {} 日 {time}", at.month, at.day) }
}

fn line(t: &'static Theme, key: &'static str, what: &str) -> El {
    row().key(key).w_full().h(38.0).pl(14.0).pr(6.0).gap(8.0).center_y().radius(12.0).continuous_corners().fill(t.tray).border(1.0, t.line).child(text(what).font(BODY).color(t.sub).grow(1.0).shrink().truncate())
}

fn act(t: &'static Theme, key: &'static str, name: &'static str) -> El {
    row().key(key).h(26.0).px(10.0).center_y().radius(7.0).hover(t.hover).press(t.hover).child(text(name).font(super::TextStyleExt::medium(13.0)).color(t.fg))
}

/// The agent's own list: the one it is on, and all of it when opened.
fn todos(s: &Ui, t: &'static Theme) -> Option<El> {
    let all = &s.chat.todos;
    let done = all.iter().filter(|d| d.status == "completed").count();
    if done == all.len() {
        return None;
    }
    let now = all.iter().find(|d| d.status == "in_progress").or_else(|| all.iter().find(|d| d.status != "completed"))?;
    let name = if now.active_form.is_empty() { &now.content } else { &now.active_form };
    let mut e = col().key("todos").w_full().radius(12.0).continuous_corners().fill(t.tray).border(1.0, t.line).child(
        row()
            .key("head")
            .w_full()
            .h(38.0)
            .px(14.0)
            .gap(8.0)
            .center_y()
            .child(text(name.as_str()).font(BODY).color(t.sub).grow(1.0).shrink().truncate())
            .child(text(format!("{done}/{}", all.len())).font(SMALL).color(t.mute))
            .child(icon(&icons::RIGHT, 12.0).icon_rotation(if s.show_todos { std::f32::consts::FRAC_PI_2 } else { 0.0 }).color(t.mute))
            .on_press(|s: &mut Ui| s.show_todos = !s.show_todos),
    );
    if s.show_todos {
        e = e.child(col().w_full().px(14.0).pb(10.0).gap(6.0).children(all.iter().enumerate().map(|(i, d)| {
            let over = d.status == "completed";
            let mark = if over { icon(&icons::DONE, 16.0).color(t.green) } else if d.status == "in_progress" { super::alive(t.info, 14.0) } else { icon(&icons::DASH, 16.0).color(t.mute) };
            row().key(i.to_string()).w_full().gap(8.0).child(row().h(20.0).center_y().child(mark)).child(text(d.content.as_str()).font(BODY.lh(20.0)).color(if over { t.mute } else { t.fg }).grow(1.0).shrink().wrap())
        })));
    }
    Some(e)
}
