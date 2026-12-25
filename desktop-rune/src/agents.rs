//! The models an agent can be on, and how each agent is told: when it is
//! started, and in the middle of a chat.

use serde::Deserialize;
use serde_json::Value;

use crate::model::{read, read_list};

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub label: String,
    /// The levels this one takes, when it isn't all of its agent's.
    pub efforts: Option<Vec<String>>,
    pub default_effort: String,
}

/// A model and how hard it thinks; "" for the agent's own choice.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pick {
    pub model: String,
    pub effort: String,
}

/// What /api/herdr/models has for one agent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Models {
    pub list: Vec<Model>,
    pub efforts: Vec<String>,
    /// What it starts on by itself.
    pub current: Pick,
    model_args: Vec<String>,
    effort_args: Vec<String>,
    pub loading: bool,
}

impl Models {
    pub fn read(v: &Value) -> Models {
        Models {
            list: read_list(v.get("models")),
            efforts: read_list(v.get("efforts")),
            current: v.get("current").cloned().and_then(read).unwrap_or_default(),
            model_args: read_list(v.pointer("/launch/model")),
            effort_args: read_list(v.pointer("/launch/effort")),
            loading: v.get("loading").and_then(Value::as_bool).unwrap_or(false),
        }
    }

    /// The entry a running model is: transcripts name it in full
    /// ("claude-opus-5-6"), Claude Code's list by alias ("opus").
    pub fn find(&self, id: &str) -> Option<&Model> {
        if id.is_empty() {
            return None;
        }
        let low = id.to_ascii_lowercase();
        let is = |m: &&Model| m.id.eq_ignore_ascii_case(id);
        let tail = |m: &&Model| m.id.to_ascii_lowercase().rsplit_once('/').is_some_and(|(_, t)| t == low);
        let alias = |m: &&Model| low.starts_with("claude-") && low.split('-').any(|w| w == m.id);
        self.list.iter().find(is).or_else(|| self.list.iter().find(tail)).or_else(|| self.list.iter().find(alias))
    }

    pub fn levels(&self, model: &str) -> &[String] {
        self.find(model).and_then(|m| m.efforts.as_deref()).unwrap_or(&self.efforts)
    }

    /// The arguments that start the agent on `p`.
    pub fn args(&self, p: &Pick) -> Vec<String> {
        let fill = |args: &[String], hole: &str, with: &str| -> Vec<String> { if with.is_empty() { vec![] } else { args.iter().map(|a| a.replace(hole, with)).collect() } };
        let mut out = fill(&self.model_args, "{model}", &p.model);
        out.extend(fill(&self.effort_args, "{effort}", &p.effort));
        out
    }
}

/// What a running agent is told to be on `p`, `was` before: its own commands.
pub fn switch(agent: &str, was: &Pick, p: &Pick) -> Vec<String> {
    let model = p.model != was.model && !p.model.is_empty();
    let effort = p.effort != was.effort && !p.effort.is_empty();
    // Codex takes both at once, and a level only with its model.
    if agent == "codex" {
        let level = if effort { format!(" --reasoning={}", p.effort) } else { String::new() };
        return if model || effort { vec![format!("/model {}{level}", p.model)] } else { vec![] };
    }
    let (m, e) = match agent {
        "claude" | "agy" | "grok" => ("/model", "/effort"),
        "pi" => ("/model", "/thinking"),
        "omp" => ("/switch", "/effort"),
        _ => return vec![],
    };
    let mut out = Vec::new();
    if model {
        out.push(format!("{m} {}", p.model));
    }
    if effort {
        out.push(format!("{e} {}", p.effort));
    }
    out
}

/// "claude-opus-5-6" as people say it: "Opus 5.6".
pub fn model_name(id: &str) -> String {
    let id = id.rsplit('/').next().unwrap_or(id);
    let Some(rest) = id.strip_prefix("claude-") else {
        return id.strip_prefix("gpt-").map_or_else(|| id.to_owned(), |r| format!("GPT-{r}"));
    };
    let mut out = String::new();
    let mut digits = false;
    // A date at the end says nothing.
    for w in rest.split('-').filter(|w| !(w.len() == 8 && w.bytes().all(|b| b.is_ascii_digit()))) {
        let n = w.starts_with(|c: char| c.is_ascii_digit());
        if !out.is_empty() {
            out.push(if n && digits { '.' } else { ' ' });
        }
        let mut c = w.chars();
        out.extend(c.next().map(|f| f.to_ascii_uppercase()));
        out.push_str(c.as_str());
        digits = n;
    }
    out
}

pub fn effort_name(level: &str) -> &str {
    match level {
        "off" | "none" => "关",
        "minimal" => "最低",
        "low" => "低",
        "medium" => "中",
        "high" => "高",
        "xhigh" => "超高",
        "max" => "最高",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pick(model: &str, effort: &str) -> Pick {
        Pick { model: model.into(), effort: effort.into() }
    }

    #[test]
    fn a_running_model_is_found_under_its_alias() {
        let m = Models::read(&json!({
            "models": [{"id": "opus", "label": "Opus"}, {"id": "opus[1m]"}, {"id": "openai/gpt-5.5", "efforts": ["low"], "defaultEffort": "low"}],
            "efforts": ["low", "high"],
            "launch": {"model": ["--model", "{model}"], "effort": ["-c", "effort={effort}"]},
            "current": {"model": "opus", "effort": null},
        }));
        assert_eq!(m.find("claude-opus-5-6").map(|m| m.id.as_str()), Some("opus"));
        assert_eq!(m.levels("gpt-5.5"), ["low"]);
        assert_eq!(m.levels("claude-opus-5-6"), ["low", "high"]);
        assert_eq!(m.current, pick("opus", ""));
        assert_eq!(m.args(&pick("opus", "high")), ["--model", "opus", "-c", "effort=high"]);
        assert!(m.args(&Pick::default()).is_empty());
    }

    #[test]
    fn each_agent_is_told_its_own_way() {
        let was = pick("a", "low");
        assert_eq!(switch("claude", &was, &pick("b", "low")), ["/model b"]);
        assert_eq!(switch("pi", &was, &pick("a", "high")), ["/thinking high"]);
        assert_eq!(switch("codex", &was, &pick("a", "high")), ["/model a --reasoning=high"]);
        assert!(switch("codex", &was, &was).is_empty());
    }

    #[test]
    fn models_have_short_names() {
        assert_eq!(model_name("claude-opus-5-6"), "Opus 5.6");
        assert_eq!(model_name("claude-haiku-5-5-20260110"), "Haiku 5.5");
        assert_eq!(model_name("openai/gpt-5.5-codex"), "GPT-5.5-codex");
    }
}
