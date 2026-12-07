//! Mailbox check: reads new messages over IMAP and turns them into changes
//! for the applications table. What a message means is decided by the Rune
//! script `scripts/mail_rules.rn`; which row it belongs to is decided here.

use crate::keychain;
use crate::model::settings::MailSettings;
use crate::model::{ApplicationsDocument, JobApplication, Settings};
use crate::scripting::Script;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default)]
pub struct MailMessage {
    pub uid: u32,
    pub date: String,
    pub from_name: String,
    pub from_addr: String,
    pub subject: String,
    pub body: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Proposal {
    pub uid: u32,
    pub date: String,
    pub from: String,
    pub subject: String,
    /// rejected | offer | interview | assessment | applied | viewed
    pub kind: String,
    /// Row the change applies to; None = add a new row.
    pub number: Option<u32>,
    pub company: String,
    pub role: String,
    /// One line that says what will change.
    pub summary: String,
    pub confident: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MailState {
    pub uid_validity: u32,
    pub last_uid: u32,
    pub last_scan: String,
    pub pending: Vec<Proposal>,
    pub history: Vec<String>,
}

impl MailState {
    fn file() -> std::path::PathBuf {
        Settings::data_dir().join("mail_state.json")
    }
    pub fn load() -> MailState {
        std::fs::read_to_string(Self::file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::file(), t);
        }
    }
    pub fn note(&mut self, line: String) {
        self.history.insert(0, line);
        self.history.truncate(60);
    }
}

#[derive(Clone, Debug, Default)]
pub struct MailReport {
    pub scanned: usize,
    pub applied: Vec<String>,
    pub queued: usize,
    pub error: Option<String>,
}

// ---- IMAP

type Session = imap::Session<native_tls::TlsStream<std::net::TcpStream>>;

fn connect(m: &MailSettings) -> Result<Session, String> {
    if m.user.trim().is_empty() {
        return Err("Mail: set the account in Settings → Mail.".into());
    }
    let password = keychain::get(keychain::IMAP).ok_or("Mail: no password in the Keychain. Add it in Settings → Mail.")?;
    let tls = native_tls::TlsConnector::builder().build().map_err(|e| e.to_string())?;
    let client = imap::connect((m.host.as_str(), m.port), &m.host, &tls).map_err(|e| format!("IMAP connect: {e}"))?;
    client.login(m.user.trim(), password).map_err(|e| format!("IMAP login: {}", e.0))
}

/// Logs in and returns the number of messages in the mailbox.
pub fn test_connection(m: &MailSettings) -> Result<String, String> {
    let mut s = connect(m)?;
    let mb = s.examine(&m.mailbox).map_err(|e| e.to_string())?;
    let _ = s.logout();
    Ok(format!("Connected. {} holds {} messages.", m.mailbox, mb.exists))
}

fn imap_date(days_ago: i64) -> String {
    (chrono::Local::now() - chrono::Duration::days(days_ago)).format("%-d-%b-%Y").to_string()
}

/// Fetches messages newer than the last seen one. Read-only: nothing is
/// marked as read, moved or deleted.
pub fn fetch(m: &MailSettings, state: &mut MailState) -> Result<Vec<MailMessage>, String> {
    let mut s = connect(m)?;
    let mb = s.examine(&m.mailbox).map_err(|e| e.to_string())?;
    let validity = mb.uid_validity.unwrap_or(0);
    if validity != state.uid_validity {
        state.uid_validity = validity;
        state.last_uid = 0;
    }
    let mut query = format!("SINCE {}", imap_date(m.lookback_days as i64));
    let rcpt = m.recipient.trim();
    if !rcpt.is_empty() && !rcpt.contains(['"', '\\', '\r', '\n']) {
        query += &format!(" TO \"{rcpt}\"");
    }
    let mut uids: Vec<u32> =
        s.uid_search(&query).map_err(|e| e.to_string())?.into_iter().filter(|u| *u > state.last_uid).collect();
    uids.sort();
    if uids.len() > 300 {
        uids = uids.split_off(uids.len() - 300);
    }
    let mut out = vec![];
    for chunk in uids.chunks(25) {
        let set = chunk.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(",");
        let fetches = s.uid_fetch(&set, "(UID BODY.PEEK[])").map_err(|e| e.to_string())?;
        for f in fetches.iter() {
            let (Some(uid), Some(raw)) = (f.uid, f.body()) else { continue };
            if let Some(msg) = parse_message(uid, raw) {
                out.push(msg);
            }
        }
    }
    let _ = s.logout();
    if let Some(max) = uids.last() {
        state.last_uid = *max;
    }
    out.sort_by_key(|m| m.uid);
    Ok(out)
}

pub fn parse_message(uid: u32, raw: &[u8]) -> Option<MailMessage> {
    let msg = mail_parser::MessageParser::default().parse(raw)?;
    let from = msg.from().and_then(|a| a.first());
    let date = msg
        .date()
        .and_then(|d| chrono::DateTime::from_timestamp(d.to_timestamp(), 0))
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
        .unwrap_or_else(crate::model::today);
    let body: String = msg.body_text(0).map(|b| b.chars().take(6000).collect()).unwrap_or_default();
    Some(MailMessage {
        uid,
        date,
        from_name: from.and_then(|a| a.name()).unwrap_or("").to_string(),
        from_addr: from.and_then(|a| a.address()).unwrap_or("").to_string(),
        subject: msg.subject().unwrap_or("").to_string(),
        body,
    })
}

// ---- matching

/// "Eleventh Hour Games (Krafton)" → ["eleventh hour games", "krafton"].
fn company_keys(company: &str) -> Vec<String> {
    let lower = company.to_lowercase();
    let mut keys = vec![];
    let (main, paren) = match lower.split_once('(') {
        Some((a, b)) => (a.trim().to_string(), b.trim_end_matches(')').trim().to_string()),
        None => (lower.trim().to_string(), String::new()),
    };
    for k in [main, paren] {
        let k = k.trim_start_matches("via ").trim_start_matches("now ").trim().to_string();
        if k.len() >= 3 && !["indeed", "linkedin", "talent sdk"].contains(&k.as_str()) {
            keys.push(k);
        }
    }
    keys
}

/// Whole-word search, so that "Nex" does not match "next".
fn contains_word(text: &str, word: &str) -> bool {
    let mut start = 0;
    while let Some(i) = text[start..].find(word) {
        let a = start + i;
        let b = a + word.len();
        let before = text[..a].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        let after = text[b..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if before && after {
            return true;
        }
        start = b;
    }
    false
}

fn match_row<'a>(msg: &MailMessage, rows: &'a [JobApplication]) -> Option<&'a JobApplication> {
    let head = format!("{} {} {}", msg.from_name, msg.from_addr.replace(['@', '.', '-'], " "), msg.subject).to_lowercase();
    let body: String = msg.body.chars().take(2500).collect::<String>().to_lowercase();
    let mut best: Option<(i32, &JobApplication)> = None;
    for row in rows {
        let mut score = 0;
        for key in company_keys(&row.company) {
            if contains_word(&head, &key) {
                score = score.max(3);
            } else if contains_word(&body, &key) {
                score = score.max(1);
            }
        }
        if score == 0 {
            continue;
        }
        let role = row.role.to_lowercase();
        if role.len() >= 6 && (head.contains(&role) || body.contains(&role)) {
            score += 2;
        }
        // Later rows win ties: the newest application is the likely subject.
        if best.is_none_or(|(s, b)| score > s || (score == s && row.applied >= b.applied)) {
            best = Some((score, row));
        }
    }
    best.map(|(_, r)| r)
}

