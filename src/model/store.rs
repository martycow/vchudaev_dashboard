//! Cards, applications and target files on disk. The window and the MCP
//! server both work through this type, so they see the same data.

use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

pub struct Store {
    pub settings: Settings,
    pub cards: Vec<Card>,
    pub applications: ApplicationsDocument,
    /// Files the app wrote this session, per repo. Publish pre-selects them.
    pub written: BTreeMap<String, BTreeSet<String>>,
    /// Why the database could not be used, if it could not.
    pub db_error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn file_and_database_stay_in_line() {
        let mut c = rusqlite::Connection::open_in_memory().unwrap();
        db::init(&c).unwrap();
        let mut doc = ApplicationsDocument::empty();
        doc.rows.push(JobApplication { number: 1, company: "Nex".into(), role: "Engineer".into(), stage: "applied".into(), ..Default::default() });
        let file = doc.serialize();

        // First run: the file fills the database and leaves no history.
        let (loaded, restore) = sync_from_file(&mut c, Some(&file), "t1").unwrap();
        assert_eq!((loaded.rows.len(), restore), (1, false));
        assert!(db::history(&c, 1, 9).is_empty());

        // The app saves: the database changes, and the export is remembered.
        let mut edited = loaded.clone();
        edited.rows[0].stage = "interview".into();
        db::replace_applications(&mut c, &edited.rows, "app", "t2").unwrap();
        let exported = edited.serialize();
        remember_export(&c, &exported, &edited).unwrap();
        assert_eq!(sync_from_file(&mut c, Some(&exported), "t3").unwrap().0.rows[0].stage, "interview");
        assert_eq!(db::history(&c, 1, 9).len(), 1);

        // Somebody edits the file by hand: the file wins, the history says "file".
        let by_hand = exported.replace("interview", "rejected ");
        assert_eq!(sync_from_file(&mut c, Some(&by_hand), "t4").unwrap().0.rows[0].stage, "rejected");
        assert_eq!(db::history(&c, 1, 9)[0].source, "file");

        // A file without the table, or no file, never empties the database.
        assert_eq!(sync_from_file(&mut c, Some("# Applications\n"), "t5").unwrap().0.rows.len(), 1);
        let (kept, restore) = sync_from_file(&mut c, None, "t6").unwrap();
        assert_eq!((kept.rows.len(), restore), (1, true));
    }
}

fn now_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

fn remember_export(c: &rusqlite::Connection, text: &str, doc: &ApplicationsDocument) -> Result<(), String> {
    crate::db::set_meta(c, "applications.exported", &crate::db::fingerprint(text))?;
    crate::db::set_meta(c, "applications.preamble", &serde_json::to_string(&doc.preamble).unwrap_or_default())?;
    crate::db::set_meta(c, "applications.postamble", &serde_json::to_string(&doc.postamble).unwrap_or_default())
}

/// Brings the database and the Markdown export in line and returns the document.
/// The flag is true when the export is missing and must be written again.
pub fn sync_from_file(c: &mut rusqlite::Connection, file: Option<&str>, at: &str) -> Result<(ApplicationsDocument, bool), String> {
    use crate::db;
    let lines = |key: &str| db::meta(c, key).and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok());
    let stored = ApplicationsDocument {
        preamble: lines("applications.preamble").unwrap_or_else(|| ApplicationsDocument::empty().preamble),
        rows: vec![],
        postamble: lines("applications.postamble").unwrap_or_default(),
    };
    let in_db = db::applications_count(c);
    let Some(text) = file else {
        return Ok((ApplicationsDocument { rows: db::applications(c)?, ..stored }, in_db > 0));
    };
    let mut doc = ApplicationsDocument::parse(text);
    let changed = db::meta(c, "applications.exported").as_deref() != Some(db::fingerprint(text).as_str());
    // A file with no table must not empty a full database: then the database wins.
    if changed && doc.rows.is_empty() && in_db > 0 {
        return Ok((ApplicationsDocument { rows: db::applications(c)?, ..stored }, false));
    }
    if changed {
        db::replace_applications(c, &doc.rows, "file", at)?;
        remember_export(c, text, &doc)?;
    } else {
        doc.rows = db::applications(c)?;
    }
    Ok((doc, false))
}

