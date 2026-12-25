//! The window's colours, light and dark, and its type. It follows the
//! system; there is nothing to choose.
//!
//! Sizes: 27 the one headline, 15 what is read and a section's title, 14 names,
//! 13 controls, 12 what goes with them. Room comes in fours. A corner inside
//! another is rounder by the gap between them.

use std::sync::LazyLock;

use rune::Color;
use rune::tok::{Family, TextStyle};

use crate::ansi::Palette;

/// The window is the lowest layer; panes lie on it, trays on a pane, and what
/// is touched on a tray. Each is a step lighter in the dark and set off by a
/// hairline, brighter along its top.
#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub main: Color,
    pub tray: Color,
    pub card: Color,
    pub float: Color,
    pub fg: Color,
    pub sub: Color,
    pub mute: Color,
    pub line: Color,
    /// A raised edge where the light falls on it.
    pub edge: Color,
    /// Quiet fills: a bubble, a segmented control, a plain button.
    pub fill: Color,
    pub row: Color,
    pub hover: Color,
    /// The one chosen, the thing to press, what is on.
    pub accent: Color,
    pub on_accent: Color,
    /// Links.
    pub blue: Color,
    /// The sidebar's quieter words and its rows' grounds, T3 Code's.
    pub label: Color,
    pub on: Color,
    pub over: Color,
    /// Where something stands, in T3's colours: at work, to be allowed, to be answered.
    pub info: Color,
    pub amber: Color,
    pub indigo: Color,
    pub code: Color,
    pub inline: Color,
    pub inline_bg: Color,
    pub green: Color,
    pub red: Color,
    pub added: Color,
    pub removed: Color,
    pub select: Color,
}

fn rgb(v: u32) -> Color {
    Color::srgb(v)
}

fn rgba(v: u32, a: f32) -> Color {
    Color { a, ..rgb(v) }
}

static LIGHT: LazyLock<Theme> = LazyLock::new(|| Theme {
    dark: false,
    bg: rgb(0xfafafa),
    main: rgb(0xffffff),
    tray: rgb(0xf6f6f7),
    card: rgb(0xffffff),
    float: rgb(0xffffff),
    fg: rgb(0x1a1a1e),
    sub: rgb(0x4d4d56),
    mute: rgb(0x6c6c76),
    line: rgba(0x14141c, 0.09),
    edge: rgba(0x14141c, 0.13),
    fill: rgba(0x14141c, 0.055),
    row: rgba(0x14141c, 0.07),
    hover: rgba(0x14141c, 0.04),
    accent: rgb(0x2b68e0),
    on_accent: rgb(0xffffff),
    blue: rgb(0x2459c4),
    label: rgb(0x5a5a62),
    on: rgb(0xffffff),
    over: rgba(0x18181b, 0.05),
    info: rgb(0x1447e6),
    amber: rgb(0xbb4d00),
    indigo: rgb(0x4f39f6),
    code: rgb(0xf7f7f8),
    inline: rgb(0x1a1a1e),
    inline_bg: rgba(0x14141c, 0.07),
    green: rgb(0x007a55),
    red: rgb(0xc10007),
    added: rgba(0x2da862, 0.15),
    removed: rgba(0xe0483e, 0.13),
    select: rgba(0x4b6bfb, 0.22),
});

static DARK: LazyLock<Theme> = LazyLock::new(|| Theme {
    dark: true,
    bg: rgb(0x000000),
    main: rgb(0x141416),
    tray: rgb(0x19191c),
    card: rgb(0x202023),
    float: rgb(0x26262a),
    fg: rgb(0xededf0),
    sub: rgb(0xb6b6be),
    mute: rgb(0x8b8b95),
    line: rgba(0xffffff, 0.075),
    edge: rgba(0xffffff, 0.15),
    fill: rgba(0xffffff, 0.07),
    row: rgba(0xffffff, 0.085),
    hover: rgba(0xffffff, 0.05),
    accent: rgb(0x2f6feb),
    on_accent: rgb(0xffffff),
    blue: rgb(0x8ab4ff),
    label: rgb(0xbbbbbb),
    on: rgba(0xf7f8fa, 0.205),
    over: rgba(0xf7f8fa, 0.17),
    info: rgb(0x51a2ff),
    amber: rgb(0xffb900),
    indigo: rgb(0xa3b3ff),
    code: rgb(0x0f0f11),
    inline: rgb(0xededf0),
    inline_bg: rgba(0xffffff, 0.09),
    green: rgb(0x00d492),
    red: rgb(0xff6467),
    added: rgba(0x3fb971, 0.20),
    removed: rgba(0xf0564c, 0.20),
    select: rgba(0x7f9bff, 0.32),
});

/// An agent's screen is dark in both.
pub static TERM: LazyLock<Palette> = LazyLock::new(|| Palette { fg: rgb(0xededf1), bg: rgb(0x141416) });

pub fn theme(dark: bool) -> &'static Theme {
    if dark { &DARK } else { &LIGHT }
}

/// A project's own colour, told from its name as T3 Code tells it: its ink,
/// and the tint under it.
pub fn hue(t: &Theme, name: &str) -> (Color, Color) {
    const DARK: [u32; 18] = [
        0x99a1af, 0xff6467, 0xff8904, 0xffb900, 0xfdc700, 0x9ae600, 0x05df72, 0x00d492, 0x00d5be, 0x00d3f2, 0x00bcff, 0x51a2ff, 0x7c86ff, 0xa684ff, 0xc27aff, 0xed6aff, 0xfb64b6, 0xff637e,
    ];
    const LIGHT: [u32; 18] = [
        0x4a5565, 0xe7000b, 0xf54900, 0xe17100, 0xd08700, 0x5ea500, 0x00a63e, 0x009966, 0x009689, 0x0092b8, 0x0084d1, 0x155dfc, 0x4f39f6, 0x7f22fe, 0x9810fa, 0xc800de, 0xe60076, 0xec003f,
    ];
    let n = name.trim().to_lowercase().chars().fold(0, |h, c| (h * 31 + c as usize) % DARK.len());
    let ink = rgb(if t.dark { DARK[n] } else { LIGHT[n] });
    (ink, Color { a: 0.14, ..ink })
}

pub const HERO: TextStyle = TextStyle { line_height: 36.0, tracking: -0.4, ..TextStyle::new(27.0, 500.0) };
pub const TITLE: TextStyle = TextStyle::new(15.0, 600.0);
pub const BODY: TextStyle = TextStyle::new(14.0, 400.0);
pub const STRONG: TextStyle = TextStyle::new(14.0, 600.0);
pub const SMALL: TextStyle = TextStyle::new(12.0, 400.0);
pub const LABEL: TextStyle = TextStyle::new(12.0, 500.0);
pub const TINY: TextStyle = TextStyle { family: Family::SystemMono, ..TextStyle::new(8.25, 700.0) };
/// Text to be read, not scanned.
pub const PROSE: TextStyle = TextStyle { line_height: 26.0, ..TextStyle::new(15.0, 400.0) };
pub const CODE: TextStyle = TextStyle { line_height: 19.0, family: Family::SystemMono, ..TextStyle::new(12.5, 400.0) };
