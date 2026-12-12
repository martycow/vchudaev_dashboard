//! Editing vchudaev.dev without touching its code.
//!
//! Everything the site shows is set in `src/content.toml` of the site repo and
//! in the Markdown files of its content pages. This module reads that TOML as
//! JSON, lets the window and the MCP tools change the JSON, and writes the
//! changes back into the TOML text. Comments and the layout of the parts that
//! did not change stay as they are.

use crate::model::Settings;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value as Toml};

pub const CONTENT: &str = "src/content.toml";
pub const PAGES_DIR: &str = "src/content/pages";
pub const SECTION_IDS: [&str; 4] = ["work", "tools", "projects", "skills"];

/// What an AI client needs to know to change the site. Also shown by `site_schema`.
pub const SCHEMA: &str = r##"vchudaev.dev is configured by src/content.toml (read it with site_get) and by Markdown page files.
Every key is optional; the site has a default for each. Image paths use Showcase/ in vchudaev_resume or photos/ under src/assets in the site repo (list them with site_list_images). Nothing is published until `publish` is called.

Paths for site_get / site_set / site_insert / site_remove / site_move:
  dot keys and indexes:  site.pitch   theme.accent   games[0].title   games[id=pantheon].gallery[2].caption
  [key=value] picks the list item whose key has that value.

[site]      title, display_name, role, pitch, description, resume_md (path in the resume repo), base_url
[theme]     band, band_dark, accent, ink, background, background_dark, card, card_dark  (hex colours, "#rrggbb")
            heading_font, body_font (Google Fonts family names), radius (0-40, px)
[hero]      headline, intro, photo (bare filename), photo_alt, primary_label, primary_href, resume_label, show_resume (bool)
[contact]   title, text
[footer]    text  ("" = "(c) year name - location")
[[figures]] value, label                       big numbers under the hero; an empty list hides the row
[[sections]] id (work | tools | projects | skills), nav (menu label, "" = not in the menu), kicker, title, intro, lead, note,
            photo (bare filename), photo_alt, photo_caption, tools_title, interests_title, show_skills, show_career,
            dark (bool), enabled (bool), career_title (skills only). The list order is the page order.
[[games]]   id, title, short, kind, stat, role, platform, about, summary, lead_bullets, company, years, cover (image), hero (image), tall (bool), tags [..],
            link_label, link_url, resume_project, bullets [..] (overrides the resume bullets), max_bullets,
            gallery [{ image, caption }], gallery_folder, max_gallery
[[notes]]   id (unique slug, required with game), game (optional games.id), title, where, text, tags [..]
            Keep ids stable for #note-<id> links. A game displays links to all matching notes under its summary.
[about]     text, photo (bare filename), photo_alt
[[interests]] title, text
[[stack]]   label, items
[[tools]]   image, title, text
[[projects]] title, enabled, status, text, stack, image, alt, link_label, link_url
[[pages]]   slug (a-z, 0-9, -), title, nav, file (src/content/pages/<slug>.md), in_nav, in_footer, enabled
            Use site_get_page / site_set_page for the text. A page file starts with frontmatter
            (title, description) and is Markdown: headings, lists, quotes, tables, code, and images written as
            ![caption](Showcase/Folder/File.png). Lines with images next to each other form one gallery.
[[nav]]     label, href                        extra menu links
After changes call site_check (add build=true to run the real Astro build)."##;

pub fn content_path(settings: &Settings) -> PathBuf {
    settings.repo_path("site").join(CONTENT)
}

// ---- TOML <-> JSON

fn toml_to_json(v: &Toml) -> Value {
    match v {
        Toml::String(s) => json!(s.value()),
        Toml::Integer(i) => json!(i.value()),
        Toml::Float(f) => json!(f.value()),
        Toml::Boolean(b) => json!(b.value()),
        Toml::Datetime(d) => json!(d.value().to_string()),
        Toml::Array(a) => Value::Array(a.iter().map(toml_to_json).collect()),
        Toml::InlineTable(t) => Value::Object(t.iter().map(|(k, v)| (k.to_string(), toml_to_json(v))).collect()),
    }
}

fn item_to_json(item: &Item) -> Value {
    match item {
        Item::None => Value::Null,
        Item::Value(v) => toml_to_json(v),
        Item::Table(t) => table_to_json(t),
        Item::ArrayOfTables(a) => Value::Array(a.iter().map(table_to_json).collect()),
    }
}

