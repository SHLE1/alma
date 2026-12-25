//! Alma: a window over the coding agents on this computer. It draws with Rune
//! and keeps no state of its own; `alma-core`, which it starts, has it all.

#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]

mod agents;
mod ansi;
mod chat;
mod clock;
mod code;
mod complete;
mod icons;
mod link;
mod machine;
mod model;
mod net;
#[cfg(feature = "dev")]
mod scenes;
mod notes;
mod shots;
mod theme;
mod ui;
mod view;

use std::time::Duration;

use rune::{App, AppSpec, Chrome, Titlebar};

use link::Link;
use ui::Ui;

const APP_ID: &str = "me.shle.alma-code";

fn main() {
    let headless = rune::is_headless();
    rune::set_app_id(APP_ID);
    if !headless && !rune::single_instance(APP_ID) {
        return;
    }
    let spec = AppSpec::<Ui> {
        min_size: Some((720.0, 480.0)),
        #[cfg(feature = "dev")]
        scenes: scenes::ALL,
        ..AppSpec::new("Alma", (1240.0, 800.0), Ui::default, view::root)
    };
    let app = App::new(spec)
        .titlebar(Titlebar::new(view::BAR))
        .chrome(Chrome { full_size_content: true, traffic_lights: Some((18.0, 21.0)), drag_regions: true })
        .on_key_capture(Ui::shortcut)
        .on_window_focus(|e| ui::notify::focused(e.focused()))
        .on_visibility(|s: &mut Ui, seen, _| s.seen(seen))
        .release_gpu_when_minimized(Duration::from_secs(30));
    let handle = app.handle();
    app.on_ready(move |_| {
        // After the first frame, and never for a picture of a scene.
        if !headless {
            ui::notify::listen(handle.clone());
            let h = handle.clone();
            handle.update(move |s, _| {
                s.link.get_or_insert_with(|| Link::open(h));
            });
        }
    })
    .run();
}
