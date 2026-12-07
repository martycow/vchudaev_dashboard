//! MCP server over stdio (JSON-RPC 2.0, one message per line), started with
//! `dashboard --mcp`. It works on the same files as the window does.

use crate::ai;
use crate::model::applications::STAGES;
use crate::model::settings::REPOS;
use crate::model::{CARD_TYPES, Card, JobApplication, Store, today};
use crate::shell;
use serde_json::{Value, json};
use std::io::{BufRead, Write};

const INSTRUCTIONS: &str = "Manages Slava Chudaev's portfolio: fact cards and job applications in vchudaev_journey, AI composition of resume and site files, git publish for the four vchudaev_* repos. Write 'resume' without an accent. Publishing pushes to GitHub; resume and site are public.";

pub fn run() {
    let mut store = Store::load();
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = handle(&mut store, &line) {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{reply}");
            let _ = out.flush();
        }
    }
}

pub fn handle(store: &mut Store, line: &str) -> Option<Value> {
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error"}}));
    };
    let id = msg.get("id").cloned().filter(|v| !v.is_null())?; // notifications get no reply
    let method = msg["method"].as_str().unwrap_or("");
    let params = &msg["params"];
    let result = match method {
        "initialize" => json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {"listChanged": false}},
            "serverInfo": {"name": "vchudaev-dashboard", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS,
        }),
        "ping" => json!({}),
        "tools/list" => json!({"tools": tools()}),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            match call(store, name, &params["arguments"]) {
                Ok(text) => json!({"content": [{"type": "text", "text": text}], "isError": false}),
                Err(e) => json!({"content": [{"type": "text", "text": format!("Error: {e}")}], "isError": true}),
            }
        }
        _ => {
            return Some(json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("Method not found: {method}")}}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

fn schema(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required, "additionalProperties": false})
}

pub fn tools() -> Vec<Value> {
    let s = json!({"type": "string"});
    let list = json!({"type": "array", "items": {"type": "string"}});
    let tool = |name: &str, description: &str, input: Value| json!({"name": name, "description": description, "inputSchema": input});
    vec![
        tool("list_cards", "List fact cards (id, type, title, org, period, visibility). Optional filter by type and a text query.",
             schema(json!({"type": {"type": "string", "enum": CARD_TYPES}, "query": s}), &[])),
        tool("get_card", "Read one fact card in full (frontmatter and Markdown body).", schema(json!({"id": s}), &["id"])),
        tool("upsert_card", "Create a fact card (omit id) or update one (give id; only the fields you pass change). Use visibility 'private' for salary, contacts, family or anything recruiters must not see.",
             schema(json!({"id": s, "type": {"type": "string", "enum": CARD_TYPES}, "title": s, "period": s, "org": s, "tags": list,
                           "visibility": {"type": "string", "enum": ["public", "private"]}, "images": list, "links": list, "body": s}), &[])),
        tool("delete_card", "Move a fact card file to the macOS Trash.", schema(json!({"id": s}), &["id"])),
        tool("list_applications", "List job applications (SQLite database, exported to vchudaev_journey/Applications.md). filter: active (default), all or closed.",
             schema(json!({"filter": {"type": "string", "enum": ["active", "all", "closed"]}, "query": s}), &[])),
        tool("upsert_application", "Add a job application (omit number) or update one by its number; only the fields you pass change. Dates are YYYY-MM-DD.",
             schema(json!({"number": {"type": "integer"}, "company": s, "role": s, "location": s, "applied": s,
                           "stage": {"type": "string", "enum": STAGES}, "next_step": s, "due": s, "notes": s}), &[])),
        tool("list_targets", "List the files the AI can compose (resumes, README, site pages, cover letter) with their repo and path.", schema(json!({}), &[])),
        tool("compose", "Compose a target file from the fact cards with the AI engine chosen in the app (Claude API, OpenAI or claude -p). Returns the new text. With save=true it also writes the file (nothing is committed).",
             schema(json!({"target_id": s, "need": s, "include_private": {"type": "boolean"}, "save": {"type": "boolean"}}), &["target_id"])),
        tool("write_target", "Write text you prepared yourself to a compose target file (nothing is committed).",
             schema(json!({"target_id": s, "text": s}), &["target_id", "text"])),
        tool("repo_status", "Branch, changed files and ahead/behind counts for vchudaev_journey, vchudaev_resume, vchudaev_site and the app repo.", schema(json!({}), &[])),
        tool("regenerate_resumes", "Rebuild PDF and DOCX for every Resume_*.md in vchudaev_resume with resume-gen.", schema(json!({}), &[])),
        tool("publish", "git add + commit + push the listed files of one repo. vchudaev_resume and vchudaev_site are PUBLIC and the push redeploys vchudaev.dev: only call this when the user asked to publish.",
             schema(json!({"repo": {"type": "string", "enum": REPOS}, "files": list, "message": s}), &["repo", "files", "message"])),
    ]
}

