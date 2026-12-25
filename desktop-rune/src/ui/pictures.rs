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
            if self.pictures.by.contains_key(&url) || !url.starts_with("/api/herdr/image/") {
                continue;
            }
            self.pictures.by.insert(url.clone(), None);
            let path = url.clone();
            l.run(move |port| crate::net::bytes(port, &path), move |s, r, _| {
                let (Ok(b), Some(l)) = (r, &s.link) else { return };
                let ui = l.ui.clone();
                let p = &mut s.pictures;
                if let Some(slot) = p.by.get_mut(&url) {
                    *slot = Some(p.cache.get_or_insert_with(|| ImageCache::new(Arc::new(move || ui.update(|_, _| {})))).load_scaled(b, SIDE, 2.0));
                }
            });
        }
    }
}
