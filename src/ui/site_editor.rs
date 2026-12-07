//! The Site section: every setting of vchudaev.dev as a form.
//!
//! The forms edit the JSON view of `src/content.toml` (see `crate::site`) and the
//! Markdown files of the content pages. "Save" writes the files; nothing is
//! committed or pushed here, that is the Publish section's job.
//!
//! This file uses plain egui widgets only, so a change of the app theme does not break it.

use super::AppState;
use crate::model::Settings;
use crate::site::{self, SiteDoc};
use bevy_egui::egui::{self, Color32, RichText, ScrollArea, TextEdit, Ui};
use serde_json::{Value, json};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    General,
    Theme,
    Home,
    Games,
    Tools,
    Projects,
    Pages,
    Menu,
}

const TABS: [(Tab, &str); 8] = [
    (Tab::General, "General"),
    (Tab::Theme, "Theme"),
    (Tab::Home, "Home page"),
    (Tab::Games, "Games"),
    (Tab::Tools, "Tools"),
    (Tab::Projects, "Projects"),
    (Tab::Pages, "Pages"),
    (Tab::Menu, "Menu"),
];

/// Theme keys with the site's defaults (src/lib/data.ts in the site repo).
const COLOURS: [(&str, &str, &str); 8] = [
    ("band", "Band (light mode)", "#4fb3e8"),
    ("band_dark", "Band (dark mode)", "#1d5f86"),
    ("accent", "Accent: figures, badges", "#ff7a1a"),
    ("ink", "Text and dark sections", "#10223a"),
    ("background", "Background (light)", "#ffffff"),
    ("background_dark", "Background (dark)", "#0b1726"),
    ("card", "Cards (light)", "#f2f7fb"),
    ("card_dark", "Cards (dark)", "#12223a"),
];

struct Editor {
    doc: Option<SiteDoc>,
    load_error: Option<String>,
    tab: Tab,
    images: Vec<String>,
    filter: String,
    selected: [usize; 4],
    page_slug: String,
    page_text: String,
    page_saved: String,
    new_slug: String,
    problems: Option<Vec<String>>,
    build: Option<Receiver<Result<String, String>>>,
    build_log: Option<Result<String, String>>,
    confirm_delete: bool,
}

impl Editor {
    fn new(settings: &Settings) -> Editor {
        let mut e = Editor {
            doc: None,
            load_error: None,
            tab: Tab::General,
            images: vec![],
            filter: String::new(),
            selected: [0; 4],
            page_slug: String::new(),
            page_text: String::new(),
            page_saved: String::new(),
            new_slug: String::new(),
            problems: None,
            build: None,
            build_log: None,
            confirm_delete: false,
        };
        e.reload(settings);
        // Debug helper for screenshots: VSM_SITE_TAB=games opens that tab.
        if let Ok(tab) = std::env::var("VSM_SITE_TAB") {
            if let Some((t, _)) = TABS.iter().find(|(_, label)| label.to_lowercase().starts_with(&tab.to_lowercase())) {
                e.tab = *t;
            }
            if e.tab == Tab::Pages {
                e.open_page(settings, "story");
            }
        }
        e
    }

    fn open_page(&mut self, settings: &Settings, slug: &str) {
        let Some(doc) = &self.doc else { return };
        if let Ok(text) = site::read_page(settings, &doc.json, slug) {
            self.page_slug = slug.to_string();
            self.page_saved = text.clone();
            self.page_text = text;
        }
    }

    fn reload(&mut self, settings: &Settings) {
        match SiteDoc::load(settings) {
            Ok(doc) => {
                self.doc = Some(doc);
                self.load_error = None;
            }
            Err(e) => {
                self.doc = None;
                self.load_error = Some(e);
            }
        }
        self.images = site::images(settings);
        self.page_slug.clear();
        self.problems = None;
    }

    fn dirty(&self) -> bool {
        let content = self.doc.as_ref().is_some_and(|d| {
            let mut json = d.json.clone();
            site::tidy(&mut json);
            d.differs(&json)
        });
        content || self.page_text != self.page_saved
    }
}

// ---- small JSON form helpers

fn table<'a>(parent: &'a mut Value, key: &str) -> &'a mut Value {
    if !parent.is_object() {
        *parent = json!({});
    }
    let o = parent.as_object_mut().expect("made an object above");
    let v = o.entry(key.to_string()).or_insert_with(|| json!({}));
    if !v.is_object() {
        *v = json!({});
    }
    v
}

