//! Pictures in a conversation, decoded at the size they are shown.

use rune::{Image, ImageCache};

use std::sync::Arc;

use super::*;

/// The most of a picture that is held: its longer side, in points.
pub const SIDE: f32 = 240.0;

#[derive(Default)]
pub struct Pictures {
    cache: Option<ImageCache>,
    by: HashMap<String, Option<Image>>,
    /// The projects' own logos, by name, and the workspaces they were read for.
    logos: HashMap<String, Image>,
    logos_of: Vec<String>,
}

impl Ui {
    pub fn picture(&self, url: &str) -> Option<&Image> {
        self.pictures.by.get(url)?.as_ref()
    }

    pub(super) fn decode(&mut self, b: Vec<u8>) -> Option<Image> {
        let ui = self.link.as_ref()?.ui.clone();
        Some(self.pictures.cache.get_or_insert_with(|| ImageCache::new(Arc::new(move || ui.update(|_, _| {})))).load_scaled(b, SIDE, 2.0))
    }

    /// One already here, for the message it goes with.
    pub(super) fn keep_picture(&mut self, url: String, i: Image) {
        self.pictures.by.insert(url, Some(i));
    }

    /// How many are ready: rows are drawn again as this grows.
    pub fn pictures_in(&self) -> usize {
        self.pictures.by.values().flatten().filter(|p| p.intrinsic_size().is_some()).count()
    }

    /// Fetches the pictures of the chat on screen, and lets go of the others.
    pub fn load_pictures(&mut self) {
        let want: Vec<String> = self.chat.pictures().map(str::to_owned).collect();
        self.pictures.by.retain(|k, _| want.contains(k));
        let Some(l) = &self.link else { return };
        for url in want {
            // The server's own, never an address an agent wrote.
            if self.pictures.by.contains_key(&url) || !(url.starts_with("/api/herdr/image/") || url.starts_with("/api/herdr/file?")) {
                continue;
            }
            self.pictures.by.insert(url.clone(), None);
            let path = url.clone();
            l.run(move |port| crate::net::bytes(port, &path), move |s, r, _| {
                let pic = r.ok().filter(|_| s.pictures.by.contains_key(&url)).and_then(|b| s.decode(b));
                if pic.is_some() {
                    s.pictures.by.insert(url, pic);
                }
            });
        }
    }

    pub fn project_logo(&self, project: &str) -> Option<&Image> {
        self.pictures.logos.get(project).filter(|p| p.intrinsic_size().is_some())
    }

    /// Reads the projects' logos again when there are other projects.
    pub(super) fn load_logos(&mut self) {
        let of: Vec<String> = self.snap.workspaces.iter().map(|w| w.workspace_id.clone()).collect();
        let Some(l) = self.link.as_ref().filter(|_| self.pictures.logos_of != of) else { return };
        l.get("/api/herdr/workspace-icons".into(), |s, r, _| {
            // Asked again with the next snapshot.
            let Ok(v) = r else { return s.pictures.logos_of.clear() };
            let of = |w: &Workspace| Some((project_name(w).to_owned(), unpack(v["icons"][&w.workspace_id].as_str()?)?));
            let found: Vec<_> = s.snap.workspaces.iter().filter(|w| !w.is_home()).filter_map(of).collect();
            s.pictures.logos = found.into_iter().filter_map(|(name, b)| Some((name, s.decode(b)?))).collect();
        });
        self.pictures.logos_of = of;
    }
}

/// The bytes of a data: address.
fn unpack(url: &str) -> Option<Vec<u8>> {
    let (_, data) = url.split_once(";base64,")?;
    let (mut out, mut held, mut bits) = (Vec::with_capacity(data.len() / 4 * 3), 0u32, 0);
    for c in data.bytes().take_while(|c| *c != b'=') {
        let six = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|x| *x == c)?;
        held = held << 6 | six as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_data_address_is_its_bytes() {
        assert_eq!(super::unpack("data:image/png;base64,aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(super::unpack("https://x.dev/a.png"), None);
        assert_eq!(super::unpack("data:image/png;base64,a-b"), None);
    }
}
