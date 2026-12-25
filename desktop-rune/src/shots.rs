//! Pictures in a message. Agents take them by path, so a message with
//! pictures is their paths, then its words, each on a line of its own: Claude
//! Code takes the picture itself only from such a line, and writes
//! `[Image #1]` in its place.

const KINDS: [(&str, &str); 5] = [("png", "image/png"), ("jpg", "image/jpeg"), ("jpeg", "image/jpeg"), ("gif", "image/gif"), ("webp", "image/webp")];

/// The media type of a picture that can be shown, by its name.
pub fn kind(path: &str) -> Option<&'static str> {
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    KINDS.iter().find(|(e, _)| *e == ext).map(|(_, m)| *m)
}

pub fn join<'a>(paths: impl IntoIterator<Item = &'a str>, words: &str) -> String {
    let mut out: Vec<String> = paths.into_iter().map(|p| if p.contains(char::is_whitespace) { format!("\"{p}\"") } else { p.to_owned() }).collect();
    let words = words.trim();
    if !words.is_empty() {
        out.push(words.to_owned());
    }
    out.join("\n")
}

/// A message without the tags Claude Code writes around one that was pasted
/// in, as alma-core gives it any that is not a command:
/// `<pasted_content id="1a2b">`, and the same id again at its end.
pub fn unpasted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        let tag = &rest[at..];
        let own = tag.strip_prefix("</").or_else(|| tag.strip_prefix('<')).and_then(|t| t.strip_prefix("pasted_content id=\""));
        let after = own.and_then(|t| t.split_once("\">")).filter(|(id, _)| id.bytes().all(|b| b.is_ascii_alphanumeric()));
        out.push_str(&rest[..at]);
        rest = after.map_or_else(
            || {
                out.push('<');
                &tag[1..]
            },
            |(_, r)| r,
        );
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// The pictures a message starts with, and its words.
pub fn split(text: &str) -> (Vec<String>, &str) {
    let mut paths = Vec::new();
    let mut rest = text.trim();
    loop {
        let (one, after) = match rest.strip_prefix('"') {
            Some(r) => match r.split_once('"') {
                Some(v) => v,
                None => break,
            },
            None => rest.split_at(rest.find(char::is_whitespace).unwrap_or(rest.len())),
        };
        let tag = one.strip_prefix("[Image");
        if uploaded(one) {
            paths.push(one.to_owned());
            rest = after.trim_start();
        } else if let Some((n, after)) = tag.and_then(|_| rest.strip_prefix("[Image #")?.split_once(']'))
            && n.bytes().all(|b| b.is_ascii_digit())
        {
            rest = after.trim_start();
        } else {
            break;
        }
    }
    (paths, rest)
}

/// Only what alma-core was given to keep: a path someone typed stays words.
fn uploaded(path: &str) -> bool {
    kind(path).is_some() && path.replace('\\', "/").contains("/herdr/uploads/")
}

/// Where alma-core serves one of them.
pub fn url(path: &str) -> String {
    format!("/api/herdr/file?path={}", crate::net::enc(path))
}

/// A message on one line of a list.
pub fn line(text: &str) -> String {
    let (paths, words) = split(text);
    match crate::notes::split(words) {
        (words, _) if !words.is_empty() => words.lines().next().unwrap_or_default().to_owned(),
        (_, notes) if !notes.is_empty() => notes[0].line(),
        _ if !paths.is_empty() => "图片".to_owned(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_message_is_what_was_written() {
        assert_eq!(unpasted("\n\n<pasted_content id=\"4888\">\na < b\n\n<quote>\nx\n</quote>\n</pasted_content id=\"4888\">\n"), "a < b\n\n<quote>\nx\n</quote>");
        assert_eq!(unpasted("看 <pasted_content> 和 <b>"), "看 <pasted_content> 和 <b>");
    }

    #[test]
    fn a_message_comes_apart_as_it_was_put_together() {
        let paths = ["/home/a/herdr/uploads/1.png", "/Users/a/Application Support/herdr/uploads/2.jpg"];
        let text = join(paths, " 看这两张\n哪里不对 ");
        assert_eq!(text, "/home/a/herdr/uploads/1.png\n\"/Users/a/Application Support/herdr/uploads/2.jpg\"\n看这两张\n哪里不对");
        assert_eq!(split(&text), (paths.map(str::to_owned).to_vec(), "看这两张\n哪里不对"));
        assert_eq!(split(&join(paths, "")).1, "");
        assert_eq!(line(&join(paths, "")), "图片");
    }

    #[test]
    fn words_stay_words() {
        for s in ["/home/a/1.png 看看", "\"没有闭合", "[Image 说明] 好", "/deploy", "看 /x/herdr/uploads/1.png", "", "[Image #x] a"] {
            assert_eq!(split(s), (vec![], s));
        }
        assert_eq!(split("[Image #1] [Image #2] look"), (vec![], "look"));
    }
}