fn list<'a>(parent: &'a mut Value, key: &str) -> &'a mut Vec<Value> {
    if !parent.is_object() {
        *parent = json!({});
    }
    let o = parent.as_object_mut().expect("made an object above");
    let v = o.entry(key.to_string()).or_insert_with(|| json!([]));
    if !v.is_array() {
        *v = json!([]);
    }
    v.as_array_mut().expect("made a list above")
}

fn caption(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).small().weak());
}

/// A text field for `obj[key]`. An empty field removes the key, so the site's default applies.
fn text(ui: &mut Ui, obj: &mut Value, key: &str, label: &str, hint: &str) {
    text_rows(ui, obj, key, label, hint, 1);
}

fn text_rows(ui: &mut Ui, obj: &mut Value, key: &str, label: &str, hint: &str, rows: usize) {
    caption(ui, label);
    let mut s = obj[key].as_str().unwrap_or("").to_string();
    let edit = if rows > 1 { TextEdit::multiline(&mut s).desired_rows(rows) } else { TextEdit::singleline(&mut s) };
    if ui.add(edit.desired_width(f32::INFINITY).hint_text(hint)).changed() {
        set_text(obj, key, &s);
    }
}

fn set_text(obj: &mut Value, key: &str, s: &str) {
    if !obj.is_object() {
        *obj = json!({});
    }
    let o = obj.as_object_mut().expect("made an object above");
    if s.is_empty() {
        o.shift_remove(key);
    } else {
        o.insert(key.to_string(), json!(s));
    }
}

fn toggle(ui: &mut Ui, obj: &mut Value, key: &str, label: &str, default: bool) {
    let mut on = obj[key].as_bool().unwrap_or(default);
    if ui.checkbox(&mut on, label).changed() {
        if !obj.is_object() {
            *obj = json!({});
        }
        obj.as_object_mut().expect("made an object above").insert(key.to_string(), json!(on));
    }
}

/// A list of short texts edited as one line each.
fn lines(ui: &mut Ui, obj: &mut Value, key: &str, label: &str, rows: usize) {
    caption(ui, label);
    let before: Vec<String> = obj[key].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    let mut s = before.join("\n");
    if ui.add(TextEdit::multiline(&mut s).desired_rows(rows).desired_width(f32::INFINITY)).changed() {
        let items: Vec<Value> = s.split('\n').map(|l| l.trim_end_matches('\r')).filter(|l| !l.trim().is_empty()).map(|l| json!(l)).collect();
        // Keep a trailing empty line while typing by storing nothing for it.
        if let Some(o) = obj.as_object_mut() {
            if items.is_empty() {
                o.shift_remove(key);
            } else {
                o.insert(key.to_string(), Value::Array(items));
            }
        }
    }
}

fn hex_to_colour(s: &str) -> Option<Color32> {
    let h = s.strip_prefix('#')?;
    let full = match h.len() {
        3 => h.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => h.to_string(),
        _ => return None,
    };
    let n = u32::from_str_radix(&full, 16).ok()?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// A picture path with a searchable list of the pictures in the resume repo.
fn image(ui: &mut Ui, id: &str, obj: &mut Value, key: &str, label: &str, images: &[String], filter: &mut String) {
    caption(ui, label);
    let mut s = obj[key].as_str().unwrap_or("").to_string();
    let missing = !s.is_empty() && !images.iter().any(|p| *p == s);
    ui.horizontal(|ui| {
        let mut pick = None;
        ui.menu_button("Pick…", |ui| {
            ui.set_min_width(420.0);
            ui.add(TextEdit::singleline(filter).hint_text("Filter: folder or file name").desired_width(f32::INFINITY));
            let q = filter.to_lowercase();
            ScrollArea::vertical().id_salt(("image-pick", id)).max_height(320.0).show(ui, |ui| {
                for p in images.iter().filter(|p| q.is_empty() || p.to_lowercase().contains(&q)) {
                    if ui.selectable_label(*p == s, p.trim_start_matches("Showcase/")).clicked() {
                        pick = Some(p.clone());
                        ui.close();
                    }
                }
            });
        });
        if let Some(p) = pick {
            s = p;
            set_text(obj, key, &s);
        }
        if ui.add(TextEdit::singleline(&mut s).desired_width(f32::INFINITY).hint_text("Showcase/Folder/File.png")).changed() {
            set_text(obj, key, &s);
        }
    });
    if missing {
        ui.colored_label(Color32::from_rgb(230, 120, 60), "This file is not in the resume repo.");
    }
}

/// Rows with select, move up, move down and delete, and an Add button. Returns true when the list changed.
fn rows(ui: &mut Ui, id: &str, items: &mut Vec<Value>, selected: &mut usize, title: impl Fn(&Value) -> String, fresh: impl Fn(usize) -> Value) {
    let mut act: Option<(usize, i32)> = None;
    ScrollArea::vertical().id_salt(("rows", id)).max_height(ui.available_height() - 40.0).show(ui, |ui| {
        for (i, item) in items.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("Up").on_hover_text("Move up").clicked() {
                    act = Some((i, -1));
                }
                if ui.small_button("Down").on_hover_text("Move down").clicked() {
                    act = Some((i, 1));
                }
                let name = title(item);
                let name = if name.is_empty() { "(empty)".to_string() } else { name };
                if ui.add(egui::Button::new(name).selected(*selected == i).frame_when_inactive(false).truncate()).clicked() {
                    *selected = i;
                }
            });
        }
    });
    if let Some((i, d)) = act {
        let j = i as i32 + d;
        if j >= 0 && (j as usize) < items.len() {
            items.swap(i, j as usize);
            if *selected == i {
                *selected = j as usize;
            } else if *selected == j as usize {
                *selected = i;
            }
        }
    }
    if ui.button("+ Add").clicked() {
        items.push(fresh(items.len()));
        *selected = items.len() - 1;
    }
    *selected = (*selected).min(items.len().saturating_sub(1));
}

