//! The job applications table in vchudaev_journey/Applications.md.
//! Text around the table is kept; the Stats section is refreshed on every save.

use serde::{Deserialize, Serialize};

pub const STAGES: [&str; 8] =
    ["applied", "assessment", "interview", "offer", "rejected", "no reply", "withdrawn", "declined"];
pub const HEADER: [&str; 9] =
    ["#", "Company", "Role", "Location", "Applied", "Stage", "Next step", "Due", "Notes"];

pub fn stage_label(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub fn stage_active(s: &str) -> bool {
    matches!(s, "applied" | "assessment" | "interview" | "offer")
}

pub fn stage_icon(s: &str) -> &'static str {
    match s {
        "applied" => "✈",
        "assessment" => "☑",
        "interview" => "👥",
        "offer" => "★",
        "rejected" => "✖",
        "no reply" => "☾",
        "withdrawn" => "↩",
        _ => "✋",
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JobApplication {
    pub number: u32,
    pub company: String,
    pub role: String,
    pub location: String,
    pub applied: String,
    pub stage: String,
    pub next_step: String,
    pub due: String,
    pub notes: String,
}

impl JobApplication {
    pub fn is_active(&self) -> bool {
        stage_active(&self.stage)
    }

    /// A row needs attention when it has a due date that has come, and it is
    /// either active or waits for a follow-up.
    pub fn is_overdue(&self, today: &str) -> bool {
        !self.due.is_empty()
            && self.due.as_str() <= today
            && (self.is_active() || (self.stage == "no reply" && !self.next_step.is_empty()))
    }

    pub fn matches(&self, q: &str) -> bool {
        let q = q.trim().to_lowercase();
        q.is_empty()
            || [&self.company, &self.role, &self.location, &self.notes, &self.next_step]
                .iter()
                .any(|s| s.to_lowercase().contains(&q))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ApplicationsDocument {
    pub preamble: Vec<String>,
    pub rows: Vec<JobApplication>,
    pub postamble: Vec<String>,
}

impl ApplicationsDocument {
    pub fn empty() -> Self {
        Self { preamble: vec!["# Applications".into(), String::new()], rows: vec![], postamble: vec![] }
    }

    pub fn parse(text: &str) -> Self {
        let lines: Vec<&str> = text.split('\n').collect();
        let mut doc = Self::default();
        let Some(start) = lines.iter().position(|l| is_row(l) && cells(l).first().map(|s| s.as_str()) == Some("#"))
        else {
            doc.preamble = lines.iter().map(|s| s.to_string()).collect();
            return doc;
        };
        doc.preamble = lines[..start].iter().map(|s| s.to_string()).collect();
        let mut i = start + 2; // header + separator
        while i < lines.len() && is_row(lines[i]) {
            let c = cells(lines[i]);
            if c.len() >= 9 {
                let stage = c[5].to_lowercase();
                doc.rows.push(JobApplication {
                    number: c[0].parse().unwrap_or(0),
                    company: c[1].clone(),
                    role: c[2].clone(),
                    location: c[3].clone(),
                    applied: c[4].clone(),
                    stage: if STAGES.contains(&stage.as_str()) { stage } else { "applied".into() },
                    next_step: c[6].clone(),
                    due: c[7].clone(),
                    // a literal "|" inside notes splits into extra cells: join them back
                    notes: c[8..].join(" | "),
                });
            }
            i += 1;
        }
        doc.postamble = lines[i.min(lines.len())..].iter().map(|s| s.to_string()).collect();
        doc
    }

    pub fn serialize(&self) -> String {
        let mut out = self.preamble.clone();
        let table: Vec<[String; 9]> = self
            .rows
            .iter()
            .map(|r| {
                [
                    r.number.to_string(),
                    clean(&r.company),
                    clean(&r.role),
                    clean(&r.location),
                    clean(&r.applied),
                    r.stage.clone(),
                    clean(&r.next_step),
                    clean(&r.due),
                    clean(&r.notes),
                ]
            })
            .collect();
        let widths: Vec<usize> = (0..9)
            .map(|col| {
                table.iter().map(|r| r[col].chars().count()).max().unwrap_or(0).max(HEADER[col].chars().count())
            })
            .collect();
        let row = |c: &[String]| {
            let cells: Vec<String> = c.iter().enumerate().map(|(i, s)| pad(s, widths[i])).collect();
            format!("| {} |", cells.join(" | "))
        };
        out.push(row(&HEADER.map(String::from)));
        out.push(format!("|{}|", widths.iter().map(|w| "-".repeat(w + 2)).collect::<Vec<_>>().join("|")));
        out.extend(table.iter().map(|r| row(r)));
        out.extend(refresh_stats(&self.postamble, &self.rows));
        let mut text = out.join("\n");
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text
    }

    pub fn stats(&self) -> Vec<(&'static str, usize)> {
        stats(&self.rows)
    }

    pub fn next_number(&self) -> u32 {
        self.rows.iter().map(|r| r.number).max().unwrap_or(0) + 1
    }

    /// Updates a `Last scanned: ...` line in the preamble, if the file has one.
    pub fn set_last_scanned(&mut self, date: &str) {
        for l in &mut self.preamble {
            if l.starts_with("Last scanned:") {
                let tail = l.find(" (period ").map(|i| {
                    let t = &l[i..];
                    match t.rfind(".. ") {
                        Some(j) => format!("{}.. {})", &t[..j], date),
                        None => t.to_string(),
                    }
                });
                *l = format!("Last scanned: {}{}", date, tail.unwrap_or_default());
            }
        }
    }
}

fn stats(rows: &[JobApplication]) -> Vec<(&'static str, usize)> {
    STAGES.iter().map(|s| (*s, rows.iter().filter(|r| r.stage == *s).count())).filter(|(_, n)| *n > 0).collect()
}

fn refresh_stats(post: &[String], rows: &[JobApplication]) -> Vec<String> {
    let mut block: Vec<String> =
        vec!["## Stats".into(), String::new(), "| Status     | Count  |".into(), "|------------|--------|".into()];
    for (s, n) in stats(rows) {
        block.push(format!("| {} | {} |", pad(&stage_label(s), 10), pad(&n.to_string(), 6)));
    }
    let total = rows.len().to_string();
    block.push(format!("| **Total**  | **{}**{} |", total, " ".repeat(2usize.saturating_sub(total.len()))));
    let Some(s) = post.iter().position(|l| l.trim() == "## Stats") else {
        let mut r = post.to_vec();
        if r.last().is_some_and(|l| !l.is_empty()) || r.is_empty() {
            r.push(String::new());
        }
        r.extend(block);
        r.push(String::new());
        return r;
    };
    let mut e = s + 1;
    while e < post.len() && !post[e].starts_with("## ") {
        e += 1;
    }
    let mut result = post[..s].to_vec();
    result.extend(block);
    result.push(String::new());
    if e < post.len() {
        result.extend_from_slice(&post[e..]);
    }
    result
}

fn pad(s: &str, w: usize) -> String {
    let n = s.chars().count();
    format!("{}{}", s, " ".repeat(w.saturating_sub(n)))
}

/// Table cells cannot hold line breaks.
fn clean(s: &str) -> String {
    s.replace(['\n', '\r'], " ").trim().to_string()
}

fn is_row(l: &str) -> bool {
    let t = l.trim();
    t.len() >= 2 && t.starts_with('|') && t.ends_with('|')
}

fn cells(l: &str) -> Vec<String> {
    let t = l.trim();
    t[1..t.len() - 1].split('|').map(|s| s.trim().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_file_round_trip() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../vchudaev_journey/Applications.md");
        let Ok(text) = std::fs::read_to_string(path) else { return };
        let doc = ApplicationsDocument::parse(&text);
        assert!(doc.rows.len() > 10);
        let out = doc.serialize();
        assert_eq!(out, text, "serialize(parse(file)) must not change the file");
    }

    #[test]
    fn stats_added_and_overdue() {
        let mut doc = ApplicationsDocument::empty();
        doc.rows.push(JobApplication {
            number: 1,
            company: "Nex".into(),
            stage: "applied".into(),
            due: "2026-12-01".into(),
            ..Default::default()
        });
        let text = doc.serialize();
        assert!(text.contains("## Stats"));
        assert!(text.contains("| Applied    | 1      |"));
        assert_eq!(ApplicationsDocument::parse(&text).rows, doc.rows);
        assert!(doc.rows[0].is_overdue("2026-12-06"));
        assert!(!doc.rows[0].is_overdue("2026-11-30"));
    }
}
