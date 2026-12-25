//! The list over the composer while a name is typed (`crate::complete`).

use super::*;
use crate::complete::{Choice, Command, Sign, Typed, find, own, put, typed, written};

#[derive(Default)]
pub struct Complete {
    pub at: usize,
    /// The name being typed when the list was last looked at, and whether
    /// Esc closed the list for it.
    open: Option<(Sign, usize)>,
    closed: bool,
    pub commands: Vec<Command>,
    /// Codex's skills, Claude's subagents.
    mentions: Vec<Command>,
    pub files: Vec<String>,
    /// What the lists above were read for.
    of: String,
    asked: u64,
}

impl Ui {
    /// The agent the message is for.
    pub fn agent(&self) -> &str {
        if self.place == Place::New { &self.fresh.agent } else { self.current().map_or("", Pane::kind) }
    }

    /// The name being typed and what it could be.
    pub fn choices(&self) -> Option<(Typed, Vec<Choice>)> {
        let d = self.drafts.get(self.draft_key())?;
        let c = &self.complete;
        if d.is_composing() || d.anchor != d.focus {
            return None;
        }
        let agent = self.agent();
        let t = typed(&d.text, d.focus, agent)?;
        if c.closed && c.open == Some((t.sign, t.start)) {
            return None;
        }
        let q = t.query.as_str();
        let all: Vec<Choice> = match t.sign {
            Sign::Command => {
                let mut own = own(agent);
                own.retain(|o| !c.commands.iter().any(|x| x.name == o.name));
                let mut all: Vec<Choice> = find(own.iter().chain(&c.commands), q).into_iter().cloned().map(Choice::Command).collect();
                if agent == "codex" {
                    all.extend(find(&c.mentions, q).into_iter().cloned().map(Choice::Skill));
                }
                all
            }
            Sign::Skill => find(&c.mentions, q).into_iter().cloned().map(Choice::Skill).collect(),
            Sign::File => {
                let files = c.files.iter().cloned().map(Choice::File);
                let agents = if agent == "claude" { c.mentions.as_slice() } else { &[] };
                let short = q.strip_prefix("agent-").unwrap_or(q).to_lowercase();
                files.chain(find(agents, &short).into_iter().filter(|a| a.name.to_lowercase().contains(&short)).cloned().map(Choice::Subagent)).collect()
            }
        };
        (!all.is_empty()).then_some((t, all))
    }

    /// After every edit of the message.
    pub fn typing(&mut self) {
        let agent = self.agent().to_owned();
        let d = self.draft();
        let t = typed(&d.text, d.focus, &agent);
        let open = t.as_ref().map(|t| (t.sign, t.start));
        let fresh = open != self.complete.open;
        self.complete.at = 0;
        if fresh {
            self.complete.open = open;
            self.complete.closed = false;
        }
        let (Some(t), Some(l)) = (t, self.link.clone()) else { return };
        let pane = if self.place == Place::New { String::new() } else { self.sel.clone() };
        let cwd = if pane.is_empty() { self.workspace(&self.fresh.workspace).map_or("", |w| &w.folder).to_owned() } else { String::new() };
        let of = format!("{agent}\n{pane}\n{cwd}");
        let c = &mut self.complete;
        if c.of != of {
            *c = Complete { open, of: of.clone(), asked: c.asked, ..Complete::default() };
        }
        let place = format!("pane={}&cwd={}", enc(&pane), enc(&cwd));
        if fresh {
            // Commands are files: read again each time a list opens.
            for mentions in [false, true] {
                let kind = if mentions { "&kind=mentions" } else { "" };
                let of = of.clone();
                l.get(format!("/api/herdr/commands?{place}&agent={agent}{kind}"), move |s, r, _| {
                    if let (Ok(v), true) = (r, s.complete.of == of) {
                        let all = read_list(v.get("commands"));
                        *(if mentions { &mut s.complete.mentions } else { &mut s.complete.commands }) = all;
                    }
                });
            }
        }
        if t.sign == Sign::File {
            self.complete.asked += 1;
            let n = self.complete.asked;
            let place = if pane.is_empty() { format!("cwd={}", enc(&cwd)) } else { format!("pane={}", enc(&pane)) };
            l.get(format!("/api/files/search?{place}&q={}", enc(&t.query)), move |s, r, _| {
                if let (Ok(v), true) = (r, s.complete.asked == n) {
                    s.complete.files = read_list(v.get("files"));
                }
            });
        }
    }

    pub fn choose(&mut self, i: usize, tx: &mut Tx) {
        let Some((t, all)) = self.choices() else { return };
        let Some(c) = all.get(i) else { return };
        let what = written(c, self.agent());
        let d = self.draft();
        let (text, caret) = put(&d.text, &t, &what);
        d.replace_text_recorded(text);
        d.set_caret(caret);
        self.complete.open = None;
        self.complete.at = 0;
        tx.focus("composer", false);
    }

    /// A key in the composer, before the text takes it.
    pub fn compose_key(&mut self, k: &KeyEvent, tx: &mut Tx) -> bool {
        let m = k.mods;
        let bare = !(m.shift || m.ctrl || m.alt || m.cmd);
        if bare && let Some((t, all)) = self.choices() {
            let at = self.complete.at.min(all.len() - 1);
            match k.key {
                Key::Up | Key::Down => {
                    let n = all.len();
                    self.complete.at = if k.key == Key::Down { (at + 1) % n } else { (at + n - 1) % n };
                    tx.scroll_into_view(format!("choice-{}", self.complete.at));
                    return true;
                }
                // A command typed out in full is sent, not looked up.
                Key::Enter if matches!(&all[at], Choice::Command(c) if c.name == t.query) => {}
                Key::Enter | Key::Tab => {
                    self.choose(at, tx);
                    return true;
                }
                Key::Escape => {
                    self.complete.closed = true;
                    return true;
                }
                _ => {}
            }
        }
        match k.key {
            Key::Tab if !m.shift => self.take_suggestion(tx),
            Key::Escape => self.leave_edit(tx),
            Key::Up if m.alt => self.edit_last(tx),
            Key::Enter if m.cmd && m.shift => self.send_first(),
            _ => false,
        }
    }
}
