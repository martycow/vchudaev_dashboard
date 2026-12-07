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
mod ui;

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
    ui::run();
}