/// A narrow pane on the left and the rest of the width on the right.
/// The closure is called twice: first with `true` for the left pane, then with `false`.
fn two_panes(ui: &mut Ui, mut pane: impl FnMut(&mut Ui, bool)) {
    const LEFT: f32 = 250.0;
    let h = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(LEFT, h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(LEFT);
            ui.set_max_width(LEFT);
            pane(ui, true);
        });
        ui.separator();
        let w = ui.available_width();
        ui.allocate_ui_with_layout(egui::vec2(w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(w);
            pane(ui, false);
        });
    });
}

/// The usual two-column layout: the list on the left, the form of the picked item on the right.
fn list_and_form(ui: &mut Ui, id: &str, items: &mut Vec<Value>, selected: &mut usize, title: impl Fn(&Value) -> String, fresh: impl Fn(usize) -> Value, form: impl FnOnce(&mut Ui, &mut Value)) {
    let mut delete = false;
    let (title, fresh) = (Some(title), Some(fresh));
    let (mut title, mut fresh, mut form) = (title, fresh, Some(form));
    two_panes(ui, |ui, left| {
        if left {
            if let (Some(title), Some(fresh)) = (title.take(), fresh.take()) {
                rows(ui, id, items, selected, title, fresh);
            }
        } else if let Some(item) = items.get_mut(*selected) {
            ScrollArea::vertical().id_salt(("form", id)).auto_shrink(false).show(ui, |ui| {
                if let Some(form) = form.take() {
                    form(ui, item);
                }
                ui.add_space(10.0);
                if ui.button("Delete this item").clicked() {
                    delete = true;
                }
            });
        } else {
            ui.label("The list is empty. Press Add.");
        }
    });
    if delete && *selected < items.len() {
        items.remove(*selected);
        *selected = selected.saturating_sub(1);
    }
}

// ---- tabs

fn general(ui: &mut Ui, root: &mut Value) {
    ScrollArea::vertical().id_salt("site-general").auto_shrink(false).show(ui, |ui| {
        ui.heading("Who you are");
        let s = table(root, "site");
        text(ui, s, "display_name", "Name on the page", "empty = name from the resume README");
        text(ui, s, "role", "Role line under the name", "empty = second line of the resume");
        text_rows(ui, s, "pitch", "Greeting under the role", "empty = SUMMARY of the resume", 4);
        text(ui, s, "title", "Browser tab and search title", "empty = name · role");
        text(ui, s, "resume_md", "Resume file the page reads (path in the resume repo)", "Gamedev/Gameplay/Resume_Gameplay_Engineer.md");
        text(ui, s, "base_url", "Site address", "https://vchudaev.dev");
        ui.add_space(12.0);
        ui.heading("Buttons under the greeting");
        let h = table(root, "hero");
        text(ui, h, "primary_label", "Main button text", "Get in touch");
        text(ui, h, "primary_href", "Main button link", "#contact");
        toggle(ui, h, "show_resume", "Show the resume button", true);
        text(ui, h, "resume_label", "Resume button text", "Resume (PDF)");
        ui.add_space(12.0);
        ui.heading("Contact block");
        let c = table(root, "contact");
        text(ui, c, "title", "Heading", "Let's make a game.");
        text_rows(ui, c, "text", "Text", "What you look for", 3);
        ui.add_space(12.0);
        ui.heading("Footer");
        text(ui, table(root, "footer"), "text", "Footer line", "empty = © year name · location");
    });
}

