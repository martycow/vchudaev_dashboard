//! Site analytics without any tracker on the page.
//!
//! vchudaev.dev sits behind Cloudflare, so Cloudflare already counts every request.
//! This module reads those counts through the GraphQL Analytics API
//! (dataset `httpRequestsAdaptiveGroups`) with a read-only token from the Keychain.
//! Clicks are counted the same way: the site sends a beacon to `/e/c/<label>`,
//! nginx answers 204, and the beacon shows up here as a request path.
//! Cloudflare keeps about a month, so daily totals are also saved locally.

use crate::model::Settings;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const TOKEN_ACCOUNT: &str = "cloudflare-analytics-token";
const GRAPHQL: &str = "https://api.cloudflare.com/client/v4/graphql";

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Day {
    pub date: String,
    pub requests: u64,
    pub visits: u64,
    pub page_views: u64,
}

/// One hour of today. `hour` is the start of the hour in UTC, as Cloudflare gives it
/// ("2026-12-07T14:00:00Z").
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Hour {
    pub hour: String,
    pub requests: u64,
    pub visits: u64,
    pub page_views: u64,
}

pub type Rows = Vec<(String, u64)>;

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Report {
    pub fetched_at: String,
    pub range_days: u32,
    #[serde(default)]
    pub zone_id: String,
    /// Every day ever fetched, oldest first.
    pub days: Vec<Day>,
    /// Today, hour by hour, from local midnight to the last read.
    #[serde(default)]
    pub hours: Vec<Hour>,
    pub pages: Rows,
    pub countries: Rows,
    pub referrers: Rows,
    pub browsers: Rows,
    pub devices: Rows,
    pub clicks: Rows,
    /// Breakdowns that could not be read, with the reason.
    pub errors: Vec<String>,
}

impl Report {
    fn file() -> std::path::PathBuf {
        Settings::data_dir().join("analytics.json")
    }

    /// Daily counters are rows in the database; the last breakdowns are one JSON value there.
    /// An old `analytics.json` is read once and moved in.
    pub fn load() -> Report {
        use crate::db;
        let from_db = db::with(|c| {
            let Some(mut report) = db::meta(c, "analytics.report").and_then(|t| serde_json::from_str::<Report>(&t).ok()) else { return Ok(None) };
            report.days = db::analytics_days(c).into_iter().map(|(date, requests, visits, page_views)| Day { date, requests, visits, page_views }).collect();
            Ok(Some(report))
        });
        match from_db {
            Ok(Some(report)) => report,
            _ => {
                let old: Report = std::fs::read_to_string(Self::file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                if !old.days.is_empty() {
                    old.save();
                }
                old
            }
        }
    }

    fn save(&self) {
        let days: Vec<(String, u64, u64, u64)> = self.days.iter().map(|d| (d.date.clone(), d.requests, d.visits, d.page_views)).collect();
        let rest = Report { days: vec![], ..self.clone() };
        let saved = crate::db::with(|c| {
            crate::db::save_analytics_days(c, &days)?;
            crate::db::set_meta(c, "analytics.report", &serde_json::to_string(&rest).unwrap_or_default())
        });
        if saved.is_err() {
            let _ = std::fs::write(Self::file(), serde_json::to_string_pretty(self).unwrap_or_default());
        }
    }

    pub fn last(&self, n: usize) -> &[Day] {
        &self.days[self.days.len().saturating_sub(n)..]
    }

    pub fn total(&self, n: usize, f: impl Fn(&Day) -> u64) -> u64 {
        self.last(n).iter().map(f).sum()
    }

    /// The hours of the local day `day`, from 00 to `until` (an hour of the day): one entry
    /// for each hour, zeros where Cloudflare saw nothing.
    pub fn hours_of(&self, day: chrono::NaiveDate, until: u32) -> Vec<(u32, Hour)> {
        use chrono::Timelike;
        let mut out: Vec<(u32, Hour)> = (0..=until.min(23)).map(|h| (h, Hour::default())).collect();
        for hour in &self.hours {
            let Ok(at) = chrono::DateTime::parse_from_rfc3339(&hour.hour) else { continue };
            let local = at.with_timezone(&chrono::Local);
            if local.date_naive() == day {
                if let Some(slot) = out.get_mut(local.hour() as usize) {
                    slot.1 = hour.clone();
                }
            }
        }
        out
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(25))).http_status_as_error(false).build().into()
}

