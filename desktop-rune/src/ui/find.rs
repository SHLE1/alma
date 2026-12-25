//! Finding words in the open conversation, and opening the files it names.

use rune_kit_core::{Case, markdown};

use super::*;
use crate::chat::{Body, Row};

#[derive(Debug, Default)]
pub struct Find {
    pub text: TextEdit,
    /// Which match is on now.
    pub at: usize,
}

/// Where `q` is in a row, as ranges of its source.
pub fn matches(r: &Row, q: &str) -> Vec<Vec<std::ops::Range<usize>>> {
    match &r.body {
        Body::User { text, .. } => plain(text, q).into_iter().map(|r| vec![r]).collect(),
        Body::Text { text, .. } => markdown::find(text, q, Case::Insensitive),
        _ => vec![],
    }
}

fn plain(text: &str, q: &str) -> Vec<std::ops::Range<usize>> {
    let q: Vec<char> = q.chars().flat_map(char::to_lowercase).collect();
    let all: Vec<(usize, char)> = text.char_indices().flat_map(|(i, c)| c.to_lowercase().map(move |c| (i, c))).collect();
    let (mut out, mut i) = (vec![], 0);
    while !q.is_empty() && i + q.len() <= all.len() {
        if all[i..i + q.len()].iter().map(|x| x.1).eq(q.iter().copied()) {
            let last = all[i + q.len() - 1].0;
            out.push(all[i].0..last + text[last..].chars().next().map_or(0, char::len_utf8));
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

impl Ui {
    pub fn open_find(&mut self, tx: &mut Tx) {
        if self.place != Place::Chat {
            return;
        }
        self.find.get_or_insert_default();
        self.older_for_find();
        tx.focus_when_shown("find-text", true);
    }

    pub fn close_find(&mut self, tx: &mut Tx) {
        self.find = None;
        tx.focus("composer", false);
    }

    /// The words looked for, once there are some.
    pub fn sought(&self) -> &str {
        self.find.as_ref().map_or("", |f| f.text.text.trim())
    }

    /// Every match: the row it is in, and which of the row's it is.
    pub fn hits(&self) -> Vec<(usize, usize)> {
        let q = self.sought();
        if q.is_empty() {
            return vec![];
        }
        self.chat.rows.iter().enumerate().flat_map(|(i, r)| (0..matches(r, q).len()).map(move |n| (i, n))).collect()
    }

    /// A new word starts from the latest match, where the reader is.
    pub fn find_changed(&mut self, tx: &mut Tx) {
        let n = self.hits().len();
        if let Some(f) = &mut self.find {
            f.at = n.saturating_sub(1);
        }
        self.show_hit(tx);
    }

    pub fn find_next(&mut self, back: bool, tx: &mut Tx) {
        let n = self.hits().len();
        let Some(f) = self.find.as_mut().filter(|_| n > 0) else { return };
        f.at = if back { (f.at + n - 1) % n } else { (f.at + 1) % n };
        self.show_hit(tx);
    }

    fn show_hit(&mut self, tx: &mut Tx) {
        let hit = self.find.as_ref().and_then(|f| self.hits().get(f.at).copied());
        let Some(key) = hit.map(|(i, _)| self.chat.rows[i].key.clone()) else { return };
        tx.release_stick_bottom("chat");
        tx.scroll_center_highlight_unless_visible_in_instant("chat", key, "find-now");
    }

    /// The whole conversation is searched: what isn't here yet is fetched. The
    /// match that is on stays on as older ones come in before it.
    pub fn older_for_find(&mut self) {
        if self.find.is_some() {
            self.older();
        }
    }

    pub fn keep_hit(&mut self, before: usize) {
        let now = self.hits().len();
        if let Some(f) = self.find.as_mut().filter(|_| before > 0) {
            f.at += now.saturating_sub(before);
        } else if let Some(f) = &mut self.find {
            f.at = now.saturating_sub(1);
        }
    }

    /// A link in a reply: a page in the browser, a file of the project beside
    /// the conversation, any other file where it lies.
    pub fn follow(&mut self, url: &str, tx: &mut Tx) {
        if url.starts_with("https://") || url.starts_with("http://") {
            let _ = tx.open_url(url);
            return;
        }
        let Some(path) = file_of(url) else { return };
        let cwd = self.current().map(|p| p.cwd.clone()).unwrap_or_default();
        match path.strip_prefix(cwd.trim_end_matches('/')).filter(|r| !cwd.is_empty() && r.starts_with('/')) {
            Some(r) => self.show_file(r.trim_start_matches('/')),
            None if path.starts_with('/') => {
                let _ = tx.reveal_path(&path);
            }
            None => self.show_file(path.trim_start_matches("./")),
        }
    }

    fn show_file(&mut self, path: &str) {
        if !matches!(self.panel, Some(Panel::Files { .. })) {
            self.panel = None;
            self.toggle_files();
        }
        self.open_file(Some(path));
    }
}

/// The path in a link such as `src/a.rs:12`, `file:///a/b.rs#L3`.
fn file_of(url: &str) -> Option<String> {
    let p = url.strip_prefix("file://").unwrap_or(url);
    if p.starts_with('#') || p.split_once(':').is_some_and(|(s, r)| r.starts_with("//") || s == "mailto") {
        return None;
    }
    let mut p = p.split('#').next().unwrap_or_default();
    while let Some((a, b)) = p.rsplit_once(':').filter(|(_, b)| !b.is_empty() && b.bytes().all(|c| c.is_ascii_digit() || c == b'-')) {
        let _ = b;
        p = a;
    }
    (!p.is_empty()).then(|| unescape(p))
}

fn unescape(p: &str) -> String {
    let (b, mut out, mut i) = (p.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| p.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_whatever_their_case() {
        assert_eq!(plain("Ab 中文 ab", "aB"), [0..2, 10..12]);
        assert_eq!(plain("中文中文", "中文"), [0..6, 6..12]);
        assert!(plain("a", "").is_empty());
    }

    #[test]
    fn a_link_names_a_file_with_or_without_a_line() {
        for (url, file) in [("src/a.rs:12", "src/a.rs"), ("src/a.rs:12:3", "src/a.rs"), ("/x/a%20b.rs#L3", "/x/a b.rs"), ("file:///x/a.rs", "/x/a.rs"), ("a.rs:1-4", "a.rs")] {
            assert_eq!(file_of(url).as_deref(), Some(file));
        }
        for url in ["#top", "mailto:a@b.c", "vscode://file/x"] {
            assert_eq!(file_of(url), None);
        }
    }
}