fn table_to_json(t: &Table) -> Value {
    Value::Object(t.iter().map(|(k, v)| (k.to_string(), item_to_json(v))).collect())
}

fn json_to_toml(v: &Value) -> Option<Toml> {
    Some(match v {
        Value::Null => return None,
        Value::Bool(b) => Toml::from(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Toml::from(i),
            None => Toml::from(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => Toml::from(s.as_str()),
        Value::Array(a) => {
            let mut arr = Array::new();
            for x in a.iter().filter_map(json_to_toml) {
                arr.push(x);
            }
            pretty_array(&mut arr);
            Toml::Array(arr)
        }
        Value::Object(o) => {
            let mut t = InlineTable::new();
            for (k, x) in o {
                if let Some(x) = json_to_toml(x) {
                    t.insert(k, x);
                }
            }
            Toml::InlineTable(t)
        }
    })
}

/// A list of tables reads better with one table per line.
fn pretty_array(arr: &mut Array) {
    if arr.len() > 1 && arr.iter().all(|v| v.is_inline_table()) {
        for v in arr.iter_mut() {
            v.decor_mut().set_prefix("\n  ");
        }
        arr.set_trailing_comma(true);
        arr.set_trailing("\n");
    }
}

fn json_to_table(o: &Map<String, Value>) -> Table {
    let mut t = Table::new();
    for (k, v) in o {
        if let Some(v) = json_to_toml(v) {
            t.insert(k, Item::Value(v));
        }
    }
    t
}

/// The key that tells list items apart, so a moved item keeps its comments.
fn identity(v: &Value) -> Option<String> {
    ["id", "slug", "title", "label", "image", "value"].iter().find_map(|k| v.get(k).and_then(|x| x.as_str()).map(|s| format!("{k}={s}")))
}

/// Makes `table` equal to `new`, changing only what differs.
fn apply_table(table: &mut Table, new: &Map<String, Value>, root: bool) {
    let gone: Vec<String> = table.iter().map(|(k, _)| k.to_string()).filter(|k| new.get(k).is_none_or(|v| v.is_null())).collect();
    for k in gone {
        table.remove(&k);
    }
    for (k, v) in new {
        if v.is_null() {
            continue;
        }
        let same = table.get(k).is_some_and(|old| item_to_json(old) == *v);
        if same {
            continue;
        }
        match (table.get_mut(k), v) {
            (Some(Item::Table(t)), Value::Object(o)) => apply_table(t, o, false),
            (Some(Item::ArrayOfTables(a)), Value::Array(list)) if list.iter().all(|x| x.is_object()) => apply_tables(a, list),
            (Some(Item::Value(old)), _) => {
                if let Some(mut fresh) = json_to_toml(v) {
                    // The comment after a value belongs to the key, so it stays.
                    *fresh.decor_mut() = old.decor().clone();
                    if let (Toml::Array(a), true) = (&mut fresh, v.as_array().is_some_and(|l| l.len() > 1 && l.iter().all(|x| x.is_object()))) {
                        pretty_array(a);
                    }
                    *old = fresh;
                }
            }
            (_, Value::Object(o)) if root => {
                let mut t = Table::new();
                apply_table(&mut t, o, false);
                table.insert(k, Item::Table(t));
            }
            (_, Value::Array(list)) if root && !list.is_empty() && list.iter().all(|x| x.is_object()) => {
                let mut a = ArrayOfTables::new();
                apply_tables(&mut a, list);
                table.insert(k, Item::ArrayOfTables(a));
            }
            _ => {
                if let Some(fresh) = json_to_toml(v) {
                    table.insert(k, Item::Value(fresh));
                }
            }
        }
    }
}

fn apply_tables(tables: &mut ArrayOfTables, new: &[Value]) {
    let mut old: Vec<Option<Table>> = tables.iter().cloned().map(Some).collect();
    let old_json: Vec<Value> = tables.iter().map(table_to_json).collect();
    let same_shape = old.len() == new.len();
    tables.clear();
    for (i, v) in new.iter().enumerate() {
        let Value::Object(o) = v else { continue };
        // Find the old table of this item: the same content, the same identity, or the same place.
        let found = old_json
            .iter()
            .enumerate()
            .position(|(j, x)| old[j].is_some() && x == v)
            .or_else(|| identity(v).and_then(|id| old_json.iter().enumerate().position(|(j, x)| old[j].is_some() && identity(x).as_deref() == Some(id.as_str()))))
            .or_else(|| (same_shape && old[i].is_some()).then_some(i));
        let mut t = match found.and_then(|j| old[j].take()) {
            Some(t) => t,
            None => json_to_table(&Map::new()),
        };
        apply_table(&mut t, o, false);
        tables.push(t);
    }
}

/// toml_edit prints tables by the position they had in the file, so a moved or
/// new table would jump back. This gives every table a position in the order we want:
/// top-level groups stay where they were, new groups go to the end.
fn renumber(root: &mut Table) {
    fn number(t: &mut Table, n: &mut isize) {
        t.set_position(Some(*n));
        *n += 1;
        for (_, v) in t.iter_mut() {
            match v {
                Item::Table(t) => number(t, n),
                Item::ArrayOfTables(a) => a.iter_mut().for_each(|t| number(t, n)),
                _ => {}
            }
        }
    }
    let mut keys: Vec<(isize, String)> = root
        .iter()
        .filter_map(|(k, v)| match v {
            Item::Table(t) => Some((t.position().unwrap_or(isize::MAX), k.to_string())),
            Item::ArrayOfTables(a) => Some((a.iter().filter_map(|t| t.position()).min().unwrap_or(isize::MAX), k.to_string())),
            _ => None,
        })
        .collect();
    keys.sort_by_key(|(pos, _)| *pos);
    let mut n = 1;
    for (_, key) in keys {
        match root.get_mut(&key) {
            Some(Item::Table(t)) => number(t, &mut n),
            Some(Item::ArrayOfTables(a)) => a.iter_mut().for_each(|t| number(t, &mut n)),
            _ => {}
        }
    }
}

// ---- the document

pub struct SiteDoc {
    pub path: PathBuf,
    doc: DocumentMut,
    /// The content as JSON. Change this, then call `save`.
    pub json: Value,
}

impl SiteDoc {
    pub fn load(settings: &Settings) -> Result<SiteDoc, String> {
        let path = content_path(settings);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        Self::parse(path, &text)
    }

    pub fn parse(path: PathBuf, text: &str) -> Result<SiteDoc, String> {
        let doc: DocumentMut = text.parse().map_err(|e| format!("content.toml is not valid TOML: {e}"))?;
        let json = table_to_json(doc.as_table());
        Ok(SiteDoc { path, doc, json })
    }

    /// The TOML text with the JSON changes written in.
    pub fn render(&mut self) -> Result<String, String> {
        let Value::Object(o) = &self.json else { return Err("The site content must be an object.".into()) };
        apply_table(self.doc.as_table_mut(), o, true);
        renumber(self.doc.as_table_mut());
        let text = self.doc.to_string();
        // Never write a file the site cannot read back.
        let check: DocumentMut = text.parse().map_err(|e| format!("The result is not valid TOML: {e}"))?;
        if table_to_json(check.as_table()) != strip_nulls(&self.json) {
            return Err("The saved file would differ from the edit. Nothing was written.".into());
        }
        Ok(text)
    }

    pub fn save(&mut self) -> Result<(), String> {
        let text = self.render()?;
        std::fs::write(&self.path, text).map_err(|e| format!("Cannot write {}: {e}", self.path.display()))
    }

    pub fn changed(&self) -> bool {
        table_to_json(self.doc.as_table()) != strip_nulls(&self.json)
    }

    /// True when `json` differs from the file as it was read.
    pub fn differs(&self, json: &Value) -> bool {
        table_to_json(self.doc.as_table()) != strip_nulls(json)
    }
}

/// Removes what a form leaves behind without meaning: empty tables, empty lists,
/// and section entries at the end of the list that only name a section.
pub fn tidy(root: &mut Value) {
    fn walk(v: &mut Value) {
        match v {
            Value::Object(o) => {
                o.values_mut().for_each(walk);
                o.retain(|_, x| !(x.is_null() || x.as_object().is_some_and(Map::is_empty) || x.as_array().is_some_and(Vec::is_empty)));
            }
            Value::Array(a) => a.iter_mut().for_each(walk),
            _ => {}
        }
    }
    if let Some(sections) = root.get_mut("sections").and_then(|s| s.as_array_mut()) {
        while sections.last().is_some_and(|s| s.as_object().is_some_and(|o| o.len() == 1 && o.contains_key("id"))) {
            sections.pop();
        }
    }
    walk(root);
}

fn strip_nulls(v: &Value) -> Value {
    match v {
        Value::Object(o) => Value::Object(o.iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), strip_nulls(v))).collect()),
        Value::Array(a) => Value::Array(a.iter().filter(|v| !v.is_null()).map(strip_nulls).collect()),
        other => other.clone(),
    }
}

