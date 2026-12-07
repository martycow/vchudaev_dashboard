//! What a click can ask for. glass.rn attaches an action to a node, like ["go", "cards"] or
//! ["apps.save"]; this module carries it out through the core. The rules that protect data
//! live here, not in the script: a push needs a confirmed question first, a card goes to the
//! Trash only after a second click.

use crate::app::{Dash, Msg};
use crate::model::Card;
use serde_json::Value;

fn arg(action: &Value, i: usize) -> String {
    action[i].as_str().map(String::from).unwrap_or_else(|| if action[i].is_null() { String::new() } else { action[i].to_string() })
}

/// Opens the application editor on a row.
pub fn open_application(dash: &mut Dash, row: crate::model::JobApplication) {
    for (key, value) in [("company", &row.company), ("role", &row.role), ("location", &row.location), ("stage", &row.stage), ("applied", &row.applied), ("due", &row.due), ("next_step", &row.next_step), ("notes", &row.notes)] {
        dash.ui.insert(format!("app.{key}"), value.clone().into());
    }
    for key in ["app.location.typed", "app.applied.month", "app.due.month", "app.confirm"] {
        dash.ui.remove(key);
    }
    dash.apps.draft = Some(row);
}

/// Opens the card editor on a card, or on a new one.
pub fn open_card(dash: &mut Dash, id: Option<&str>) {
    let card = match id {
        Some(id) => dash.store.card(id).cloned(),
        None if std::env::var("GLASS_SNAPSHOT").is_ok() => dash.store.cards.first().cloned(),
        None => Some(Card::new()),
    };
    let Some(card) = card else { return };
    for (key, value) in [("title", &card.title), ("org", &card.org), ("period", &card.period), ("body", &card.body), ("type", &card.r#type)] {
        dash.ui.insert(format!("card.{key}"), value.clone().into());
    }
    dash.ui.insert("card.tags".into(), card.tags.join(", ").into());
    dash.ui.insert("card.private".into(), card.private.into());
    dash.ui.insert("card.confirm".into(), false.into());
    dash.cards.draft = Some(card);
    dash.cards.opened = dash.now;
}

/// The command line that starts this binary as an MCP server.
pub fn mcp_binary() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or("dashboard".into())
}

fn register_mcp() -> Result<String, String> {
    use crate::shell;
    if shell::which("claude").is_none() {
        return Err("The claude CLI is not installed.".into());
    }
    let exe = mcp_binary();
    // The entry of the old SwiftUI app goes away too.
    let _ = shell::run("claude", &["mcp", "remove", "--scope", "user", "vchudaev-site"], None, None);
    let _ = shell::run("claude", &["mcp", "remove", "--scope", "user", "vchudaev-dashboard"], None, None);
    let r = shell::run("claude", &["mcp", "add", "--scope", "user", "vchudaev-dashboard", "--", &exe, "--mcp"], None, None);
    if r.ok() { Ok("Registered. Restart Claude Code sessions to see the tools.".into()) } else { Err(r.combined()) }
}

