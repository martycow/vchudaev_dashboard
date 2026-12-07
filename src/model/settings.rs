//! App settings. The file format stays compatible with the SwiftUI app's
//! settings.json, so the first start imports its paths, models and targets.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const REPOS: [&str; 4] = ["journey", "resume", "site", "manager"];

pub fn repo_label(kind: &str) -> &'static str {
    match kind {
        "journey" => "Journey",
        "resume" => "Resume",
        "site" => "Site",
        _ => "Dashboard",
    }
}

pub fn repo_blurb(kind: &str) -> &'static str {
    match kind {
        "journey" => "Private. Fact cards, applications, profile.",
        "resume" => "Public. Resumes and Showcase screenshots.",
        "site" => "Public. Astro site, built by GitHub Actions.",
        _ => "Public. This app, its MCP server and scripts.",
    }
}

pub fn repo_public(kind: &str) -> bool {
    matches!(kind, "resume" | "site" | "manager")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeTarget {
    pub id: String,
    pub name: String,
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub include_private: bool,
    pub instructions: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MailSettings {
    pub enabled: bool,
    pub check_on_start: bool,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub mailbox: String,
    /// Only mail sent to this address counts (empty = all mail).
    pub recipient: String,
    pub lookback_days: u32,
    /// Apply confident stage changes without asking.
    pub auto_apply: bool,
    /// Ask the AI engine about mail the rules cannot place.
    pub use_ai: bool,
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            check_on_start: true,
            host: "imap.gmail.com".into(),
            port: 993,
            user: String::new(),
            mailbox: "INBOX".into(),
            recipient: "contact@vchudaev.dev".into(),
            lookback_days: 21,
            auto_apply: true,
            use_ai: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BusyBarSettings {
    pub enabled: bool,
    /// usb | wifi | cloud
    pub connection: String,
    pub host: String,
    pub sync_minutes: u32,
    pub priority: u32,
    pub blink_on_mail: bool,
}

impl Default for BusyBarSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            connection: "usb".into(),
            host: String::new(),
            sync_minutes: 15,
            priority: 50,
            blink_on_mail: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnalyticsSettings {
    pub enabled: bool,
    pub domain: String,
    /// Cloudflare zone id; found from the domain when empty.
    pub zone_id: String,
    pub range_days: u32,
}

impl Default for AnalyticsSettings {
    fn default() -> Self {
        Self { enabled: true, domain: "vchudaev.dev".into(), zone_id: String::new(), range_days: 30 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateSettings {
    pub check_on_start: bool,
    /// Pull, rebuild and restart without asking.
    pub auto_install: bool,
}

impl Default for UpdateSettings {
    fn default() -> Self {
        Self { check_on_start: true, auto_install: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    pub journey_repo: String,
    pub resume_repo: String,
    pub site_repo: String,
    pub manager_repo: String,
    /// Folder with generate.mjs (Markdown to PDF and DOCX).
    pub resume_gen_dir: String,
    pub facts_subpath: String,
    pub applications_subpath: String,
    /// claudeAPI | openAIAPI | claudeCLI
    pub provider: String,
    pub claude_model: String,
    pub claude_effort: String,
    #[serde(rename = "openAIModel")]
    pub openai_model: String,
    pub cli_model: String,
    pub style_guide: String,
    pub targets: Vec<ComposeTarget>,
    pub mail: MailSettings,
    pub busy_bar: BusyBarSettings,
    pub update: UpdateSettings,
    pub analytics: AnalyticsSettings,
    pub animations: bool,
    /// Chip-tune sound effects.
    pub sound: bool,
    pub sound_volume: f32,
    pub accent: String,
}

pub const STYLE_GUIDE: &str = "Voice: plain, confident US English. Short sentences, strong verbs, no buzzwords, no stock phrases.\n\
Spelling: always \"resume\", without an accent.\n\
Name forms: \"Viacheslav (Slava) Chudaev\" in headers, \"Slava\" in first person narrative.\n\
Public contact only: contact@vchudaev.dev, linkedin.com/in/vchudaev, github.com/martycow, vchudaev.dev.";

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 3,
            journey_repo: "~/Documents/Career/vchudaev_journey".into(),
            resume_repo: "~/Documents/Career/vchudaev_resume".into(),
            site_repo: "~/Documents/Career/vchudaev_site".into(),
            manager_repo: env!("CARGO_MANIFEST_DIR").into(),
            resume_gen_dir: default_resume_gen(),
            facts_subpath: "facts".into(),
            applications_subpath: "Applications.md".into(),
            provider: "claudeAPI".into(),
            claude_model: "claude-opus-5-5".into(),
            claude_effort: "high".into(),
            openai_model: String::new(),
            cli_model: "opus".into(),
            style_guide: STYLE_GUIDE.into(),
            targets: default_targets(),
            mail: MailSettings::default(),
            busy_bar: BusyBarSettings::default(),
            update: UpdateSettings::default(),
            analytics: AnalyticsSettings::default(),
            animations: true,
            sound: true,
            sound_volume: 0.5,
            accent: "aurora".into(),
        }
    }
}

fn default_resume_gen() -> String {
    let own = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resume-gen");
    if own.join("node_modules").exists() {
        return own.to_string_lossy().into();
    }
    "~/Documents/Career/vchudaev_site_manager/resume-gen".into()
}

pub fn expand(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

impl Settings {
    pub fn repo_path(&self, kind: &str) -> PathBuf {
        expand(match kind {
            "journey" => &self.journey_repo,
            "resume" => &self.resume_repo,
            "site" => &self.site_repo,
            _ => &self.manager_repo,
        })
    }

    pub fn facts_dir(&self) -> PathBuf {
        self.repo_path("journey").join(&self.facts_subpath)
    }

    pub fn applications_path(&self) -> PathBuf {
        self.repo_path("journey").join(&self.applications_subpath)
    }

    pub fn target(&self, id: &str) -> Option<&ComposeTarget> {
        self.targets.iter().find(|t| t.id == id)
    }

    pub fn data_dir() -> PathBuf {
        let dir = std::env::var_os("VSM_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
            dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("vchudaev-dashboard")
        });
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    pub fn file() -> PathBuf {
        Self::data_dir().join("settings.json")
    }

    pub fn load() -> Settings {
        if let Ok(text) = std::fs::read_to_string(Self::file()) {
            if let Ok(s) = serde_json::from_str::<Settings>(&text) {
                return s;
            }
        }
        // The app was called "Site Manager" before: bring its settings and mail state over.
        if std::env::var_os("VSM_DATA_DIR").is_none() {
            if let Some(old) = dirs::data_dir().map(|d| d.join("vchudaev-site-manager")) {
                let _ = std::fs::copy(old.join("mail_state.json"), Self::data_dir().join("mail_state.json"));
                if let Some(mut s) = std::fs::read_to_string(old.join("settings.json")).ok().and_then(|t| serde_json::from_str::<Settings>(&t).ok()) {
                    s.manager_repo = Settings::default().manager_repo;
                    s.save();
                    return s;
                }
            }
        }
        // First start: take paths, models and targets from the SwiftUI app.
        let legacy = dirs::data_dir().map(|d| d.join("PortfolioSiteManager/settings.json"));
        if std::env::var_os("VSM_DATA_DIR").is_none() {
            if let Some(text) = legacy.and_then(|p| std::fs::read_to_string(p).ok()) {
                if let Ok(mut s) = serde_json::from_str::<Settings>(&text) {
                    let d = Settings::default();
                    s.version = d.version;
                    s.manager_repo = d.manager_repo;
                    s.resume_gen_dir = d.resume_gen_dir;
                    s.save();
                    return s;
                }
            }
        }
        Settings::default()
    }

    pub fn save(&self) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let path = Self::file();
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }
}

const RESUME_CONTRACT: &str = "Keep the exact Markdown contract that resume-gen parses: line 1 `**Name**`, then the title line, then the contact line, then optional note lines; sections as bold all-caps lines (**SUMMARY**, **TECHNICAL SKILLS**, **EXPERIENCE**, **EDUCATION**, **LANGUAGES**); skills rows `**Label**  text` (two spaces after the label); experience entries `**Company**    dates`, then `Role  |  Location`, then `**Project**  |  description`, then `* bullets`. Keep it to about two pages. Quantify only with numbers that appear in metric or experience cards.";

pub fn default_targets() -> Vec<ComposeTarget> {
    let t = |id: &str, name: &str, repo: &str, path: &str, private: bool, instructions: String| ComposeTarget {
        id: id.into(),
        name: name.into(),
        repo: repo.into(),
        path: path.into(),
        include_private: private,
        instructions,
    };
    vec![
        t("resume-gameplay", "Resume · Gameplay Engineer", "resume", "Gamedev/Gameplay/Resume_Gameplay_Engineer.md", false,
          format!("Resume for Unity gameplay engineer roles. {RESUME_CONTRACT}")),
        t("resume-software", "Resume · Software Engineer", "resume", "Software/Resume_Software_Engineer.md", false,
          format!("Resume for general software engineer roles (C#, .NET, ASP.NET Core, Angular, tools, desktop). {RESUME_CONTRACT}")),
        t("readme", "Resume repo README (public landing)", "resume", "README.md", false,
          "Public landing page of the resume repository. Recruiters read it on GitHub. Keep existing links, tables and the file's structure unless the need says otherwise.".into()),
        t("site-content", "Site · Home data (content.toml)", "site", "src/content.toml", false,
          "Data file of the Astro site. Output must be valid TOML. Keep every table, key and comment that the site code reads; update texts (pitch, figures, games, captions, bullets) from the cards. Image paths are relative to the resume repo root and must point to files listed in card images.".into()),
        t("site-story", "Site · My Story page", "site", "src/content/pages/story.md", false,
          "The My Story page: a first-person narrative built from story, experience and education cards, 600–900 words, a few `##` headings, no bullet lists of skills. Start the file with a frontmatter block: title, description.".into()),
        t("site-uses", "Site · Uses page", "site", "src/content/pages/uses.md", false,
          "The Uses page (hardware, software, tools, AI setup) from uses cards, grouped under `##` headings, short lists with one-line notes. Start the file with a frontmatter block: title, description.".into()),
        t("site-archive", "Site · Archive page", "site", "src/content/pages/archive.md", false,
          "The Archive page: older and Flash-era projects from archive cards, newest first, each with year, one-paragraph description and its images as Markdown images. Start the file with a frontmatter block: title, description.".into()),
        t("cover-letter", "Cover letter (private)", "journey", "CoverLetters/Cover_Letter.md", true,
          "A cover letter for the vacancy given in the current need, about 250 words: why this role, two or three pieces of evidence from the cards, a clear close. No salary, no phone number. The file lives in the private journey repo.".into()),
    ]
}