// ---- paths into the JSON

#[derive(Debug, PartialEq)]
enum Seg {
    Key(String),
    Index(usize),
    Pick(String, String),
}

fn segments(path: &str) -> Result<Vec<Seg>, String> {
    let mut out = vec![];
    let mut rest = path.trim();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('.') {
            rest = r;
        } else if let Some(r) = rest.strip_prefix('[') {
            let end = r.find(']').ok_or_else(|| format!("Missing ] in path {path}"))?;
            let inner = &r[..end];
            out.push(match inner.split_once('=') {
                Some((k, v)) => Seg::Pick(k.trim().into(), v.trim().trim_matches('"').into()),
                None => Seg::Index(inner.trim().parse().map_err(|_| format!("Bad index [{inner}] in path {path}"))?),
            });
            rest = &r[end + 1..];
        } else {
            let end = rest.find(['.', '[']).unwrap_or(rest.len());
            out.push(Seg::Key(rest[..end].to_string()));
            rest = &rest[end..];
        }
    }
    Ok(out)
}

fn step<'a>(v: &'a mut Value, seg: &Seg, create: bool) -> Result<&'a mut Value, String> {
    match seg {
        Seg::Key(k) => {
            if v.is_null() && create {
                *v = json!({});
            }
            let o = v.as_object_mut().ok_or_else(|| format!("{k}: the parent is not a table"))?;
            if !o.contains_key(k) {
                if !create {
                    return Err(format!("No key {k}"));
                }
                o.insert(k.clone(), Value::Null);
            }
            Ok(o.get_mut(k).expect("inserted above"))
        }
        Seg::Index(i) => {
            let a = v.as_array_mut().ok_or_else(|| format!("[{i}]: the parent is not a list"))?;
            let n = a.len();
            a.get_mut(*i).ok_or_else(|| format!("Index {i} is out of range (the list has {n} items)"))
        }
        Seg::Pick(k, want) => {
            let a = v.as_array_mut().ok_or_else(|| format!("[{k}={want}]: the parent is not a list"))?;
            a.iter_mut().find(|x| x.get(k).and_then(|s| s.as_str()) == Some(want.as_str())).ok_or_else(|| format!("No item with {k} = {want}"))
        }
    }
}

