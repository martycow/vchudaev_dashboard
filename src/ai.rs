//! AI engines (Claude API, OpenAI Responses API, `claude -p`) and the prompts.

use crate::keychain;
use crate::model::{CARD_TYPES, Card, ComposeTarget, Settings};
use crate::shell;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader};
use std::time::Duration;

pub const PROVIDERS: [(&str, &str); 3] = [
    ("claudeAPI", "Claude API"),
    ("openAIAPI", "OpenAI API (ChatGPT)"),
    ("claudeCLI", "Claude Code CLI (claude -p)"),
];

fn agent(timeout_s: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(timeout_s)))
        .build()
        .into()
}

fn anthropic_key() -> Result<String, String> {
    keychain::get(keychain::ANTHROPIC)
        .or_else(|| std::env::var("ANTHROPIC_API_KEY").ok())
        .ok_or_else(|| "No Anthropic API key. Add it in Settings → AI.".to_string())
}

fn openai_key() -> Result<String, String> {
    keychain::get(keychain::OPENAI)
        .or_else(|| std::env::var("OPENAI_API_KEY").ok())
        .ok_or_else(|| "No OpenAI API key. Add it in Settings → AI.".to_string())
}

fn http_error(status: u16, body: &str) -> String {
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from))
        .unwrap_or_else(|| body.chars().take(400).collect());
    format!("HTTP {status}: {msg}")
}

/// One request in, one text out. `on_delta` gets the text so far where the engine streams.
pub fn complete(s: &Settings, system: &str, user: &str, on_delta: &mut dyn FnMut(&str)) -> Result<String, String> {
    match s.provider.as_str() {
        "openAIAPI" => openai(&s.openai_model, system, user, on_delta),
        "claudeCLI" => claude_cli(&s.cli_model, system, user, on_delta),
        _ => claude_api(&s.claude_model, &s.claude_effort, system, user, on_delta),
    }
}

fn claude_api(model: &str, effort: &str, system: &str, user: &str, on_delta: &mut dyn FnMut(&str)) -> Result<String, String> {
    let key = anthropic_key()?;
    let body = json!({
        "model": model,
        "max_tokens": 64000,
        "stream": true,
        "system": system,
        "thinking": {"type": "adaptive"},
        "output_config": {"effort": effort},
        // If a safety classifier declines, the API retries on a fallback model.
        "fallbacks": "default",
        "messages": [{"role": "user", "content": user}],
    });
    let mut resp = agent(900)
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", &key)
        .header("anthropic-version", "2026-10-21")
        .header("anthropic-beta", "server-side-fallback-2026-07-01")
        .header("content-type", "application/json")
        .send_json(&body)
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        return Err(http_error(status, &text));
    }
    let mut text = String::new();
    let mut stop = String::new();
    let reader = BufReader::new(resp.body_mut().as_reader());
    for line in reader.lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Some(data) = line.strip_prefix("data:") else { continue };
        let Ok(ev) = serde_json::from_str::<Value>(data.trim()) else { continue };
        match ev["type"].as_str() {
            Some("content_block_delta") => {
                if ev["delta"]["type"] == "text_delta" {
                    if let Some(t) = ev["delta"]["text"].as_str() {
                        text.push_str(t);
                        on_delta(&text);
                    }
                }
            }
            Some("message_delta") => {
                if let Some(s) = ev["delta"]["stop_reason"].as_str() {
                    stop = s.to_string();
                }
            }
            Some("error") => {
                return Err(format!("Claude API error: {}", ev["error"]["message"].as_str().unwrap_or(data)));
            }
            _ => {}
        }
    }
    match stop.as_str() {
        "refusal" => Err("Claude declined this request (refusal). Try rewording the need.".into()),
        "max_tokens" => Err("The answer hit max_tokens and was cut off.".into()),
        _ => Ok(text),
    }
}

