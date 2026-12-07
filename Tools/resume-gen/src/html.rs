//! The resume as one HTML page, made to be printed to PDF on US Letter paper.

use crate::parse::{Block, Line, Resume};

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn spans(line: &Line) -> String {
    let mut out = String::new();
    for s in line {
        let mut t = esc(&s.text);
        if s.bold {
            t = format!("<b>{t}</b>");
        }
        if s.italic {
            t = format!("<i>{t}</i>");
        }
        if let Some(url) = &s.link {
            t = format!("<a href=\"{}\">{t}</a>", esc(url));
        }
        out += &t;
    }
    out
}

const CSS: &str = r#"
@page { size: Letter; margin: 0.6in; }
* { box-sizing: border-box; }
html { -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body { margin: 0; font: 10.5pt/1.27 Calibri, Arial, Helvetica, sans-serif; color: #111827; }
a { color: inherit; text-decoration: none; }
h1 { font: bold 22pt/1.15 Georgia, "Times New Roman", serif; color: #1e3a5f; margin: 0 0 3pt; }
.title { font-size: 13pt; color: #4b5563; margin: 0 0 4pt; }
.contact { color: #4b5563; margin: 0; }
.note { font-size: 10pt; color: #4b5563; margin: 1pt 0 0; }
h2 { font: bold 11pt/1.2 Georgia, "Times New Roman", serif; color: #1e3a5f; letter-spacing: 0.06em; text-transform: uppercase;
     margin: 10pt 0 4pt; padding-bottom: 2.5pt; border-bottom: 0.9pt solid #1e3a5f; break-after: avoid; }
p { margin: 0 0 1.5pt; }
.skill b { color: #1e3a5f; }
.entry { display: flex; justify-content: space-between; align-items: baseline; gap: 12pt; margin-top: 7pt; break-after: avoid; }
h2 + .entry { margin-top: 0; }
.entry .left { font-size: 12pt; }
.entry .right { color: #4b5563; white-space: nowrap; }
.sub { color: #4b5563; break-after: avoid; white-space: pre-wrap; }
.project { break-after: avoid; white-space: pre-wrap; }
.project b:first-child { color: #1e3a5f; }
ul { margin: 1pt 0 2pt; padding-left: 14pt; }
li { margin: 0 0 1.5pt; padding-left: 2pt; break-inside: avoid; }
"#;

pub fn render(r: &Resume) -> String {
    let mut b = String::new();
    b += &format!("<h1>{}</h1>\n<p class=\"title\">{}</p>\n<p class=\"contact\">{}</p>\n", esc(&r.name), esc(&r.title), spans(&r.contact));
    for n in &r.notes {
        b += &format!("<p class=\"note\">{}</p>\n", spans(n));
    }
    for block in &r.blocks {
        match block {
            Block::Section(t) => b += &format!("<h2>{}</h2>\n", esc(t)),
            Block::Skill { label, rest } => b += &format!("<p class=\"skill\"><b>{}:</b> {}</p>\n", esc(label), spans(rest)),
            Block::Entry { left, right } => b += &format!("<div class=\"entry\"><span class=\"left\">{}</span><span class=\"right\">{}</span></div>\n", spans(left), esc(right)),
            Block::Sub(l) => b += &format!("<p class=\"sub\">{}</p>\n", spans(l)),
            Block::Project(l) => b += &format!("<p class=\"project\">{}</p>\n", spans(l)),
            Block::Bullets(items) => {
                b += "<ul>\n";
                for i in items {
                    b += &format!("<li>{}</li>\n", spans(i));
                }
                b += "</ul>\n";
            }
            Block::Para(l) => b += &format!("<p>{}</p>\n", spans(l)),
        }
    }
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>{} - {}</title>\n<meta name=\"author\" content=\"{}\">\n<style>{CSS}</style>\n</head>\n<body>\n{b}</body>\n</html>\n",
        esc(&r.name),
        esc(&r.title),
        esc(&r.name)
    )
}
