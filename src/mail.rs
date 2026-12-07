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
    /// The state is in the database. An old `mail_state.json` is read once and then left alone.
    pub fn load() -> MailState {
        use crate::db;
        let from_db = db::with(|c| {
            let number = |key: &str| db::meta(c, key).and_then(|v| v.parse::<u32>().ok());
            Ok(number("mail.last_uid").map(|last_uid| MailState {
                uid_validity: number("mail.uid_validity").unwrap_or(0),
                last_uid,
                last_scan: db::meta(c, "mail.last_scan").unwrap_or_default(),
                pending: db::mail_pending(c).iter().filter_map(|t| serde_json::from_str(t).ok()).collect(),
                history: db::mail_log(c, 60),
            }))
        });
        match from_db {
            Ok(Some(state)) => state,
            _ => {
                let old: MailState = std::fs::read_to_string(Self::file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                if old.last_uid > 0 || !old.pending.is_empty() || !old.history.is_empty() {
                    old.save();
                }
                old
            }
        }
    }
    pub fn save(&self) {
        let pending: Vec<String> = self.pending.iter().filter_map(|p| serde_json::to_string(p).ok()).collect();
        let saved = crate::db::with(|c| crate::db::save_mail(c, self.uid_validity, self.last_uid, &self.last_scan, &pending, &self.history));
        // Without the database the old file keeps the state.
        if saved.is_err() {
            if let Ok(t) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(Self::file(), t);
            }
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
    client.login(m.user.trim(), password).map_err(|e| login_hint(&e.0.to_string(), m))
}

/// A login error with the usual causes, so the fix is clear without a search.
fn login_hint(error: &str, m: &MailSettings) -> String {
    let lower = error.to_lowercase();
    let auth = ["authenticationfailed", "invalid credentials", "authentication failed", "login failed"].iter().any(|k| lower.contains(k));
    if !auth {
        return format!("IMAP login: {error}");
    }
    let mut hint = format!("IMAP login: the server refused the account {}. Check these three things. ", m.user.trim());
    hint += "1) Account: it must be the real mailbox. If this address is an alias, log in with the main address of the mailbox and keep the alias in \"Only mail sent to\". ";
    if m.host.contains("gmail") {
        hint += "2) Password: Google needs an app password (16 letters, myaccount.google.com/apppasswords, made while signed in to that mailbox), not the usual password. ";
        hint += "3) IMAP access: in Google Workspace Admin it is under Apps, Google Workspace, Gmail, End User Access.";
    } else {
        hint += "2) Password: many providers need an app password when two-step sign-in is on. 3) IMAP access must be on for the mailbox.";
    }
    hint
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
    // Many senders put a stub in the text part and the real letter in HTML.
    let text = msg.body_text(0).map(|b| b.to_string()).unwrap_or_default();
    let html = msg.body_html(0).map(|b| mail_parser::decoders::html::html_to_text(&b)).unwrap_or_default();
    let body = clean_body(if text.trim().chars().count() < 120 && html.trim().len() > text.trim().len() { &html } else { &text });
    Some(MailMessage {
        uid,
        date,
        from_name: from.and_then(|a| a.name()).unwrap_or("").to_string(),
        from_addr: from.and_then(|a| a.address()).unwrap_or("").to_string(),
        subject: msg.subject().unwrap_or("").to_string(),
        body,
    })
}

// ---- reading

/// Leaves the part of a body that the sender wrote: no quoted replies, no
/// invisible characters, no link-only lines, no runs of blank lines.
pub fn clean_body(text: &str) -> String {
    let mut out = String::new();
    let mut blank = false;
    for line in text.lines() {
        let line: String = line
            .chars()
            .filter(|c| !matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}' | '\u{00ad}' | '\u{034f}'))
            .map(|c| if c == '\u{00a0}' || c == '\t' { ' ' } else { c })
            .collect();
        let t = line.split_whitespace().collect::<Vec<_>>().join(" ");
        let lower = t.to_lowercase();
        // Everything below a reply header is somebody else's older text.
        if (lower.starts_with("on ") && lower.ends_with("wrote:")) || lower.starts_with("-----original message") || lower.starts_with("from:") && out.len() > 200 {
            break;
        }
        if t.starts_with('>') || ((t.starts_with("http://") || t.starts_with("https://")) && !t.contains(' ')) {
            continue;
        }
        if t.is_empty() {
            blank = !out.is_empty();
            continue;
        }
        if blank {
            out.push('\n');
            blank = false;
        }
        out += &t;
        out.push('\n');
    }
    out.trim_end().chars().take(6000).collect()
}

/// Hiring platforms and mail hosts. Their domain says nothing about the employer.
const PLATFORMS: &[&str] = &[
    "greenhouse", "greenhouse-mail", "lever", "hire", "ashbyhq", "ashby", "myworkday", "myworkdayjobs", "workday", "smartrecruiters", "icims", "jobvite", "bamboohr",
    "workable", "workablemail", "recruitee", "teamtailor", "breezy", "jazzhr", "applytojob", "rippling", "gem", "dover", "linkedin", "indeed", "glassdoor", "ziprecruiter",
    "wellfound", "angel", "otta", "gmail", "googlemail", "google", "outlook", "hotmail", "yahoo", "icloud", "proton", "protonmail", "mailchimp", "sendgrid", "amazonses",
    "hubspot", "calendly",
];

/// "jobs@mail.riotgames.com" -> "riotgames". None for hiring platforms and public mail hosts.
fn sender_org(addr: &str) -> Option<String> {
    let domain = addr.rsplit_once('@')?.1.to_lowercase();
    let labels: Vec<&str> = domain.split('.').filter(|l| !l.is_empty()).collect();
    if labels.len() < 2 {
        return None;
    }
    // "co.uk" style endings have a short second-to-last label.
    let last = labels.len() - 1;
    let at = if labels.len() >= 3 && labels[last].len() == 2 && labels[last - 1].len() <= 3 { last - 2 } else { last - 1 };
    let org = labels[at].to_string();
    (!PLATFORMS.contains(&org.as_str()) && org.len() >= 3).then_some(org)
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

// ---- matching

/// "Eleventh Hour Games (Krafton), Inc." -> ["eleventh hour games", "krafton"].
fn company_keys(company: &str) -> Vec<String> {
    let lower = company.to_lowercase();
    let mut keys = vec![];
    let (main, paren) = match lower.split_once('(') {
        Some((a, b)) => (a.trim().to_string(), b.trim_end_matches(')').trim().to_string()),
        None => (lower.trim().to_string(), String::new()),
    };
    for k in [main, paren] {
        let mut k = k.trim_start_matches("via ").trim_start_matches("now ").trim_start_matches("formerly ").trim().to_string();
        for suffix in [", inc.", ", inc", " inc.", " inc", ", llc", " llc", " ltd.", " ltd", " gmbh", " corp.", " corp", " co."] {
            if let Some(cut) = k.strip_suffix(suffix) {
                k = cut.trim().to_string();
            }
        }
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

/// How many of the role's own words (longer than three letters) the text has.
fn role_overlap(role: &str, text: &str) -> usize {
    role.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 3 && contains_word(text, w)).count()
}

fn match_row<'a>(msg: &MailMessage, rows: &'a [JobApplication]) -> Option<&'a JobApplication> {
    let head = format!("{} {}", msg.from_name, msg.subject).to_lowercase();
    let body: String = msg.body.chars().take(2500).collect::<String>().to_lowercase();
    let org = sender_org(&msg.from_addr);
    let mut best: Option<(i32, &JobApplication)> = None;
    for row in rows {
        let mut score = 0;
        for key in company_keys(&row.company) {
            let flat = squash(&key);
            // The sender's own domain is the strongest sign, then the subject, then the text.
            if org.as_ref().is_some_and(|o| flat.len() >= 4 && (*o == flat || o.starts_with(&flat) || flat.starts_with(o.as_str()) && o.len() >= 5)) {
                score = score.max(4);
            } else if contains_word(&head, &key) {
                score = score.max(3);
            } else if contains_word(&body, &key) {
                score = score.max(1);
            }
        }
        if score == 0 {
            continue;
        }
        // With several rows for one company, the role and the stage pick the row.
        let role = row.role.to_lowercase();
        let all = format!("{head}\n{body}");
        if role.len() >= 6 && all.contains(&role) {
            score += 3;
        } else {
            score += role_overlap(&role, &all).min(2) as i32;
        }
        if !matches!(row.stage.as_str(), "rejected" | "withdrawn") {
            score += 1;
        }
        // Later rows win ties: the newest application is the likely subject.
        if best.is_none_or(|(s, b)| score > s || (score == s && row.applied >= b.applied)) {
            best = Some((score, row));
        }
    }
    best.map(|(_, r)| r)
}

/// The text after `marker`, up to the first stop. `text` and `lower` are the same string in two cases.
fn between<'a>(text: &'a str, lower: &str, marker: &str, stops: &[&str]) -> Option<&'a str> {
    let i = lower.find(marker)? + marker.len();
    let rest = text.get(i..)?;
    let rest_lower = lower.get(i..)?;
    let mut end = rest.len();
    for stop in stops {
        if let Some(j) = rest_lower.find(stop) {
            end = end.min(j);
        }
    }
    let s = rest.get(..end)?.trim().trim_matches(|c: char| matches!(c, '!' | '.' | ':' | '"' | ',' | '\'' | '“' | '”' | '(' | ')'));
    if s.is_empty() || s.chars().count() > 70 { None } else { Some(s.trim()) }
}

