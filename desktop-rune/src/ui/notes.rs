//! Quotes and comments going into a message.

use super::*;
use crate::notes::Note;

/// Words selected in a reply.
pub struct Selected {
    /// The reply's row.
    row: String,
    text: String,
}

impl Ui {
    pub fn notes(&self) -> &[Note] {
        self.notes.get(self.draft_key()).map_or(&[], Vec::as_slice)
    }

    /// Adds it to what is being written in the session on screen.
    pub fn add_note(&mut self, note: Note, tx: &mut Tx) {
        let key = self.draft_key().to_owned();
        self.notes.entry(key).or_default().push(note);
        tx.focus_when_shown("composer", false);
    }

    pub fn remove_note(&mut self, at: usize) {
        let key = self.draft_key().to_owned();
        if let Some(all) = self.notes.get_mut(&key).filter(|a| at < a.len()) {
            all.remove(at);
        }
    }

    /// None when the selection has left the reply `row`.
    pub fn select(&mut self, row: &str, text: Option<&str>) {
        match text.map(str::trim).filter(|x| !x.is_empty()) {
            Some(x) => self.selected = Some(Selected { row: row.to_owned(), text: x.to_owned() }),
            // Another reply may have been heard first.
            None if self.selected.as_ref().is_some_and(|q| q.row == row) => self.selected = None,
            None => {}
        }
    }

    pub fn quote(&mut self, tx: &mut Tx) {
        let Some(q) = self.selected.take() else { return };
        tx.clear_text_selection();
        self.add_note(Note { text: q.text, ..Note::default() }, tx);
    }
}
