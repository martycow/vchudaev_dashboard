---
category: tech
owner: marty
created_at: 2026-12-07
last_verified: 2026-12-07
source_of_truth: how the resume-gen tool turns resume Markdown into PDF and DOCX
guard: none
---

# resume-gen

A command-line tool. It reads a resume in Markdown and writes a PDF file and a DOCX file with the same name.
The tool is a separate Rust crate with no dependencies. vchudaev Dashboard starts it from the Publish screen ("Rebuild PDF and DOCX") and from the MCP tool `regenerate_resumes`.

## Run

```bash
cd Tools/resume-gen && cargo build --release
```

```bash
target/release/resume-gen ~/Documents/Career/vchudaev_resume/Software/Resume_Software_Engineer.md
```

| Option | Effect |
|---|---|
| `--out DIR` | Write the files to DIR. The default is the folder of the Markdown file |
| `--pdf-only`, `--docx-only` | Write only one format |
| `--keep-html` | Keep the HTML page that the PDF is printed from |
| `--version`, `--help` | Show the version or the usage |

The PDF is printed by a Chromium browser in headless mode (Chrome, Chromium, Edge, Brave or Arc in `/Applications`). To use a different browser, set `RESUME_GEN_BROWSER` to the path of its executable.
The DOCX is written directly. It has real text, real lists and real links, so applicant tracking systems can read it.

## Markdown that the tool understands

| Line | Meaning |
|---|---|
| `**Name**` (first line) | Name |
| Second paragraph | Job title |
| Third paragraph | Contact line. Links are kept |
| Other paragraphs before the first section | Notes below the contact line |
| `**SUMMARY**` (bold, all capitals) | Section heading |
| `**Label**  values` in a section with SKILL in its name | Skill row, shown as "Label: values" |
| `**Company**    July 2026 – Present` (three or more spaces before the dates) | Entry with the dates at the right margin |
| `Role  \|  Location` directly below an entry | Gray line below the entry |
| `**Project**  \|  description` | Project line |
| `* text` | List item |
| `**bold**`, `*italic*`, `***both***`, `[text](url)` | Inline styles |

## Layout

| File | What |
|---|---|
| `src/parse.rs` | Markdown to blocks |
| `src/html.rs` | Blocks to the HTML page for the PDF. The CSS at the top sets the look |
| `src/docx.rs` | Blocks to the Word file |
| `src/zip.rs` | Minimal ZIP writer for the DOCX |

## Tests

```bash
cargo test
```
