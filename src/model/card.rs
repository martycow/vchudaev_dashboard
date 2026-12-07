//! Fact cards: one Markdown file with a small frontmatter block per card.
//! Lists are written as JSON arrays (valid YAML flow syntax).

use serde::{Deserialize, Serialize};

pub const CARD_TYPES: [&str; 11] = [
    "identity", "story", "experience", "project", "skill", "metric", "uses", "archive", "education",
    "preference", "note",
];

pub fn type_label(t: &str) -> &'static str {
    match t {
        "identity" => "Identity",
        "story" => "Story",
        "experience" => "Experience",
        "project" => "Projects",
        "skill" => "Skills",
        "metric" => "Metrics",
        "uses" => "Uses",
        "archive" => "Archive",
        "education" => "Education",
        "preference" => "Preferences",
        _ => "Notes",
    }
}

pub fn type_icon(t: &str) -> &'static str {
    match t {
        "identity" => "👤",
        "story" => "📖",
        "experience" => "💼",
        "project" => "🎮",
        "skill" => "🔨",
        "metric" => "📈",
        "uses" => "💻",
        "archive" => "📦",
        "education" => "🎓",
        "preference" => "🔧",
        _ => "📝",
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub r#type: String,
    pub title: String,
    pub period: String,
    pub org: String,
    pub tags: Vec<String>,
    pub private: bool,
    pub images: Vec<String>,
    pub links: Vec<String>,
    pub updated: String,
    pub body: String,
}

impl Card {
    pub fn new() -> Self {
        Card { r#type: "note".into(), ..Default::default() }
    }

    pub fn visibility(&self) -> &'static str {
        if self.private { "private" } else { "public" }
    }

    pub fn subtitle(&self) -> String {
        [self.org.as_str(), self.period.as_str()]
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return true;
        }
        [&self.title, &self.org, &self.period, &self.body, &self.tags.join(" ")]
            .iter()
            .any(|s| s.to_lowercase().contains(&q))
    }

    pub fn parse(text: &str, id: &str) -> Card {
        let mut card = Card::new();
        card.id = id.to_string();
        let lines: Vec<&str> = text.split('\n').collect();
        let end = if lines.first().map(|l| l.trim()) == Some("---") {
            lines.iter().skip(1).position(|l| l.trim() == "---").map(|i| i + 1)
        } else {
            None
        };
        let Some(end) = end else {
            card.body = text.to_string();
            return card;
        };
        for line in &lines[1..end] {
            let Some((key, raw)) = line.split_once(':') else { continue };
            let raw = raw.trim();
            match key.trim() {
                "type" => {
                    let t = scalar(raw);
                    card.r#type = if CARD_TYPES.contains(&t.as_str()) { t } else { "note".into() };
                }
                "title" => card.title = scalar(raw),
                "period" => card.period = scalar(raw),
                "org" => card.org = scalar(raw),
                "tags" => card.tags = list(raw),
                "visibility" => card.private = scalar(raw) == "private",
                "images" => card.images = list(raw),
                "links" => card.links = list(raw),
                "updated" => card.updated = scalar(raw),
                _ => {}
            }
        }
        let mut rest = &lines[end + 1..];
        while rest.first().is_some_and(|l| l.is_empty()) {
            rest = &rest[1..];
        }
        card.body = rest.join("\n");
        card
    }

    pub fn serialize(&self) -> String {
        let mut out = String::from("---\n");
        out += &format!("type: {}\n", self.r#type);
        out += &format!("title: {}\n", quote(&self.title));
        if !self.period.is_empty() {
            out += &format!("period: {}\n", quote(&self.period));
        }
        if !self.org.is_empty() {
            out += &format!("org: {}\n", quote(&self.org));
        }
        out += &format!("tags: {}\n", json_list(&self.tags));
        out += &format!("visibility: {}\n", self.visibility());
        if !self.images.is_empty() {
            out += &format!("images: {}\n", json_list(&self.images));
        }
        if !self.links.is_empty() {
            out += &format!("links: {}\n", json_list(&self.links));
        }
        out += &format!("updated: {}\n---\n\n", self.updated);
        out += self.body.trim();
        out.push('\n');
        out
    }

    /// Plain text form for prompts.
    pub fn prompt_text(&self) -> String {
        let mut s = format!("### [{}] {}  (id: {}, {})\n", self.r#type, self.title, self.id, self.visibility());
        if !self.org.is_empty() {
            s += &format!("org: {}\n", self.org);
        }
        if !self.period.is_empty() {
            s += &format!("period: {}\n", self.period);
        }
        if !self.tags.is_empty() {
            s += &format!("tags: {}\n", self.tags.join(", "));
        }
        if !self.images.is_empty() {
            s += &format!("images: {}\n", self.images.join(" | "));
        }
        if !self.links.is_empty() {
            s += &format!("links: {}\n", self.links.join(" | "));
        }
        s += self.body.trim();
        s
    }
}

pub fn slug(title: &str) -> String {
    let mut s = String::new();
    for ch in title.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch);
        } else if !s.ends_with('-') {
            s.push('-');
        }
    }
    let s = s.trim_matches('-');
    if s.is_empty() { "card".into() } else { s.chars().take(60).collect::<String>().trim_matches('-').to_string() }
}

fn scalar(raw: &str) -> String {
    if raw.starts_with('"') {
        if let Ok(s) = serde_json::from_str::<String>(raw) {
            return s;
        }
    }
    if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        return raw[1..raw.len() - 1].to_string();
    }
    raw.to_string()
}

fn list(raw: &str) -> Vec<String> {
    if raw.starts_with('[') {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(raw) {
            return v;
        }
    }
    // tolerate hand-written `[a, b]`
    raw.trim_matches(|c| c == '[' || c == ']')
        .split(',')
        .map(|s| s.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn json_list(a: &[String]) -> String {
    format!("[{}]", a.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let text = "---\ntype: project\ntitle: \"A: \\\"B\\\"\"\nperiod: \"2023–2024\"\norg: \"Cubic Games\"\ntags: [\"AI\", \"Tools\"]\nvisibility: private\nimages: [\"Showcase/a b.png\"]\nupdated: 2026-12-06\n---\n\nBody line.\n\nMore.\n";
        let c = Card::parse(text, "x");
        assert_eq!(c.title, "A: \"B\"");
        assert_eq!(c.tags, vec!["AI", "Tools"]);
        assert!(c.private);
        assert_eq!(c.serialize(), text);
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("project-Block City Wars 2: NPC"), "project-block-city-wars-2-npc");
        assert_eq!(slug("—"), "card");
    }
}
