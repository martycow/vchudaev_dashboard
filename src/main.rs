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
    if args.iter().any(|a| a == "--analytics") {
        // Reads the site counters now and prints what came back, to check the Cloudflare queries.
        let settings = model::Settings::load().analytics;
        let report = keychain::get(analytics::TOKEN_ACCOUNT).ok_or("No Cloudflare token in the Keychain.".to_string()).and_then(|token| {
            let zone = if settings.zone_id.trim().is_empty() { analytics::zone_id(&token, settings.domain.trim())? } else { settings.zone_id.trim().to_string() };
            analytics::fetch(&token, &zone, settings.range_days)
        });
        match report {
            Ok(r) => {
                println!("{} days on record, {} hours of today, read at {}", r.days.len(), r.hours.len(), r.fetched_at);
                for h in &r.hours {
                    println!("{}  visits {}  page views {}  requests {}", h.hour, h.visits, h.page_views, h.requests);
                }
                for e in &r.errors {
                    println!("problem: {e}");
                }
            }
            Err(e) => println!("problem: {e}"),
        }
        return;
    }
    if args.iter().any(|a| a == "--version") {
        println!("vchudaev Dashboard {} ({})", selfupdate::VERSION, selfupdate::BUILD_HASH);
        return;
    }
    frame::run();
}
