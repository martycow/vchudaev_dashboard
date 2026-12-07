//! The resume as a Word file. Plain structure, real text and real lists, so that
//! applicant tracking systems read it without trouble.

use crate::html::esc;
use crate::parse::{Block, Line, Resume, Span};
use crate::zip;

const NAVY: &str = "1E3A5F";
const GRAY: &str = "4B5563";
const INK: &str = "111827";
/// Text width in twips: US Letter (12240) minus two margins of 0.6 inch (864).
const WIDTH: u32 = 12240 - 2 * 864;

#[derive(Clone, Copy)]
struct Style {
    font: &'static str,
    /// Size in half-points.
    size: u32,
    color: &'static str,
    bold: bool,
}

const BODY: Style = Style { font: "Calibri", size: 21, color: INK, bold: false };
const MUTED: Style = Style { font: "Calibri", size: 21, color: GRAY, bold: false };

struct Doc {
    body: String,
    links: Vec<String>,
}

impl Doc {
    fn run(&self, text: &str, st: Style, bold: bool, italic: bool) -> String {
        let mut props = format!("<w:rFonts w:ascii=\"{0}\" w:hAnsi=\"{0}\" w:cs=\"{0}\"/>", st.font);
        if st.bold || bold {
            props += "<w:b/><w:bCs/>";
        }
        if italic {
            props += "<w:i/><w:iCs/>";
        }
        props += &format!("<w:color w:val=\"{}\"/><w:sz w:val=\"{1}\"/><w:szCs w:val=\"{1}\"/>", st.color, st.size);
        format!("<w:r><w:rPr>{props}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(text))
    }

    fn spans(&mut self, line: &[Span], st: Style) -> String {
        let mut out = String::new();
        for s in line {
            let run = self.run(&s.text, st, s.bold, s.italic);
            match &s.link {
                Some(url) => {
                    self.links.push(url.clone());
                    out += &format!("<w:hyperlink r:id=\"rLink{}\">{run}</w:hyperlink>", self.links.len());
                }
                None => out += &run,
            }
        }
        out
    }

    fn para(&mut self, props: &str, runs: String) {
        self.body += &format!("<w:p><w:pPr>{props}</w:pPr>{runs}</w:p>");
    }
}

fn spacing(before: u32, after: u32) -> String {
    format!("<w:spacing w:before=\"{before}\" w:after=\"{after}\"/>")
}

pub fn render(r: &Resume) -> Vec<u8> {
    let mut d = Doc { body: String::new(), links: vec![] };
    let name = d.run(&r.name, Style { font: "Georgia", size: 44, color: NAVY, bold: true }, false, false);
    d.para(&spacing(0, 20), name);
    let title = d.run(&r.title, Style { size: 26, ..MUTED }, false, false);
    d.para(&spacing(0, 60), title);
    let contact = d.spans(&r.contact, MUTED);
    d.para(&spacing(0, 20), contact);
    for n in &r.notes {
        let runs = d.spans(n, Style { size: 20, ..MUTED });
        d.para(&spacing(0, 20), runs);
    }
    let mut after_section = false;
    for block in &r.blocks {
        let first = std::mem::take(&mut after_section);
        match block {
            Block::Section(t) => {
                let run = d.run(&t.to_uppercase(), Style { font: "Georgia", size: 22, color: NAVY, bold: true }, false, false);
                let props = format!("<w:keepNext/><w:pBdr><w:bottom w:val=\"single\" w:sz=\"8\" w:space=\"3\" w:color=\"{NAVY}\"/></w:pBdr>{}", spacing(240, 100));
                d.para(&props, run);
                after_section = true;
            }
            Block::Skill { label, rest } => {
                let mut runs = d.run(&format!("{label}: "), Style { color: NAVY, bold: true, ..BODY }, false, false);
                runs += &d.spans(rest, BODY);
                d.para(&spacing(0, 40), runs);
            }
            Block::Entry { left, right } => {
                let mut runs = d.spans(left, Style { size: 24, ..BODY });
                runs += "<w:r><w:tab/></w:r>";
                runs += &d.run(right, MUTED, false, false);
                let props = format!("<w:keepNext/><w:tabs><w:tab w:val=\"right\" w:pos=\"{WIDTH}\"/></w:tabs>{}", spacing(if first { 0 } else { 160 }, 20));
                d.para(&props, runs);
            }
            Block::Sub(l) => {
                let runs = d.spans(l, MUTED);
                d.para(&format!("<w:keepNext/>{}", spacing(0, 20)), runs);
            }
            Block::Project(l) => {
                // The project name is the first bold part; it gets the accent color.
                let split = l.iter().position(|s| !s.bold).unwrap_or(l.len());
                let mut runs = d.spans(&l[..split], Style { color: NAVY, ..BODY });
                runs += &d.spans(&l[split..], BODY);
                d.para(&format!("<w:keepNext/>{}", spacing(0, 40)), runs);
            }
            Block::Bullets(items) => {
                for item in items {
                    let runs = d.spans(item, BODY);
                    d.para(&format!("<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr>{}", spacing(0, 40)), runs);
                }
            }
            Block::Para(l) => {
                let runs = d.spans(l as &Line, BODY);
                d.para(&spacing(0, 40), runs);
            }
        }
    }

    const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
    const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    let document = format!(
        "{HEAD}<w:document {NS}><w:body>{}<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"864\" w:right=\"864\" w:bottom=\"864\" w:left=\"864\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>",
        d.body
    );
    let styles = format!(
        "{HEAD}<w:styles {NS}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"21\"/><w:szCs w:val=\"21\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"40\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style></w:styles>"
    );
    let numbering = format!(
        "{HEAD}<w:numbering {NS}><w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"\u{2022}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"360\" w:hanging=\"240\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>"
    );
    let mut rels = format!(
        "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rStyles\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rNum\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>"
    );
    for (i, url) in d.links.iter().enumerate() {
        rels += &format!("<Relationship Id=\"rLink{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>", i + 1, esc(url));
    }
    rels += "</Relationships>";
    let core = format!(
        "{HEAD}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{} - {}</dc:title><dc:creator>{}</dc:creator></cp:coreProperties>",
        esc(&r.name),
        esc(&r.title),
        esc(&r.name)
    );
    let types = format!(
        "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/><Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/><Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/><Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/></Types>"
    );
    let root = format!(
        "{HEAD}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/></Relationships>"
    );
    zip::archive(&[
        ("[Content_Types].xml", types.into_bytes()),
        ("_rels/.rels", root.into_bytes()),
        ("word/document.xml", document.into_bytes()),
        ("word/styles.xml", styles.into_bytes()),
        ("word/numbering.xml", numbering.into_bytes()),
        ("word/_rels/document.xml.rels", rels.into_bytes()),
        ("docProps/core.xml", core.into_bytes()),
    ])
}
