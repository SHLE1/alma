//! What a message points at: words quoted from a reply, and comments on lines
//! of a file. They follow its words, each in a block of its own that the agent
//! reads as it is, and come apart again wherever the message is shown.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    /// None for a quote.
    pub file: String,
    pub lines: String,
    /// The quoted words, or the lines commented on.
    pub text: String,
    /// The comment.
    pub words: String,
}

impl Note {
    pub fn is_quote(&self) -> bool {
        self.file.is_empty()
    }

    /// It on one line: a comment by where it is.
    pub fn place(&self) -> String {
        let name = self.file.rsplit(['/', '\\']).next().unwrap_or_default();
        if self.lines.is_empty() { name.to_owned() } else { format!("{name}:{}", self.lines) }
    }

    pub fn line(&self) -> String {
        let said = if self.is_quote() || self.words.trim().is_empty() { &self.text } else { &self.words };
        said.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn block(&self) -> String {
        let text = self.text.trim_matches('\n');
        if self.is_quote() {
            return format!("<quote>\n{}\n</quote>", shut(text));
        }
        let attr = |s: &str| s.replace('&', "&amp;").replace('"', "&quot;");
        let words = shut(self.words.trim());
        format!("<comment file=\"{}\" lines=\"{}\">\n<code>\n{}\n</code>\n{words}\n</comment>", attr(&self.file), attr(&self.lines), shut(text))
    }

    /// The block `text` ends with, and what stands before it.
    fn last(text: &str) -> Option<(&str, Note)> {
        let start = |tag: &str| text.rmatch_indices(tag).map(|(i, _)| i).find(|i| *i == 0 || text[..*i].ends_with('\n'));
        if let Some(body) = text.strip_suffix("\n</quote>") {
            let at = start("<quote>\n")?;
            let text = open(body.get(at + "<quote>\n".len()..)?);
            return Some((text_before(body, at), Note { text, ..Note::default() }));
        }
        let body = text.strip_suffix("\n</comment>")?;
        let at = start("<comment file=\"")?;
        let (file, rest) = body.get(at + "<comment file=\"".len()..)?.split_once("\" lines=\"")?;
        let (lines, rest) = rest.split_once("\">\n<code>\n")?;
        let (code, words) = rest.rsplit_once("\n</code>\n")?;
        let attr = |s: &str| s.replace("&quot;", "\"").replace("&amp;", "&");
        Some((text_before(body, at), Note { file: attr(file), lines: attr(lines), text: open(code), words: open(words) }))
    }
}

fn text_before(text: &str, at: usize) -> &str {
    text[..at].trim_end()
}

const TAGS: [&str; 5] = ["<quote>", "</quote>", "<comment ", "</comment>", "</code>"];

/// Quoted words that hold these very tags must not end their block.
fn shut(text: &str) -> String {
    TAGS.iter().fold(text.to_owned(), |s, tag| s.replace(tag, &tag.replacen('<', "<\\", 1)))
}

fn open(text: &str) -> String {
    TAGS.iter().fold(text.to_owned(), |s, tag| s.replace(&tag.replacen('<', "<\\", 1), tag))
}

pub fn join(words: &str, notes: &[Note]) -> String {
    let words = Some(words.trim().to_owned()).filter(|w| !w.is_empty());
    words.into_iter().chain(notes.iter().map(Note::block)).collect::<Vec<_>>().join("\n\n")
}

/// A message's own words, and what it points at.
pub fn split(text: &str) -> (&str, Vec<Note>) {
    let (mut rest, mut out) = (text.trim(), Vec::new());
    while let Some((before, note)) = Note::last(rest) {
        out.push(note);
        rest = before;
    }
    out.reverse();
    (rest, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_comes_apart_as_it_was_put_together() {
        let notes = vec![
            Note { text: "第一段\n\n<quote>\nx\n</quote>".into(), ..Note::default() },
            Note { file: "src/a \"b\" & c.html".into(), lines: "12-18".into(), text: "+<code>\n+</code>\n+</comment>".into(), words: "换个写法\n\n再看看".into() },
            Note { file: "a.rs".into(), lines: "旧 3".into(), text: "-x".into(), words: String::new() },
        ];
        for words in ["改一下\n\n这里", ""] {
            assert_eq!(split(&join(words, &notes)), (words, notes.clone()));
        }
    }

    #[test]
    fn other_words_stay_as_they_are() {
        for s in ["<quote>", "a <quote>\nb\n</quote>", "看 <comment file=\"a\">", "</quote>", "\n</quote>x"] {
            assert_eq!(split(s), (s.trim(), vec![]));
        }
    }

    #[test]
    fn a_note_says_itself_on_one_line() {
        let n = Note { file: "src/view/talk.rs".into(), lines: "12".into(), text: "x".into(), words: "换\n掉".into() };
        assert_eq!((n.place().as_str(), n.line().as_str()), ("talk.rs:12", "换 掉"));
    }
}