fn theme_tab(ui: &mut Ui, root: &mut Value) {
    ScrollArea::vertical().id_salt("site-theme").auto_shrink(false).show(ui, |ui| {
        ui.heading("Colours");
        let t = table(root, "theme");
        egui::Grid::new("site-colours").num_columns(4).spacing([12.0, 8.0]).show(ui, |ui| {
            for (key, label, default) in COLOURS {
                let current = t[key].as_str().unwrap_or(default).to_string();
                let mut colour = hex_to_colour(&current).unwrap_or(Color32::GRAY);
                ui.label(label);
                if ui.color_edit_button_srgba(&mut colour).changed() {
                    set_text(t, key, &format!("#{:02x}{:02x}{:02x}", colour.r(), colour.g(), colour.b()));
                }
                let mut hex = current.clone();
                if ui.add(TextEdit::singleline(&mut hex).desired_width(90.0)).changed() {
                    set_text(t, key, &hex);
                }
                if t.get(key).is_some() {
                    if ui.small_button("default").clicked() {
                        set_text(t, key, "");
                    }
                } else {
                    ui.weak("default");
                }
                ui.end_row();
            }
        });
        ui.add_space(12.0);
        ui.heading("Type and shape");
        text(ui, t, "heading_font", "Heading font (a Google Fonts family name)", "Outfit");
        text(ui, t, "body_font", "Text font (a Google Fonts family name)", "Inter");
        caption(ui, "Corner radius of the game cards, px");
        let mut r = t["radius"].as_f64().unwrap_or(16.0) as i64;
        if ui.add(egui::Slider::new(&mut r, 0..=40)).changed() {
            t.as_object_mut().expect("theme is a table").insert("radius".into(), json!(r));
        }
        ui.add_space(12.0);
        if ui.button("Reset the whole theme to the defaults").clicked() {
            *t = json!({});
        }
    });
}

fn home(ui: &mut Ui, root: &mut Value, selected: &mut usize) {
    ui.columns(2, |c| {
        c[0].heading("Sections, top to bottom");
        c[0].weak("The order here is the order on the page.");
        let sections = list(root, "sections");
        // The site adds missing sections at the end; show them so they can be edited.
        for id in site::SECTION_IDS {
            if !sections.iter().any(|s| s["id"] == id) {
                sections.push(json!({"id": id}));
            }
        }
        let mut swap: Option<(usize, usize)> = None;
        let n = sections.len();
        ScrollArea::vertical().id_salt("site-sections").auto_shrink(false).show(&mut c[0], |ui| {
            for (i, s) in sections.iter_mut().enumerate() {
                let id = s["id"].as_str().unwrap_or("?").to_string();
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button("Up").clicked() && i > 0 {
                            swap = Some((i, i - 1));
                        }
                        if ui.small_button("Down").clicked() && i + 1 < n {
                            swap = Some((i, i + 1));
                        }
                        ui.strong(match id.as_str() {
                            "work" => "Games",
                            "tools" => "Tools",
                            "projects" => "Personal projects",
                            "skills" => "Skills and career",
                            _ => "Unknown",
                        });
                        toggle(ui, s, "enabled", "shown", true);
                        toggle(ui, s, "dark", "dark band", id == "tools");
                    });
                    text(ui, s, "title", "Heading", "default heading");
                    if id == "skills" {
                        text(ui, s, "career_title", "Heading of the career column", "Career");
                    } else {
                        text_rows(ui, s, "intro", "Line next to the heading", "default line", 2);
                    }
                    caption(ui, "Menu label (empty = not in the menu)");
                    let mut nav = s["nav"].as_str().map(String::from);
                    let mut shown = nav.clone().unwrap_or_default();
                    if ui.add(TextEdit::singleline(&mut shown).desired_width(f32::INFINITY).hint_text("default label")).changed() {
                        nav = Some(shown);
                        s.as_object_mut().expect("a section is a table").insert("nav".into(), json!(nav));
                    }
                });
            }
        });
        if let Some((a, b)) = swap {
            sections.swap(a, b);
        }

        c[1].heading("Big numbers under the greeting");
        c[1].weak("Delete all of them to hide the row.");
        let figures = list(root, "figures");
        let mut act: Option<(usize, i32)> = None;
        let n = figures.len();
        ScrollArea::vertical().id_salt("site-figures").auto_shrink(false).show(&mut c[1], |ui| {
            for (i, f) in figures.iter_mut().enumerate() {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button("Up").clicked() && i > 0 {
                            act = Some((i, -1));
                        }
                        if ui.small_button("Down").clicked() && i + 1 < n {
                            act = Some((i, 1));
                        }
                        if ui.small_button("Remove").clicked() {
                            act = Some((i, 0));
                        }
                    });
                    text(ui, f, "value", "Number", "50M+");
                    text(ui, f, "label", "What it counts", "downloads on …");
                });
            }
            if ui.button("+ Add a number").clicked() {
                act = Some((n, 2));
            }
        });
        match act {
            Some((_, 2)) => figures.push(json!({"value": "", "label": ""})),
            Some((i, 0)) => drop(figures.remove(i)),
            Some((i, d)) => figures.swap(i, (i as i32 + d) as usize),
            None => {}
        }
        let _ = selected;
    });
}

