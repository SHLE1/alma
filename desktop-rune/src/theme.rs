//! The window's colours, light and dark, and its type. It follows the
//! system; there is nothing to choose.

use std::sync::LazyLock;

use rune::Color;
use rune::tok::{Family, TextStyle};

use crate::ansi::Palette;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub main: Color,
    pub card: Color,
    pub fg: Color,
    pub sub: Color,
    pub mute: Color,
    pub line: Color,
    /// Quiet fills: a bubble, a segmented control, the first choice.
    pub fill: Color,
    pub row: Color,
    pub row_line: Color,
    pub hover: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub code: Color,
    pub green: Color,
    pub red: Color,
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
    bg: rgb(0xf4f4f6),
    main: rgb(0xffffff),
    card: rgb(0xffffff),
    fg: rgb(0x1c1c21),
    sub: rgb(0x4b4b53),
    mute: rgb(0x686870),
    line: rgb(0xe3e3e8),
    fill: rgb(0xececf0),
    row: rgb(0xffffff),
    row_line: rgb(0xebebef),
    hover: rgba(0x1c1c21, 0.05),
    accent: rgb(0x45474e),
    on_accent: rgb(0xffffff),
    code: rgb(0xf9f9fb),
    green: rgb(0x1f6f48),
    red: rgb(0xb83232),
    select: rgba(0x4b6bfb, 0.22),
});

static DARK: LazyLock<Theme> = LazyLock::new(|| Theme {
    dark: true,
    bg: rgb(0x1a1a1e),
    main: rgb(0x1f1f23),
    card: rgb(0x232327),
    fg: rgb(0xededf1),
    sub: rgb(0xb9b9c1),
    mute: rgb(0x9a9aa3),
    line: rgb(0x333339),
    fill: rgb(0x2d2d33),
    row: rgb(0x2f3035),
    row_line: rgba(0, 0.0),
    hover: rgba(0xffffff, 0.06),
    accent: rgb(0xc6c8ce),
    on_accent: rgb(0x17181b),
    code: rgb(0x1a1a1e),
    green: rgb(0x7fcb9f),
    red: rgb(0xf28b82),
    select: rgba(0x7f9bff, 0.32),
});

/// An agent's screen is dark in both.
pub static TERM: LazyLock<Palette> = LazyLock::new(|| Palette { fg: rgb(0xededf1), bg: rgb(0x1b1c20) });

pub fn theme(dark: bool) -> &'static Theme {
    if dark { &DARK } else { &LIGHT }
}

pub const BODY: TextStyle = TextStyle::new(14.0, 400.0);
pub const STRONG: TextStyle = TextStyle::new(14.0, 600.0);
pub const SMALL: TextStyle = TextStyle::new(12.0, 400.0);
pub const LABEL: TextStyle = TextStyle::new(12.0, 500.0);
pub const TINY: TextStyle = TextStyle::new(8.0, 700.0);
/// Text to be read, not scanned.
pub const PROSE: TextStyle = TextStyle { line_height: 23.0, ..TextStyle::new(14.0, 400.0) };
pub const CODE: TextStyle = TextStyle { line_height: 18.0, family: Family::SystemMono, ..TextStyle::new(12.0, 400.0) };