fn walk<'a>(root: &'a mut Value, segs: &[Seg], create: bool) -> Result<&'a mut Value, String> {
    let mut v = root;
    for s in segs {
        v = step(v, s, create)?;
    }
    Ok(v)
}

pub fn get(root: &Value, path: &str) -> Result<Value, String> {
    let mut copy = root.clone();
    walk(&mut copy, &segments(path)?, false).map(|v| v.clone())
}

/// Sets the value at `path`. Missing tables on the way are created. `null` removes the key.
pub fn set(root: &mut Value, path: &str, value: Value) -> Result<(), String> {
    let segs = segments(path)?;
    let Some((last, parents)) = segs.split_last() else { return Err("The path is empty.".into()) };
    let parent = walk(root, parents, true)?;
    if value.is_null() {
        return match last {
            Seg::Key(k) => parent.as_object_mut().map(|o| drop(o.shift_remove(k))).ok_or_else(|| "The parent is not a table.".into()),
            _ => Err("Use site_remove to delete a list item.".into()),
        };
    }
    *step(parent, last, true)? = value;
    Ok(())
}

/// Adds an item to the list at `path`, at `index` or at the end. The list is created if it is missing.
pub fn insert(root: &mut Value, path: &str, value: Value, index: Option<usize>) -> Result<usize, String> {
    let list = walk(root, &segments(path)?, true)?;
    if list.is_null() {
        *list = json!([]);
    }
    let a = list.as_array_mut().ok_or_else(|| format!("{path} is not a list"))?;
    let at = index.unwrap_or(a.len()).min(a.len());
    a.insert(at, value);
    Ok(at)
}

