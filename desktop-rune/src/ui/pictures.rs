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
}