fn openai(model: &str, system: &str, user: &str, on_delta: &mut dyn FnMut(&str)) -> Result<String, String> {
    let key = openai_key()?;
    if model.is_empty() {
        return Err("Pick an OpenAI model in Settings → AI (Load models).".into());
    }
    on_delta(&format!("Waiting for {model}…"));
    let mut resp = agent(900)
        .post("https://api.openai.com/v1/responses")
        .header("Authorization", &format!("Bearer {key}"))
        .send_json(&json!({"model": model, "instructions": system, "input": user}))
        .map_err(|e| e.to_string())?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    if !(200..300).contains(&status) {
        return Err(http_error(status, &body));
    }
    let obj: Value = serde_json::from_str(&body).map_err(|_| "Unexpected OpenAI response".to_string())?;
    if let Some(t) = obj["output_text"].as_str() {
        return Ok(t.to_string());
    }
    let mut text = String::new();
    for item in obj["output"].as_array().into_iter().flatten() {
        for c in item["content"].as_array().into_iter().flatten() {
            if c["type"] == "output_text" {
                text.push_str(c["text"].as_str().unwrap_or(""));
            }
        }
    }
    Ok(text)
}

fn claude_cli(model: &str, system: &str, user: &str, on_delta: &mut dyn FnMut(&str)) -> Result<String, String> {
    let claude = shell::which("claude").ok_or("`claude` CLI not found in PATH.")?;
    let tmp = std::env::temp_dir().join("vsm-cli");
    let _ = std::fs::create_dir_all(&tmp);
    on_delta(&format!("Running claude -p ({model})…"));
    let mut args = vec!["-p", "--output-format", "text", "--tools", "", "--no-session-persistence", "--system-prompt", system];
    if !model.is_empty() {
        args.extend(["--model", model]);
    }
    let r = shell::run(&claude, &args, Some(&tmp), Some(user));
    if !r.ok() {
        return Err(format!("claude -p failed ({}): {}", r.status, r.combined()));
    }
    Ok(r.stdout)
}

pub fn list_models(provider: &str) -> Result<Vec<String>, String> {
    let ids = |body: &str| -> Vec<String> {
        serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|v| v["data"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|m| m["id"].as_str().map(String::from))
            .collect()
    };
    match provider {
        "claudeCLI" => Ok(vec!["opus".into(), "sonnet".into(), "haiku".into()]),
        "openAIAPI" => {
            let mut resp = agent(60)
                .get("https://api.openai.com/v1/models")
                .header("Authorization", &format!("Bearer {}", openai_key()?))
                .call()
                .map_err(|e| e.to_string())?;
            let status = resp.status().as_u16();
            let body = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
            if !(200..300).contains(&status) {
                return Err(http_error(status, &body));
            }
            let mut v = ids(&body);
            v.sort();
            Ok(v)
        }
        _ => {
            let mut resp = agent(60)
                .get("https://api.anthropic.com/v1/models?limit=100")
                .header("x-api-key", &anthropic_key()?)
                .header("anthropic-version", "2026-10-21")
                .call()
                .map_err(|e| e.to_string())?;
            let status = resp.status().as_u16();
            let body = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
            if !(200..300).contains(&status) {
                return Err(http_error(status, &body));
            }
            Ok(ids(&body))
        }
    }
}

// ---- prompts

pub fn system_prompt(style: &str) -> String {
    format!(
        "You write content for the personal portfolio site (vchudaev.dev) and resumes of Viacheslav (Slava) Chudaev, a Unity gameplay and software engineer.\n\n\
Rules:\n\
- Use only facts from the FACT CARDS and from the CURRENT FILE. Never invent employers, titles, dates, metrics, technologies or achievements. If the need asks for something the cards do not support, leave it out.\n\
- Cards marked private are background only. Never put phone numbers, personal e-mail, salary or other private details into the output.\n\
- Keep what already works in the current file: structure, links, image paths and wording that the cards still support. Change what the need and the cards call for.\n\
- Reply with the complete new content of the target file and nothing else: no preface, no explanation, no code fences.\n\n\
Style guide:\n{style}"
    )
}

fn cards_block(cards: &[&Card]) -> String {
    cards.iter().map(|c| c.prompt_text()).collect::<Vec<_>>().join("\n\n")
}

pub fn user_prompt(target: &ComposeTarget, need: &str, current: Option<&str>, cards: &[&Card]) -> String {
    let need = if need.trim().is_empty() { "Refresh the file so it matches the fact cards." } else { need.trim() };
    let mut s = format!(
        "TARGET: {}\nFILE: {}\n\nTARGET INSTRUCTIONS:\n{}\n\nCURRENT NEED:\n{}\n\n",
        target.name, target.path, target.instructions, need
    );
    match current {
        Some(c) if !c.is_empty() => s += &format!("<current_file>\n{c}\n</current_file>\n\n"),
        _ => s += "The file does not exist yet. Create it.\n\n",
    }
    s += &format!("<fact_cards>\n{}\n</fact_cards>\n", cards_block(cards));
    s
}