fn strings(v: &Value) -> Option<Vec<String>> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|_| "[]".into())
}

pub fn regenerate_resumes(store: &Store) -> Result<String, String> {
    regenerate(&store.settings, &store.resume_files())
}

/// Where the resume-gen tool is: inside the app bundle, or built in the repo's Tools folder.
fn resume_gen(settings: &crate::model::Settings) -> Result<std::path::PathBuf, String> {
    let beside = std::env::current_exe().ok().and_then(|e| e.canonicalize().ok()).and_then(|e| e.parent().map(|p| p.join("resume-gen")));
    if let Some(p) = beside.filter(|p| p.exists()) {
        return Ok(p);
    }
    let tool = settings.repo_path("manager").join("Tools/resume-gen");
    let built = tool.join("target/release/resume-gen");
    if built.exists() {
        return Ok(built);
    }
    if !tool.join("Cargo.toml").exists() {
        return Err(format!("{} not found. Check the Dashboard repo path in Settings, General.", tool.display()));
    }
    let build = shell::run("cargo", &["build", "--release"], Some(&tool), None);
    if build.ok() && built.exists() { Ok(built) } else { Err(format!("resume-gen did not build:\n{}", build.combined())) }
}

/// Makes a PDF and a DOCX next to each resume Markdown file.
pub fn regenerate(settings: &crate::model::Settings, files: &[String]) -> Result<String, String> {
    if files.is_empty() {
        return Err("No Resume_*.md found.".into());
    }
    let tool = resume_gen(settings)?;
    let tool = tool.to_string_lossy().to_string();
    let args: Vec<&str> = files.iter().map(|s| s.as_str()).collect();
    let r = shell::run(&tool, &args, Some(&settings.repo_path("resume")), None);
    if r.ok() { Ok(r.combined()) } else { Err(r.combined()) }
}

