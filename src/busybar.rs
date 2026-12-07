//! BUSY Bar sync over its open HTTP API (https://docs.busy.app/bar/dev/http-api).
//! The app draws two text lines on the front display: what needs attention in
//! the job search right now. The lines come from `scripts/busybar.rn`.

use crate::keychain;
use crate::model::settings::BusyBarSettings;
use serde_json::{Value, json};
use std::time::Duration;

const APP_NAME: &str = "vchudaev";

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into()
}

/// Base URL and the auth header for the chosen connection.
fn endpoint(s: &BusyBarSettings) -> Result<(String, Option<(&'static str, String)>), String> {
    match s.connection.as_str() {
        "usb" => Ok(("http://10.0.4.20/api".into(), None)),
        "wifi" => {
            let host = s.host.trim();
            if host.is_empty() {
                return Err("Busy Bar: set the IP address in Settings → Busy Bar.".into());
            }
            let token = keychain::get(keychain::BUSYBAR).ok_or("Busy Bar: no HTTP API password in the Keychain.")?;
            Ok((format!("http://{host}/api"), Some(("X-API-Token", token))))
        }
        _ => {
            let token = keychain::get(keychain::BUSYBAR).ok_or("Busy Bar: no API token in the Keychain.")?;
            Ok(("https://api.busy.app/busybar".into(), Some(("Authorization", format!("Bearer {token}")))))
        }
    }
}

fn request(s: &BusyBarSettings, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
    let (base, auth) = endpoint(s)?;
    let url = format!("{base}{path}");
    let a = agent();
    let result = match (method, body) {
        ("POST", Some(b)) => {
            let mut r = a.post(&url).header("Accept", "application/json");
            if let Some((k, v)) = &auth {
                r = r.header(*k, v);
            }
            r.send_json(&b)
        }
        ("DELETE", _) => {
            let mut r = a.delete(&url).header("Accept", "application/json");
            if let Some((k, v)) = &auth {
                r = r.header(*k, v);
            }
            r.call()
        }
        _ => {
            let mut r = a.get(&url).header("Accept", "application/json");
            if let Some((k, v)) = &auth {
                r = r.header(*k, v);
            }
            r.call()
        }
    };
    let mut resp = result.map_err(|e| format!("Busy Bar is not reachable ({e})."))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().unwrap_or_default();
    if !(200..300).contains(&status) {
        let hint = match status {
            401 | 403 => " Check the password or token.",
            409 => " A higher-priority app holds the display (for example an active BUSY session).",
            _ => "",
        };
        return Err(format!("Busy Bar: HTTP {status}.{hint} {}", text.chars().take(160).collect::<String>()));
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
}

/// One line about the device, for the Test button.
pub fn status(s: &BusyBarSettings) -> Result<String, String> {
    let v = request(s, "GET", "/status", None)?;
    let fw = v["firmware"]["version"].as_str().unwrap_or("?");
    let battery = v["power"]["battery_charge"].as_i64().map(|b| format!(", battery {b}%")).unwrap_or_default();
    Ok(format!("Connected. Firmware {fw}{battery}."))
}

/// The display takes printable ASCII only.
fn ascii(s: &str, max: usize) -> String {
    let t: String = s.chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).take(max).collect();
    if t.trim().is_empty() { "-".into() } else { t }
}

fn rgba(color: &str) -> String {
    let c = color.trim();
    let ok = c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit());
    format!("{}FF", if ok { c } else { "#FFFFFF" })
}

pub fn draw(s: &BusyBarSettings, top: &str, bottom: &str, color: &str, blink: bool) -> Result<(), String> {
    let mut body = json!({
        "application_name": APP_NAME,
        "priority": s.priority.clamp(1, 100),
        "elements": [
            {"id": "top", "type": "text", "text": ascii(top, 24), "font": "small", "color": rgba(color),
             "align": "top_mid", "x": 36, "y": 0, "display": "front", "timeout": 0},
            {"id": "bottom", "type": "text", "text": ascii(bottom, 120), "font": "small", "color": "#C8D0E0FF",
             "align": "bottom_mid", "x": 36, "y": 16, "width": 72, "scroll_rate": 1200,
             "scroll_start_delay": 1500, "scroll_repeat_delay": 2500, "display": "front", "timeout": 0},
        ],
    });
    if blink {
        body["led_notification_color"] = json!(rgba(color));
    }
    request(s, "POST", "/display/draw", Some(body)).map(|_| ())
}

pub fn clear(s: &BusyBarSettings) -> Result<(), String> {
    request(s, "DELETE", &format!("/display/draw?application_name={APP_NAME}"), None).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_made_safe() {
        assert_eq!(ascii("Привет – ok", 20), "?????? ? ok");
        assert_eq!(rgba("#FFB020"), "#FFB020FF");
        assert_eq!(rgba("orange"), "#FFFFFFFF");
    }
}