fn games(ui: &mut Ui, root: &mut Value, selected: &mut usize, images: &[String], filter: &mut String) {
    let items = list(root, "games");
    list_and_form(ui, "games", items, selected, |g| g["title"].as_str().unwrap_or("").to_string(), |n| json!({"id": format!("game-{}", n + 1), "title": "New game", "cover": ""}), |ui, g| {
        ui.columns(2, |c| {
            text(&mut c[0], g, "title", "Title", "");
            text(&mut c[1], g, "short", "Short name (hero mosaic)", "empty = title");
        });
        ui.columns(2, |c| {
            text(&mut c[0], g, "id", "Id (anchor on the page: a-z, 0-9, -)", "pantheon");
            text(&mut c[1], g, "kind", "Kind", "PC MMORPG");
        });
        ui.columns(3, |c| {
            text(&mut c[0], g, "company", "Company", "");
            text(&mut c[1], g, "years", "Years", "2025–2026");
            text(&mut c[2], g, "stat", "Badge on the cover", "Steam Early Access");
        });
        image(ui, "cover", g, "cover", "Cover picture", images, filter);
        image(ui, "hero", g, "hero", "Hero mosaic picture (empty = cover)", images, filter);
        caption(ui, "Tags, separated by commas");
        let mut tags = g["tags"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        if ui.add(TextEdit::singleline(&mut tags).desired_width(f32::INFINITY)).changed() {
            let list: Vec<Value> = tags.split(',').map(str::trim).filter(|t| !t.is_empty()).map(|t| json!(t)).collect();
            g.as_object_mut().expect("a game is a table").insert("tags".into(), Value::Array(list));
        }
        ui.columns(2, |c| {
            text(&mut c[0], g, "link_label", "Link text", "Steam page");
            text(&mut c[1], g, "link_url", "Link address", "https://…");
        });
        lines(ui, g, "bullets", "What I did, one point per line (empty = the bullets of this project in the resume)", 5);
        text(ui, g, "resume_project", "Project heading in the resume to take bullets from", "empty = title");
        ui.add_space(8.0);
        ui.strong("Gallery");
        let mut act: Option<(usize, i32)> = None;
        let shots = list(g, "gallery");
        let n = shots.len();
        for (i, shot) in shots.iter_mut().enumerate() {
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    if ui.small_button("Up").clicked() && i > 0 {
                        act = Some((i, -1));
                    }
                    if ui.small_button("Down").clicked() && i + 1 < n {
                        act = Some((i, 1));
                    }
                    if ui.small_button("Remove").on_hover_text("Remove this picture").clicked() {
                        act = Some((i, 0));
                    }
                    ui.weak(format!("Picture {}", i + 1));
                });
                image(ui, &format!("shot{i}"), shot, "image", "File", images, filter);
                text(ui, shot, "caption", "Caption", "");
            });
        }
        match act {
            Some((i, 0)) => drop(shots.remove(i)),
            Some((i, d)) => shots.swap(i, (i as i32 + d) as usize),
            None => {}
        }
        if ui.button("+ Add a picture").clicked() {
            shots.push(json!({"image": "", "caption": ""}));
        }
        if shots.is_empty() {
            if let Some(o) = g.as_object_mut() {
                o.shift_remove("gallery");
            }
            text(ui, g, "gallery_folder", "Or show a whole folder of the resume repo", "Showcase/2025 - Pantheon");
        }
    });
}