fn call(store: &mut Store, name: &str, a: &Value) -> Result<String, String> {
    let text = |k: &str| a[k].as_str().map(String::from);
    match name {
        "list_cards" => {
            store.reload_cards();
            let cards: Vec<Value> = store
                .cards
                .iter()
                .filter(|c| text("type").is_none_or(|t| c.r#type == t))
                .filter(|c| text("query").is_none_or(|q| c.matches(&q)))
                .map(|c| json!({"id": c.id, "type": c.r#type, "title": c.title, "org": c.org, "period": c.period, "visibility": c.visibility()}))
                .collect();
            Ok(pretty(&json!(cards)))
        }
        "get_card" => {
            store.reload_cards();
            let id = text("id").unwrap_or_default();
            store.card(&id).map(|c| c.serialize()).ok_or("No card with that id.".into())
        }
        "upsert_card" => {
            store.reload_cards();
            let id = text("id").unwrap_or_default();
            let mut c = if id.is_empty() {
                Card::new()
            } else {
                store.card(&id).cloned().ok_or(format!("No card with id {id}."))?
            };
            if let Some(v) = text("type").filter(|t| CARD_TYPES.contains(&t.as_str())) {
                c.r#type = v;
            }
            if let Some(v) = text("title") {
                c.title = v;
            }
            if let Some(v) = text("period") {
                c.period = v;
            }
            if let Some(v) = text("org") {
                c.org = v;
            }
            if let Some(v) = strings(&a["tags"]) {
                c.tags = v;
            }
            if let Some(v) = text("visibility") {
                c.private = v == "private";
            }
            if let Some(v) = strings(&a["images"]) {
                c.images = v;
            }
            if let Some(v) = strings(&a["links"]) {
                c.links = v;
            }
            if let Some(v) = text("body") {
                c.body = v;
            }
            if c.id.is_empty() {
                let saved = store.add_card(&c)?;
                return Ok(format!("Created card {}.", saved.id));
            }
            store.update_card(&c)?;
            Ok(format!("Updated card {}.", c.id))
        }
        "delete_card" => {
            store.reload_cards();
            let id = text("id").unwrap_or_default();
            if store.card(&id).is_none() {
                return Err("No card with that id.".into());
            }
            store.delete_card(&id)?;
            Ok(format!("Moved {id}.md to the Trash."))
        }
        "list_applications" => {
            store.reload_applications();
            let filter = text("filter").unwrap_or_else(|| "active".into());
            let t = today();
            let rows: Vec<Value> = store
                .applications
                .rows
                .iter()
                .filter(|r| match filter.as_str() {
                    "all" => true,
                    "closed" => !r.is_active(),
                    _ => r.is_active(),
                })
                .filter(|r| text("query").is_none_or(|q| r.matches(&q)))
                .map(|r| json!({"number": r.number, "company": r.company, "role": r.role, "location": r.location, "applied": r.applied,
                                "stage": r.stage, "next_step": r.next_step, "due": r.due, "notes": r.notes, "overdue": r.is_overdue(&t)}))
                .collect();
            Ok(pretty(&json!(rows)))
        }
        "upsert_application" => {
            store.reload_applications();
            let number = a["number"].as_u64().map(|n| n as u32);
            let existing = number.and_then(|n| store.applications.rows.iter().position(|r| r.number == n));
            let mut row = match existing {
                Some(i) => store.applications.rows[i].clone(),
                None => JobApplication {
                    number: store.applications.next_number(),
                    applied: today(),
                    stage: "applied".into(),
                    ..Default::default()
                },
            };
            if let Some(v) = text("company") {
                row.company = v;
            }
            if let Some(v) = text("role") {
                row.role = v;
            }
            if let Some(v) = text("location") {
                row.location = v;
            }
            if let Some(v) = text("applied") {
                row.applied = v;
            }
            if let Some(v) = text("stage").filter(|s| STAGES.contains(&s.as_str())) {
                row.stage = v;
            }
            if let Some(v) = text("next_step") {
                row.next_step = v;
            }
            if let Some(v) = text("due") {
                row.due = v;
            }
            if let Some(v) = text("notes") {
                row.notes = v;
            }
            let line = format!("{} application #{} ({}).", if existing.is_some() { "Updated" } else { "Added" }, row.number, row.company);
            match existing {
                Some(i) => store.applications.rows[i] = row,
                None => store.applications.rows.push(row),
            }
            store.save_applications_as("mcp")?;
            Ok(line)
        }
        "list_targets" => {
            let v: Vec<Value> = store
                .settings
                .targets
                .iter()
                .map(|t| json!({"id": t.id, "name": t.name, "repo": t.repo, "path": t.path, "exists": store.target_path(t).exists()}))
                .collect();
            Ok(pretty(&json!(v)))
        }
        "compose" => {
            store.reload_cards();
            let t = target(store, a)?;
            let include_private = a["include_private"].as_bool().unwrap_or(t.include_private);
            let current = store.read_target(&t);
            let cards = store.cards_for_prompt(include_private);
            let user = ai::user_prompt(&t, &text("need").unwrap_or_default(), current.as_deref(), &cards);
            let system = ai::system_prompt(&store.settings.style_guide);
            let out = ai::strip_fences(&ai::complete(&store.settings, &system, &user, &mut |_| {})?);
            if a["save"].as_bool() == Some(true) {
                store.write_target(&t, &out)?;
                return Ok(format!("Saved {}/{}:\n\n{out}", t.repo, t.path));
            }
            Ok(out)
        }
        "write_target" => {
            let t = target(store, a)?;
            let body = text("text").ok_or("text is required.")?;
            store.write_target(&t, &body)?;
            Ok(format!("Wrote {}/{}.", t.repo, t.path))
        }
        "repo_status" => {
            let mut lines = vec![];
            for kind in REPOS {
                let path = store.settings.repo_path(kind);
                let s = shell::repo_status(kind, &path);
                let folder = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                if !s.exists {
                    lines.push(format!("{folder}: not a git repo at {}", path.display()));
                    continue;
                }
                let files = if s.changed.is_empty() {
                    "  clean".to_string()
                } else {
                    s.changed.iter().map(|f| format!("{} {}", f.code, f.path)).collect::<Vec<_>>().join("\n")
                };
                let remote = if s.remote.is_empty() { "none" } else { &s.remote };
                lines.push(format!("{folder} [{}] ↑{} ↓{} remote: {remote}\n{files}", s.branch, s.ahead, s.behind));
            }
            Ok(lines.join("\n\n"))
        }
        "regenerate_resumes" => regenerate_resumes(store),
        "publish" => {
            let repo = text("repo").filter(|r| REPOS.contains(&r.as_str())).ok_or("repo, files and message are required.")?;
            let files = strings(&a["files"]).unwrap_or_default();
            let message = text("message").unwrap_or_default();
            shell::publish(&store.settings.repo_path(&repo), &files, &message, true)
        }
        _ => Err(format!("Unknown tool {name}.")),
    }
}

fn target(store: &Store, a: &Value) -> Result<crate::model::ComposeTarget, String> {
    a["target_id"]
        .as_str()
        .and_then(|id| store.settings.target(id))
        .cloned()
        .ok_or("Unknown target_id. Call list_targets.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_tools() {
        let t = tools();
        assert_eq!(t.len(), 12);
        assert!(t.iter().all(|x| x["inputSchema"]["type"] == "object"));
    }
}