const COMPANY_MARKERS: &[&str] = &[
    " position at ", " role at ", " opening at ", " job at ", " opportunity at ", " team at ", "application was sent to ", "applying to ", "application to ", "applying at ",
    "application at ", "applied to ", "interest in joining ", "interest in working at ", "interest in ", "careers at ",
];
const COMPANY_STOPS: &[&str] = &[" - ", " | ", "!", ". ", ".\n", "\n", ",", " for the ", " for our ", " position", " role", " has been", " was ", " is ", " and ", " we ", "; "];
const ROLE_MARKERS: &[&str] = &[
    "for the position of ", "for the role of ", "indeed application: ", "applying for the ", "applying to the ", "application for the ", "applied for the ", "interest in the ",
    "application for ", "applying for ", "applied for ", "for the ", "for our ",
];
const ROLE_STOPS: &[&str] = &[" position", " role", " opening", " job", " opportunity", " at ", " with ", " - ", " | ", "!", ". ", ".\n", "\n", ",", " here", " has "];

fn usable_company(c: &str) -> bool {
    let l = c.to_lowercase();
    c.chars().any(|ch| ch.is_alphabetic()) && !["the ", "our ", "this ", "a ", "an ", "us", "our", "your "].iter().any(|p| l.starts_with(p) || l == *p)
}

