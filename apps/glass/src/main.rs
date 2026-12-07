//! vchudaev Dashboard, Glass edition. The logic is the main app's own Rust modules, pulled in by
//! path; this crate adds a different face: a glass shader (Bevy) and a Rune script that decides
//! the theme, the layout, the motion and what every screen shows.
#![allow(dead_code)]

#[path = "../../../src/ai.rs"]
mod ai;
#[path = "../../../src/analytics.rs"]
mod analytics;
#[path = "../../../src/db.rs"]
mod db;
#[path = "../../../src/keychain.rs"]
mod keychain;
#[path = "../../../src/mcp.rs"]
mod mcp;
#[path = "../../../src/model/mod.rs"]
mod model;
#[path = "../../../src/shell.rs"]
mod shell;
#[path = "../../../src/site.rs"]
mod site;

mod act;
mod app;
mod feed;
mod frame;
mod glass;
mod icons;
mod script;
mod ui;
mod view;

fn main() {
    frame::run();
}
