//! What a subagent does, in the side panel: a conversation of its own.

use super::*;
use crate::model::Page;

/// A subagent the panel is open on.
#[derive(Debug, Default)]
pub struct Helper {
    /// The call that sent it out.
    pub tool: String,
    pub name: String,
    pub chat: Chat,
}

impl Ui {
    /// The conversation a row is in: the panel's or the session's.
    pub fn talk(&self, aside: bool) -> &Chat {
        match &self.panel {
            Some(Panel::Helper(h)) if aside => &h.chat,
            _ => &self.chat,
        }
    }

    pub fn toggle_row(&mut self, aside: bool, key: &str) {
        match &mut self.panel {
            Some(Panel::Helper(h)) if aside => h.chat.toggle(key),
            _ => self.chat.toggle(key),
        }
    }

    pub fn open_helper(&mut self, tool: &str, name: &str) {
        self.panel = Some(Panel::Helper(Helper { tool: tool.to_owned(), name: name.to_owned(), chat: Chat::new(&self.sel) }));
        self.read_helper(Duration::ZERO);
    }

    /// Reads it again and again while the panel is open on it: there is no
    /// socket for it, only its file.
    fn read_helper(&self, wait: Duration) {
        let (Some(l), Some(Panel::Helper(h))) = (&self.link, &self.panel) else { return };
        let (pane, tool) = (self.sel.clone(), h.tool.clone());
        l.get_after(wait, format!("/api/herdr/subagent?pane={}&tool={}&limit=200", enc(&pane), enc(&tool)), move |s, r, _| {
            let busy = s.pane(&pane).is_some_and(|p| p.agent_status == AgentStatus::Working);
            let same = s.sel == pane;
            let Some(Panel::Helper(h)) = &mut s.panel else { return };
            if !same || h.tool != tool {
                return;
            }
            match r.ok().filter(|v| v.get("page").is_some()) {
                Some(v) => {
                    let page = Page::read(&v);
                    if page.end != h.chat.end || page.items != h.chat.items {
                        h.chat.replace(page);
                    }
                }
                // Just sent out, it has no file yet.
                None => h.chat.fail(""),
            }
            s.read_helper(Duration::from_secs(if busy { 2 } else { 10 }));
        });
    }
}
