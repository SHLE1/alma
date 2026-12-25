//! Which changes the panel shows, and a comment written on some of their
//! lines. Both work as T3 Code's do.

use rune::{Drag, Phase};
use serde::Deserialize;

use super::*;
use crate::notes::Note;

/// What the changes panel shows the changes of: `of` as alma-core takes it,
/// "" for what is not committed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub of: String,
    /// The message or commit it is named for, "" for the ones there always are.
    pub text: String,
}

impl Span {
    pub fn new(of: &str) -> Span {
        Span { of: of.into(), text: String::new() }
    }

    pub fn name(&self) -> &str {
        match self.of.as_str() {
            "" => "未提交",
            "branch" => "分支改动",
            "turn" => "最近一轮",
            _ => &self.text,
        }
    }
}

/// GET /api/git/spans, the latest first.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Spans {
    pub turns: Vec<Past>,
    pub commits: Vec<Past>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Past {
    pub id: String,
    pub text: String,
    pub at: f64,
}

/// A comment being written on lines `from` to `to` of what is shown of a
/// file: its diff, or in the files panel the file.
#[derive(Debug, Default)]
pub struct Remark {
    pub path: String,
    pub file: bool,
    pub from: usize,
    pub to: usize,
    /// The line the choice began at.
    pub anchor: usize,
    /// The pointer is still choosing.
    pub held: bool,
    pub text: TextEdit,
}

impl Remark {
    pub fn on(&self, path: &str, file: bool) -> bool {
        self.path == path && self.file == file
    }

    pub fn has(&self, i: usize) -> bool {
        (self.from..=self.to).contains(&i)
    }

    fn reach(&mut self, i: usize) {
        (self.from, self.to) = (self.anchor.min(i), self.anchor.max(i));
    }
}

/// Each line of a diff by its number in the file: the new one, or for a
/// line taken out the old one, negative. 0 for what is not a line of it.
pub fn numbers(lines: &[String]) -> Vec<i64> {
    let (mut old, mut new) = (0, 0);
    let mut step = |l: &String| match l.as_bytes().first() {
        Some(b'@') => {
            let mut at = l.split([' ', ',']).filter_map(|w| w.strip_prefix(['-', '+'])?.parse::<i64>().ok());
            (old, new) = (at.next().unwrap_or(1), at.next().unwrap_or(1));
            0
        }
        Some(b'-') => {
            old += 1;
            1 - old
        }
        Some(b'+') => {
            new += 1;
            new - 1
        }
        Some(b'\\') => 0,
        _ => {
            old += 1;
            new += 1;
            new - 1
        }
    };
    lines.iter().map(&mut step).collect()
}

/// The lines a comment is on, as the agent and the person read them.
fn said_lines(at: &[i64]) -> String {
    let span = |v: Vec<i64>| match (v.first(), v.last()) {
        (Some(a), Some(b)) if a == b => a.to_string(),
        (Some(a), Some(b)) => format!("{a}-{b}"),
        _ => String::new(),
    };
    let new = span(at.iter().copied().filter(|n| *n > 0).collect());
    if new.is_empty() { format!("旧 {}", span(at.iter().map(|n| n.abs()).filter(|n| *n > 0).collect())) } else { new }
}

/// As far from `from` towards `to` as the lines are of one hunk.
fn within(at: &[i64], from: usize, to: usize) -> usize {
    let ok = |i: &usize| at.get(*i).is_some_and(|n| *n != 0);
    if to >= from { (from..=to).take_while(ok).last() } else { (to..=from).rev().take_while(ok).last() }.unwrap_or(from)
}

impl Ui {
    pub fn span_menu(&mut self) {
        self.menu = if self.menu == Some(Menu::Span) { None } else { Some(Menu::Span) };
    }

    pub fn pick_span(&mut self, span: Span) {
        self.menu = None;
        if self.git.span == span {
            return;
        }
        self.git.span = span;
        self.git.skip.clear();
        self.git.remark = None;
        let Some(Panel::Changes { of, open }) = &mut self.panel else { return };
        (*of, *open) = (None, None);
        self.load_changes();
    }

    pub(super) fn load_spans(&self) {
        let Some(l) = &self.link else { return };
        let pane = self.sel.clone();
        l.get(format!("/api/git/spans?pane={}", enc(&pane)), move |s, r, _| {
            if let (true, Some(v)) = (s.sel == pane, r.ok().and_then(read)) {
                s.git.spans = v;
            }
        });
    }

    /// The shown lines `r` is on, each by its number: see `numbers`.
    fn remarked(&self, r: &Remark) -> Option<(Vec<i64>, &[String])> {
        match &self.panel {
            Some(Panel::Changes { open: Some((p, d)), .. }) if r.on(p, false) => d.lines.as_deref().map(|l| (numbers(l), l)),
            Some(Panel::Files { file: Some((p, Some(f))), .. }) if r.on(p, true) => Some(((1..=f.lines.len() as i64).collect(), &f.lines[..])),
            _ => None,
        }
    }