impl Store {
    pub fn load() -> Store {
        let mut s = Store {
            settings: Settings::load(),
            cards: vec![],
            applications: ApplicationsDocument::empty(),
            written: BTreeMap::new(),
            db_error: None,
        };
        s.reload_cards();
        s.reload_applications();
        s
    }

    fn mark(&mut self, repo: &str, path: String) {
        self.written.entry(repo.to_string()).or_default().insert(path);
    }

    // ---- cards

    pub fn reload_cards(&mut self) {
        let dir = self.settings.facts_dir();
        let mut cards = vec![];
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                if p.extension().and_then(|s| s.to_str()) != Some("md") || name.starts_with('_') {
                    continue;
                }
                if let Ok(text) = std::fs::read_to_string(&p) {
                    cards.push(Card::parse(&text, &name));
                }
            }
        }
        cards.sort_by(card_order);
        self.cards = cards;
    }

    pub fn card(&self, id: &str) -> Option<&Card> {
        self.cards.iter().find(|c| c.id == id)
    }

    pub fn count(&self, t: Option<&str>) -> usize {
        match t {
            Some(t) => self.cards.iter().filter(|c| c.r#type == t).count(),
            None => self.cards.len(),
        }
    }

    fn card_path(&self, id: &str) -> PathBuf {
        self.settings.facts_dir().join(format!("{id}.md"))
    }

    fn write_card(&mut self, c: &Card) -> Result<(), String> {
        let path = self.card_path(&c.id);
        std::fs::create_dir_all(self.settings.facts_dir()).map_err(|e| e.to_string())?;
        std::fs::write(&path, c.serialize()).map_err(|e| format!("Cannot save {}.md: {e}", c.id))?;
        self.mark("journey", format!("{}/{}.md", self.settings.facts_subpath, c.id));
        Ok(())
    }

    pub fn update_card(&mut self, card: &Card) -> Result<(), String> {
        let mut c = card.clone();
        c.updated = today();
        match self.cards.iter_mut().find(|x| x.id == c.id) {
            Some(slot) => *slot = c.clone(),
            None => self.cards.push(c.clone()),
        }
        self.write_card(&c)
    }

    pub fn add_card(&mut self, template: &Card) -> Result<Card, String> {
        let mut c = template.clone();
        let title = if c.title.is_empty() { "new" } else { &c.title };
        let base = card::slug(&format!("{}-{}", c.r#type, title));
        let mut id = base.clone();
        let mut n = 2;
        while self.card(&id).is_some() || self.card_path(&id).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        c.id = id;
        c.updated = today();
        self.write_card(&c)?;
        self.cards.push(c.clone());
        self.cards.sort_by(card_order);
        Ok(c)
    }

    /// Moves the card file to the Trash. The journey repo keeps history too.
    pub fn delete_card(&mut self, id: &str) -> Result<(), String> {
        let path = self.card_path(id);
        if path.exists() {
            trash::delete(&path).map_err(|e| e.to_string())?;
        }
        self.mark("journey", format!("{}/{}.md", self.settings.facts_subpath, id));
        self.cards.retain(|c| c.id != id);
        Ok(())
    }

    pub fn cards_for_prompt(&self, include_private: bool) -> Vec<&Card> {
        self.cards.iter().filter(|c| include_private || !c.private).collect()
    }

    // ---- applications

    /// Loads the applications from the database. `Applications.md` is the export
    /// of that table; when somebody changed the file by hand, the file wins and
    /// the difference goes to the history as a "file" change.
    pub fn reload_applications(&mut self) {
        let path = self.settings.applications_path();
        let file = std::fs::read_to_string(&path).ok();
        let loaded = crate::db::with(|c| sync_from_file(c, file.as_deref(), &now_stamp()));
        match loaded {
            Ok((doc, restore)) => {
                self.applications = doc;
                self.db_error = None;
                // The export is gone but the folder is there: write it again.
                if restore && path.parent().is_some_and(|p| p.is_dir()) {
                    let _ = self.export_applications();
                }
            }
            Err(e) => {
                // No database: work on the Markdown file alone, as before.
                self.db_error = Some(e);
                self.applications = file.map(|t| ApplicationsDocument::parse(&t)).unwrap_or_else(ApplicationsDocument::empty);
            }
        }
    }

    pub fn save_applications(&mut self) -> Result<(), String> {
        self.save_applications_as("app")
    }

    /// `source` goes to the change history: "app", "mail" or "mcp".
    pub fn save_applications_as(&mut self, source: &str) -> Result<(), String> {
        let rows = self.applications.rows.clone();
        let saved = crate::db::with(|c| crate::db::replace_applications(c, &rows, source, &now_stamp()).map(|_| ()));
        self.db_error = saved.as_ref().err().cloned();
        let exported = self.export_applications();
        match (saved, exported) {
            (Ok(()), Ok(())) => Ok(()),
            (Ok(()), Err(e)) => Err(format!("Saved to the database, but the export failed. {e}")),
            // Without the database the file is still the full copy.
            (Err(_), Ok(())) => Ok(()),
            (Err(d), Err(e)) => Err(format!("{d} {e}")),
        }
    }

    /// Writes the readable copy for git and remembers what was written.
    fn export_applications(&mut self) -> Result<(), String> {
        let text = self.applications.serialize();
        std::fs::write(self.settings.applications_path(), &text).map_err(|e| format!("Cannot write Applications.md: {e}"))?;
        let doc = &self.applications;
        let _ = crate::db::with(|c| remember_export(c, &text, doc));
        self.mark("journey", self.settings.applications_subpath.clone());
        Ok(())
    }

    /// The newest changes of one application, for the editor.
    pub fn application_history(&self, number: u32, limit: usize) -> Vec<crate::db::Change> {
        crate::db::with(|c| Ok(crate::db::history(c, number, limit))).unwrap_or_default()
    }

    pub fn new_application(&mut self) -> JobApplication {
        let a = JobApplication {
            number: self.applications.next_number(),
            company: "New company".into(),
            applied: today(),
            stage: "applied".into(),
            next_step: "follow-up".into(),
            due: date_in(7),
            ..Default::default()
        };
        self.applications.rows.push(a.clone());
        a
    }

    pub fn overdue(&self) -> Vec<&JobApplication> {
        let t = today();
        let mut v: Vec<_> = self.applications.rows.iter().filter(|r| r.is_overdue(&t)).collect();
        v.sort_by(|a, b| a.due.cmp(&b.due));
        v
    }

    pub fn active(&self) -> Vec<&JobApplication> {
        self.applications.rows.iter().filter(|r| r.is_active()).collect()
    }

    // ---- compose targets

    pub fn target_path(&self, t: &ComposeTarget) -> PathBuf {
        self.settings.repo_path(&t.repo).join(&t.path)
    }

    pub fn read_target(&self, t: &ComposeTarget) -> Option<String> {
        std::fs::read_to_string(self.target_path(t)).ok()
    }

    pub fn write_target(&mut self, t: &ComposeTarget, text: &str) -> Result<(), String> {
        let path = self.target_path(t);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
        self.mark(&t.repo, t.path.clone());
        Ok(())
    }

    /// Every Resume_*.md in the resume repo (Showcase and node_modules skipped).
    pub fn resume_files(&self) -> Vec<String> {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name == "Showcase" || name == "node_modules" {
                    continue;
                }
                if p.is_dir() {
                    walk(&p, out);
                } else if name.starts_with("Resume_") && name.ends_with(".md") {
                    out.push(p.to_string_lossy().to_string());
                }
            }
        }
        let mut out = vec![];
        walk(&self.settings.repo_path("resume"), &mut out);
        out.sort();
        out
    }
}

fn card_order(a: &Card, b: &Card) -> std::cmp::Ordering {
    let idx = |t: &str| CARD_TYPES.iter().position(|x| *x == t).unwrap_or(99);
    idx(&a.r#type)
        .cmp(&idx(&b.r#type))
        .then(b.period.cmp(&a.period)) // newest first
        .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
}
