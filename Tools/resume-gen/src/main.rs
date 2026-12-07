//! resume-gen: turns a resume in Markdown into a PDF and a DOCX file.
//!
//!   resume-gen [--pdf-only | --docx-only] [--out DIR] [--keep-html] FILE.md...
//!
//! The PDF is printed by a Chromium browser in headless mode. The DOCX is written directly.

mod docx;
mod html;
mod parse;
mod zip;

use std::path::{Path, PathBuf};
use std::process::Command;

const BROWSERS: [&str; 5] = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
    "/Applications/Arc.app/Contents/MacOS/Arc",
];

fn browser() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("RESUME_GEN_BROWSER") {
        return Some(path.into());
    }
    BROWSERS.iter().map(PathBuf::from).find(|p| p.exists())
}

fn print_pdf(html: &Path, pdf: &Path) -> Result<(), String> {
    let browser = browser().ok_or("No Chromium browser found (Chrome, Chromium, Edge, Brave or Arc). Install one, or set RESUME_GEN_BROWSER to its executable.")?;
    let profile = std::env::temp_dir().join(format!("resume-gen-profile-{}", std::process::id()));
    let out = Command::new(&browser)
        .arg("--headless=new")
        .arg("--disable-gpu")
        .arg("--no-pdf-header-footer")
        .arg("--no-first-run")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--print-to-pdf={}", pdf.display()))
        .arg(format!("file://{}", html.display()))
        .output()
        .map_err(|e| format!("{} did not start: {e}", browser.display()))?;
    let _ = std::fs::remove_dir_all(&profile);
    if !out.status.success() || !pdf.exists() {
        return Err(format!("The browser did not make the PDF: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

fn generate(md: &Path, out_dir: Option<&Path>, pdf: bool, docx: bool, keep_html: bool) -> Result<Vec<PathBuf>, String> {
    let text = std::fs::read_to_string(md).map_err(|e| format!("{}: {e}", md.display()))?;
    let resume = parse::parse(&text);
    if resume.name.is_empty() {
        return Err(format!("{}: the first line must be the name in bold, for example **Jane Doe**.", md.display()));
    }
    let md = md.canonicalize().map_err(|e| e.to_string())?;
    let dir = out_dir.map(Path::to_path_buf).unwrap_or_else(|| md.parent().unwrap_or(Path::new(".")).to_path_buf());
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = md.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let mut made = vec![];
    if pdf {
        let html_path = if keep_html { dir.join(format!("{stem}.html")) } else { std::env::temp_dir().join(format!("resume-gen-{}-{stem}.html", std::process::id())) };
        std::fs::write(&html_path, html::render(&resume)).map_err(|e| e.to_string())?;
        let target = dir.join(format!("{stem}.pdf"));
        let result = print_pdf(&html_path, &target);
        if !keep_html {
            let _ = std::fs::remove_file(&html_path);
        }
        result?;
        made.push(target);
    }
    if docx {
        let target = dir.join(format!("{stem}.docx"));
        std::fs::write(&target, docx::render(&resume)).map_err(|e| e.to_string())?;
        made.push(target);
    }
    Ok(made)
}

fn main() {
    let mut files = vec![];
    let (mut pdf, mut docx, mut keep_html) = (true, true, false);
    let mut out_dir: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--pdf-only" => docx = false,
            "--docx-only" => pdf = false,
            "--keep-html" => keep_html = true,
            "--out" => out_dir = args.next().map(PathBuf::from),
            "--version" => {
                println!("resume-gen {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "-h" | "--help" => {
                println!("resume-gen [--pdf-only | --docx-only] [--out DIR] [--keep-html] FILE.md...\n\nMakes FILE.pdf and FILE.docx next to each FILE.md (or in DIR).");
                return;
            }
            _ => files.push(PathBuf::from(a)),
        }
    }
    if files.is_empty() {
        eprintln!("No input. Usage: resume-gen FILE.md...");
        std::process::exit(2);
    }
    let mut failed = false;
    for f in &files {
        match generate(f, out_dir.as_deref(), pdf, docx, keep_html) {
            Ok(made) => made.iter().for_each(|p| println!("wrote {}", p.display())),
            Err(e) => {
                eprintln!("error: {e}");
                failed = true;
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
