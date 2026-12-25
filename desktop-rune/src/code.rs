//! Code in the colours of its language.

use rune::El;
use rune::el::rich_shared;
use rune_kit_core::syntax::{Highlight, Highlighter, SyntaxTheme, lang_for_path};

/// A file's colours, line by line, each from its line's start.
pub fn colours(path: &str, text: &str) -> Vec<Vec<Highlight>> {
    let Some(lang) = lang_for_path(path) else { return vec![] };
    let all = Highlighter::builtin().highlight(Some(lang), text);
    let mut out: Vec<Vec<Highlight>> = Vec::new();
    let (mut start, mut from) = (0, 0);
    for l in text.split_inclusive('\n') {
        let end = start + l.trim_end_matches(['\n', '\r']).len();
        while all.get(from).is_some_and(|h| h.0.end <= start) {
            from += 1;
        }
        let here = all[from..].iter().take_while(|h| h.0.start < end);
        out.push(here.map(|(r, p)| (r.start.max(start) - start..r.end.min(end) - start, *p)).filter(|h| h.0.start < h.0.end).collect());
        start += l.len();
    }
    out
}

/// One line on its own, as in a diff: `skip` bytes in is where its code starts.
pub fn line(path: &str, line: &str, skip: usize, dark: bool) -> El {
    let marks = lang_for_path(path).and_then(|lang| Some(Highlighter::builtin().highlight(Some(lang), line.get(skip..)?)));
    painted(line, marks.as_deref().unwrap_or_default(), skip, dark)
}

pub fn painted(line: &str, marks: &[Highlight], skip: usize, dark: bool) -> El {
    rich_shared(line.to_owned(), SyntaxTheme::neutral(dark).spans(marks, skip).into())
}

#[cfg(test)]
mod tests {
    use rune_kit_core::syntax::{Paint, Syntax};

    use super::*;

    #[test]
    fn a_files_colours_are_split_by_line() {
        let text = "/* a\nb */\r\nfn x() {}\n";
        let c = colours("a.rs", text);
        assert_eq!(c.len(), 3);
        assert_eq!((c[0][0].0.clone(), c[1][0].0.clone()), (0..4, 0..4), "a comment over two lines");
        assert_eq!(c[2][0], (0..3, Paint::Kind(Syntax::Keyword)));
        assert!(colours("notes", text).is_empty());
    }
}