fn tools(ui: &mut Ui, root: &mut Value, selected: &mut usize, images: &[String], filter: &mut String) {
    let items = list(root, "tools");
    list_and_form(ui, "tools", items, selected, |t| t["title"].as_str().unwrap_or("").to_string(), |_| json!({"title": "New tool", "image": "", "text": ""}), |ui, t| {
        text(ui, t, "title", "Title", "");
        image(ui, "tool", t, "image", "Picture", images, filter);
        text_rows(ui, t, "text", "Text", "", 4);
    });
}

fn projects(ui: &mut Ui, root: &mut Value, selected: &mut usize, images: &[String], filter: &mut String) {
    let items = list(root, "projects");
    list_and_form(ui, "projects", items, selected, |p| p["title"].as_str().unwrap_or("").to_string(), |_| json!({"title": "New project", "text": ""}), |ui, p| {
        text(ui, p, "title", "Title", "");
        text_rows(ui, p, "text", "Text", "", 4);
        text(ui, p, "stack", "Stack line", "Unity 6, URP · in development");
        image(ui, "project", p, "image", "Picture (optional)", images, filter);
        text(ui, p, "alt", "Picture description for screen readers", "empty = title");
        ui.columns(2, |c| {
            text(&mut c[0], p, "link_label", "Link text", "Code on GitHub");
            text(&mut c[1], p, "link_url", "Link address", "https://…");
        });
    });
}

fn menu(ui: &mut Ui, root: &mut Value, selected: &mut usize) {
    ui.weak("The menu holds the sections and pages that have a menu label, then these extra links, then Contact.");
    let items = list(root, "nav");
    list_and_form(ui, "nav", items, selected, |n| n["label"].as_str().unwrap_or("").to_string(), |_| json!({"label": "Link", "href": "https://"}), |ui, n| {
        text(ui, n, "label", "Text", "GitHub");
        text(ui, n, "href", "Address (/page/, #section, https://… or mailto:…)", "https://github.com/…");
    });
}

