//! Secrets live in the macOS Keychain, never in files. The service name is
//! the one the SwiftUI app used, so saved API keys carry over.

use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

const SERVICE: &str = "dev.vchudaev.portfolio-site-manager";

pub const ANTHROPIC: &str = "anthropic";
pub const OPENAI: &str = "openai";
pub const IMAP: &str = "imap-password";
pub const BUSYBAR: &str = "busybar-token";

pub fn get(account: &str) -> Option<String> {
    let bytes = get_generic_password(SERVICE, account).ok()?;
    let s = String::from_utf8(bytes).ok()?;
    if s.is_empty() { None } else { Some(s) }
}

/// An empty value removes the item.
pub fn set(account: &str, value: &str) -> Result<(), String> {
    let v = value.trim();
    if v.is_empty() {
        let _ = delete_generic_password(SERVICE, account);
        return Ok(());
    }
    set_generic_password(SERVICE, account, v.as_bytes()).map_err(|e| e.to_string())
}

pub fn has(account: &str) -> bool {
    get(account).is_some()
}