/// Removes the list item that `path` points at, for example `games[2]` or `games[id=cq]`.
pub fn remove(root: &mut Value, path: &str) -> Result<Value, String> {
    let segs = segments(path)?;
    let Some((last, parents)) = segs.split_last() else { return Err("The path is empty.".into()) };
    let a = walk(root, parents, false)?.as_array_mut().ok_or_else(|| "The parent is not a list.".to_string())?;
    let i = match last {
        Seg::Index(i) => *i,
        Seg::Pick(k, want) => a.iter().position(|x| x.get(k).and_then(|s| s.as_str()) == Some(want.as_str())).ok_or_else(|| format!("No item with {k} = {want}"))?,
        Seg::Key(_) => return Err("The path must end with a list item, like games[2].".into()),
    };
    if i >= a.len() {
        return Err(format!("Index {i} is out of range (the list has {} items)", a.len()));
    }
    Ok(a.remove(i))
}

pub fn move_item(root: &mut Value, path: &str, from: usize, to: usize) -> Result<(), String> {
    let a = walk(root, &segments(path)?, false)?.as_array_mut().ok_or_else(|| format!("{path} is not a list"))?;
    if from >= a.len() || to >= a.len() {
        return Err(format!("The list has {} items.", a.len()));
    }
    let item = a.remove(from);
    a.insert(to, item);
    Ok(())
}

// ---- images and pages

/// Paths accepted by the site's image loader.
pub fn images(settings: &Settings) -> Vec<String> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if p.is_dir() {
                walk(&p, root, out);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp")) {
                if let Ok(rel) = p.strip_prefix(root) {
                    out.push(rel.to_string_lossy().to_string());
                }
            }
        }
    }
    let root = settings.repo_path("resume");
    let mut out = vec![];
    walk(&root.join("Showcase"), &root, &mut out);
    let assets = settings.repo_path("site").join("src/assets");
    walk(&assets.join("photos"), &assets, &mut out);
    out.sort();
    out
}

pub fn valid_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.len() <= 40 && slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The file of a page entry, checked to be inside the pages folder of the site repo.
pub fn page_file(settings: &Settings, entry: &Value) -> Result<PathBuf, String> {
    let slug = entry["slug"].as_str().unwrap_or("");
    let rel = entry["file"].as_str().map(String::from).unwrap_or_else(|| format!("{PAGES_DIR}/{slug}.md"));
    if !rel.starts_with(&format!("{PAGES_DIR}/")) || rel.contains("..") || !rel.ends_with(".md") {
        return Err(format!("A page file must be a .md file in {PAGES_DIR}/. Got: {rel}"));
    }
    Ok(settings.repo_path("site").join(rel))
}

pub fn page_entry<'a>(root: &'a Value, slug: &str) -> Option<&'a Value> {
    root["pages"].as_array()?.iter().find(|p| p["slug"].as_str() == Some(slug))
}

pub fn read_page(settings: &Settings, root: &Value, slug: &str) -> Result<String, String> {
    let entry = page_entry(root, slug).ok_or_else(|| format!("No page with the slug {slug}."))?;
    let file = page_file(settings, entry)?;
    std::fs::read_to_string(&file).map_err(|e| format!("Cannot read {}: {e}", file.display()))
}