fn between<'a>(text: &'a str, lower: &str, after: &str, stops: &[&str]) -> Option<&'a str> {
    let i = lower.find(after)? + after.len();
    let rest = &text[i..];
    let rest_lower = &lower[i..];
    let mut end = rest.len();
    for stop in stops {
        if let Some(j) = rest_lower.find(stop) {
            end = end.min(j);
        }
    }
    let s = rest[..end].trim().trim_matches(|c: char| c == '!' || c == '.' || c == ':' || c == '"' || c == ',');
    if s.is_empty() || s.len() > 70 { None } else { Some(s.trim()) }
}

/// Best effort: company and role of a "thank you for applying" message.
fn guess_company_role(msg: &MailMessage) -> (String, String) {
    let subject = msg.subject.as_str();
    let lower = subject.to_lowercase();
    let stops = [" - ", " | ", "!", " for the ", " position", " role", ". ", " has been", " was "];
    let mut company = String::new();
    for marker in ["applying to ", "application to ", "application was sent to ", "interest in ", "applying at ", "application at "] {
        if let Some(c) = between(subject, &lower, marker, &stops) {
            company = c.to_string();
            break;
        }
    }
    if company.is_empty() {
        let mut name = msg.from_name.clone();
        for junk in ["Recruiting", "Recruitment", "Careers", "Talent Acquisition", "Talent", "Hiring Team", "Hiring", "Team", "Jobs", "HR", "no-reply", "noreply", "Notifications", "@"] {
            name = name.replace(junk, " ");
        }
        company = name.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    let mut role = String::new();
    for marker in ["for the position of ", "application for ", "applying for the ", "applying for ", "for the "] {
        if let Some(r) = between(subject, &lower, marker, &[" at ", " position", " role", " - ", " | ", "!", " with "]) {
            role = r.to_string();
            break;
        }
    }
    (company, role)
}

/// Turns messages into proposals. Messages the rules do not recognize are skipped.
pub fn analyze(msgs: &[MailMessage], doc: &ApplicationsDocument, rules: &Script) -> Vec<Proposal> {
    let mut out = vec![];
    for msg in msgs {
        let kind = match rules.classify(&msg.from_addr, &msg.subject, &msg.body) {
            Ok(k) if !k.is_empty() => k,
            _ => continue,
        };
        let row = match_row(msg, &doc.rows);
        let from = if msg.from_name.is_empty() { msg.from_addr.clone() } else { msg.from_name.clone() };
        let mut p = Proposal {
            uid: msg.uid,
            date: msg.date.clone(),
            from,
            subject: msg.subject.clone(),
            kind: kind.clone(),
            ..Default::default()
        };
        match (kind.as_str(), row) {
            ("applied", Some(r)) => {
                // Confirmation of a row that is already tracked: nothing to do.
                if r.applied.is_empty() || days_between(&r.applied, &msg.date).abs() <= 2 {
                    continue;
                }
                p.company = r.company.clone();
                p.role = guess_company_role(msg).1;
                p.summary = format!("New application to {} (you also applied on {}, #{})", r.company, r.applied, r.number);
            }
            ("applied", None) => {
                let (company, role) = guess_company_role(msg);
                if company.is_empty() {
                    continue;
                }
                p.summary = format!("New application: {company}{}", if role.is_empty() { String::new() } else { format!(", {role}") });
                p.confident = !role.is_empty();
                p.company = company;
                p.role = role;
            }
            (_, Some(r)) => {
                if r.stage == kind && r.notes.contains(&msg.date) {
                    continue; // already recorded
                }
                // A late rejection never reopens a row that got further.
                p.confident = match kind.as_str() {
                    "rejected" => r.stage != "rejected" && r.stage != "offer",
                    "viewed" => !r.notes.contains("Viewed"),
                    _ => r.stage != "rejected",
                };
                if kind == "viewed" && !p.confident {
                    continue;
                }
                p.number = Some(r.number);
                p.company = r.company.clone();
                p.role = r.role.clone();
                p.summary = match kind.as_str() {
                    "viewed" => format!("#{} {}: application viewed", r.number, r.company),
                    k => format!("#{} {}: {} → {}", r.number, r.company, r.stage, k),
                };
            }
            (k, None) => {
                if k == "viewed" {
                    continue;
                }
                let (company, _) = guess_company_role(msg);
                p.company = company;
                p.summary = format!("{k}: no matching row. Pick the application by hand.");
            }
        }
        out.push(p);
    }
    out
}

fn days_between(a: &str, b: &str) -> i64 {
    let parse = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    match (parse(a), parse(b)) {
        (Some(a), Some(b)) => (b - a).num_days(),
        _ => 999,
    }
}

fn plus_days(date: &str, days: i64) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| (d + chrono::Duration::days(days)).format("%Y-%m-%d").to_string())
        .unwrap_or_default()
}