fn api_error(v: &Value) -> Option<String> {
    let errors = v.get("errors")?.as_array()?;
    let text: Vec<String> = errors.iter().filter_map(|e| e["message"].as_str().map(String::from)).collect();
    (!text.is_empty()).then(|| text.join("; "))
}

/// Finds the zone id for a domain. Needs the Zone:Read permission.
pub fn zone_id(token: &str, domain: &str) -> Result<String, String> {
    let mut resp = agent()
        .get("https://api.cloudflare.com/client/v4/zones")
        .query("name", domain)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| e.to_string())?;
    let v: Value = resp.body_mut().read_json().map_err(|e| e.to_string())?;
    if let Some(e) = api_error(&v) {
        return Err(e);
    }
    v["result"][0]["id"].as_str().map(String::from).ok_or_else(|| format!("Cloudflare has no zone named {domain} for this token."))
}

fn groups(token: &str, zone: &str, since: &str, until: &str, dims: &str, extra_filter: &str, order: &str, limit: u32) -> Result<Vec<Value>, String> {
    let query = format!(
        "query($zone:String!,$since:Time!,$until:Time!){{viewer{{zones(filter:{{zoneTag:$zone}}){{httpRequestsAdaptiveGroups(limit:{limit},filter:{{datetime_geq:$since,datetime_lt:$until,requestSource:\"eyeball\"{extra_filter}}},orderBy:[{order}]){{count sum{{visits}} dimensions{{{dims}}}}}}}}}}}"
    );
    let mut resp = agent()
        .post(GRAPHQL)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(json!({"query": query, "variables": {"zone": zone, "since": since, "until": until}}))
        .map_err(|e| e.to_string())?;
    let v: Value = resp.body_mut().read_json().map_err(|e| e.to_string())?;
    if let Some(e) = api_error(&v) {
        return Err(e);
    }
    v["data"]["viewer"]["zones"][0]["httpRequestsAdaptiveGroups"].as_array().cloned().ok_or_else(|| "Cloudflare returned no data for this zone.".to_string())
}

const PAGES: &str = ",edgeResponseContentTypeName:\"html\",edgeResponseStatus:200";

fn rows(v: Vec<Value>, dim: &str) -> Rows {
    v.iter().map(|g| (g["dimensions"][dim].as_str().unwrap_or("").to_string(), g["count"].as_u64().unwrap_or(0))).collect()
}