    /// The pointer on the number of line `i`: a press takes the line, a drag
    /// or a press with shift the ones to there.
    pub fn choose_lines(&mut self, path: &str, file: bool, i: usize, d: &Drag, tx: &mut Tx) {
        match d.phase {
            Phase::Down => {
                let shift = d.press_mods.shift;
                match &mut self.git.remark {
                    Some(r) if r.on(path, file) && shift => {}
                    Some(r) if r.on(path, file) => (r.from, r.to, r.anchor) = (i, i, i),
                    r => *r = Some(Remark { path: path.into(), file, from: i, to: i, anchor: i, ..Remark::default() }),
                }
                if let Some(r) = &mut self.git.remark {
                    r.held = true;
                }
                self.git.rows.clear();
                if shift {
                    self.reach(i);
                }
            }
            Phase::Move => {
                let y = d.window[1];
                let at = self.git.rows.iter().find(|(_, [_, top, _, h])| (*top..top + h).contains(&y)).map(|r| *r.0);
                if let Some(i) = at {
                    self.reach(i);
                }
            }
            Phase::Up => {
                self.git.rows.clear();
                if let Some(r) = &mut self.git.remark {
                    r.held = false;
                    tx.focus_when_shown("remark", false);
                }
            }
        }
    }

    fn reach(&mut self, i: usize) {
        let Some(r) = &self.git.remark else { return };
        let Some((at, _)) = self.remarked(r) else { return };
        let to = within(&at, r.anchor, i);
        if let Some(r) = &mut self.git.remark {
            r.reach(to);
        }
    }

    pub fn drop_remark(&mut self) {
        self.git.remark = None;
    }

    pub fn remark_key(&mut self, k: &KeyEvent, tx: &mut Tx) -> bool {
        match k.key {
            Key::Escape => self.drop_remark(),
            Key::Enter if k.mods.cmd || k.mods.ctrl => self.add_remark(tx),
            _ => return false,
        }
        true
    }

    /// Hands the comment to the composer, to go with the next message.
    pub fn add_remark(&mut self, tx: &mut Tx) {
        let Some(note) = self.remark_note() else { return };
        self.git.remark = None;
        self.add_note(note, tx);
    }

    fn remark_note(&self) -> Option<Note> {
        let r = self.git.remark.as_ref()?;
        let words = r.text.text.trim();
        let (at, lines) = self.remarked(r)?;
        let (at, text) = (at.get(r.from..=r.to)?, lines.get(r.from..=r.to)?);
        if words.is_empty() {
            return None;
        }
        let mut said = said_lines(at);
        // Its numbers are those of that commit, not of the file as it is.
        if let Some(id) = self.git.span.of.strip_prefix("commit:").filter(|_| !r.file) {
            said = format!("{said} @ {}", id.get(..7).unwrap_or(id));
        }
        Some(Note { file: r.path.clone(), lines: said, text: text.join("\n"), words: words.into() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff() -> Vec<String> {
        ["@@ -10,4 +10,5 @@ func Error(", " a", "-b", "+c", "+d", " e", "@@ -30 +31,2 @@", "+x", " y"].map(String::from).to_vec()
    }

    fn on(from: usize, to: usize) -> Ui {
        let mut u = Ui::default();
        u.panel = Some(Panel::Changes { of: None, open: Some(("a.go".into(), Diff { lines: Some(diff()), truncated: false })) });
        u.git.remark = Some(Remark { path: "a.go".into(), from, to, anchor: from, text: TextEdit::new(" 为什么 "), ..Remark::default() });
        u
    }

    #[test]
    fn lines_are_numbered_as_in_the_file() {
        assert_eq!(numbers(&diff()), [0, 10, -11, 11, 12, 13, 0, 31, 32]);
        assert_eq!(numbers(&["@@ -0,0 +1 @@".into(), "+x".into(), "\\ No newline at end of file".into()]), [0, 1, 0]);
    }

    #[test]
    fn a_comment_says_its_lines() {
        let note = |from, to| on(from, to).remark_note().map(|n| (n.lines, n.text, n.words)).unwrap();
        assert_eq!(note(1, 4), ("10-12".into(), " a\n-b\n+c\n+d".into(), "为什么".into()));
        assert_eq!(note(2, 2).0, "旧 11");
        assert_eq!(note(3, 3).0, "11");
        let mut u = on(3, 3);
        u.git.span = Span { of: "commit:0123456789".into(), text: "x".into() };
        assert_eq!(u.remark_note().unwrap().lines, "11 @ 0123456");
        u.git.remark.as_mut().unwrap().text = TextEdit::new("  ");
        assert!(u.remark_note().is_none());
    }

    #[test]
    fn a_choice_stays_in_its_hunk() {
        let chosen = |from, to| {
            let mut u = on(from, from);
            u.reach(to);
            u.git.remark.map(|r| (r.from, r.to)).unwrap()
        };
        assert_eq!(chosen(2, 4), (2, 4));
        assert_eq!(chosen(4, 2), (2, 4));
        assert_eq!(chosen(3, 8), (3, 5));
        assert_eq!(chosen(8, 1), (7, 8));
    }

    #[test]
    fn another_span_starts_over() {
        let mut u = on(3, 3);
        u.git.skip.insert("a.go".into());
        u.pick_span(Span::new("branch"));
        assert!(u.git.remark.is_none() && u.git.skip.is_empty());
        assert!(matches!(&u.panel, Some(Panel::Changes { of: None, open: None })));
    }
}