pub fn run(dash: &mut Dash, action: &Value) {
    let name = arg(action, 0);
    match name.as_str() {
        // Several actions from one click.
        "do" => {
            for a in action[1].as_array().cloned().unwrap_or_default() {
                run(dash, &a);
            }
        }
        "go" => dash.go(&arg(action, 1)),
        "set" => {
            dash.ui.insert(arg(action, 1), action[2].clone());
        }
        "unset" => {
            dash.ui.remove(&arg(action, 1));
        }
        // Moves what is typed under one key to another: ["take", from, to].
        "take" => {
            let typed = dash.text(&arg(action, 1)).trim().to_string();
            dash.ui.remove(&arg(action, 1));
            if !typed.is_empty() {
                dash.ui.insert(arg(action, 2), typed.into());
            }
        }
        "toast" => dash.toast(arg(action, 1), action[2] == true),
        // The look goes back to what the script gives when nobody chose anything.
        "prefs.reset" => {
            dash.ui.retain(|key, _| !key.starts_with("prefs."));
            dash.toast("The look is back to its defaults.", false);
        }
        "script.open" => {
            let path = dash.store.settings.repo_path("manager").join("scripts/glass.rn").to_string_lossy().to_string();
            std::thread::spawn(move || {
                crate::shell::run("open", &["-t", &path], None, None);
            });
        }
        // Which AI writes in Compose.
        "settings.engine" => {
            let id = arg(action, 1);
            if let Some(engine) = crate::ai::PROVIDERS.iter().find(|p| p.0 == id) {
                if dash.store.settings.provider != id {
                    dash.store.settings.provider = id;
                    dash.store.settings.save();
                    dash.toast(format!("Compose now uses {}.", engine.1), false);
                }
            }
        }
        // Claude Code gets this very binary as its MCP server.
        "mcp.register" => {
            let tx = dash.tx.clone();
            dash.toast("Registering in Claude Code…", false);
            std::thread::spawn(move || {
                let _ = match register_mcp() {
                    Ok(text) => tx.send(Msg::Toast(text, false)),
                    Err(e) => tx.send(Msg::Toast(e, true)),
                };
            });
        }
        "update.check" => dash.check_update(),
        "update.install" => {
            if dash.update.as_ref().is_some_and(|u| u.available()) {
                dash.toast("Updating: pull, build, install. The app restarts when it is done.", false);
                dash.install_update();
            }
        }
        // A dry run of the pipeline: it shows the motion and touches nothing.
        "deploy.demo" => {
            if dash.deploy.as_ref().is_none_or(|run| run.finished.is_some()) {
                dash.deploy = Some(crate::deploy::Run::new("site", true, dash.now));
                let tx = dash.tx.clone();
                std::thread::spawn(move || crate::deploy::demo(&|update| drop(tx.send(Msg::Deploy(update)))));
            } else if let Some(run) = dash.deploy.as_mut() {
                run.open = true;
            }
        }
        "deploy.open" | "deploy.close" => {
            if let Some(run) = dash.deploy.as_mut() {
                run.open = name == "deploy.open";
            }
        }

        // A secret goes from its field straight to the Keychain and leaves the window.
        "secret.save" => {
            let account = arg(action, 1);
            let key = format!("secret.{account}");
            let value = dash.text(&key).trim().to_string();
            if value.is_empty() || !crate::app::SECRETS.contains(&account.as_str()) {
                return;
            }
            dash.ui.remove(&key);
            let saved = crate::keychain::set(&account, &value);
            if dash.report(saved, "Saved to the Keychain.") {
                dash.secrets.insert(account.clone(), true);
                if account == crate::analytics::TOKEN_ACCOUNT {
                    dash.refresh_analytics();
                }
            }
        }

        "mail.check" => dash.check_mail(),
        "mail.test" => {
            let settings = dash.store.settings.mail.clone();
            dash.job("mail.status", move || crate::mail::test_connection(&settings));
        }
        "mail.apply" => dash.apply_proposal(action[1].as_u64().unwrap_or(0) as u32),
        "mail.dismiss" => dash.dismiss_proposal(action[1].as_u64().unwrap_or(0) as u32),

        "bar.test" => {
            let settings = dash.store.settings.busy_bar.clone();
            dash.job("bar.status", move || crate::busybar::status(&settings));
        }
        "bar.sync" => {
            if dash.store.settings.busy_bar.enabled {
                dash.ui.insert("bar.status".into(), "Working…".into());
                dash.sync_busybar(false);
            } else {
                dash.toast("The Busy Bar is off. Turn it on first.", true);
            }
        }
        "bar.clear" => {
            let settings = dash.store.settings.busy_bar.clone();
            dash.job("bar.status", move || crate::busybar::clear(&settings).map(|_| "The display is cleared.".to_string()));
        }

        // Compose targets: what the AI can write, and where.
        "targets.new" => {
            let n = dash.store.settings.targets.len();
            let id = (1..).map(|i| format!("target-{i}")).find(|id| dash.store.settings.target(id).is_none()).unwrap_or_default();
            dash.store.settings.targets.push(crate::model::ComposeTarget { id, name: "New target".into(), repo: "journey".into(), path: String::new(), include_private: false, instructions: String::new() });
            dash.store.settings.save();
            dash.ui.insert("targets.open".into(), n.into());
            dash.seed_cfg();
        }
        // The first click asks, the second removes. The file that the target wrote stays.
        "targets.delete" => {
            let i = action[1].as_u64().unwrap_or(u64::MAX) as usize;
            if i >= dash.store.settings.targets.len() {
                return;
            }
            if dash.ui.get("targets.confirm").and_then(|v| v.as_u64()) != Some(i as u64) {
                dash.ui.insert("targets.confirm".into(), i.into());
                return;
            }
            let gone = dash.store.settings.targets.remove(i);
            dash.store.settings.save();
            dash.ui.remove("targets.confirm");
            dash.ui.insert("targets.open".into(), i.saturating_sub(1).into());
            dash.seed_cfg();
            dash.toast(format!("The target \"{}\" is removed. Its file stays.", gone.name), false);
        }
        "reload" => {
            dash.reload();
            dash.toast("Everything is read again.", false);
        }

        "apps.new" => {
            let row = dash.store.new_application();
            let saved = dash.store.save_applications();
            dash.report(saved, &format!("Application #{} is added. Fill it in.", row.number));
            dash.ui.insert("apps.filter".into(), 0.into());
            open_application(dash, row);
        }
        "apps.open" => {
            let number = action[1].as_u64().unwrap_or(0) as u32;
            if dash.apps.draft.as_ref().is_some_and(|d| d.number == number) {
                dash.apps.draft = None;
            } else if let Some(row) = dash.store.applications.rows.iter().find(|r| r.number == number).cloned() {
                open_application(dash, row);
            }
        }
        "apps.close" => dash.apps.draft = None,
        "apps.delete" => {
            // The first click only asks; the row goes on the second one.
            if !dash.flag("app.confirm") {
                dash.ui.insert("app.confirm".into(), true.into());
                return;
            }
            dash.ui.remove("app.confirm");
            if let Some(draft) = dash.apps.draft.take() {
                dash.store.applications.rows.retain(|r| r.number != draft.number);
                let saved = dash.store.save_applications();
                dash.report(saved, &format!("Application #{} ({}) is deleted.", draft.number, draft.company));
            }
        }
        "apps.save" => {
            let Some(mut draft) = dash.apps.draft.take() else { return };
            draft.company = dash.text("app.company");
            draft.role = dash.text("app.role");
            // A location that is still being typed counts too.
            run(dash, &serde_json::json!(["take", "app.location.typed", "app.location"]));
            draft.location = dash.text("app.location");
            draft.stage = dash.text("app.stage");
            draft.applied = dash.text("app.applied");
            draft.due = dash.text("app.due");
            draft.next_step = dash.text("app.next_step");
            draft.notes = dash.text("app.notes");
            if draft.company.trim().is_empty() {
                dash.toast("An application needs a company.", true);
                dash.apps.draft = Some(draft);
                return;
            }
            if let Some(row) = dash.store.applications.rows.iter_mut().find(|r| r.number == draft.number) {
                *row = draft.clone();
            }
            let saved = dash.store.save_applications();
            dash.report(saved, &format!("Saved #{} ({}).", draft.number, draft.company));
        }

        "cards.open" => {
            let id = arg(action, 1);
            open_card(dash, if id.is_empty() { None } else { Some(&id) });
        }
        "cards.close" => dash.cards.draft = None,
        "cards.save" => {
            let Some(mut card) = dash.cards.draft.take() else { return };
            card.title = dash.text("card.title");
            card.org = dash.text("card.org");
            card.period = dash.text("card.period");
            card.body = dash.text("card.body");
            card.r#type = dash.text("card.type");
            card.private = dash.flag("card.private");
            card.tags = dash.text("card.tags").split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
            if card.title.trim().is_empty() {
                dash.toast("A card needs a title.", true);
                dash.cards.draft = Some(card);
                return;
            }
            let result = if card.id.is_empty() { dash.store.add_card(&card).map(|c| c.id) } else { dash.store.update_card(&card).map(|_| card.id.clone()) };
            match result {
                Ok(id) => dash.toast(format!("Saved the card {id}."), false),
                Err(e) => {
                    dash.toast(e, true);
                    dash.cards.draft = Some(card);
                }
            }
        }
        "cards.delete" => {
            // The first click only asks; the card moves on the second one.
            if !dash.flag("card.confirm") {
                dash.ui.insert("card.confirm".into(), true.into());
                return;
            }
            if let Some(card) = dash.cards.draft.take() {
                let result = dash.store.delete_card(&card.id);
                dash.report(result, &format!("{}.md is in the Trash.", card.id));
            }
        }

        "compose.pick" => {
            dash.ui.insert("compose.target".into(), arg(action, 1).into());
            dash.ui.remove("compose.output");
        }
        "compose.run" => {
            let Some(t) = dash.store.settings.target(&dash.text("compose.target")).cloned() else { return };
            if dash.compose.busy {
                return;
            }
            dash.store.reload_cards();
            let include_private = dash.flag("compose.private") || t.include_private;
            let current = dash.store.read_target(&t);
            let cards = dash.store.cards_for_prompt(include_private);
            let user = crate::ai::user_prompt(&t, &dash.text("compose.need"), current.as_deref(), &cards);
            let system = crate::ai::system_prompt(&dash.store.settings.style_guide);
            let settings = dash.store.settings.clone();
            let tx = dash.tx.clone();
            dash.compose.busy = true;
            dash.compose.started = dash.now;
            dash.ui.remove("compose.output");
            std::thread::spawn(move || {
                let live = tx.clone();
                let result = crate::ai::complete(&settings, &system, &user, &mut |so_far| {
                    let _ = live.send(Msg::ComposeDelta(so_far.to_string()));
                });
                let _ = tx.send(Msg::ComposeDone(result.map(|text| crate::ai::strip_fences(&text))));
            });
        }
        "compose.save" => {
            let Some(t) = dash.store.settings.target(&dash.text("compose.target")).cloned() else { return };
            let text = dash.text("compose.output");
            if text.is_empty() || dash.compose.busy {
                return;
            }
            let result = dash.store.write_target(&t, &text);
            dash.report(result, &format!("Wrote {}/{}.", t.repo, t.path));
            dash.refresh_repos();
        }

        // ["site.set", path, "text" | "number" | "list"]: the new text waits in ui["site.edit.<path>"].
        "site.set" | "site.set_bool" => {
            let path = arg(action, 1);
            let value = if name == "site.set_bool" {
                Some(Value::Bool(action[2] == true))
            } else {
                let key = format!("site.edit.{path}");
                let typed = dash.text(&key);
                dash.ui.remove(&key);
                match arg(action, 2).as_str() {
                    "number" => typed.trim().parse::<i64>().map(Value::from).ok().or_else(|| typed.trim().parse::<f64>().ok().map(Value::from)),
                    "list" => Some(Value::Array(typed.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()).map(|x| Value::String(x.to_string())).collect())),
                    _ => Some(Value::String(typed)),
                }
            };
            let Some(value) = value else {
                dash.toast("That is not a number.", true);
                return;
            };
            let result = (|| {
                let doc = dash.site.doc.as_mut().ok_or("The site is not loaded.")?;
                crate::site::set(&mut doc.json, &path, value)?;
                doc.save()?;
                Ok::<Vec<String>, String>(crate::site::check(&dash.store.settings, &doc.json))
            })();
            match result {
                Ok(problems) => {
                    dash.store.written.entry("site".into()).or_default().insert(crate::site::CONTENT.into());
                    if problems.is_empty() {
                        dash.toast(format!("Set {path}."), false);
                    } else {
                        dash.toast(format!("Saved, but check this: {}", problems[0]), true);
                    }
                }
                Err(e) => {
                    dash.toast(e, true);
                    dash.site.doc = None;
                }
            }
            dash.refresh_repos();
        }
        "site.check" | "site.build" => {
            let problems = dash.site.doc.as_ref().map(|d| crate::site::check(&dash.store.settings, &d.json)).unwrap_or_default();
            dash.site.report = if problems.is_empty() { "The settings and pages look good.".to_string() } else { format!("Problems:\n- {}", problems.join("\n- ")) };
            if name == "site.build" && !dash.site.building {
                dash.site.building = true;
                let settings = dash.store.settings.clone();
                let tx = dash.tx.clone();
                let head = dash.site.report.clone();
                std::thread::spawn(move || {
                    let tail = match crate::site::build(&settings) {
                        Ok(log) => format!("The build passed.\n{log}"),
                        Err(e) => e,
                    };
                    let _ = tx.send(Msg::SiteBuilt(format!("{head}\n\n{tail}")));
                });
            }
        }

        "publish.refresh" => dash.refresh_repos(),
        "publish.regen" => {
            if dash.publish.regenerating {
                return;
            }
            dash.publish.regenerating = true;
            let settings = dash.store.settings.clone();
            let files = dash.store.resume_files();
            let tx = dash.tx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(Msg::Regenerated(crate::mcp::regenerate(&settings, &files)));
            });
        }
        // The question before a push. Nothing leaves the machine here.
        "publish.ask" => {
            if dash.publish.pushing.is_none() {
                dash.publish.confirm = Some(arg(action, 1));
            }
        }
        "publish.cancel" => dash.publish.confirm = None,
        // The push itself. It runs only for the repository whose question is on screen.
        "publish.push" => {
            let kind = arg(action, 1);
            if dash.publish.confirm.as_deref() != Some(kind.as_str()) || dash.publish.pushing.is_some() {
                return;
            }
            dash.publish.confirm = None;
            let Some(repo) = dash.repos.iter().find(|r| r.kind == kind) else { return };
            let files: Vec<String> = repo.changed.iter().map(|f| f.path.clone()).filter(|p| !dash.flag(&format!("publish.skip.{kind}/{p}"))).collect();
            let message = dash.text(&format!("publish.msg.{kind}"));
            if files.is_empty() || message.trim().is_empty() {
                dash.toast("Choose files and write a commit message first.", true);
                return;
            }
            dash.publish.pushing = Some(kind.clone());
            dash.ui.remove(&format!("publish.msg.{kind}"));
            let path = dash.store.settings.repo_path(&kind);
            let tx = dash.tx.clone();
            // The push is the first stations of the pipeline; the rest follow it to the live site.
            let job = crate::deploy::Job { kind: kind.clone(), repo: path, site_repo: dash.store.settings.repo_path("site"), files, message, push: true };
            dash.deploy = Some(crate::deploy::Run::new(&kind, false, dash.now));
            std::thread::spawn(move || {
                let done = tx.clone();
                crate::deploy::run(job, &|update| drop(tx.send(Msg::Deploy(update))), &|result| drop(done.send(Msg::Published(result))));
            });
        }
        other => dash.toast(format!("glass.rn asked for an unknown action: {other}"), true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::{GlassScript, text};
    use serde_json::json;

    /// Every node of a tree with this kind.
    fn find<'a>(tree: &'a Value, kind: &str, out: &mut Vec<&'a Value>) {
        match tree {
            Value::Array(a) => a.iter().for_each(|x| find(x, kind, out)),
            Value::Object(o) => {
                if tree["kind"] == kind {
                    out.push(tree);
                }
                o.values().for_each(|x| find(x, kind, out));
            }
            _ => {}
        }
    }

    fn all<'a>(tree: &'a Value, kind: &str) -> Vec<&'a Value> {
        let mut out = vec![];
        find(tree, kind, &mut out);
        out
    }

    fn screen(script: &GlassScript, dash: &mut Dash, section: &str, detail: f32) -> Value {
        let function = if section == "overview" { "overview".to_string() } else { format!("screen_{section}") };
        let tree = script.view(&function, crate::feed::build(section, dash, 2.0, detail), 1320.0, 860.0);
        assert!(!tree.is_null(), "{section}: {:?}", script.problem(&function));
        tree
    }

    /// The real data, the real script, and actions that only read: the whole path from a click
    /// to the next picture, without a window. Nothing here writes a file.
    #[test]
    fn actions_change_what_the_script_shows() {
        let script = GlassScript::load(std::path::PathBuf::from("/nonexistent/glass.rn"));
        let mut dash = Dash::new();
        for section in crate::app::SECTIONS {
            let tree = screen(&script, &mut dash, section, 0.0);
            assert!(!text(&tree["title"]).is_empty() && tree["nodes"].as_array().is_some_and(|n| !n.is_empty()), "{section}");
        }

        // Applications: the filter, then a click on a row opens the editor with that row's values.
        let Some(row) = dash.store.applications.rows.last().cloned() else { return };
        let active = all(&screen(&script, &mut dash, "applications", 0.0), "row").len();
        run(&mut dash, &json!(["set", "apps.filter", 1]));
        let every = all(&screen(&script, &mut dash, "applications", 0.0), "row").len();
        assert_eq!(every, dash.store.applications.rows.len());
        assert!(active <= every);
        run(&mut dash, &json!(["apps.open", row.number]));
        assert_eq!(dash.text("app.company"), row.company);
        // Delete only asks on the first click, and opening a row forgets the question.
        run(&mut dash, &json!(["apps.delete"]));
        assert!(dash.flag("app.confirm") && dash.apps.draft.is_some());
        assert_eq!(dash.store.applications.rows.len(), every);
        run(&mut dash, &json!(["unset", "app.confirm"]));
        let tree = screen(&script, &mut dash, "applications", 1.0);
        assert_eq!(tree["nodes"].as_array().unwrap().len(), 2, "the editor is on screen");
        assert_eq!(all(&tree, "row").iter().filter(|r| r["selected"].is_array()).count(), 1);
        run(&mut dash, &json!(["set", "app.stage", "interview"]));
        let tree = screen(&script, &mut dash, "applications", 1.0);
        let lit: Vec<String> = all(&tree, "stage").iter().filter(|c| c["strong"] == true).map(|c| text(&c["stage"])).collect();
        assert_eq!(lit, ["interview"]);
        // A second click on the same row closes the editor; the stored row was never touched.
        run(&mut dash, &json!(["apps.open", row.number]));
        assert!(dash.apps.draft.is_none());
        assert_eq!(dash.store.applications.rows.last().unwrap().stage, row.stage);

        // Cards: the dialog opens on a card; Trash only asks on the first click.
        if let Some(card) = dash.store.cards.first().cloned() {
            let cards = dash.store.cards.len();
            run(&mut dash, &json!(["cards.open", card.id]));
            let tree = screen(&script, &mut dash, "cards", 0.0);
            assert!(tree["dialog"].is_object());
            assert_eq!(dash.text("card.title"), card.title);
            run(&mut dash, &json!(["cards.delete"]));
            assert!(dash.cards.draft.is_some() && dash.store.cards.len() == cards, "one click does not delete");
            let tree = screen(&script, &mut dash, "cards", 0.0);
            assert!(all(&tree["dialog"], "button").iter().any(|b| text(&b["text"]) == "Really move to Trash?"));
            run(&mut dash, &json!(["cards.close"]));
            assert!(screen(&script, &mut dash, "cards", 0.0)["dialog"].is_null());
        }

        // Site: pick a section, open a list item, run the check (it reads only).
        if screen(&script, &mut dash, "site", 0.0)["nodes"].as_array().unwrap().len() == 2 {
            let doc = dash.site.doc.as_ref().unwrap().json.clone();
            if let Some((key, _)) = doc.as_object().unwrap().iter().find(|(_, v)| v.as_array().is_some_and(|a| a.first().is_some_and(|x| x.is_object()))) {
                run(&mut dash, &json!(["set", "site.section", key]));
                let closed = all(&screen(&script, &mut dash, "site", 0.0), "field").len();
                run(&mut dash, &json!(["set", format!("site.open.{key}[0]"), true]));
                let open = all(&screen(&script, &mut dash, "site", 0.0), "field").len();
                assert!(open > closed, "an open item shows its fields");
            }
            run(&mut dash, &json!(["site.check"]));
            assert_eq!(all(&screen(&script, &mut dash, "site", 0.0), "well").len(), 1);
        }

        // Publish: a push without the question does nothing; the question shows the second step.
        dash.repos = vec![crate::shell::RepoStatus { kind: "site".into(), path: "/tmp/vchudaev_site".into(), exists: true, branch: "main".into(), changed: vec![crate::shell::ChangedFile { code: " M".into(), path: "a.txt".into() }], ..Default::default() }];
        run(&mut dash, &json!(["set", "publish.msg.site", "Update"]));
        run(&mut dash, &json!(["publish.push", "site"]));
        assert!(dash.publish.pushing.is_none(), "no push without the question");
        run(&mut dash, &json!(["publish.ask", "site"]));
        let tree = screen(&script, &mut dash, "publish", 0.0);
        let words: Vec<String> = all(&tree, "button").iter().map(|b| text(&b["text"])).collect();
        assert!(words.iter().any(|w| w == "Yes, push 1 file to public GitHub"), "{words:?}");
        run(&mut dash, &json!(["publish.cancel"]));
        assert!(dash.publish.confirm.is_none());

        // An action the app does not know is reported, not ignored.
        run(&mut dash, &json!(["fly.away"]));
        assert!(dash.toasts.last().is_some_and(|t| t.error));
    }
}