fn usable_role(r: &str) -> bool {
    let l = r.to_lowercase();
    r.chars().any(|ch| ch.is_alphabetic())
        && !["position", "role", "job", "opportunity", "following", "team", "company", "time", "update", "your", "our", "this", "that", "next", "moment"].iter().any(|w| l == *w || l.starts_with(&format!("{w} ")))
}

fn tidy_company(c: &str) -> String {
    let mut c = c.trim().to_string();
    for suffix in [", Inc.", ", Inc", " Inc.", " Inc", ", LLC", " LLC", " Ltd.", " Ltd"] {
        if let Some(cut) = c.strip_suffix(suffix) {
            c = cut.trim().to_string();
        }
    }
    c
}

/// The employer from a sender name like "Riot Games Recruiting" or "Acme via Greenhouse".
fn company_from_sender(name: &str) -> String {
    let mut name = name.to_string();
    for sep in [" via ", " @ ", " | ", " - "] {
        if let Some((a, b)) = name.split_once(sep) {
            // "Workday @ Acme" names the platform first; everything else names the employer first.
            name = if PLATFORMS.contains(&squash(a).as_str()) { b.to_string() } else { a.to_string() };
        }
    }
    for junk in [
        "Recruiting Team", "Recruiting", "Recruitment", "Recruiter", "Careers", "Talent Acquisition", "Talent Team", "Talent", "Hiring Team", "Hiring", "People Team", "People Ops", "Team",
        "Jobs", "HR", "no-reply", "noreply", "No Reply", "Notifications", "Notification", "Applications", "@",
    ] {
        name = name.replace(junk, " ");
    }
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    // "Indeed Apply", "LinkedIn Job Alerts": the first word names a platform, not an employer.
    let first = name.split_whitespace().next().map(squash).unwrap_or_default();
    if PLATFORMS.contains(&first.as_str()) || PLATFORMS.contains(&squash(&name).as_str()) { String::new() } else { tidy_company(&name) }
}

