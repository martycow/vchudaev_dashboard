//! The local SQLite database: `dashboard.db` in the app data folder.
//!
//! It holds the job applications with their change history, the mail scan
//! state, and the daily site counters. The file is private and stays out of
//! every repo. `Applications.md` in vchudaev_journey is an export of the
//! applications table, written on every save, so git keeps a readable copy.
//!
//! The window and the MCP server are two processes on one file. SQLite locks
//! the file for each write, and WAL mode lets the other process read meanwhile.

use crate::model::{JobApplication, Settings};
use rusqlite::{Connection, OptionalExtension, params};
use std::sync::{Mutex, OnceLock};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS applications (
    position  INTEGER PRIMARY KEY,
    number    INTEGER NOT NULL,
    company   TEXT NOT NULL,
    role      TEXT NOT NULL,
    location  TEXT NOT NULL,
    applied   TEXT NOT NULL,
    stage     TEXT NOT NULL,
    next_step TEXT NOT NULL,
    due       TEXT NOT NULL,
    notes     TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS applications_number ON applications (number);
CREATE TABLE IF NOT EXISTS application_history (
    id     INTEGER PRIMARY KEY AUTOINCREMENT,
    number INTEGER NOT NULL,
    at     TEXT NOT NULL,
    source TEXT NOT NULL,
    field  TEXT NOT NULL,
    old    TEXT NOT NULL,
    new    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS application_history_number ON application_history (number, id);
CREATE TABLE IF NOT EXISTS mail_pending (position INTEGER PRIMARY KEY, proposal TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS mail_log (id INTEGER PRIMARY KEY AUTOINCREMENT, line TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS analytics_days (
    date       TEXT PRIMARY KEY,
    requests   INTEGER NOT NULL,
    visits     INTEGER NOT NULL,
    page_views INTEGER NOT NULL
);
";

pub fn path() -> std::path::PathBuf {
    Settings::data_dir().join("dashboard.db")
}

pub fn init(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(SCHEMA).map_err(|e| e.to_string())
}

fn open() -> Result<Connection, String> {
    let conn = Connection::open(path()).map_err(|e| format!("Cannot open {}: {e}", path().display()))?;
    let _ = conn.busy_timeout(std::time::Duration::from_secs(4));
    let _ = conn.pragma_update(None, "journal_mode", "WAL");
    init(&conn)?;
    Ok(conn)
}

/// Runs `f` on the one connection of this process.
pub fn with<T>(f: impl FnOnce(&mut Connection) -> Result<T, String>) -> Result<T, String> {
    static DB: OnceLock<Mutex<Option<Connection>>> = OnceLock::new();
    let mut guard = DB.get_or_init(|| Mutex::new(None)).lock().map_err(|_| "The database lock is broken.".to_string())?;
    if guard.is_none() {
        *guard = Some(open()?);
    }
    f(guard.as_mut().expect("opened above"))
}

fn text(e: rusqlite::Error) -> String {
    format!("Database: {e}")
}

// ---- meta

pub fn meta(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional().ok().flatten()
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<(), String> {
    conn.execute("INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, value])
        .map(|_| ())
        .map_err(text)
}

/// FNV-1a. The value is stored, so it must not change between Rust versions.
pub fn fingerprint(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

// ---- applications

pub fn applications(conn: &Connection) -> Result<Vec<JobApplication>, String> {
    let mut q = conn
        .prepare("SELECT number, company, role, location, applied, stage, next_step, due, notes FROM applications ORDER BY position")
        .map_err(text)?;
    let rows = q
        .query_map([], |r| {
            Ok(JobApplication {
                number: r.get(0)?,
                company: r.get(1)?,
                role: r.get(2)?,
                location: r.get(3)?,
                applied: r.get(4)?,
                stage: r.get(5)?,
                next_step: r.get(6)?,
                due: r.get(7)?,
                notes: r.get(8)?,
            })
        })
        .map_err(text)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(text)
}

pub fn applications_count(conn: &Connection) -> usize {
    conn.query_row("SELECT COUNT(*) FROM applications", [], |r| r.get::<_, i64>(0)).unwrap_or(0) as usize
}

fn fields(a: &JobApplication) -> [(&'static str, &str); 8] {
    [
        ("company", &a.company),
        ("role", &a.role),
        ("location", &a.location),
        ("applied", &a.applied),
        ("stage", &a.stage),
        ("next step", &a.next_step),
        ("due", &a.due),
        ("notes", &a.notes),
    ]
}

/// Makes the table equal to `rows` and records what changed, field by field.
/// `source` says who changed it: "app", "mail", "mcp" or "file" (the Markdown was edited).
/// Returns the number of history lines written.
pub fn replace_applications(conn: &mut Connection, rows: &[JobApplication], source: &str, at: &str) -> Result<usize, String> {
    let old = applications(conn)?;
    let first_fill = old.is_empty() && conn.query_row("SELECT COUNT(*) FROM application_history", [], |r| r.get::<_, i64>(0)).unwrap_or(0) == 0;
    let tx = conn.transaction().map_err(text)?;
    let mut written = 0;
    {
        let mut note = |number: u32, field: &str, old: &str, new: &str| -> Result<(), String> {
            tx.execute("INSERT INTO application_history (number, at, source, field, old, new) VALUES (?1, ?2, ?3, ?4, ?5, ?6)", params![number, at, source, field, old, new])
                .map_err(text)?;
            written += 1;
            Ok(())
        };
        // The first import is not a change, so it leaves no history.
        if !first_fill {
            for new in rows {
                match old.iter().find(|o| o.number == new.number) {
                    None => note(new.number, "added", "", &format!("{} · {}", new.company, new.role))?,
                    Some(o) => {
                        for ((field, a), (_, b)) in fields(o).into_iter().zip(fields(new)) {
                            if a != b {
                                note(new.number, field, a, b)?;
                            }
                        }
                    }
                }
            }
            for o in &old {
                if !rows.iter().any(|n| n.number == o.number) {
                    note(o.number, "deleted", &format!("{} · {}", o.company, o.role), "")?;
                }
            }
        }
    }
    tx.execute("DELETE FROM applications", []).map_err(text)?;
    for (i, a) in rows.iter().enumerate() {
        tx.execute(
            "INSERT INTO applications (position, number, company, role, location, applied, stage, next_step, due, notes) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![i as i64, a.number, a.company, a.role, a.location, a.applied, a.stage, a.next_step, a.due, a.notes],
        )
        .map_err(text)?;
    }
    tx.commit().map_err(text)?;
    Ok(written)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub at: String,
    pub source: String,
    pub field: String,
    pub old: String,
    pub new: String,
}

/// The newest changes of one application first.
pub fn history(conn: &Connection, number: u32, limit: usize) -> Vec<Change> {
    let Ok(mut q) = conn.prepare("SELECT at, source, field, old, new FROM application_history WHERE number = ?1 ORDER BY id DESC LIMIT ?2") else {
        return vec![];
    };
    q.query_map(params![number, limit as i64], |r| Ok(Change { at: r.get(0)?, source: r.get(1)?, field: r.get(2)?, old: r.get(3)?, new: r.get(4)? }))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

// ---- mail

pub fn mail_pending(conn: &Connection) -> Vec<String> {
    let Ok(mut q) = conn.prepare("SELECT proposal FROM mail_pending ORDER BY position") else { return vec![] };
    q.query_map([], |r| r.get(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

pub fn mail_log(conn: &Connection, limit: usize) -> Vec<String> {
    let Ok(mut q) = conn.prepare("SELECT line FROM mail_log ORDER BY id DESC LIMIT ?1") else { return vec![] };
    q.query_map([limit as i64], |r| r.get(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// Stores the scan state. `log` is newest first, like in memory.
pub fn save_mail(conn: &mut Connection, uid_validity: u32, last_uid: u32, last_scan: &str, pending: &[String], log: &[String]) -> Result<(), String> {
    let tx = conn.transaction().map_err(text)?;
    set_meta(&tx, "mail.uid_validity", &uid_validity.to_string())?;
    set_meta(&tx, "mail.last_uid", &last_uid.to_string())?;
    set_meta(&tx, "mail.last_scan", last_scan)?;
    tx.execute("DELETE FROM mail_pending", []).map_err(text)?;
    for (i, p) in pending.iter().enumerate() {
        tx.execute("INSERT INTO mail_pending (position, proposal) VALUES (?1, ?2)", params![i as i64, p]).map_err(text)?;
    }
    tx.execute("DELETE FROM mail_log", []).map_err(text)?;
    for line in log.iter().rev() {
        tx.execute("INSERT INTO mail_log (line) VALUES (?1)", [line]).map_err(text)?;
    }
    tx.commit().map_err(text)
}

// ---- analytics

pub fn analytics_days(conn: &Connection) -> Vec<(String, u64, u64, u64)> {
    let Ok(mut q) = conn.prepare("SELECT date, requests, visits, page_views FROM analytics_days ORDER BY date") else { return vec![] };
    q.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u64, r.get::<_, i64>(2)? as u64, r.get::<_, i64>(3)? as u64)))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

pub fn save_analytics_days(conn: &mut Connection, days: &[(String, u64, u64, u64)]) -> Result<(), String> {
    let tx = conn.transaction().map_err(text)?;
    for (date, requests, visits, page_views) in days {
        tx.execute(
            "INSERT INTO analytics_days (date, requests, visits, page_views) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(date) DO UPDATE SET requests = excluded.requests, visits = excluded.visits, page_views = excluded.page_views",
            params![date, *requests as i64, *visits as i64, *page_views as i64],
        )
        .map_err(text)?;
    }
    tx.commit().map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        init(&c).unwrap();
        c
    }

    fn row(number: u32, company: &str, stage: &str) -> JobApplication {
        JobApplication { number, company: company.into(), role: "Engineer".into(), stage: stage.into(), ..Default::default() }
    }

    #[test]
    fn applications_keep_order_and_history() {
        let mut c = memory();
        let mut rows = vec![row(2, "Nex", "applied"), row(1, "Acme", "applied")];
        assert_eq!(replace_applications(&mut c, &rows, "file", "2026-12-07 10:00").unwrap(), 0, "the first import is not a change");
        assert_eq!(applications(&c).unwrap(), rows);

        rows[0].stage = "interview".into();
        rows[0].due = "2026-12-10".into();
        rows.remove(1);
        rows.push(row(3, "Riot", "applied"));
        assert_eq!(replace_applications(&mut c, &rows, "app", "2026-12-07 11:00").unwrap(), 4);
        assert_eq!(applications(&c).unwrap(), rows);

        let h = history(&c, 2, 10);
        assert_eq!(h.len(), 2);
        assert!(h.iter().any(|x| x.field == "stage" && x.old == "applied" && x.new == "interview" && x.source == "app"));
        assert_eq!(history(&c, 1, 10)[0].field, "deleted");
        assert_eq!(history(&c, 3, 10)[0].field, "added");
        // The same rows again change nothing.
        assert_eq!(replace_applications(&mut c, &rows, "app", "2026-12-07 12:00").unwrap(), 0);
    }

    #[test]
    fn mail_and_analytics_round_trip() {
        let mut c = memory();
        save_mail(&mut c, 7, 120, "2026-12-07", &["{\"a\":1}".into()], &["newest".into(), "older".into()]).unwrap();
        assert_eq!(meta(&c, "mail.last_uid").as_deref(), Some("120"));
        assert_eq!(mail_pending(&c), vec!["{\"a\":1}".to_string()]);
        assert_eq!(mail_log(&c, 60), vec!["newest".to_string(), "older".to_string()]);

        save_analytics_days(&mut c, &[("2026-12-06".into(), 10, 4, 6), ("2026-12-05".into(), 1, 1, 1)]).unwrap();
        save_analytics_days(&mut c, &[("2026-12-06".into(), 12, 5, 7)]).unwrap();
        assert_eq!(analytics_days(&c), vec![("2026-12-05".to_string(), 1, 1, 1), ("2026-12-06".to_string(), 12, 5, 7)]);
    }

    #[test]
    fn fingerprint_is_stable() {
        assert_eq!(fingerprint(""), "cbf29ce484222325");
        assert_ne!(fingerprint("a"), fingerprint("b"));
    }
}
