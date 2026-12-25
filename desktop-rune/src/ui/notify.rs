//! Telling the person, in another app or another session, that an agent
//! finished or waits for them.

use std::sync::atomic::{AtomicBool, Ordering};

use rune::AppHandle;
use rune_notify::Notification;

use super::*;

/// Whether the window has the keyboard.
static FOCUSED: AtomicBool = AtomicBool::new(true);

pub fn focused(on: bool) {
    FOCUSED.store(on, Ordering::Relaxed);
}

/// Has a click on a notification open its session.
pub fn listen(app: AppHandle<Ui>) {
    rune_notify::on_click(move |c| {
        let Some(pane) = c.get("pane").map(str::to_owned) else { return };
        app.activate(c.activation_token().unwrap_or_default());
        app.update(move |s, tx| {
            if s.pane(&pane).is_some() {
                s.open(&pane, tx);
            }
        });
    });
}

impl Ui {
    /// What to say of each session that `next` has finished or stopped to ask.
    fn news<'a>(&self, next: &'a Snapshot, focused: bool) -> Vec<(&'a Pane, &'static str)> {
        if self.prefs.notify == "off" {
            return Vec::new();
        }
        let quiet = |p: &Pane| self.set.muted.contains(&p.workspace_id) || self.muted_tabs.contains(&p.tab_id) || focused && self.current().is_some_and(|c| c.pane_id == p.pane_id);
        next.panes
            .iter()
            .filter(|p| !p.kind().is_empty() && !self.coming(p) && !quiet(p))
            .filter_map(|p| {
                let was = self.pane(&p.pane_id)?.agent_status;
                let what = match p.agent_status {
                    AgentStatus::Blocked if was != AgentStatus::Blocked => match p.blocked_kind.as_str() {
                        "approve" => "待批准",
                        "usage_limit" => "额度用完",
                        "disconnected" => "已断开",
                        _ => "待输入",
                    },
                    // A thread's end is its lead's to hear of.
                    AgentStatus::Done if was == AgentStatus::Working && p.parent_pane_id.is_empty() => "完成",
                    _ => return None,
                };
                Some((p, what))
            })
            .collect()
    }

    pub(super) fn announce(&self, next: &Snapshot) {
        if self.link.is_none() {
            return;
        }
        let sound = self.prefs.notify == "sound";
        for (p, what) in self.news(next, FOCUSED.load(Ordering::Relaxed)) {
            let n = Notification::new(format!("pane-{}", p.pane_id), p.title()).body(what).info("pane", p.pane_id.clone()).sound(sound);
            rune_notify::post(&n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(panes: &[(&str, AgentStatus, &str)]) -> Snapshot {
        let panes = panes.iter().map(|(id, st, parent)| Pane {
            pane_id: (*id).into(),
            workspace_id: format!("w{id}"),
            agent: "claude".into(),
            agent_status: *st,
            parent_pane_id: (*parent).into(),
            ..Pane::default()
        });
        Snapshot { panes: panes.collect(), ..Snapshot::default() }
    }

    #[test]
    fn only_news_is_told() {
        use AgentStatus::*;
        let mut u = Ui { snap: snap(&[("a", Working, ""), ("b", Working, ""), ("c", Done, ""), ("d", Working, "a"), ("e", Working, "a")]), ..Ui::default() };
        let next = snap(&[("a", Done, ""), ("b", Blocked, ""), ("c", Done, ""), ("d", Done, "a"), ("e", Blocked, "a"), ("new", Done, "")]);
        let told = |u: &Ui, focused| u.news(&next, focused).iter().map(|(p, w)| format!("{} {w}", p.pane_id)).collect::<Vec<_>>();
        assert_eq!(told(&u, true), ["a 完成", "b 待输入", "e 待输入"]);

        u.place = Place::Chat;
        u.sel = "a".into();
        assert_eq!(told(&u, true), ["b 待输入", "e 待输入"], "the open session is being looked at");
        assert_eq!(told(&u, false).len(), 3, "not from another app");

        u.set.muted.push("wb".into());
        assert_eq!(told(&u, true), ["e 待输入"]);
        u.prefs.notify = "off".into();
        assert!(told(&u, false).is_empty());
    }
}
