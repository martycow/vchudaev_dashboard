pub mod applications;
pub mod card;
pub mod settings;
pub mod store;

pub use applications::{ApplicationsDocument, JobApplication, STAGES};
pub use card::{CARD_TYPES, Card};
pub use settings::{ComposeTarget, REPOS, Settings};
pub use store::Store;

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn date_in(days: i64) -> String {
    (chrono::Local::now() + chrono::Duration::days(days)).format("%Y-%m-%d").to_string()
}
