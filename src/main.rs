//! vchudaev Dashboard. The core (cards, applications, site, mail, analytics, MCP) is plain Rust;
//! the face is liquid glass: a shader (Bevy) and a Rune script, `scripts/glass.rn`, that decides
//! the theme, the layout, the motion and what every screen shows.
#![allow(dead_code)]

mod ai;
mod analytics;
mod busybar;
mod db;
mod deploy;
mod keychain;
mod mail;
mod mcp;
mod model;
mod scripting;
mod selfupdate;
mod shell;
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--mcp") {
        mcp::run();
        return;
    }
    if args.iter().any(|a| a == "--version") {
        println!("vchudaev Dashboard {} ({})", selfupdate::VERSION, selfupdate::BUILD_HASH);
        return;
    }
    frame::run();
}
