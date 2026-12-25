//! Pictures going into a message: pasted, dropped or chosen. alma-core keeps
//! a copy, as what is pasted has no file and a chosen one may go.

use rune::{ClipboardContent, Image};

use super::*;
use crate::{net, notes, shots};

pub struct Shot {
    pub key: u64,
    /// None while alma-core is being given it.
    path: Option<String>,
    pub pic: Option<Image>,
}

impl Shot {
    pub fn ready(&self) -> bool {
        self.path.is_some()
    }
}

/// The words and pictures of one composer, and what they point at.
pub type Written = (TextEdit, Vec<Shot>, Vec<notes::Note>);

impl Ui {
    pub fn shots(&self) -> &[Shot] {
        self.shots.get(self.draft_key()).map_or(&[], Vec::as_slice)
    }

    pub fn paste_in(&mut self, c: &ClipboardContent, tx: &mut Tx) -> bool {
        if !c.files().is_empty() {
            self.add_files(c.files(), tx);
            return true;
        }
        // Text copied from a document can come with a picture of itself.
        let Some(i) = c.image().filter(|_| c.text().is_empty()) else { return false };
        let png = i.png().to_vec();
        self.add_shot(move || Ok(png), "image/png");
        true
    }

    pub(super) fn add_shot(&mut self, bytes: impl FnOnce() -> std::io::Result<Vec<u8>> + Send + 'static, kind: &'static str) {
        let Some(l) = self.link.clone() else { return };
        self.shot_keys += 1;
        let key = self.shot_keys;
        let to = self.draft_key().to_owned();
        self.shots.entry(to).or_default().push(Shot { key, path: None, pic: None });
        self.error.clear();
        let ui = l.ui.clone();
        l.run(
            move |port| {
                let b = bytes().map_err(|e| Failed { code: "unreadable".into(), message: e.to_string() })?;
                let shown = b.clone();
                ui.update(move |s, _| {
                    let pic = s.decode(shown);
                    if let Some(x) = s.shot(key) {
                        x.pic = pic;
                    }
                });
                let v = net::upload(port, kind, &b)?;
                v.get("path").and_then(Value::as_str).map(str::to_owned).ok_or(Failed { code: "上传失败".into(), message: String::new() })
            },
            move |s, r, _| match r {
                Ok(p) => {
                    if let Some(x) = s.shot(key) {
                        x.path = Some(p);
                    }
                }
                Err(e) => {
                    s.remove_shot(key);
                    s.report::<()>(Err(e));
                }
            },
        );
    }

    /// Wherever its message has gone meanwhile.
    fn shot(&mut self, key: u64) -> Option<&mut Shot> {
        let kept = self.edits.values_mut().map(|e| &mut e.kept.1);
        self.shots.values_mut().chain(kept).flatten().find(|x| x.key == key)
    }

    pub fn remove_shot(&mut self, key: u64) {
        let kept = self.edits.values_mut().map(|e| &mut e.kept.1);
        self.shots.values_mut().chain(kept).for_each(|v| v.retain(|x| x.key != key));
    }

    /// What is written, as the agent is told it. None while there is nothing
    /// to send, or a picture is still on its way to alma-core.
    pub fn message(&self) -> Option<String> {
        let words = self.drafts.get(self.draft_key()).map_or("", |d| d.text.as_str());
        let paths: Option<Vec<&str>> = self.shots().iter().map(|x| x.path.as_deref()).collect();
        Some(shots::join(paths?, &notes::join(words, self.notes()))).filter(|m| !m.is_empty())
    }

    /// The composer is empty again: its message is on its way.
    pub(super) fn sent(&mut self) {
        let key = self.draft_key().to_owned();
        self.draft().clear();
        self.notes.remove(&key);
        for x in self.shots.remove(&key).unwrap_or_default() {
            if let (Some(p), Some(i)) = (x.path, x.pic) {
                self.keep_picture(shots::url(&p), i);
            }
        }
    }

    pub(super) fn take_written(&mut self, key: &str) -> Written {
        (self.drafts.remove(key).unwrap_or_default(), self.shots.remove(key).unwrap_or_default(), self.notes.remove(key).unwrap_or_default())
    }

    pub(super) fn put_written(&mut self, key: String, w: Written) {
        self.drafts.insert(key.clone(), w.0);
        self.shots.insert(key.clone(), w.1);
        self.notes.insert(key, w.2);
    }

    /// A message as it was sent, in a composer again.
    pub(super) fn write(&mut self, key: &str, text: &str) {
        let (paths, words) = shots::split(text);
        let (words, notes) = notes::split(words);
        let mut all = Vec::new();
        for p in paths {
            self.shot_keys += 1;
            let k = self.shot_keys;
            let at = shots::url(&p);
            let pic = self.picture(&at).cloned();
            if pic.is_none()
                && let Some(l) = &self.link
            {
                l.run(move |port| net::bytes(port, &at), move |s, r, _| {
                    let pic = r.ok().and_then(|b| s.decode(b));
                    if let Some(x) = s.shot(k) {
                        x.pic = pic;
                    }
                });
            }
            all.push(Shot { key: k, path: Some(p), pic });
        }
        self.put_written(key.to_owned(), (TextEdit::new(words), all, notes));
    }

    /// Words that were not sent go back to where they were written, unless
    /// new ones were typed there meanwhile.
    pub(super) fn give_back(&mut self, to: &str, text: &str) {
        let blank = self.drafts.get(to).is_none_or(|d| d.text.trim().is_empty()) && self.shots.get(to).is_none_or(Vec::is_empty) && self.notes.get(to).is_none_or(Vec::is_empty);
        if blank {
            self.write(to, text);
        }
    }

    /// The agents run here, so any other file goes in by its path.
    pub fn add_files(&mut self, files: &[std::path::PathBuf], tx: &mut Tx) {
        let mut paths = Vec::new();
        for f in files {
            let p = f.display().to_string();
            match shots::kind(&p) {
                Some(kind) => {
                    let f = f.clone();
                    self.add_shot(move || std::fs::read(f), kind);
                }
                None => paths.push(if p.contains(char::is_whitespace) { format!("\"{p}\"") } else { p }),
            }
        }
        if !paths.is_empty() {
            let d = self.draft();
            let gap = if d.text.is_empty() || d.text.ends_with(char::is_whitespace) { "" } else { " " };
            *d = TextEdit::new(format!("{}{gap}{} ", d.text, paths.join(" ")));
        }
        tx.focus_when_shown("composer", false);
    }
}
