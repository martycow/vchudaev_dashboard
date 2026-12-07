//! Reads the resume Markdown into blocks with a meaning (name, section, job header and so on).

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub link: Option<String>,
}

pub type Line = Vec<Span>;

#[derive(Debug, PartialEq)]
pub enum Block {
    /// **SUMMARY**
    Section(String),
    /// **Label**  values
    Skill { label: String, rest: Line },
    /// **Company**    dates
    Entry { left: Line, right: String },
    /// Role  |  Location
    Sub(Line),
    /// **Project**  |  description
    Project(Line),
    Bullets(Vec<Line>),
    Para(Line),
}

#[derive(Debug, Default)]
pub struct Resume {
    pub name: String,
    pub title: String,
    pub contact: Line,
    pub notes: Vec<Line>,
    pub blocks: Vec<Block>,
}

/// Inline Markdown: ***bold italic***, **bold**, *italic*, [text](url).
pub fn inline(text: &str) -> Line {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Line = vec![];
    let (mut bold, mut italic) = (false, false);
    let mut buf = String::new();
    let mut i = 0;
    let flush = |buf: &mut String, out: &mut Line, bold: bool, italic: bool, link: Option<String>| {
        if !buf.is_empty() {
            out.push(Span { text: std::mem::take(buf), bold, italic, link });
        }
    };
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            buf.push(chars[i + 1]);
            i += 2;
        } else if c == '*' {
            let n = chars[i..].iter().take_while(|c| **c == '*').count().min(3);
            flush(&mut buf, &mut out, bold, italic, None);
            if n & 2 != 0 {
                bold = !bold;
            }
            if n & 1 != 0 {
                italic = !italic;
            }
            i += n;
        } else if c == '[' {
            // A link, if "](" and ")" follow.
            let rest: String = chars[i + 1..].iter().collect();
            if let Some(mid) = rest.find("](")
                && let Some(end) = rest[mid + 2..].find(')')
                && !rest[..mid].contains('[')
            {
                flush(&mut buf, &mut out, bold, italic, None);
                let label = &rest[..mid];
                let url = rest[mid + 2..mid + 2 + end].to_string();
                for mut span in inline(label) {
                    span.bold |= bold;
                    span.italic |= italic;
                    span.link = Some(url.clone());
                    out.push(span);
                }
                i += 1 + rest[..mid + 2 + end + 1].chars().count();
            } else {
                buf.push(c);
                i += 1;
            }
        } else {
            buf.push(c);
            i += 1;
        }
    }
    flush(&mut buf, &mut out, bold, italic, None);
    out
}

pub fn plain(line: &Line) -> String {
    line.iter().map(|s| s.text.as_str()).collect()
}

/// Splits "left    right" at the last run of three or more spaces, when the right part looks like dates.
fn split_right(text: &str) -> Option<(&str, &str)> {
    let at = text.rfind("   ")?;
    let right = text[at..].trim();
    let left = text[..at].trim_end();
    let date_like = right.chars().any(|c| c.is_ascii_digit()) && right.chars().count() <= 40 && !right.contains('*');
    (date_like && !left.is_empty()).then_some((left, right))
}

fn whole_bold(text: &str) -> Option<&str> {
    let inner = text.strip_prefix("**")?.strip_suffix("**")?;
    (!inner.contains('*') && !inner.is_empty()).then_some(inner)
}

fn is_heading(text: &str) -> bool {
    whole_bold(text).is_some_and(|t| t.chars().any(|c| c.is_alphabetic()) && !t.chars().any(|c| c.is_lowercase()))
}