pub fn check_prompt(new_text: &str, current: Option<&str>, cards: &[&Card]) -> (String, String) {
    let system = "You are a strict fact checker for a resume and portfolio site. Compare the NEW FILE with the FACT CARDS and the OLD FILE.\n\
List every claim in the NEW FILE (number, metric, employer, title, date, technology, achievement) that neither the cards nor the old file support, and any private detail (phone, personal e-mail, salary) that leaked.\n\
Answer in Russian, one short bullet per problem, quoting the claim. If there are no problems, answer exactly: OK";
    let mut user = format!("<new_file>\n{new_text}\n</new_file>\n\n");
    if let Some(c) = current.filter(|c| !c.is_empty()) {
        user += &format!("<old_file>\n{c}\n</old_file>\n\n");
    }
    user += &format!("<fact_cards>\n{}\n</fact_cards>", cards_block(cards));
    (system.into(), user)
}

pub fn capture_prompt(text: &str, existing: &[Card]) -> (String, String) {
    let system = format!(
        "You turn raw notes about Viacheslav (Slava) Chudaev's life and career into atomic fact cards for his portfolio CMS.\n\
One card = one fact or one closely related group of facts (a job, a project, a skill area, a metric, a story episode, a tool he uses).\n\
Keep his own wording and every concrete detail (names, numbers, dates). Do not invent anything. Write card bodies in English Markdown; translate from Russian if needed.\n\
Card types: {}. Use visibility \"private\" for salary, contacts, health, family, or anything he would not show recruiters.\n\
Skip facts that an existing card already covers.\n\
Reply with a JSON array only, no code fences. Each element:\n\
{{\"type\": \"...\", \"title\": \"...\", \"period\": \"\", \"org\": \"\", \"tags\": [], \"visibility\": \"public\", \"body\": \"...\"}}",
        CARD_TYPES.join(", ")
    );
    let titles: Vec<String> = existing.iter().map(|c| format!("- [{}] {}", c.r#type, c.title)).collect();
    (system, format!("EXISTING CARD TITLES:\n{}\n\nNOTES:\n{}", titles.join("\n"), text))
}

pub fn parse_capture(raw: &str) -> Result<Vec<Card>, String> {
    let cleaned = strip_fences(raw);
    let err = "The model did not return a JSON array of cards.";
    let (start, end) = (cleaned.find('[').ok_or(err)?, cleaned.rfind(']').ok_or(err)?);
    if end < start {
        return Err(err.into());
    }
    let arr: Vec<Value> = serde_json::from_str(&cleaned[start..=end]).map_err(|_| err.to_string())?;
    Ok(arr
        .iter()
        .map(|o| {
            let s = |k: &str| o[k].as_str().unwrap_or("").to_string();
            let t = s("type");
            Card {
                id: String::new(),
                r#type: if CARD_TYPES.contains(&t.as_str()) { t } else { "note".into() },
                title: if s("title").is_empty() { "Untitled".into() } else { s("title") },
                period: s("period"),
                org: s("org"),
                tags: o["tags"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
                private: s("visibility") == "private",
                body: s("body"),
                ..Default::default()
            }
        })
        .collect())
}

/// Removes a ``` fence if the model wrapped the whole file in one.
pub fn strip_fences(s: &str) -> String {
    let mut t = s.trim();
    if t.starts_with("```") {
        if let Some(nl) = t.find('\n') {
            t = &t[nl + 1..];
        }
        t = t.strip_suffix("```").unwrap_or(t);
    }
    format!("{}\n", t.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fences_and_capture() {
        assert_eq!(strip_fences("```md\nhello\n```"), "hello\n");
        let cards = parse_capture("Here: [{\"type\":\"skill\",\"title\":\"Rust\",\"visibility\":\"private\",\"tags\":[\"a\"],\"body\":\"b\"}]").unwrap();
        assert_eq!(cards[0].r#type, "skill");
        assert!(cards[0].private);
    }
}
