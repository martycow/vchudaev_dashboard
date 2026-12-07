use crate::app::{Dash, Msg};
use crate::model::settings::repo_public;
use crate::ui::{self, Cx, alpha, badge, chip, field, font, header, label, paint_text, rect_of, rgb};
use bevy_egui::egui::{self, Align2, Color32, Rect, Sense, Ui, pos2, vec2};
use serde_json::Value;

pub fn show(cx: &mut Cx, dash: &mut Dash, root: &mut Ui, layout: &Value) {
    let green = rgb([0.24, 0.8, 0.42]);
    let mut refresh = false;
    let mut regenerate = false;
    header(cx, root, rect_of(&layout["header"]), "Publish", "Commit and push each repository. A push to vchudaev_site redeploys vchudaev.dev.", |cx, ui| {
        refresh = ui::button(cx, ui, "refresh", "reload", "Refresh", None, true);
        regenerate = ui::button(cx, ui, "regen", "doc", if dash.publish.regenerating { "Building PDF and DOCX…" } else { "Regenerate resumes" }, None, !dash.publish.regenerating);
    });
    if refresh {
        dash.refresh_repos();
    }
    if regenerate {
        dash.publish.regenerating = true;
        let settings = dash.store.settings.clone();
        let files = dash.store.resume_files();
        let tx = dash.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Regenerated(crate::mcp::regenerate(&settings, &files)));
        });
    }

    let repos = dash.repos.clone();
    let mut push: Option<(String, Vec<String>, String)> = None;
    for (i, repo) in repos.iter().enumerate() {
        let name = format!("repo.{i}");
        cx.panel(root, &name, rect_of(&layout[&name]), 20.0, |cx, ui| {
            let clean = repo.changed.is_empty();
            let public = repo_public(&repo.kind);
            let folder = std::path::Path::new(&repo.path).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
            let o = ui.opacity();
            badge(ui, Rect::from_min_size(head.min + vec2(0.0, 2.0), vec2(38.0, 38.0)), if clean { "seal" } else { "box" }, if clean { green } else { rgb([1.0, 0.62, 0.2]) }, 19.0);
            paint_text(ui.painter(), head.min + vec2(50.0, 2.0), Align2::LEFT_TOP, &folder, font(15.0), alpha(cx.theme.text, o), 1);
            let state = if repo.exists { format!("{}   ↑{} ↓{}", repo.branch, repo.ahead, repo.behind) } else { "not a git repository".to_string() };
            ui.painter().text(head.min + vec2(50.0, 24.0), Align2::LEFT_TOP, state, font(11.5), alpha(cx.theme.soft, o * 0.66));
            let spot = Rect::from_min_max(pos2(head.right() - 78.0, head.top() + 8.0), head.right_bottom());
            ui::place(ui, spot, egui::Layout::default(), |ui| {
                if public { chip(ui, "eye", "Public", rgb([1.0, 0.66, 0.2]), false) } else { chip(ui, "lock", "Private", cx.theme.soft, false) }
            });
            ui.add_space(6.0);
            if clean {
                label(ui, "Clean. Nothing to publish.", font(13.5), cx.theme.soft, 0);
                return;
            }
            let chosen: Vec<String> = repo.changed.iter().map(|f| f.path.clone()).filter(|p| !dash.publish.skipped.contains(&(repo.kind.clone(), p.clone()))).collect();
            let list_height = (ui.available_height() - 118.0).max(40.0);
            egui::ScrollArea::vertical().id_salt(("files", &repo.kind)).max_height(list_height).min_scrolled_height(list_height).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for f in &repo.changed {
                    let key = (repo.kind.clone(), f.path.clone());
                    let on = !dash.publish.skipped.contains(&key);
                    ui.horizontal(|ui| {
                        if ui::tick(cx, ui, on, green).clicked() {
                            if on {
                                dash.publish.skipped.insert(key.clone());
                            } else {
                                dash.publish.skipped.remove(&key);
                            }
                        }
                        let code = f.code.trim();
                        let tone = if code.contains('?') || code.contains('A') { green } else if code.contains('D') { rgb([1.0, 0.36, 0.34]) } else { rgb([1.0, 0.62, 0.2]) };
                        let (tag, _) = ui.allocate_exact_size(vec2(22.0, 18.0), Sense::hover());
                        ui.painter().rect_filled(tag, 5.0, alpha(tone, ui.opacity()));
                        ui.painter().text(tag.center(), Align2::CENTER_CENTER, code, ui::mono(10.5), Color32::WHITE);
                        label(ui, &f.path, ui::mono(11.5), cx.theme.text, 0);
                    });
                }
            });
            let message = dash.publish.message.entry(repo.kind.clone()).or_default();
            field(cx, ui, &format!("msg-{}", repo.kind), "Commit message", message, 1);
            let ready = !chosen.is_empty() && !message.trim().is_empty() && dash.publish.pushing.is_none();
            let confirming = dash.publish.confirm.as_deref() == Some(repo.kind.as_str());
            let pushing = dash.publish.pushing.as_deref() == Some(repo.kind.as_str());
            let files = if chosen.len() == 1 { "1 file".to_string() } else { format!("{} files", chosen.len()) };
            if pushing {
                ui::wide_button(cx, ui, "push", "arrow-up", "Pushing…", green, false);
            } else if confirming {
                ui.columns(2, |cols| {
                    if ui::wide_button(cx, &mut cols[0], "cancel", "cross", "Cancel", rgb([0.45, 0.47, 0.55]), true) {
                        dash.publish.confirm = None;
                    }
                    let word = if public { format!("Yes, push {files} to public GitHub") } else { format!("Yes, push {files}") };
                    if ui::wide_button(cx, &mut cols[1], "yes", "arrow-up", &word, rgb([1.0, 0.45, 0.2]), true) {
                        push = Some((repo.kind.clone(), chosen.clone(), message.clone()));
                    }
                });
            } else if ui::wide_button(cx, ui, "push", "arrow-up", &format!("Commit and push {files}"), green, ready) {
                dash.publish.confirm = Some(repo.kind.clone());
            }
        });
    }
    if repos.is_empty() {
        cx.panel(root, "repo.0", rect_of(&layout["repo.0"]), 20.0, |cx, ui| {
            label(ui, "Reading git…", font(13.5), cx.theme.soft, 0);
        });
    }
    if let Some((kind, files, message)) = push {
        dash.publish.confirm = None;
        dash.publish.pushing = Some(kind.clone());
        dash.publish.message.remove(&kind);
        let path = dash.store.settings.repo_path(&kind);
        let tx = dash.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Published(crate::shell::publish(&path, &files, &message, true)));
        });
    }
}