pub fn parse(text: &str) -> Resume {
    let mut resume = Resume::default();
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let mut i = 0;
    // Header: everything before the first section heading.
    let mut head: Vec<&str> = vec![];
    while i < lines.len() && !is_heading(lines[i].trim()) {
        if !lines[i].trim().is_empty() {
            head.push(lines[i].trim());
        }
        i += 1;
    }
    let mut head = head.into_iter();
    resume.name = head.next().and_then(whole_bold).map(|s| s.trim_start_matches("# ").to_string()).unwrap_or_default();
    resume.title = head.next().map(|l| plain(&inline(l))).unwrap_or_default();
    resume.contact = head.next().map(inline).unwrap_or_default();
    resume.notes = head.map(inline).collect();

    let mut section = String::new();
    while i < lines.len() {
        let line = lines[i].trim();
        i += 1;
        if line.is_empty() {
            continue;
        }
        if is_heading(line) {
            section = whole_bold(line).unwrap_or_default().to_string();
            resume.blocks.push(Block::Section(section.clone()));
            continue;
        }
        if let Some(item) = line.strip_prefix("* ").or_else(|| line.strip_prefix("- ")) {
            let mut items = vec![inline(item.trim())];
            // Bullets stay one list across blank lines.
            while i < lines.len() {
                let next = lines[i].trim();
                if let Some(item) = next.strip_prefix("* ").or_else(|| next.strip_prefix("- ")) {
                    items.push(inline(item.trim()));
                    i += 1;
                } else if next.is_empty() && lines.get(i + 1).is_some_and(|l| l.trim().starts_with("* ") || l.trim().starts_with("- ")) {
                    i += 1;
                } else {
                    break;
                }
            }
            resume.blocks.push(Block::Bullets(items));
            continue;
        }
        if let Some((left, right)) = split_right(line) {
            resume.blocks.push(Block::Entry { left: inline(left), right: right.to_string() });
            continue;
        }
        let spans = inline(line);
        let starts_bold = line.starts_with("**") && !line.starts_with("***");
        if starts_bold && line.contains("  |  ") {
            resume.blocks.push(Block::Project(spans));
        } else if starts_bold && section.contains("SKILL") && spans.len() >= 2 {
            let label = spans[0].text.trim().trim_end_matches(':').to_string();
            let mut rest: Line = spans[1..].to_vec();
            if let Some(first) = rest.first_mut() {
                first.text = first.text.trim_start().to_string();
            }
            resume.blocks.push(Block::Skill { label, rest });
        } else if !line.contains('*') && line.contains("  |  ") && matches!(resume.blocks.last(), Some(Block::Entry { .. })) {
            resume.blocks.push(Block::Sub(spans));
        } else {
            resume.blocks.push(Block::Para(spans));
        }
    }
    resume
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "**Jane Doe**\n\nEngineer\n\nPortland, OR  ·  [jane@example.com](mailto:jane@example.com)\n\nOpen to relocation.\n\n**SUMMARY**\n\nBuilt **things** fast.\n\n**TECHNICAL SKILLS**\n\n**Languages**  C#, SQL\n\n**EXPERIENCE**\n\n**Acme**    July 2026 – Present\n\nEngineer  |  Remote\n\n**Rocket**  |  A game ([Steam](https://example.com))\n\n* One **bold** thing.\n* Two.\n\n* Three.\n\n**EDUCATION**\n\n***MIT***  |  BSc   2012–2016\n";

    #[test]
    fn header_is_read() {
        let r = parse(SAMPLE);
        assert_eq!(r.name, "Jane Doe");
        assert_eq!(r.title, "Engineer");
        assert_eq!(r.contact[1].link.as_deref(), Some("mailto:jane@example.com"));
        assert_eq!(r.notes.len(), 1);
    }

    #[test]
    fn blocks_get_their_meaning() {
        let r = parse(SAMPLE);
        let kinds: Vec<&str> = r
            .blocks
            .iter()
            .map(|b| match b {
                Block::Section(_) => "section",
                Block::Skill { .. } => "skill",
                Block::Entry { .. } => "entry",
                Block::Sub(_) => "sub",
                Block::Project(_) => "project",
                Block::Bullets(_) => "bullets",
                Block::Para(_) => "para",
            })
            .collect();
        assert_eq!(kinds, ["section", "para", "section", "skill", "section", "entry", "sub", "project", "bullets", "section", "entry"]);
        let Block::Bullets(items) = &r.blocks[8] else { panic!() };
        assert_eq!(items.len(), 3);
        let Block::Entry { left, right } = &r.blocks[10] else { panic!() };
        assert_eq!(right, "2012–2016");
        assert!(left[0].bold && left[0].italic);
    }

    #[test]
    fn inline_marks() {
        let l = inline("a **b** *c* [d **e**](u) \\*f");
        assert_eq!(plain(&l), "a b c d e *f");
        assert!(l[1].bold && l[3].italic);
        assert_eq!(l[5].link.as_deref(), Some("u"));
        assert!(l[6].bold && l[6].link.is_some());
    }
}
