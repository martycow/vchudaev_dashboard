//! What each screen function in glass.rn gets to work with: the app's data as plain values.

use crate::app::Dash;
use crate::model::settings::repo_public;
use crate::model::today;
use crate::model::{CARD_TYPES, applications::STAGES};
use serde_json::{Value, json};

fn folder(path: &str) -> String {
    std::path::Path::new(path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()
}

/// The data for one screen. `since` is seconds on this screen, `detail` how far a side panel is open.
pub fn build(section: &str, dash: &mut Dash, since: f32, detail: f32) -> Value {
    let now = today();
    let mut data = match section {
        "applications" => {
            let query = dash.text("apps.query");
            let mut rows: Vec<_> = dash.store.applications.rows.iter().collect();
            rows.sort_by(|a, b| b.number.cmp(&a.number));
            let rows: Vec<Value> = rows
                .iter()
                .map(|r| json!({"number": r.number, "company": r.company, "role": r.role, "location": r.location, "stage": r.stage, "applied": r.applied, "due": r.due, "late": r.is_overdue(&now), "active": r.is_active(), "hit": r.matches(&query)}))
                .collect();
            let editing = dash.apps.draft.as_ref().map(|d| d.number as i64).unwrap_or(-1);
            // The locations already in use, the most used first, narrowed by what is typed.
            let typed = dash.text("app.location.typed").trim().to_lowercase();
            let mut used: Vec<(String, usize)> = Vec::new();
            for r in &dash.store.applications.rows {
                let place = r.location.trim();
                if place.is_empty() {
                    continue;
                }
                match used.iter_mut().find(|(name, _)| name.eq_ignore_ascii_case(place)) {
                    Some(found) => found.1 += 1,
                    None => used.push((place.to_string(), 1)),
                }
            }
            used.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            let locations: Vec<&String> = used.iter().map(|(name, _)| name).filter(|name| name.to_lowercase().contains(&typed)).take(8).collect();
            let history: Vec<Value> = if editing >= 0 { dash.store.application_history(editing as u32, 12).iter().map(|h| json!({"field": h.field, "old": h.old, "new": h.new, "at": h.at, "source": h.source})).collect() } else { vec![] };
            json!({"rows": rows, "total": rows.len(), "active": dash.store.active().len(), "editing": editing, "detail": detail as f64, "stages": STAGES, "history": history, "locations": locations})
        }
        "cards" => {
            let query = dash.text("cards.query");
            let cards: Vec<Value> = dash.store.cards.iter().map(|c| json!({"id": c.id, "title": c.title, "kind": c.r#type, "private": c.private, "sub": c.subtitle(), "hit": c.matches(&query)})).collect();
            let age = ((dash.now - dash.cards.opened) as f32).clamp(0.0, 1.0);
            json!({"cards": cards, "kinds": CARD_TYPES, "open": dash.cards.draft.is_some(), "draft_id": dash.cards.draft.as_ref().map(|c| c.id.clone()).unwrap_or_default(), "dialog_age": age as f64})
        }
        "compose" => {
            if dash.text("compose.target").is_empty() {
                let first = dash.store.settings.targets.first().map(|t| t.id.clone()).unwrap_or_default();
                dash.ui.insert("compose.target".into(), first.into());
            }
            let targets: Vec<Value> = dash.store.settings.targets.iter().map(|t| json!({"id": t.id, "name": t.name, "repo": t.repo, "path": t.path})).collect();
            let engine = crate::ai::PROVIDERS.iter().find(|p| p.0 == dash.store.settings.provider).map(|p| p.1).unwrap_or("AI");
            json!({"targets": targets, "engine": engine, "busy": dash.compose.busy, "elapsed": if dash.compose.busy { (dash.now - dash.compose.started) as i64 } else { 0 }})
        }
        "site" => {
            if dash.site.doc.is_none() && dash.site.error.is_none() {
                match crate::site::SiteDoc::load(&dash.store.settings) {
                    Ok(doc) => dash.site.doc = Some(doc),
                    Err(e) => dash.site.error = Some(e),
                }
            }
            let content = dash.site.doc.as_ref().map(|d| d.json.clone()).unwrap_or(Value::Null);
            let keys: Vec<String> = content.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
            if !keys.contains(&dash.text("site.section")) {
                dash.ui.insert("site.section".into(), keys.first().cloned().unwrap_or_default().into());
            }
            json!({"loaded": dash.site.doc.is_some(), "content": content, "keys": keys, "error": dash.site.error.clone().unwrap_or_default(), "report": dash.site.report, "building": dash.site.building})
        }
        "publish" => {
            let repos: Vec<Value> = dash
                .repos
                .iter()
                .map(|r| {
                    let changed: Vec<Value> = r.changed.iter().map(|f| json!({"path": f.path, "code": f.code.trim()})).collect();
                    json!({"kind": r.kind, "name": folder(&r.path), "exists": r.exists, "branch": r.branch, "ahead": r.ahead, "behind": r.behind, "public": repo_public(&r.kind), "changed": changed})
                })
                .collect();
            // The pipeline of the last publish: six stations from this Mac to the live site.
            let pipeline = dash.deploy.is_some();
            let deploy = dash.deploy.as_ref().map(|run| {
                let stages: Vec<Value> = crate::deploy::STAGES.iter().enumerate().map(|(i, s)| json!({"title": s.title, "place": s.place, "about": s.about, "state": format!("{:?}", run.states[i]).to_lowercase(), "detail": run.details[i]})).collect();
                json!({"kind": run.kind, "demo": run.demo, "open": run.open, "stages": stages, "current": run.current(), "over": run.finished.is_some(), "failed": run.failed(), "age": ((dash.now - run.started).min(1.0) * 100.0).round() / 100.0})
            });
            let deploy = deploy.unwrap_or_else(|| json!({"open": false}));
            json!({"repos": repos, "ready": !dash.repos.is_empty(), "confirm": dash.publish.confirm.clone().unwrap_or_default(), "pushing": dash.publish.pushing.clone().unwrap_or_default(), "regenerating": dash.publish.regenerating, "pipeline": pipeline, "deploy": deploy})
        }
        "mail" => {
            let m = &dash.store.settings.mail;
            let pending: Vec<Value> = dash.mail_state.pending.iter().map(|p| json!({"uid": p.uid, "date": p.date, "from": p.from, "subject": p.subject, "kind": p.kind, "row": p.number.map(|n| format!("#{n}")).unwrap_or_else(|| "new row".into()), "company": p.company, "role": p.role, "summary": p.summary})).collect();
            let history: Vec<&String> = dash.mail_state.history.iter().rev().take(60).collect();
            let report = match &dash.mail_report {
                Some(r) => json!({"has": true, "scanned": r.scanned, "applied": r.applied, "queued": r.queued, "error": r.error.clone().unwrap_or_default()}),
                None => json!({"has": false}),
            };
            json!({"enabled": m.enabled, "account": m.user, "recipient": m.recipient, "auto": m.auto_apply, "busy": dash.mail_busy, "last_scan": dash.mail_state.last_scan, "pending": pending, "history": history, "report": report})
        }
        // The live line under each box of the system map.
        "flow" => {
            let repo = |kind: &str| match dash.repos.iter().find(|r| r.kind == kind) {
                Some(r) if !r.exists => "not found".to_string(),
                Some(r) if r.changed.is_empty() && r.ahead == 0 => format!("{}, clean", r.branch),
                Some(r) => format!("{} to publish", r.changed.len() + r.ahead as usize),
                None => "reading…".to_string(),
            };
            let settings = &dash.store.settings;
            let mail = if !settings.mail.enabled {
                "check is off".to_string()
            } else if dash.mail_state.last_scan.is_empty() {
                "not checked yet".to_string()
            } else {
                format!("checked {}", dash.mail_state.last_scan.get(5..).unwrap_or(""))
            };
            let engine = crate::ai::PROVIDERS.iter().find(|p| p.0 == settings.provider).map(|p| p.1).unwrap_or("AI").split(" (").next().unwrap_or("AI");
            let bar = if settings.busy_bar.enabled { format!("{} follow-ups due", dash.store.overdue().len()) } else { "sync is off".to_string() };
            let app_repo = match &dash.update {
                Some(u) if u.behind > 0 => format!("{} new commits", u.behind),
                _ => repo("manager"),
            };
            let visits = dash.report.days.last().map(|d| format!("{} visits on {}", d.visits, d.date.get(5..).unwrap_or(""))).unwrap_or_else(|| "counts visits".to_string());
            json!({"live": {
                "you": "the source of facts",
                "mail": mail,
                "claude": "tools over stdio",
                "app": format!("v{}, on this Mac", env!("CARGO_PKG_VERSION")),
                "ai": engine,
                "bar": bar,
                "journey": format!("{} cards, {} apps", dash.store.cards.len(), dash.store.applications.rows.len()),
                "resume": repo("resume"),
                "site": repo("site"),
                "manager": app_repo,
                "actions": "builds the site",
                "pi": "pulls every 5 min",
                "cloud": visits,
                "people": "read vchudaev.dev",
            }})
        }
        "settings" => {
            dash.ask_secrets();
            let repos: Vec<Value> = crate::model::REPOS.iter().map(|kind| json!({"kind": kind, "public": repo_public(kind), "label": crate::model::settings::repo_label(kind), "blurb": crate::model::settings::repo_blurb(kind), "exists": dash.store.settings.repo_path(kind).join(".git").exists()})).collect();
            let stored: serde_json::Map<String, Value> = dash.secrets.iter().map(|(k, v)| (k.clone(), Value::Bool(*v))).collect();
            // What the Busy Bar would show now. The script is run again every few seconds, not every frame.
            static BAR: std::sync::Mutex<(f64, Value)> = std::sync::Mutex::new((-10.0, Value::Null));
            let bar = match BAR.lock() {
                Ok(mut kept) => {
                    if dash.now - kept.0 > 3.0 {
                        *kept = (dash.now, dash.bar_headline().map(|(top, bottom, color)| json!({"top": top, "bottom": bottom, "color": color})).unwrap_or_else(|e| json!({"top": "busybar.rn", "bottom": e, "color": "#FF5040"})));
                    }
                    kept.1.clone()
                }
                Err(_) => Value::Null,
            };
            let engines: Vec<Value> = crate::ai::PROVIDERS.iter().map(|p| json!({"id": p.0, "name": p.1})).collect();
            json!({
                "engines": engines,
                "engine": dash.store.settings.provider,
                "dark": dash.dark,
                "prefs_file": short(&crate::app::prefs_file().to_string_lossy()),
                "build": format!("v{} · commit {}", crate::selfupdate::VERSION, crate::selfupdate::BUILD_HASH),
                "update": {"line": dash.update_line(), "busy": dash.update_busy, "ready": dash.update.as_ref().is_some_and(|u| u.available() && u.error.is_none())},
                "mcp": short(&format!("{} --mcp", crate::act::mcp_binary())),
                "repos": repos,
                "stored": stored,
                "targets": dash.store.settings.targets.len(),
                "bar": bar,
                "data_dir": short(&crate::model::Settings::data_dir().to_string_lossy()),
                "repo": short(&dash.store.settings.repo_path("manager").to_string_lossy()),
            })
        }
        "analytics" => {
            // The last 30 days, and today by the hour in this Mac's time zone.
            let days: Vec<Value> = dash.report.last(30).iter().map(|d| json!({"date": d.date, "short": d.date.get(5..).unwrap_or(""), "visits": d.visits, "page_views": d.page_views, "requests": d.requests})).collect();
            let time = chrono::Local::now();
            let hours: Vec<Value> = dash.report.hours_of(time.date_naive(), chrono::Timelike::hour(&time)).iter().map(|(h, n)| json!({"hour": format!("{h:02}"), "visits": n.visits, "page_views": n.page_views, "requests": n.requests})).collect();
            json!({"days": days, "hours": hours, "recorded": dash.report.days.len(), "fetched_at": dash.report.fetched_at, "today": time.format("%A, %B %-d").to_string(), "problems": dash.report.errors})
        }
        _ => {
            let time = chrono::Local::now();
            let rows = &dash.store.applications.rows;
            let pipeline: Vec<Value> = STAGES.iter().map(|stage| json!({"stage": stage, "count": rows.iter().filter(|r| r.stage == *stage).count()})).collect();
            let mut due: Vec<_> = rows.iter().filter(|r| r.is_active() && (!r.due.is_empty() || !r.next_step.is_empty())).collect();
            due.sort_by_key(|r| if r.due.is_empty() { "9".to_string() } else { r.due.clone() });
            let next: Vec<Value> = due.iter().map(|r| json!({"company": r.company, "role": r.role, "next_step": r.next_step, "due": r.due, "stage": r.stage, "late": r.is_overdue(&now)})).collect();
            let repos: Vec<Value> = dash.repos.iter().map(|r| json!({"kind": r.kind, "public": repo_public(&r.kind), "name": folder(&r.path), "branch": r.branch, "changed": r.changed.len()})).collect();
            json!({
                "name": "Slava",
                "hour": chrono::Timelike::hour(&time),
                "date": time.format("%A, %B %-d, %Y").to_string(),
                "counts": {"active": dash.store.active().len(), "talks": dash.talks(), "offers": dash.offers(), "reply_rate": dash.reply_rate(), "cards": dash.store.cards.len()},
                "pipeline": pipeline,
                "total": rows.len(),
                "next": next,
                "visits": dash.report.total(7, |d| d.visits),
                "traffic": dash.report.last(30).iter().map(|d| d.requests).collect::<Vec<_>>(),
                "repos": repos,
                "repos_ready": !dash.repos.is_empty(),
            })
        }
    };
    // Past two seconds every arrival is over, so the answer can be reused until the data changes.
    data["since"] = json!(((since.min(2.0) * 100.0).round() / 100.0) as f64);
    // The fields of Settings ("cfg.…") are many; only Settings gets them.
    data["ui"] = Value::Object(if section == "settings" { dash.ui.clone() } else { dash.ui.iter().filter(|(key, _)| !key.starts_with("cfg.")).map(|(k, v)| (k.clone(), v.clone())).collect() });
    data
}

/// A path as a person writes it: the home folder is "~".
fn short(path: &str) -> String {
    match std::env::var("HOME") {
        Ok(home) if !home.is_empty() && path.starts_with(&home) => format!("~{}", &path[home.len()..]),
        _ => path.to_string(),
    }
}
