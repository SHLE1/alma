//! What can be typed by name in a message: the agent's commands after "/",
//! its skills after "$", the project's files and its subagents after "@".
//! No state, no drawing.

use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Command,
    Skill,
    File,
}

/// A name being typed: `text[start..end]`, its sign included, up to the caret.
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    pub sign: Sign,
    pub start: usize,
    pub end: usize,
    pub query: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Command {
    pub name: String,
    pub description: String,
    pub hint: String,
    /// command, skill, prompt, agent; "" for one of the agent's own.
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Command(Command),
    /// Codex's, typed as `$name`.
    Skill(Command),
    Subagent(Command),
    /// A path in the project; a folder's ends in "/".
    File(String),
}

/// The name under the caret, if one is being typed there.
pub fn typed(text: &str, caret: usize, agent: &str) -> Option<Typed> {
    let before = text.get(..caret)?;
    // Only at a word's end: moving through a message opens nothing.
    if text[caret..].chars().next().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let word = before.rfind(char::is_whitespace).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    let of = |sign, start: usize| Some(Typed { sign, start, end: caret, query: before[start + 1..].to_owned() });
    let name = |s: &str| s.chars().all(|c| c.is_alphanumeric() || "_:.-".contains(c));
    let w = &before[word..];
    if let Some(q) = w.strip_prefix('/') {
        // Agents take a command only as a message's first word.
        return if before[..word].trim().is_empty() && name(q) { of(Sign::Command, word) } else { None };
    }
    // "看一下@src" too, where nobody types a space; not "me@example.com".
    let opens = |i: usize| !before[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || "._-+/@$".contains(c));
    if let Some(i) = w.rfind('@').map(|i| word + i).filter(|i| opens(*i)) {
        return of(Sign::File, i);
    }
    let i = w.rfind('$').map(|i| word + i).filter(|i| agent == "codex" && opens(*i))?;
    let q = &before[i + 1..];
    // "$5" is money.
    if name(q) && !q.starts_with(|c: char| c.is_ascii_digit()) { of(Sign::Skill, i) } else { None }
}

/// `text` with `t` written out as `what`, and where the caret goes.
pub fn put(text: &str, t: &Typed, what: &str) -> (String, usize) {
    let (before, after) = (&text[..t.start], &text[t.end..]);
    // The agents know a name by the space before it.
    let lead = if before.chars().next_back().is_none_or(|c| c.is_whitespace() || c == '(') { "" } else { " " };
    let tail = if after.starts_with(' ') { "" } else { " " };
    let head = format!("{before}{lead}{what}{tail}");
    let caret = head.len() + usize::from(tail.is_empty());
    (head + after, caret)
}

/// What stands for `c` in a message to `agent`.
pub fn written(c: &Choice, agent: &str) -> String {
    match c {
        Choice::Command(c) => format!("/{}", c.name),
        Choice::Skill(c) => format!("${}", c.name),
        Choice::Subagent(c) => format!("@agent-{}", c.name),
        Choice::File(p) => {
            let p = if p.contains(char::is_whitespace) { format!("\"{p}\"") } else { p.clone() };
            // Claude and Pi read a file named after "@"; Codex's own list writes the bare path.
            if matches!(agent, "claude" | "pi" | "omp") { format!("@{p}") } else { p }
        }
    }
}

/// The commands `q` finds, best first.
pub fn find<'a>(all: impl IntoIterator<Item = &'a Command>, q: &str) -> Vec<&'a Command> {
    let q = q.to_lowercase();
    let rank = |c: &Command| {
        let n = c.name.to_lowercase();
        if n == q {
            0
        } else if n.split(':').any(|p| p.starts_with(&q)) || n.starts_with(&q) {
            1
        } else if n.contains(&q) {
            2
        } else if c.description.to_lowercase().contains(&q) {
            3
        } else {
            4
        }
    };
    let mut hits: Vec<(i32, &Command)> = all.into_iter().map(|c| (if q.is_empty() { 0 } else { rank(c) }, c)).filter(|h| h.0 < 4).collect();
    hits.sort_by_key(|h| h.0);
    hits.into_iter().map(|h| h.1).collect()
}

