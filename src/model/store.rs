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
}

impl Store {
    pub fn load() -> Store {
        let mut s = Store {
            settings: Settings::load(),
            cards: vec![],
            applications: ApplicationsDocument::empty(),
            written: BTreeMap::new(),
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

    pub fn reload_applications(&mut self) {
        self.applications = match std::fs::read_to_string(self.settings.applications_path()) {
            Ok(text) => ApplicationsDocument::parse(&text),
            Err(_) => ApplicationsDocument::empty(),
        };
    }

    pub fn save_applications(&mut self) -> Result<(), String> {
        std::fs::write(self.settings.applications_path(), self.applications.serialize())
            .map_err(|e| format!("Cannot save Applications.md: {e}"))?;
        self.mark("journey", self.settings.applications_subpath.clone());
        Ok(())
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
