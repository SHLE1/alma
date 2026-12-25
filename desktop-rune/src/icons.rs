//! The icons of the design, 16 units square with 1.5 strokes, and the agents'
//! own marks.

use rune::{Color, El, Icon, icon, row};

use crate::theme::Theme;

macro_rules! line {
    ($name:ident, $body:literal) => {
        pub static $name: Icon = Icon::svg(
            concat!("alma-", stringify!($name)),
            concat!(
                r#"<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</svg>"
            ),
        );
    };
}

line!(WARN, r#"<path d="M8 1.8 13 3.8V8c0 3.2-2.2 5.2-5 6.3C5.2 13.2 3 11.2 3 8V3.8z"/><path d="M8 5v3.2M8 10.6v.1"/>"#);
line!(QUOTE, r#"<path d="M6.800 4C4.500 4.600 3.200 6.200 3.200 8.500V12h3.600V8.500H3.200M13 4c-2.300.6-3.600 2.200-3.600 4.500V12H13V8.500H9.400"/>"#);
line!(COMMENT, r#"<path d="M2.500 3.500h11v7.500H8l-3 2.500V11H2.500z"/>"#);
line!(DONE, r#"<circle cx="8" cy="8" r="6"/><path d="m5.500 8.200 1.700 1.700 3.300-3.600"/>"#);
line!(DASH, r#"<circle cx="8" cy="8" r="6" stroke-dasharray="3 3.280"/>"#);
line!(BOT, r#"<rect x="2.500" y="5.500" width="11" height="8" rx="2"/><path d="M8 5.500V2.500H6M6 9v1M10 9v1"/>"#);
line!(ADD_FOLDER, r#"<path d="M2 12.500v-9h4l1.500 2H14v7z"/><path d="M8 7.300v3.400M6.300 9h3.400"/>"#);
line!(SWAP, r#"<path d="M3 5.5h9M9.5 3 12 5.5 9.5 8M13 10.5H4M6.5 8 4 10.5 6.5 13"/>"#);
line!(BOARD, r#"<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M5.500 6v4M8 6v2.500M10.500 6v5"/>"#);
line!(SIDE, r#"<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M6 3v10"/>"#);
line!(SEARCH, r#"<circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5 14 14"/>"#);
line!(EDIT, r#"<path d="M8 2.5H3.5a1 1 0 0 0-1 1v9a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1V8"/><path d="M12.2 2.3l1.5 1.5L8.5 9 6.5 9.5 7 7.5z"/>"#);
line!(GEAR, r#"<circle cx="8" cy="8" r="2.2"/><path d="M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6 5 5M11 11l1.4 1.4M3.6 12.4 5 11M11 5l1.4-1.4"/>"#);
line!(CLOCK, r#"<circle cx="8" cy="8" r="6"/><path d="M8 4.800V8l2.200 1.500"/>"#);
line!(SPARK, r#"<path d="M8 2.200 9.500 6.500 13.800 8 9.500 9.500 8 13.800 6.500 9.500 2.200 8 6.500 6.500z"/>"#);
line!(FILE, r#"<path d="M4 2h5.500L12.500 5v9H4z"/><path d="M9.200 2.200V5.300h3"/>"#);
line!(SLASH, r#"<path d="M9.800 3 6.200 13"/>"#);
line!(PLUS, r#"<path d="M8 3v10M3 8h10"/>"#);
line!(SHIELD, r#"<path d="M8 1.8 13 3.8V8c0 3.2-2.2 5.2-5 6.3C5.2 13.2 3 11.2 3 8V3.8z"/><path d="m5.8 8 1.6 1.6 2.9-3"/>"#);
line!(HALF, r#"<path d="M8 1.8 13 3.8V8c0 3.2-2.2 5.2-5 6.3C5.2 13.2 3 11.2 3 8V3.8z"/><path d="M8 1.8v12.5"/>"#);
line!(OPEN, r#"<path d="M8 1.8 13 3.8V8c0 3.2-2.2 5.2-5 6.3C5.2 13.2 3 11.2 3 8V3.8z"/><path d="M2 2l12 12"/>"#);
line!(UP, r#"<path d="M8 13V3M4 7l4-4 4 4"/>"#);
line!(ABOVE, r#"<path d="M4 10l4-4 4 4"/>"#);
line!(TRASH, r#"<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5"/>"#);
line!(DOWN, r#"<path d="M4 6l4 4 4-4"/>"#);
line!(RIGHT, r#"<path d="M6 4l4 4-4 4"/>"#);
line!(BRANCH, r#"<circle cx="4.5" cy="4" r="1.6"/><circle cx="4.5" cy="12" r="1.6"/><circle cx="11.5" cy="5.5" r="1.6"/><path d="M4.5 5.6v4.8M11.5 7.1c0 2.4-3 2.4-7 3.3"/>"#);
line!(COMMIT, r#"<circle cx="8" cy="8" r="2.6"/><path d="M1.800 8h3.600M10.600 8h3.600"/>"#);
line!(PULL, r#"<circle cx="4.500" cy="4" r="1.600"/><circle cx="4.500" cy="12" r="1.600"/><circle cx="11.500" cy="12" r="1.600"/><path d="M4.500 5.600v4.800M11.500 10.400V6a2 2 0 0 0-2-2H7.500"/>"#);
line!(MERGE, r#"<circle cx="4.500" cy="4" r="1.600"/><circle cx="4.500" cy="12" r="1.600"/><circle cx="11.500" cy="9" r="1.600"/><path d="M4.500 5.600v4.800M4.500 5.600c.3 2.200 2.400 3.400 5.400 3.400"/>"#);
line!(OUT, r#"<path d="M9 2.500h4.500V7M13.500 2.500 7.500 8.500M11.500 9.500v4h-9v-9h4"/>"#);
line!(FOLDER, r#"<path d="M2 12.5v-9h4l1.5 2H14v7z"/>"#);
line!(CHECK, r#"<path d="M3 8.5 6.5 12 13 4.5"/>"#);
line!(TERM, r#"<path d="M3 4.5 6.5 8 3 11.5M8.5 11.5H13"/>"#);
line!(COPY, r#"<rect x="5.5" y="5.500" width="8" height="8" rx="1.500"/><path d="M10.500 3.500V3A1.500 1.500 0 0 0 9 1.500H3.500A1.500 1.500 0 0 0 2 3v5.500A1.500 1.500 0 0 0 3.500 10H4"/>"#);
line!(PENCIL, r#"<path d="M10.800 2.700 13.300 5.200 5.700 12.800 2.500 13.500 3.200 10.300zM9.200 4.300 11.700 6.800"/>"#);
line!(FORK, r#"<circle cx="4" cy="3.500" r="1.600"/><circle cx="12" cy="3.500" r="1.600"/><circle cx="8" cy="12.500" r="1.600"/><path d="M4 5.100V6.500A1.500 1.500 0 0 0 5.500 8h5A1.500 1.500 0 0 0 12 6.500V5.100M8 8v2.900"/>"#);
line!(CLIP, r#"<path d="M12.5 7.5 8 12a3 3 0 0 1-4.2-4.2l5-5a2 2 0 0 1 2.8 2.8l-5 5"/>"#);
line!(BACK, r#"<path d="M10 3 5 8l5 5"/>"#);
line!(DIFF, r#"<path d="M3 2h7l3 3v9H3z"/><path d="M8 5.5v4M6 7.5h4M6 11.5h4"/>"#);
line!(CLOSE, r#"<path d="M4 4l8 8M12 4l-8 8"/>"#);
line!(STOP, r#"<rect x="4.500" y="4.500" width="7" height="7" rx="1.500" fill="currentColor"/>"#);
line!(PIN, r#"<path d="M6 2.500h4l-.5 4 2 2.500h-7l2-2.500zM8 9v4.500"/>"#);
line!(UNDO, r#"<path d="M3 6.500h6.500a3.500 3.500 0 0 1 0 7H6M5.500 4 3 6.500 5.500 9"/>"#);
line!(SLIDERS, r#"<path d="M2 5h6M11.500 5H14M2 11h2.500M8 11h6"/><circle cx="9.750" cy="5" r="1.750"/><circle cx="6.250" cy="11" r="1.750"/>"#);
line!(KEYS, r#"<rect x="1.750" y="4" width="12.500" height="8" rx="1.500"/><path d="M4.500 6.750v.1M7 6.750v.1M9.300 6.750v.1M11.600 6.750v.1M5.500 9.500h5"/>"#);
line!(DOTS, r#"<circle cx="3.5" cy="8" r="1.1" fill="currentColor" stroke="none"/><circle cx="8" cy="8" r="1.1" fill="currentColor" stroke="none"/><circle cx="12.5" cy="8" r="1.1" fill="currentColor" stroke="none"/>"#);

line!(GLOBE, r#"<circle cx="8" cy="8" r="6"/><path d="M2 8h12M8 2c2 1.800 2.800 3.800 2.800 6S10 12.200 8 14C6 12.200 5.200 10.200 5.200 8S6 3.800 8 2z"/>"#);

/// Lucide's (ISC), as T3 Code's sidebar has them.
macro_rules! lucide {
    ($name:ident, $body:literal) => {
        pub static $name: Icon = Icon::svg(
            concat!("lucide-", stringify!($name)),
            concat!(
                r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</svg>"
            ),
        );
    };
}

lucide!(NO_PROJECT, r#"<path d="M10 17H7l-4 4v-7M14 17h1M14 3h1M19 3a2 2 0 0 1 2 2M21 14v1a2 2 0 0 1-2 2M21 9v1M3 9v1M5 3a2 2 0 0 0-2 2M9 3h1"/>"#);
lucide!(LAPTOP, r#"<path d="M20 16V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9m16 0H4m16 0 1.280 2.550a1 1 0 0 1-.9 1.450H3.620a1 1 0 0 1-.9-1.450L4 16"/>"#);
lucide!(MONITOR, r#"<rect width="20" height="14" x="2" y="3" rx="2"/><path d="M8 21h8M12 17v4"/>"#);
lucide!(HELPERS, r#"<path d="M12 8V4H8M2 14h2M20 14h2M15 13v2M9 13v2"/><rect width="16" height="12" x="4" y="8" rx="2"/>"#);
lucide!(PINNED, r#"<path d="M12 17v5M9 10.760a2 2 0 0 1-1.110 1.790l-1.780.9A2 2 0 0 0 5 15.240V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.760a2 2 0 0 0-1.110-1.790l-1.780-.9A2 2 0 0 1 15 10.760V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#);
lucide!(FIND, r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.300-4.300"/>"#);
lucide!(WRITE, r#"<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.840a.5.5 0 0 1-.620-.620l.840-2.873a2 2 0 0 1 .506-.852z"/>"#);
lucide!(AT_WORK, r#"<path d="M10.100 2.182a10 10 0 0 1 3.800 0M13.900 21.818a10 10 0 0 1-3.800 0M17.609 3.721a10 10 0 0 1 2.690 2.700M2.182 13.900a10 10 0 0 1 0-3.800M20.279 17.609a10 10 0 0 1-2.700 2.690M21.818 10.100a10 10 0 0 1 0 3.800M3.721 6.391a10 10 0 0 1 2.700-2.690M6.391 20.279a10 10 0 0 1-2.690-2.700"/>"#);

/// A sign: a filled shape, and the glyph that is cut out of it.
pub struct Sign {
    shape: Icon,
    glyph: Icon,
}

macro_rules! sign {
    ($name:ident, $shape:literal, $glyph:literal) => {
        pub static $name: Sign = Sign {
            shape: Icon::svg(concat!("sign-", stringify!($name)), concat!(r#"<svg viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linejoin="round">"#, $shape, "</svg>")),
            glyph: Icon::svg(
                concat!("cut-", stringify!($name)),
                concat!(r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.500" stroke-linecap="round" stroke-linejoin="round"><path d=""#, $glyph, r#""/></svg>"#),
            ),
        };
    };
}

sign!(DONE_SIGN, r#"<circle cx="12" cy="12" r="10"/>"#, "m7.500 12 3 3 6-6");
sign!(ALERT_SIGN, r#"<circle cx="12" cy="12" r="10"/>"#, "M12 7v5.500M12 16.500h.01");
sign!(ASK_SIGN, r#"<circle cx="12" cy="12" r="10"/>"#, "M9.100 9a3 3 0 0 1 5.820 1c0 2-2.910 3-2.910 3M12 17h.01");
sign!(
    SHIELD_SIGN,
    r#"<path d="M20 13c0 5-3.500 7.500-7.660 8.950a1 1 0 0 1-.670-.01C7.500 20.500 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.500-1.200 6.240-2.720a1.170 1.170 0 0 1 1.520 0C14.510 3.810 17 5 19 5a1 1 0 0 1 1 1z"/>"#,
    "M12 8v4M12 16h.01"
);

/// A sign on `ground`, which shows through its glyph.
pub fn sign(s: &'static Sign, size: f32, ink: Color, ground: Color) -> El {
    row().size(size, size).child(icon(&s.shape, size).color(ink)).child(row().absolute(0.0, 0.0).child(icon(&s.glyph, size).color(ground)))
}

pub static CLAUDE: Icon = Icon::svg(
    "alma-claude",
    r#"<svg viewBox="0 0 24 24" fill="currentColor"><path d="M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z"/></svg>"#,
);
/// Codex's own mark, in its colours (lobehub/lobe-icons, MIT).
pub static CODEX: Icon = Icon::svg(
    "alma-codex",
    r##"<svg viewBox="2 2 20 20"><defs><linearGradient gradientUnits="userSpaceOnUse" id="c" x1="12" x2="12" y1="3" y2="21"><stop stop-color="#B1A7FF"/><stop offset=".5" stop-color="#7A9DFF"/><stop offset="1" stop-color="#3941FF"/></linearGradient></defs><path d="M9.064 3.344a4.578 4.578 0 012.285-.312c1 .115 1.891.54 2.673 1.275.01.01.024.017.037.021a.09.09 0 00.043 0 4.55 4.55 0 013.046.275l.047.022.116.057a4.581 4.581 0 012.188 2.399c.209.51.313 1.041.315 1.595a4.24 4.24 0 01-.134 1.223.123.123 0 00.03.115c.594.607.988 1.33 1.183 2.17.289 1.425-.007 2.71-.887 3.854l-.136.166a4.548 4.548 0 01-2.201 1.388.123.123 0 00-.081.076c-.191.551-.383 1.023-.74 1.494-.9 1.187-2.222 1.846-3.711 1.838-1.187-.006-2.239-.44-3.157-1.302a.107.107 0 00-.105-.024c-.388.125-.78.143-1.204.138a4.441 4.441 0 01-1.945-.466 4.544 4.544 0 01-1.61-1.335c-.152-.202-.303-.392-.414-.617a5.81 5.81 0 01-.37-.961 4.582 4.582 0 01-.014-2.298.124.124 0 00.006-.056.085.085 0 00-.027-.048 4.467 4.467 0 01-1.034-1.651 3.896 3.896 0 01-.251-1.192 5.189 5.189 0 01.141-1.6c.337-1.112.982-1.985 1.933-2.618.212-.141.413-.251.601-.33.215-.089.43-.164.646-.227a.098.098 0 00.065-.066 4.51 4.51 0 01.829-1.615 4.535 4.535 0 011.837-1.388zm3.482 10.565a.637.637 0 000 1.272h3.636a.637.637 0 100-1.272h-3.636zM8.462 9.23a.637.637 0 00-1.106.631l1.272 2.224-1.266 2.136a.636.636 0 101.095.649l1.454-2.455a.636.636 0 00.005-.64L8.462 9.23z" fill="url(#c)"/></svg>"##,
);
pub static PI: Icon = Icon::svg(
    "alma-pi",
    r#"<svg viewBox="165.29 165.29 469.43 469.43" fill="currentColor"><path d="M165.29 165.29H517.36V400H400V282.65H165.29Z"/><path d="M165.29 282.65H282.65V400H400V517.36H282.65V634.72H165.29Z"/><path d="M517.36 400H634.72V634.72H517.36Z"/></svg>"#,
);

pub fn agent(kind: &str) -> &'static Icon {
    match kind {
        "claude" => &CLAUDE,
        "codex" => &CODEX,
        "pi" => &PI,
        "" => &TERM,
        _ => &BOT,
    }
}

/// An agent's mark, in T3 Code's colours: Claude's is its own, the others are ink.
pub fn logo(t: &Theme, kind: &str, size: f32) -> El {
    match kind {
        "claude" => icon(agent(kind), size).color(Color::srgb(0xd97757)),
        "codex" | "pi" => icon(agent(kind), size).icon_one_color().color(t.fg),
        _ => icon(agent(kind), size).color(t.sub),
    }
}

/// The same, for one at rest.
pub fn quiet(t: &Theme, kind: &str, size: f32) -> El {
    icon(agent(kind), size).icon_one_color().color(t.mute)
}

/// What a step was done with.
pub fn step(name: &str) -> &'static Icon {
    match name {
        "Read" | "read" | "NotebookRead" => &FILE,
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "edit" | "write" | "apply_patch" => &PENCIL,
        "Bash" | "bash" | "shell" | "exec_command" => &TERM,
        "Grep" | "Glob" | "LS" | "grep" | "find" | "ls" => &SEARCH,
        "WebFetch" | "WebSearch" | "web_search" => &GLOBE,
        "Task" | "Agent" => &BOT,
        "TodoWrite" => &BOARD,
        _ => &SPARK,
    }
}