/// The agent's own commands that answer in a conversation; the rest open
/// something in its terminal.
pub fn own(agent: &str) -> Vec<Command> {
    let all: &[(&str, &str)] = match agent {
        "claude" => &[
            ("compact", "压缩上下文"),
            ("clear", "清空上下文"),
            ("context", "上下文用量"),
            ("cost", "本次会话的费用"),
            ("init", "生成 CLAUDE.md"),
            ("review", "审查 PR"),
            ("security-review", "检查安全问题"),
            ("pr-comments", "读取 PR 评论"),
            ("add-dir", "添加工作目录"),
            ("model", "切换模型"),
        ],
        "codex" => &[
            ("compact", "压缩上下文"),
            ("new", "清空上下文"),
            ("review", "审查改动"),
            ("diff", "查看改动"),
            ("status", "会话设置和用量"),
            ("init", "生成 AGENTS.md"),
            ("mcp", "MCP 工具"),
            ("model", "切换模型"),
            ("permissions", "审批方式"),
        ],
        "pi" => &[
            ("compact", "压缩上下文"),
            ("new", "清空上下文"),
            ("session", "会话信息和用量"),
            ("name", "会话改名"),
            ("reload", "重新加载扩展和技能"),
            ("model", "切换模型"),
            ("thinking", "思考强度"),
        ],
        _ => &[],
    };
    all.iter().map(|(n, d)| Command { name: (*n).into(), description: (*d).into(), ..Command::default() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, agent: &str) -> Option<(Sign, String)> {
        typed(text, text.len(), agent).map(|t| (t.sign, t.query))
    }

    #[test]
    fn a_name_is_known_by_its_sign() {
        let some = |s, q: &str| Some((s, q.to_owned()));
        assert_eq!(at("/", "claude"), some(Sign::Command, ""));
        assert_eq!(at("  /com", "claude"), some(Sign::Command, "com"));
        assert_eq!(at("fix /com", "claude"), None, "not a message's first word");
        assert_eq!(at("/usr/bin", "claude"), None, "a path");
        assert_eq!(at("/compact now", "claude"), None);
        assert_eq!(at("see @src/ui", "claude"), some(Sign::File, "src/ui"));
        assert_eq!(at("看一下@src", "claude"), some(Sign::File, "src"));
        assert_eq!(at("me@example.com", "claude"), None);
        assert_eq!(at("use $dep", "codex"), some(Sign::Skill, "dep"));
        assert_eq!(at("use $dep", "claude"), None);
        assert_eq!(at("costs $5", "codex"), None);
        assert_eq!(typed("@src done", 2, "claude"), None, "inside a word");
        assert_eq!(typed("a\n@x", 4, "claude").map(|t| t.start), Some(2));
    }

    #[test]
    fn a_choice_is_written_the_agents_way() {
        let t = |s: &str| typed(s, s.len(), "claude").unwrap();
        assert_eq!(put("看@co", &t("看@co"), "@a.rs"), ("看 @a.rs ".into(), 10));
        let mid = typed("see @co then", 7, "claude").unwrap();
        assert_eq!(put("see @co then", &mid, "@a.rs"), ("see @a.rs then".into(), 10));
        let f = Choice::File("a b.txt".into());
        assert_eq!(written(&f, "claude"), "@\"a b.txt\"");
        assert_eq!(written(&f, "codex"), "\"a b.txt\"");
    }

    #[test]
    fn names_come_before_descriptions() {
        let c = |n: &str, d: &str| Command { name: n.into(), description: d.into(), ..Command::default() };
        let all = [c("x", "about review"), c("pr-review", ""), c("team:review", ""), c("review", ""), c("zzz", "")];
        let names: Vec<&str> = find(&all, "review").iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["review", "team:review", "pr-review", "x"]);
    }
}
