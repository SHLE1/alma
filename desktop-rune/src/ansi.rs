//! An agent's screen: herdr sends it as text with SGR colours, one line a
//! row, already laid out. This reads it into the rows Rune's grid draws.

use std::rc::Rc;

use rune::tok::{Family, TextStyle};
use rune::{Color, GridRow, Span};

pub struct Palette {
    pub fg: Color,
    pub bg: Color,
}

/// The 16 colours of a terminal, on its dark ground.
const BASE: [u32; 16] = [
    0x3b3d45, 0xf28b82, 0x7fcb9f, 0xe6b566, 0x8fb2f7, 0xc9a0f0, 0x79c7d4, 0xd5d5db, //
    0x7d7e88, 0xf7a59e, 0x9adbb5, 0xf0c985, 0xabc6fa, 0xd8b9f6, 0x98d8e3, 0xffffff,
];

fn indexed(n: u32) -> Color {
    let rgb = match n {
        0..=15 => BASE[n as usize],
        16..=231 => {
            let level = |c: u32| if c == 0 { 0 } else { 55 + 40 * c };
            let n = n - 16;
            level(n / 36) << 16 | level(n / 6 % 6) << 8 | level(n % 6)
        }
        _ => (8 + 10 * (n.min(255) - 232)) * 0x01_01_01,
    };
    Color::srgb(rgb)
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Pen {
    fg: Option<Color>,
    bg: Option<Color>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
    reverse: bool,
    hidden: bool,
}

impl Pen {
    fn apply(&mut self, params: &str) {
        let mut it = params.split([';', ':']).map(|p| p.parse::<u32>().unwrap_or(0));
        while let Some(p) = it.next() {
            match p {
                0 => *self = Pen::default(),
                1 => self.bold = true,
                2 => self.dim = true,
                3 => self.italic = true,
                4 => self.underline = true,
                7 => self.reverse = true,
                8 => self.hidden = true,
                22 => (self.bold, self.dim) = (false, false),
                23 => self.italic = false,
                24 => self.underline = false,
                27 => self.reverse = false,
                28 => self.hidden = false,
                30..=37 => self.fg = Some(indexed(p - 30)),
                90..=97 => self.fg = Some(indexed(p - 82)),
                39 => self.fg = None,
                40..=47 => self.bg = Some(indexed(p - 40)),
                100..=107 => self.bg = Some(indexed(p - 92)),
                49 => self.bg = None,
                38 | 48 => {
                    let c = match it.next() {
                        Some(5) => it.next().map(indexed),
                        Some(2) => {
                            let mut part = || it.next().unwrap_or(0).min(255) as u8;
                            Some(Color::srgb_u8(part(), part(), part()))
                        }
                        _ => None,
                    };
                    if p == 38 { self.fg = c } else { self.bg = c }
                }
                _ => {}
            }
        }
    }

    fn colors(&self, p: &Palette) -> (Color, Option<Color>) {
        let (mut fg, mut bg) = (self.fg.unwrap_or(p.fg), self.bg);
        if self.reverse {
            (fg, bg) = (bg.unwrap_or(p.bg), Some(fg));
        }
        if self.hidden {
            fg = bg.unwrap_or(p.bg);
        } else if self.dim {
            fg = fg.mix(bg.unwrap_or(p.bg), 0.45);
        }
        (fg, bg)
    }
}

/// How many columns a character takes: 2 for East Asian wide ones and emoji,
/// 0 for what joins the character before it.
pub fn width(c: char) -> u16 {
    match c as u32 {
        0..=0x1f | 0x7f..=0x9f => 0,
        0x300..=0x36f | 0x200b..=0x200f | 0x20d0..=0x20ff | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f | 0x1f3fb..=0x1f3ff | 0xe0100..=0xe01ef => 0,
        0x1100..=0x115f
        | 0x231a..=0x231b
        | 0x23e9..=0x23ec
        | 0x23f0
        | 0x23f3
        | 0x25fd..=0x25fe
        | 0x2614..=0x2615
        | 0x26a1
        | 0x2705
        | 0x274c
        | 0x274e
        | 0x2753..=0x2755
        | 0x2757
        | 0x2795..=0x2797
        | 0x2b1b..=0x2b1c
        | 0x2b50
        | 0x2e80..=0x303e
        | 0x3041..=0x33ff
        | 0x3400..=0x4dbf
        | 0x4e00..=0x9fff
        | 0xa000..=0xa4cf
        | 0xa960..=0xa97f
        | 0xac00..=0xd7a3
        | 0xf900..=0xfaff
        | 0xfe30..=0xfe6f
        | 0xff00..=0xff60
        | 0xffe0..=0xffe6
        | 0x1f300..=0x1f64f
        | 0x1f680..=0x1f6ff
        | 0x1f900..=0x1f9ff
        | 0x1fa70..=0x1faff
        | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}

/// A run of cells the font is trusted to lay on the grid by itself: ASCII.
/// Anything else is placed by its own column.
#[derive(Default)]
struct Row {
    text: String,
    spans: Vec<Span>,
    fills: Vec<(u16, u16, Color)>,
    cells: Vec<(u16, u16, String, Pen)>,
    col: u16,
}

impl Row {
    fn put(&mut self, c: char, pen: &Pen, p: &Palette) {
        let w = width(c);
        if w == 0 {
            if c as u32 >= 0x300
                && let Some(last) = self.cells.last_mut().filter(|l| l.0 + l.1 == self.col)
            {
                last.2.push(c);
            }
            return;
        }
        let (fg, bg) = pen.colors(p);
        if let Some(bg) = bg {
            match self.fills.last_mut() {
                Some(f) if f.1 == self.col && f.2 == bg => f.1 += w,
                _ => self.fills.push((self.col, self.col + w, bg)),
            }
        }
        let at = self.text.len();
        if c.is_ascii() {
            self.text.push(c);
            let plain = Pen { bg: None, ..*pen } == Pen::default();
            if !plain && c != ' ' || pen.underline {
                let mut s = Span::new(at, at + 1).color(fg);
                s.weight = pen.bold.then_some(600.0);
                s.italic = pen.italic;
                s.underline = pen.underline.then_some(fg);
                match self.spans.last_mut() {
                    Some(l)
                        if l.end == s.start
                            && (l.color, l.weight, l.italic, l.underline) == (s.color, s.weight, s.italic, s.underline) =>
                    {
                        l.end = s.end;
                    }
                    _ => self.spans.push(s),
                }
            }
        } else {
            for _ in 0..w {
                self.text.push(' ');
            }
            self.cells.push((self.col, w, c.to_string(), *pen));
        }
        self.col += w;
    }

    fn finish(self, p: &Palette, style: TextStyle) -> Rc<GridRow> {
        let mut g = GridRow::new(self.text, self.spans, style).color(p.fg);
        for (a, b, c) in self.fills {
            g = g.fill(a, b, c);
        }
        for (col, w, text, pen) in self.cells {
            let mut st = style;
            if pen.bold {
                st.weight = 600.0;
            }
            st.italic = pen.italic;
            g = g.cell(col, w, text, st, pen.colors(p).0);
        }
        Rc::new(g)
    }
}

pub fn font(size: f32, line: f32) -> TextStyle {
    TextStyle { line_height: line, family: Family::SystemMono, ..TextStyle::new(size, 400.0) }
}

pub fn rows(ansi: &str, p: &Palette, style: TextStyle) -> Vec<Rc<GridRow>> {
    let mut pen = Pen::default();
    let mut out = Vec::new();
    for line in ansi.split('\n') {
        let mut row = Row::default();
        let mut it = line.chars().peekable();
        while let Some(c) = it.next() {
            if c != '\x1b' {
                // Claude's mark is an emoji in most fonts.
                row.put(if c == '⏺' { '●' } else { c }, &pen, p);
                continue;
            }
            match it.next() {
                Some('[') => {
                    let mut params = String::new();
                    for c in it.by_ref() {
                        if ('\x40'..='\x7e').contains(&c) {
                            if c == 'm' {
                                pen.apply(&params);
                            }
                            break;
                        }
                        params.push(c);
                    }
                }
                // A title or a link: up to BEL or ST.
                Some(']') => {
                    while let Some(c) = it.next() {
                        if c == '\x07' || c == '\x1b' && it.next_if_eq(&'\\').is_some() {
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        out.push(row.finish(p, style));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Palette = Palette { fg: Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, bg: Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 } };

    fn read(s: &str) -> Vec<Rc<GridRow>> {
        rows(s, &P, font(13.0, 18.0))
    }

    #[test]
    fn colours_carry_over_lines_until_reset() {
        let r = read("\x1b[31mred\nstill\x1b[0m not");
        assert_eq!(r[0].text(), "red");
        assert_eq!(r[1].spans()[0].color, Some(indexed(1)));
        assert_eq!(r[1].spans()[0].end, 5);
        assert_eq!(r[1].spans().len(), 1);
    }

    #[test]
    fn wide_characters_keep_their_columns() {
        let r = read("a找到b");
        assert_eq!(r[0].text(), "a    b", "b stays in column 5");
        assert_eq!(r[0].cell_count(), 2);
    }

    #[test]
    fn a_link_and_a_truecolour_ground() {
        let r = read("\x1b]8;;http://x\x1b\\go\x1b]8;;\x07 \x1b[48;2;1;2;3mhi\x1b[49m");
        assert_eq!(r[0].text(), "go hi");
        assert_eq!(r[0].fill_count(), 1);
    }

    #[test]
    fn the_colour_cube() {
        assert_eq!(indexed(196), Color::srgb(0xff0000));
        assert_eq!(indexed(255), Color::srgb(0xeeeeee));
    }
}