/// Writes the Markdown of a page. Returns the path relative to the site repo.
pub fn write_page(settings: &Settings, root: &Value, slug: &str, markdown: &str) -> Result<String, String> {
    let entry = page_entry(root, slug).ok_or_else(|| format!("No page with the slug {slug}."))?;
    let file = page_file(settings, entry)?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let mut text = markdown.replace("\r\n", "\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    std::fs::write(&file, text).map_err(|e| format!("Cannot write {}: {e}", file.display()))?;
    Ok(file.strip_prefix(settings.repo_path("site")).map(|p| p.to_string_lossy().to_string()).unwrap_or_default())
}

pub fn new_page_text(title: &str) -> String {
    format!("---\ntitle: {title}\ndescription: \n---\n\n## First heading\n\nWrite the page here.\n")
}

// ---- checks

fn is_hex(s: &str) -> bool {
    s.starts_with('#') && matches!(s.len(), 4 | 7 | 9) && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// Problems that would break the build or show wrong on the site. Empty = good.
pub fn check(settings: &Settings, root: &Value) -> Vec<String> {
    let mut out = vec![];
    let resume = settings.repo_path("resume");
    let assets = settings.repo_path("site").join("src/assets");
    let image_exists = |path: &str| {
        let root = if path.starts_with("photos/") { &assets } else { &resume };
        root.join(path).is_file()
    };
    let mut image = |what: String, v: &Value| {
        if let Some(p) = v.as_str().filter(|p| !p.is_empty()) {
            if !image_exists(p) {
                out.push(format!("{what}: the image \"{p}\" was not found."));
            }
        }
    };
    let list = |key: &str| root[key].as_array().cloned().unwrap_or_default();
    for (i, g) in list("games").iter().enumerate() {
        let name = g["title"].as_str().unwrap_or("?").to_string();
        if g["cover"].as_str().unwrap_or("").is_empty() {
            image(String::new(), &Value::Null);
        }
        image(format!("games[{i}] {name}, cover"), &g["cover"]);
        image(format!("games[{i}] {name}, hero"), &g["hero"]);
        for (j, shot) in g["gallery"].as_array().cloned().unwrap_or_default().iter().enumerate() {
            image(format!("games[{i}] {name}, gallery[{j}]"), &shot["image"]);
        }
    }
    for (i, t) in list("tools").iter().enumerate() {
        image(format!("tools[{i}]"), &t["image"]);
    }
    for (i, p) in list("projects").iter().enumerate() {
        image(format!("projects[{i}]"), &p["image"]);
    }
    for (i, g) in list("games").iter().enumerate() {
        if g["cover"].as_str().unwrap_or("").is_empty() {
            out.push(format!("games[{i}]: a game needs a cover image."));
        }
        if g["id"].as_str().is_none_or(|s| !valid_slug(s)) {
            out.push(format!("games[{i}]: id must use a-z, 0-9 and - only."));
        }
        if g["title"].as_str().unwrap_or("").is_empty() {
            out.push(format!("games[{i}]: a game needs a title."));
        }
    }
    for (i, t) in list("tools").iter().enumerate() {
        if t["image"].as_str().unwrap_or("").is_empty() {
            out.push(format!("tools[{i}]: a tool needs an image."));
        }
    }
    if let Some(theme) = root["theme"].as_object() {
        for (k, v) in theme {
            match k.as_str() {
                "radius" => {
                    if v.as_f64().is_none_or(|r| !(0.0..=40.0).contains(&r)) {
                        out.push("theme.radius must be a number from 0 to 40.".into());
                    }
                }
                "heading_font" | "body_font" => {
                    if v.as_str().is_none_or(|f| f.is_empty() || f.len() > 40 || !f.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ')) {
                        out.push(format!("theme.{k} must be a Google Fonts family name (letters, digits, spaces)."));
                    }
                }
                _ => {
                    if v.as_str().is_none_or(|c| !is_hex(c)) {
                        out.push(format!("theme.{k} must be a hex colour like #4fb3e8."));
                    }
                }
            }
        }
    }
    for (i, s) in list("sections").iter().enumerate() {
        if s["id"].as_str().is_none_or(|id| !SECTION_IDS.contains(&id)) {
            out.push(format!("sections[{i}]: id must be one of {}.", SECTION_IDS.join(", ")));
        }
    }
    let games = list("games");
    let mut note_ids = std::collections::BTreeSet::new();
    for (i, note) in list("notes").iter().enumerate() {
        let game = note["game"].as_str().unwrap_or("");
        let id = note["id"].as_str().unwrap_or("");
        if !game.is_empty() && !games.iter().any(|g| g["id"] == game) {
            out.push(format!("notes[{i}].game: unknown game {game}."));
        }
        if (!id.is_empty() || !game.is_empty()) && (!valid_slug(id) || !note_ids.insert(id.to_owned())) {
            out.push(format!("notes[{i}].id: use a unique slug for linked notes."));
        }
    }
    let mut slugs = std::collections::BTreeSet::new();
    for (i, p) in list("pages").iter().enumerate() {
        let slug = p["slug"].as_str().unwrap_or("");
        if !valid_slug(slug) {
            out.push(format!("pages[{i}]: slug must use a-z, 0-9 and - only."));
            continue;
        }
        if !slugs.insert(slug.to_string()) {
            out.push(format!("pages[{i}]: the slug {slug} is used twice."));
        }
        match page_file(settings, p) {
            Err(e) => out.push(format!("pages[{i}] {slug}: {e}")),
            Ok(file) => match std::fs::read_to_string(&file) {
                Err(_) => out.push(format!("pages[{i}] {slug}: the file {} is missing, so the page is not built.", p["file"].as_str().unwrap_or(""))),
                Ok(text) => {
                    for line in text.lines() {
                        let t = line.trim();
                        if let Some(rest) = t.strip_prefix("![") {
                            if let Some((_, tail)) = rest.split_once("](") {
                                let path = tail.trim_end_matches(')');
                                if path.contains("://") {
                                    out.push(format!("page {slug}: the image {path} is a web address. Use Showcase/ or photos/ paths."));
                                } else if !image_exists(path) {
                                    out.push(format!("page {slug}: the image \"{path}\" was not found."));
                                }
                            }
                        }
                    }
                }
            },
        }
    }
    for (i, n) in list("nav").iter().enumerate() {
        let href = n["href"].as_str().unwrap_or("");
        if !(href.starts_with('/') || href.starts_with('#') || href.starts_with("https://") || href.starts_with("mailto:")) {
            out.push(format!("nav[{i}]: href must start with /, #, https:// or mailto:."));
        }
    }
    for g in list("games").iter().chain(list("projects").iter()) {
        if let Some(url) = g["link_url"].as_str().filter(|u| !u.is_empty()) {
            if !url.starts_with("https://") && !url.starts_with("http://") {
                out.push(format!("{}: link_url must start with https://.", g["title"].as_str().unwrap_or("?")));
            }
        }
    }
    let md = root["site"]["resume_md"].as_str().unwrap_or("");
    if !md.is_empty() && !resume.join(md).is_file() {
        out.push(format!("site.resume_md: \"{md}\" was not found."));
    }
    out
}

/// Runs the real Astro build of the site. Returns the end of its output.
pub fn build(settings: &Settings) -> Result<String, String> {
    let repo = settings.repo_path("site");
    if crate::shell::which("npm").is_none() {
        return Err("npm is not installed, so the site cannot be built here.".into());
    }
    if !repo.join("node_modules").is_dir() {
        let r = crate::shell::run("npm", &["ci"], Some(&repo), None);
        if !r.ok() {
            return Err(format!("npm ci failed:\n{}", tail(&r.combined(), 30)));
        }
    }
    let resume = settings.repo_path("resume");
    let r = crate::shell::run("env", &[&format!("RESUME_DIR={}", resume.display()), "npm", "run", "build"], Some(&repo), None);
    let text = tail(&r.combined(), 30);
    if r.ok() { Ok(text) } else { Err(format!("The build failed:\n{text}")) }
}

fn tail(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"# Top comment
[site]
title = "Old title"   # tab title
role = "Engineer"

[[figures]]
value = "50M+"
label = "downloads"
[[figures]]
value = "3x"
label = "revenue"

# Games on the shelf
[[games]]
id = "pantheon"
title = "Pantheon"
cover = "Showcase/a.png"   # the cover
tags = ["C#", "Unity"]
gallery = [
  { image = "Showcase/a.png", caption = "One" },
  { image = "Showcase/b.png", caption = "Two" },
]

[[games]]
id = "bcw"
title = "Block City Wars 2"
cover = "Showcase/c.png"
"##;

    fn doc() -> SiteDoc {
        SiteDoc::parse(PathBuf::from("content.toml"), SAMPLE).unwrap()
    }

    #[test]
    fn nothing_changes_without_an_edit() {
        let mut d = doc();
        assert!(!d.changed());
        assert_eq!(d.render().unwrap(), SAMPLE);
    }

    #[test]
    fn an_edit_keeps_comments_and_the_rest_of_the_file() {
        let mut d = doc();
        set(&mut d.json, "site.title", json!("New title")).unwrap();
        set(&mut d.json, "games[id=pantheon].gallery[1].caption", json!("Second")).unwrap();
        set(&mut d.json, "theme.accent", json!("#ff0000")).unwrap();
        let text = d.render().unwrap();
        assert!(text.contains("title = \"New title\"   # tab title"), "{text}");
        assert!(text.contains("# Top comment") && text.contains("# Games on the shelf") && text.contains("# the cover"), "{text}");
        assert!(text.contains("caption = \"Second\""));
        assert!(text.contains("[theme]\naccent = \"#ff0000\""), "{text}");
        assert!(text.contains("value = \"3x\""));
    }

    #[test]
    fn lists_can_grow_shrink_and_reorder() {
        let mut d = doc();
        move_item(&mut d.json, "games", 1, 0).unwrap();
        insert(&mut d.json, "figures", json!({"value": "200", "label": "NPCs"}), Some(0)).unwrap();
        insert(&mut d.json, "pages", json!({"slug": "story", "title": "My Story"}), None).unwrap();
        remove(&mut d.json, "games[id=bcw].nothing").unwrap_err();
        assert_eq!(remove(&mut d.json, "figures[value=3x]").unwrap()["label"], "revenue");
        let text = d.render().unwrap();
        let again = SiteDoc::parse(PathBuf::new(), &text).unwrap();
        assert_eq!(again.json["games"][0]["id"], "bcw");
        // The moved game keeps its comment.
        assert!(text.contains("# the cover"), "{text}");
        assert_eq!(again.json["figures"].as_array().unwrap().len(), 2);
        assert_eq!(again.json["figures"][0]["value"], "200");
        assert!(text.contains("[[pages]]\nslug = \"story\""), "{text}");
    }

    #[test]
    fn null_removes_a_key_and_paths_are_checked() {
        let mut d = doc();
        set(&mut d.json, "site.role", Value::Null).unwrap();
        assert!(!d.render().unwrap().contains("role ="));
        assert!(get(&d.json, "games[5].title").is_err());
        assert!(set(&mut d.json, "games[oops", json!(1)).is_err());
        assert_eq!(get(&d.json, "games[id=bcw].title").unwrap(), "Block City Wars 2");
        assert_eq!(segments("a.b[2][k=v].c").unwrap().len(), 5);
    }

    #[test]
    fn the_real_site_file_round_trips() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vchudaev_site").join(CONTENT);
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let mut d = SiteDoc::parse(path, &text).unwrap();
        assert_eq!(d.render().unwrap(), text);
        set(&mut d.json, "site.role", json!("Gameplay engineer")).unwrap();
        let edited = d.render().unwrap();
        assert_eq!(edited.lines().count(), text.lines().count());
        assert_eq!(edited.lines().zip(text.lines()).filter(|(a, b)| a != b).count(), 1);
    }

    #[test]
    #[ignore = "requires SITE_DIR and RESUME_DIR checkouts"]
    fn validate_portfolio_checkout() {
        let settings = Settings {
            site_repo: std::env::var("SITE_DIR").unwrap(),
            resume_repo: std::env::var("RESUME_DIR").unwrap(),
            ..Settings::default()
        };
        let mut doc = SiteDoc::load(&settings).unwrap();
        let issues = check(&settings, &doc.json);
        assert!(issues.is_empty(), "{issues:?}");
        let rendered = doc.render().unwrap();
        assert_eq!(SiteDoc::parse(doc.path.clone(), &rendered).unwrap().json, doc.json);
    }

    #[test]
    fn linked_notes_and_local_photos() {
        let dir = std::env::temp_dir().join(format!("portfolio-test-{}", std::process::id()));
        let photos = dir.join("src/assets/photos");
        std::fs::create_dir_all(&photos).unwrap();
        std::fs::write(photos.join("scene.jpg"), b"test").unwrap();
        let settings = Settings {
            site_repo: dir.to_string_lossy().into_owned(),
            resume_repo: dir.join("resume").to_string_lossy().into_owned(),
            ..Settings::default()
        };
        let mut data = json!({"games":[{"id":"pc","title":"PC","cover":"photos/scene.jpg"}],
                              "notes":[{"id":"ai","game":"pc"},{"title":"Unlinked"}]});
        assert!(images(&settings).contains(&"photos/scene.jpg".to_string()));
        assert!(check(&settings, &data).is_empty());
        data["notes"][1] = json!({"id":"ai","game":"missing"});
        let errors = check(&settings, &data).join(" ");
        assert!(errors.contains("notes[1].id") && errors.contains("notes[1].game"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn checks_find_bad_values() {
        let settings = Settings::default();
        let bad = json!({"theme": {"accent": "orange", "radius": 90}, "sections": [{"id": "blog"}], "pages": [{"slug": "My Page"}], "nav": [{"label": "x", "href": "javascript:1"}]});
        let found = check(&settings, &bad).join("\n");
        for part in ["theme.accent", "theme.radius", "sections[0]", "pages[0]", "nav[0]"] {
            assert!(found.contains(part), "{part} missing in:\n{found}");
        }
    }
}
