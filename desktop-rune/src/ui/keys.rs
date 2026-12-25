//! Shortcuts, and the keys and text a terminal takes.

use super::*;

impl Ui {
    /// The window's own shortcuts, before anything with focus.
    pub fn shortcut(&mut self, k: &KeyEvent, tx: &mut Tx) -> bool {
        if k.key == Key::Escape && self.menu.take().is_some() {
            return true;
        }
        if !k.mods.cmd || k.mods.alt || k.mods.shift {
            return false;
        }
        // Off macOS ⌘ is Ctrl, which the terminal needs for itself.
        if self.place == Place::Term && !cfg!(target_os = "macos") {
            return false;
        }
        match k.key {
            Key::Command('n') => self.go(Place::New, tx),
            Key::Command('k') => {
                self.search = Some(TextEdit::default());
                self.hide_side = false;
                tx.focus_when_shown("search", false);
            }
            Key::Command('f') if self.place == Place::Chat => self.open_find(tx),
            Key::Command('b') => self.hide_side = !self.hide_side,
            Key::Command('j') => self.toggle_term(tx),
            Key::Command(',') => self.go(Place::Settings, tx),
            Key::Command(c @ '1'..='9') => {
                let n = c as usize - '1' as usize;
                let Some(id) = self.sections().active.get(n).map(|p| p.pane_id.clone()) else { return true };
                self.open(&id, tx);
            }
            _ => return false,
        }
        true
    }

    pub fn term_key(&mut self, k: &KeyEvent) -> bool {
        match term_input(k) {
            Some(Input::Text(t)) => self.type_in(&t),
            Some(Input::Key(n)) => self.key(&n),
            None => return false,
        }
        true
    }

    pub fn term_paths(&self, paths: &[String]) {
        let quoted: Vec<String> = paths.iter().map(|p| if p.contains(' ') { format!("'{p}'") } else { p.clone() }).collect();
        self.type_in(&format!("{} ", quoted.join(" ")));
    }

    pub fn paste(&mut self, c: &rune::ClipboardContent, tx: &mut Tx) {
        if matches!(self.place, Place::Chat | Place::New) && self.paste_in(c, tx) {
            return tx.focus_when_shown("composer", false);
        }
        let text = c.text();
        match self.place {
            Place::Term => self.type_in(&pasted(text)),
            Place::Chat | Place::New => {
                let d = self.draft();
                *d = TextEdit::new(format!("{}{text}", d.text));
                tx.focus_when_shown("composer", false);
            }
            Place::Settings => {}
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Input {
    Text(String),
    Key(String),
}

/// What a key sends to an agent's terminal (desktop-native's
/// `TerminalKeyInput`): by name where herdr has one, so that it encodes it for
/// the program's own modes, else as xterm's bytes.
pub fn term_input(k: &KeyEvent) -> Option<Input> {
    let m = k.mods;
    let mac_cmd = cfg!(target_os = "macos") && m.cmd;
    if mac_cmd {
        if m.ctrl || m.alt {
            return None;
        }
        return match k.key {
            Key::Left => Some(Input::Key("ctrl+a".into())),
            Key::Right => Some(Input::Key("ctrl+e".into())),
            Key::Backspace => Some(Input::Key("ctrl+u".into())),
            _ => None,
        };
    }
    let code = 1 + u8::from(m.shift) + 2 * u8::from(m.alt) + 4 * u8::from(m.ctrl);
    let csi = |end: &str| {
        Some(Input::Text(match end.parse::<u8>() {
            Ok(n) if code > 1 => format!("\x1b[{n};{code}~"),
            Ok(n) => format!("\x1b[{n}~"),
            Err(_) if code > 1 => format!("\x1b[1;{code}{end}"),
            Err(_) => format!("\x1b[{end}"),
        }))
    };
    let mut held = String::new();
    for (on, name) in [(m.ctrl, "ctrl+"), (m.alt, "alt+"), (m.shift, "shift+")] {
        if on {
            held.push_str(name);
        }
    }
    let named = |n: &str| Some(Input::Key(format!("{held}{n}")));
    match &k.key {
        Key::Home => csi("H"),
        Key::End => csi("F"),
        Key::Insert => csi("2"),
        Key::Delete => csi("3"),
        Key::PageUp => csi("5"),
        Key::PageDown => csi("6"),
        Key::Enter => named("enter"),
        Key::Tab => named("tab"),
        Key::Escape => named("esc"),
        Key::Backspace => named("backspace"),
        Key::Up => named("up"),
        Key::Down => named("down"),
        Key::Left => named("left"),
        Key::Right => named("right"),
        Key::Function(n @ 1..=12) => named(&format!("f{n}")),
        Key::Command(' ') => named("space"),
        Key::Command(c) => named(&c.to_string()),
        Key::Text(t) if m.ctrl || m.alt => {
            let t = t.to_lowercase();
            if t == " " { named("space") } else { named(&t) }
        }
        Key::Text(t) => Some(Input::Text(t.clone())),
        _ => None,
    }
}

/// Lines pasted into a terminal, marked so that none of them is submitted.
pub(super) fn pasted(text: &str) -> String {
    let t = text.replace("\r\n", "\r").replace('\n', "\r");
    if t.contains('\r') { format!("\x1b[200~{t}\x1b[201~") } else { t }
}