fn pages(ui: &mut Ui, e: &mut Editor, settings: &Settings) -> Option<String> {
    let mut note = None;
    let Editor { doc, page_slug, page_text, page_saved, new_slug, images, filter, confirm_delete, .. } = e;
    let root = &mut doc.as_mut().expect("checked by the caller").json;
    let entries = list(root, "pages");
    two_panes(ui, |ui, left| {
        if left {
        ui.heading("Pages");
        let mut open: Option<String> = None;
        let mut act: Option<(usize, i32)> = None;
        let n = entries.len();
        for (i, p) in entries.iter().enumerate() {
            let slug = p["slug"].as_str().unwrap_or("").to_string();
            ui.horizontal(|ui| {
                if ui.small_button("Up").clicked() && i > 0 {
                    act = Some((i, -1));
                }
                if ui.small_button("Down").clicked() && i + 1 < n {
                    act = Some((i, 1));
                }
                if ui.selectable_label(*page_slug == slug, format!("{}  /{slug}/", p["title"].as_str().unwrap_or(&slug))).clicked() {
                    open = Some(slug.clone());
                }
            });
        }
        if let Some((i, d)) = act {
            entries.swap(i, (i as i32 + d) as usize);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(new_slug).desired_width(120.0).hint_text("new-page"));
            if ui.button("+ New page").clicked() {
                let slug = new_slug.trim().to_lowercase();
                if !site::valid_slug(&slug) {
                    note = Some("A page address uses a-z, 0-9 and - only.".to_string());
                } else if entries.iter().any(|p| p["slug"] == slug.as_str()) {
                    note = Some(format!("The page /{slug}/ is already there."));
                } else {
                    let title = slug.replace('-', " ");
                    entries.push(json!({"slug": slug, "title": title, "nav": title, "file": format!("{}/{slug}.md", site::PAGES_DIR), "in_nav": false, "in_footer": true}));
                    *page_slug = slug.clone();
                    *page_text = site::new_page_text(&title);
                    page_saved.clear();
                    new_slug.clear();
                }
            }
        });
        if let Some(slug) = open {
            if *page_text != *page_saved {
                note = Some("Save or revert the open page first.".to_string());
            } else {
                let entry = entries.iter().find(|p| p["slug"] == slug.as_str()).cloned().unwrap_or(Value::Null);
                let text = site::page_file(settings, &entry).ok().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_else(|| site::new_page_text(entry["title"].as_str().unwrap_or(&slug)));
                *page_slug = slug;
                *page_saved = text.clone();
                *page_text = text;
                *confirm_delete = false;
            }
        }
        return;
        }

        let Some(entry) = entries.iter_mut().find(|p| p["slug"] == page_slug.as_str()) else {
            ui.label("Pick a page on the left, or make a new one.");
            return;
        };
        let mut delete = false;
        ScrollArea::vertical().id_salt("site-page").auto_shrink(false).show(ui, |ui| {
            ui.columns(2, |c| {
                text(&mut c[0], entry, "title", "Title", "");
                text(&mut c[1], entry, "nav", "Link text in the menu and footer", "empty = title");
            });
            ui.horizontal(|ui| {
                toggle(ui, entry, "enabled", "published", true);
                toggle(ui, entry, "in_nav", "in the menu", true);
                toggle(ui, entry, "in_footer", "in the footer", true);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.strong("Text (Markdown)");
                let mut pick = None;
                ui.menu_button("Insert a picture…", |ui| {
                    ui.set_min_width(420.0);
                    ui.add(TextEdit::singleline(filter).hint_text("Filter: folder or file name").desired_width(f32::INFINITY));
                    let q = filter.to_lowercase();
                    ScrollArea::vertical().id_salt("page-image").max_height(320.0).show(ui, |ui| {
                        for p in images.iter().filter(|p| q.is_empty() || p.to_lowercase().contains(&q)) {
                            if ui.selectable_label(false, p.trim_start_matches("Showcase/")).clicked() {
                                pick = Some(p.clone());
                                ui.close();
                            }
                        }
                    });
                });
                if let Some(p) = pick {
                    let name = std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    if !page_text.ends_with('\n') {
                        page_text.push('\n');
                    }
                    page_text.push_str(&format!("\n![{name}]({p})\n"));
                }
            });
            ui.weak("Pictures on lines next to each other form one gallery. On the site a click opens a picture in full size.");
            ui.add(TextEdit::multiline(page_text).code_editor().desired_rows(24).desired_width(f32::INFINITY));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if *confirm_delete {
                    if ui.button(RichText::new("Yes, remove the page").color(Color32::from_rgb(230, 90, 80))).clicked() {
                        delete = true;
                    }
                    if ui.button("Keep").clicked() {
                        *confirm_delete = false;
                    }
                } else if ui.button("Delete this page").clicked() {
                    *confirm_delete = true;
                }
            });
        });
        if delete {
            let slug = page_slug.clone();
            let file = entries.iter().find(|p| p["slug"] == slug.as_str()).and_then(|p| site::page_file(settings, p).ok());
            entries.retain(|p| p["slug"] != slug.as_str());
            if let Some(f) = file.filter(|f| f.is_file()) {
                let _ = trash::delete(f);
            }
            page_slug.clear();
            page_text.clear();
            page_saved.clear();
            *confirm_delete = false;
            note = Some(format!("The page /{slug}/ is removed. Press Save to write the change. Its file is in the Trash."));
        }
    });
    note
}

// ---- the section