/// Reads the last `range_days` days and merges them into the saved history.
pub fn fetch(token: &str, zone: &str, range_days: u32) -> Result<Report, String> {
    let range_days = range_days.clamp(1, 30);
    let now = chrono::Utc::now();
    // Whole days only, so a saved day is never replaced by a part of it. Cloudflare takes a
    // range of 30 days at most, so with today that is 29 days back.
    let since = (now - chrono::Duration::days(range_days as i64 - 1)).format("%Y-%m-%dT00:00:00Z").to_string();
    let until = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let mut report = Report::load();
    report.errors.clear();
    report.range_days = range_days;

    // Daily totals are the one query that must work.
    let all = groups(token, zone, &since, &until, "date", "", "date_ASC", 1000)?;
    let mut days: BTreeMap<String, Day> = report.days.drain(..).map(|d| (d.date.clone(), d)).collect();
    for g in &all {
        let date = g["dimensions"]["date"].as_str().unwrap_or("").to_string();
        let day = days.entry(date.clone()).or_default();
        day.date = date;
        day.requests = g["count"].as_u64().unwrap_or(0);
        day.visits = g["sum"]["visits"].as_u64().unwrap_or(0);
    }
    match groups(token, zone, &since, &until, "date", PAGES, "date_ASC", 1000) {
        Ok(v) => {
            for g in &v {
                if let Some(day) = days.get_mut(g["dimensions"]["date"].as_str().unwrap_or("")) {
                    day.page_views = g["count"].as_u64().unwrap_or(0);
                }
            }
        }
        Err(e) => report.errors.push(format!("Page views by day: {e}")),
    }
    report.days = days.into_values().filter(|d| !d.date.is_empty()).collect();

    // Today by the hour, from local midnight. A second look at the same counters, so a failure is only noted.
    let midnight = chrono::Local::now().date_naive().and_hms_opt(0, 0, 0).and_then(|t| t.and_local_timezone(chrono::Local).earliest()).map(|t| t.with_timezone(&chrono::Utc)).unwrap_or(now - chrono::Duration::hours(24));
    let today = midnight.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    match groups(token, zone, &today, &until, "datetimeHour", "", "datetimeHour_ASC", 100) {
        Ok(all) => {
            let mut hours: BTreeMap<String, Hour> = BTreeMap::new();
            for g in &all {
                let at = g["dimensions"]["datetimeHour"].as_str().unwrap_or("").to_string();
                hours.insert(at.clone(), Hour { hour: at, requests: g["count"].as_u64().unwrap_or(0), visits: g["sum"]["visits"].as_u64().unwrap_or(0), page_views: 0 });
            }
            match groups(token, zone, &today, &until, "datetimeHour", PAGES, "datetimeHour_ASC", 100) {
                Ok(pages) => {
                    for g in &pages {
                        if let Some(hour) = hours.get_mut(g["dimensions"]["datetimeHour"].as_str().unwrap_or("")) {
                            hour.page_views = g["count"].as_u64().unwrap_or(0);
                        }
                    }
                }
                Err(e) => report.errors.push(format!("Page views by hour: {e}")),
            }
            report.hours = hours.into_values().filter(|h| !h.hour.is_empty()).collect();
        }
        Err(e) => report.errors.push(format!("Today by hour: {e}")),
    }

    let part = |name: &str, dim: &str, filter: &str, limit: u32, into: &mut Rows, errors: &mut Vec<String>| match groups(token, zone, &since, &until, dim, filter, "count_DESC", limit) {
        Ok(v) => *into = rows(v, dim),
        Err(e) => errors.push(format!("{name}: {e}")),
    };
    let mut errors = vec![];
    part("Pages", "clientRequestPath", PAGES, 15, &mut report.pages, &mut errors);
    part("Countries", "clientCountryName", PAGES, 12, &mut report.countries, &mut errors);
    part("Referrers", "clientRefererHost", PAGES, 12, &mut report.referrers, &mut errors);
    part("Browsers", "userAgentBrowser", PAGES, 8, &mut report.browsers, &mut errors);
    part("Devices", "clientDeviceType", PAGES, 6, &mut report.devices, &mut errors);
    part("Clicks", "clientRequestPath", ",clientRequestPath_like:\"/e/c/%\"", 60, &mut report.clicks, &mut errors);
    report.errors.extend(errors);
    for (path, _) in &mut report.clicks {
        *path = path.trim_start_matches("/e/c/").to_string();
    }
    report.referrers.retain(|(host, _)| !host.is_empty());
    report.fetched_at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    report.save();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_use_the_last_days() {
        let mut r = Report::default();
        for i in 0..10 {
            r.days.push(Day { date: format!("2026-12-{:02}", i + 1), requests: 10, visits: 2, page_views: 1 });
        }
        assert_eq!(r.total(7, |d| d.visits), 14);
        assert_eq!(r.total(30, |d| d.page_views), 10);
    }

    #[test]
    fn hours_of_today_fill_the_day_from_midnight() {
        use chrono::{TimeZone, Timelike};
        let nine = chrono::Local.with_ymd_and_hms(2026, 12, 7, 9, 0, 0).unwrap();
        let yesterday = chrono::Local.with_ymd_and_hms(2026, 12, 6, 23, 0, 0).unwrap();
        let stamp = |t: chrono::DateTime<chrono::Local>| t.with_timezone(&chrono::Utc).format("%Y-%m-%dT%H:%M:%SZ").to_string();
        let r = Report { hours: vec![Hour { hour: stamp(yesterday), requests: 50, visits: 9, page_views: 9 }, Hour { hour: stamp(nine), requests: 40, visits: 3, page_views: 5 }], ..Default::default() };
        let hours = r.hours_of(nine.date_naive(), 11);
        assert_eq!(hours.len(), 12, "00 to 11");
        assert_eq!(hours[nine.hour() as usize].1.visits, 3);
        assert_eq!(hours.iter().map(|(_, h)| h.visits).sum::<u64>(), 3, "yesterday's hour is not today");
    }

    #[test]
    fn api_errors_are_joined() {
        let v = json!({"errors": [{"message": "a"}, {"message": "b"}]});
        assert_eq!(api_error(&v).as_deref(), Some("a; b"));
        assert_eq!(api_error(&json!({"errors": null})), None);
    }
}