fn add_note(notes: &mut String, note: &str) {
    if !notes.is_empty() && !notes.ends_with(' ') {
        notes.push(' ');
    }
    notes.push_str(note);
}

/// Applies one proposal to the table. Returns the line for the activity log.
pub fn apply(p: &Proposal, doc: &mut ApplicationsDocument, follow_up_days: i64) -> Option<String> {
    let Some(number) = p.number else {
        if p.kind != "applied" || p.company.is_empty() {
            return None;
        }
        let row = JobApplication {
            number: doc.next_number(),
            company: p.company.clone(),
            role: p.role.clone(),
            applied: p.date.clone(),
            stage: "applied".into(),
            next_step: "follow-up".into(),
            due: plus_days(&p.date, follow_up_days),
            notes: format!("From mail: \"{}\".", p.subject.replace('|', "/")),
            ..Default::default()
        };
        let line = format!("Added #{} {} ({})", row.number, row.company, p.date);
        doc.rows.push(row);
        return Some(line);
    };
    let row = doc.rows.iter_mut().find(|r| r.number == number)?;
    match p.kind.as_str() {
        "rejected" => {
            row.stage = "rejected".into();
            row.next_step.clear();
            row.due.clear();
            add_note(&mut row.notes, &format!("Rejected {}.", p.date));
        }
        "interview" => {
            row.stage = "interview".into();
            row.next_step = "interview: reply and schedule".into();
            row.due = plus_days(&p.date, 1);
            add_note(&mut row.notes, &format!("Interview invite {}.", p.date));
        }
        "assessment" => {
            row.stage = "assessment".into();
            row.next_step = "complete the assessment".into();
            row.due = plus_days(&p.date, 4);
            add_note(&mut row.notes, &format!("Assessment sent {}.", p.date));
        }
        "offer" => {
            row.stage = "offer".into();
            row.next_step = "review the offer".into();
            row.due = plus_days(&p.date, 2);
            add_note(&mut row.notes, &format!("Offer {}.", p.date));
        }
        "viewed" => add_note(&mut row.notes, &format!("Viewed {}.", p.date)),
        _ => return None,
    }
    Some(format!("#{} {}: {} ({})", row.number, row.company, p.kind, p.date))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::{MAIL_RULES, Script};

    fn doc() -> ApplicationsDocument {
        let mut d = ApplicationsDocument::empty();
        let row = |n: u32, c: &str, r: &str, applied: &str, stage: &str| JobApplication {
            number: n,
            company: c.into(),
            role: r.into(),
            applied: applied.into(),
            stage: stage.into(),
            ..Default::default()
        };
        d.rows.push(row(43, "Nex", "Software Engineer (Party Cell)", "2026-10-28", "no reply"));
        d.rows.push(row(7, "Eleventh Hour Games (Krafton)", "Senior Technical Designer", "2026-09-21", "applied"));
        d.rows.push(row(50, "Second Dinner", "Senior SDET", "2026-11-07", "applied"));
        d
    }

    fn msg(uid: u32, from: &str, subject: &str, body: &str) -> MailMessage {
        MailMessage {
            uid,
            date: "2026-12-05".into(),
            from_name: from.into(),
            from_addr: "no-reply@ats.example".into(),
            subject: subject.into(),
            body: body.into(),
        }
    }

    #[test]
    fn rejection_updates_the_right_row() {
        let rules = Script::load(std::path::Path::new("/nonexistent"), "mail_rules.rn", MAIL_RULES);
        let mut d = doc();
        let msgs = vec![
            msg(1, "Nex Recruiting", "Your application to Nex", "Thank you for the time. Unfortunately, we decided to move forward with other candidates. What comes next is up to you."),
            msg(2, "Newsletter", "Next week in games", "Nothing about jobs."),
            msg(3, "Krafton Careers", "Interview invitation", "We would like to schedule an interview for the Senior Technical Designer role."),
            msg(4, "Riot Games Recruiting", "Thank you for applying to Riot Games for the Gameplay Engineer position", "We received your application."),
            msg(5, "Second Dinner", "Thank you for applying to Second Dinner", "We received your application."),
        ];
        let ps = analyze(&msgs, &d, &rules);
        assert_eq!(ps.len(), 4, "{ps:#?}");
        assert_eq!((ps[0].number, ps[0].kind.as_str(), ps[0].confident), (Some(43), "rejected", true));
        assert_eq!((ps[1].number, ps[1].kind.as_str()), (Some(7), "interview"));
        assert_eq!((ps[2].number, ps[2].company.as_str(), ps[2].role.as_str()), (None, "Riot Games", "Gameplay Engineer"));
        // #50 was applied to a month earlier, so this is a second application.
        assert_eq!(ps[3].number, None);
        for p in &ps[..3] {
            assert!(apply(p, &mut d, 7).is_some());
        }
        assert_eq!(d.rows[0].stage, "rejected");
        assert!(d.rows[0].notes.contains("Rejected 2026-12-05."));
        assert_eq!(d.rows[1].stage, "interview");
        let new = d.rows.last().unwrap();
        assert_eq!((new.number, new.company.as_str(), new.due.as_str()), (51, "Riot Games", "2026-12-12"));
        // A second scan of the same mail changes nothing.
        assert!(analyze(&msgs[..1], &d, &rules).is_empty());
    }

    #[test]
    fn parses_raw_mail() {
        let raw = b"From: \"Nex Recruiting\" <jobs@nex.example>\r\nTo: contact@vchudaev.dev\r\nSubject: Update on your application\r\nDate: Sat, 5 Dec 2026 10:00:00 -0800\r\nContent-Type: text/plain\r\n\r\nUnfortunately we will not proceed.\r\n";
        let m = parse_message(9, raw).unwrap();
        assert_eq!(m.from_name, "Nex Recruiting");
        assert_eq!(m.from_addr, "jobs@nex.example");
        assert!(m.body.contains("Unfortunately"));
        assert_eq!(m.date.len(), 10);
    }
}