pub fn show(ui: &mut Ui, state: &mut AppState) {
    let id = egui::Id::new("site-editor-state");
    let shared: Arc<Mutex<Editor>> = match ui.data(|d| d.get_temp::<Arc<Mutex<Editor>>>(id)) {
        Some(e) => e,
        None => {
            let e = Arc::new(Mutex::new(Editor::new(&state.store.settings)));
            ui.data_mut(|d| d.insert_temp(id, e.clone()));
            e
        }
    };
    let Ok(mut guard) = shared.lock() else { return };
    let e = &mut *guard;
    let settings = state.store.settings.clone();

    if let Some(rx) = &e.build {
        if let Ok(result) = rx.try_recv() {
            match &result {
                Ok(_) => state.toast("The site builds with these settings."),
                Err(_) => state.error("The site build failed. See the log in the Site section."),
            }
            e.build_log = Some(result);
            e.build = None;
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        }
    }

    ui.horizontal(|ui| {
        ui.heading("Site");
        ui.weak("vchudaev.dev: every text, picture, colour, section and page. Save writes the files; Publish sends them.");
    });
    ui.add_space(4.0);
    let dirty = e.dirty();
    let mut save = false;
    let mut revert = false;
    ui.horizontal_wrapped(|ui| {
        for (tab, label) in TABS {
            if ui.selectable_label(e.tab == tab, label).clicked() {
                e.tab = tab;
            }
        }
        ui.separator();
        if ui.add_enabled(dirty, egui::Button::new("Save")).clicked() {
            save = true;
        }
        if ui.add_enabled(dirty, egui::Button::new("Revert")).clicked() {
            revert = true;
        }
        if ui.button("Reload from disk").on_hover_text("Read the files again, for example after an AI changed them through MCP").clicked() {
            if dirty {
                state.error("Save or revert your changes first.");
            } else {
                e.reload(&settings);
            }
        }
        if ui.button("Check").on_hover_text("Look for missing pictures, bad colours and wrong ids").clicked() {
            if let Some(doc) = &e.doc {
                e.problems = Some(site::check(&settings, &doc.json));
            }
        }
        if ui.add_enabled(e.build.is_none() && !dirty, egui::Button::new(if e.build.is_some() { "Building…" } else { "Test build" })).on_hover_text("Run the real Astro build on this Mac. Save first.").clicked() {
            let (tx, rx) = std::sync::mpsc::channel();
            let s = settings.clone();
            std::thread::spawn(move || {
                let _ = tx.send(site::build(&s));
            });
            e.build = Some(rx);
            e.build_log = None;
        }
        ui.weak(if dirty { "Not saved" } else { "Saved" });
    });
    ui.separator();

    if let Some(err) = &e.load_error {
        ui.colored_label(Color32::from_rgb(230, 90, 80), err);
        ui.label("Check the site repo path in Settings, then press Reload from disk.");
        return;
    }
    if e.doc.is_none() {
        return;
    }

    if revert {
        e.reload(&settings);
        state.toast("Changes dropped.");
        return;
    }
    if save {
        let mut done = vec![];
        let mut failed = None;
        if let Some(doc) = e.doc.as_mut() {
            site::tidy(&mut doc.json);
            if doc.changed() {
                match doc.save() {
                    Ok(()) => done.push(site::CONTENT.to_string()),
                    Err(err) => failed = Some(err),
                }
            }
            if failed.is_none() && e.page_text != e.page_saved && !e.page_slug.is_empty() {
                match site::write_page(&settings, &doc.json, &e.page_slug, &e.page_text) {
                    Ok(file) => {
                        e.page_saved = e.page_text.clone();
                        done.push(file);
                    }
                    Err(err) => failed = Some(err),
                }
            }
            e.problems = Some(site::check(&settings, &doc.json));
        }
        for file in &done {
            state.store.written.entry("site".into()).or_default().insert(file.clone());
        }
        match failed {
            Some(err) => state.error(err),
            None => state.toast(format!("Saved {}. Publish sends it to the site.", done.join(" and "))),
        }
    }

    if let Some(problems) = &e.problems {
        if problems.is_empty() {
            ui.colored_label(Color32::from_rgb(90, 190, 120), "Check: no problems found.");
        } else {
            ui.colored_label(Color32::from_rgb(230, 150, 60), format!("Check: {} to fix", problems.len()));
            for p in problems.iter().take(8) {
                ui.label(format!("• {p}"));
            }
        }
        ui.separator();
    }
    if let Some(log) = &e.build_log {
        let (colour, head, body) = match log {
            Ok(t) => (Color32::from_rgb(90, 190, 120), "Test build passed.", t),
            Err(t) => (Color32::from_rgb(230, 90, 80), "Test build failed.", t),
        };
        ui.colored_label(colour, head);
        ui.collapsing("Build log", |ui| {
            ScrollArea::vertical().id_salt("site-build-log").max_height(160.0).show(ui, |ui| ui.monospace(body));
        });
        ui.separator();
    }

    let tab = e.tab;
    if tab == Tab::Pages {
        if let Some(note) = pages(ui, e, &settings) {
            state.toast(note);
        }
        return;
    }
    let Editor { doc, images, filter, selected, .. } = e;
    let root = &mut doc.as_mut().expect("checked above").json;
    match tab {
        Tab::General => general(ui, root),
        Tab::Theme => theme_tab(ui, root),
        Tab::Home => home(ui, root, &mut selected[0]),
        Tab::Games => games(ui, root, &mut selected[1], images, filter),
        Tab::Tools => tools(ui, root, &mut selected[2], images, filter),
        Tab::Projects => projects(ui, root, &mut selected[3], images, filter),
        Tab::Menu => menu(ui, root, &mut selected[0]),
        Tab::Pages => {}
    }
}