/// Best effort: company and role of a message about an application.
/// The subject is read first, then the start of the body, then the sender name.
fn guess_company_role(msg: &MailMessage) -> (String, String) {
    let start: String = msg.body.chars().take(700).collect();
    let texts = [msg.subject.clone(), start];
    let mut company = String::new();
    let mut role = String::new();
    for text in &texts {
        let lower = text.to_lowercase();
        // to_lowercase can change byte lengths; the markers are only safe when it did not.
        if lower.len() != text.len() {
            continue;
        }
        if company.is_empty() {
            company = COMPANY_MARKERS.iter().filter_map(|m| between(text, &lower, m, COMPANY_STOPS)).find(|c| usable_company(c)).map(tidy_company).unwrap_or_default();
        }
        if role.is_empty() {
            role = ROLE_MARKERS.iter().filter_map(|m| between(text, &lower, m, ROLE_STOPS)).find(|r| usable_role(r)).unwrap_or_default().to_string();
        }
    }
    if company.is_empty() {
        company = company_from_sender(&msg.from_name);
    }
    if role.eq_ignore_ascii_case(&company) {
        role.clear();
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
    dedupe(out)
}

/// One scan can hold several letters about the same thing (a confirmation from
/// the company and one from the job board). The newest letter per row and kind stays.
fn dedupe(proposals: Vec<Proposal>) -> Vec<Proposal> {
    let mut out: Vec<Proposal> = vec![];
    for p in proposals {
        let same = |q: &Proposal| {
            q.kind == p.kind && if p.number.is_some() { q.number == p.number } else { q.number.is_none() && !p.company.is_empty() && q.company.eq_ignore_ascii_case(&p.company) }
        };
        match out.iter_mut().find(|q| same(q)) {
            Some(q) => {
                let role = if p.role.is_empty() { q.role.clone() } else { p.role.clone() };
                let keep_summary = p.role.is_empty() && !q.role.is_empty();
                let summary = if keep_summary { q.summary.clone() } else { p.summary.clone() };
                let confident = q.confident || p.confident;
                *q = Proposal { role, summary, confident, ..p };
            }
            None => out.push(p),
        }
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

    fn mail(from_name: &str, from_addr: &str, subject: &str, body: &str) -> MailMessage {
        MailMessage { uid: 1, date: "2026-12-05".into(), from_name: from_name.into(), from_addr: from_addr.into(), subject: subject.into(), body: body.into() }
    }

    #[test]
    fn company_and_role_come_from_subject_body_or_sender() {
        let cases = [
            (mail("Riot Games Recruiting", "no-reply@greenhouse.io", "Thank you for applying to Riot Games", "Hi Slava,\nThank you for applying for the Senior Gameplay Engineer position at Riot Games. We will review it."), "Riot Games", "Senior Gameplay Engineer"),
            (mail("LinkedIn", "jobs-noreply@linkedin.com", "Slava, your application was sent to Second Dinner", "Your application was sent to Second Dinner\nGameplay Engineer\nRemote"), "Second Dinner", ""),
            (mail("Indeed Apply", "indeedapply@indeed.com", "Indeed Application: Unity Developer", "The following items were sent to Focus Cloud Group. Good luck!"), "", "Unity Developer"),
            (mail("Acme via Greenhouse", "no-reply@greenhouse.io", "We received your application", "Thanks for your interest in the Tools Engineer role at Acme, Inc. Our team will be in touch."), "Acme", "Tools Engineer"),
            (mail("Nex Hiring Team", "jobs@nex.example", "Application received", "We got it."), "Nex", ""),
        ];
        for (m, company, role) in cases {
            assert_eq!(guess_company_role(&m), (company.to_string(), role.to_string()), "{}", m.subject);
        }
    }

    #[test]
    fn sender_domain_picks_the_row_and_platforms_do_not() {
        assert_eq!(sender_org("jobs@mail.riotgames.com").as_deref(), Some("riotgames"));
        assert_eq!(sender_org("hr@studio.co.uk").as_deref(), Some("studio"));
        assert_eq!(sender_org("no-reply@us.greenhouse-mail.io"), None);
        assert_eq!(sender_org("someone@gmail.com"), None);
        let d = doc();
        // Neither the sender name nor the subject names the company; the domain does.
        let m = mail("Talent Team", "recruiting@seconddinner.com", "An update on your candidacy", "Unfortunately we will not be moving forward.");
        assert_eq!(match_row(&m, &d.rows).map(|r| r.number), Some(50));
    }

    #[test]
    fn body_is_cleaned() {
        let raw = "Hi Slava,\u{200b}\n\n\n\nWe\u{00a0}would   like to talk.\nhttps://tracking.example/abc123\n\nOn Mon, Dec 1, 2026 at 9:00 AM Slava <a@b.c> wrote:\n> Unfortunately I am busy.\n";
        assert_eq!(clean_body(raw), "Hi Slava,\n\nWe would like to talk.");
    }

    #[test]
    fn rules_ignore_noise_and_read_context() {
        let rules = Script::load(std::path::Path::new("/nonexistent"), "mail_rules.rn", MAIL_RULES);
        let kind = |subject: &str, body: &str| rules.classify("a@b.c", subject, body).unwrap();
        assert_eq!(kind("12 new jobs for you", "Unfortunately some listings expired. Thank you for applying through us."), "");
        assert_eq!(kind("Weekly newsletter", "Unfortunately our event is sold out."), "");
        assert_eq!(kind("Interview availability", "Unfortunately Tuesday is taken. Could we schedule a call on Wednesday about the role?"), "interview");
        assert_eq!(kind("Your application", "Thank you for your interest. Unfortunately, we have decided to pursue other candidates."), "rejected");
        assert_eq!(kind("Update", "After careful consideration, we will not be moving forward with your application at this time."), "rejected");
        assert_eq!(kind("Next steps", "Please complete the assessment on HackerRank within five days."), "assessment");
        assert_eq!(kind("Offer", "We are pleased to offer you the position."), "offer");
    }

    #[test]
    fn two_letters_about_one_application_make_one_proposal() {
        let rules = Script::load(std::path::Path::new("/nonexistent"), "mail_rules.rn", MAIL_RULES);
        let msgs = vec![
            msg(1, "LinkedIn", "Slava, your application was sent to Riot Games", "Your application was sent to Riot Games"),
            msg(2, "Riot Games Recruiting", "Thank you for applying to Riot Games", "Thank you for applying for the Gameplay Engineer position at Riot Games."),
        ];
        let ps = analyze(&msgs, &doc(), &rules);
        assert_eq!(ps.len(), 1, "{ps:#?}");
        assert_eq!((ps[0].company.as_str(), ps[0].role.as_str(), ps[0].confident), ("Riot Games", "Gameplay Engineer", true));
    }

    #[test]
    fn login_error_explains_the_usual_causes() {
        let m = MailSettings { user: "contact@vchudaev.dev".into(), host: "imap.gmail.com".into(), ..Default::default() };
        let hint = login_hint("[AUTHENTICATIONFAILED] Invalid credentials (Failure)", &m);
        assert!(hint.contains("alias") && hint.contains("app password") && hint.contains("IMAP access"), "{hint}");
        assert_eq!(login_hint("connection reset", &m), "IMAP login: connection reset");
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
