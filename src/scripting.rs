//! Rune scripting layer. The scripts in `scripts/*.rn` hold the rules a user
//! may want to change without a rebuild: how mail is classified and what the
//! Busy Bar shows. A broken or missing script falls back to the built-in copy.

use rune::runtime::RuntimeContext;
use rune::termcolor::Buffer;
use rune::{Context, Diagnostics, Source, Sources, Unit, Vm};
use std::path::Path;
use std::sync::Arc;

pub const MAIL_RULES: &str = include_str!("../scripts/mail_rules.rn");
pub const BUSYBAR: &str = include_str!("../scripts/busybar.rn");

pub struct Script {
    runtime: Arc<RuntimeContext>,
    unit: Arc<Unit>,
    /// Where the code came from: a file path or "built-in".
    pub origin: String,
    /// Compile error of the user's file, when the built-in copy runs instead.
    pub warning: Option<String>,
}

fn compile(name: &str, code: &str) -> Result<(Arc<RuntimeContext>, Arc<Unit>), String> {
    let context = Context::with_default_modules().map_err(|e| e.to_string())?;
    let runtime = Arc::new(context.runtime().map_err(|e| e.to_string())?);
    let mut sources = Sources::new();
    sources.insert(Source::new(name, code).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut diagnostics = Diagnostics::new();
    let result = rune::prepare(&mut sources).with_context(&context).with_diagnostics(&mut diagnostics).build();
    match result {
        Ok(unit) => Ok((runtime, Arc::new(unit))),
        Err(e) => {
            let mut out = Buffer::no_color();
            let _ = diagnostics.emit(&mut out, &sources);
            let text = String::from_utf8_lossy(out.as_slice()).trim().to_string();
            Err(if text.is_empty() { e.to_string() } else { text })
        }
    }
}

impl Script {
    /// Loads `<dir>/<file>`; on any problem runs the built-in code.
    pub fn load(dir: &Path, file: &str, builtin: &str) -> Script {
        let path = dir.join(file);
        let mut warning = None;
        if let Ok(code) = std::fs::read_to_string(&path) {
            match compile(file, &code) {
                Ok((runtime, unit)) => {
                    return Script { runtime, unit, origin: path.to_string_lossy().into(), warning: None };
                }
                Err(e) => warning = Some(format!("{file}: {e}")),
            }
        }
        let (runtime, unit) = compile(file, builtin).expect("built-in script compiles");
        Script { runtime, unit, origin: "built-in".into(), warning }
    }

    fn vm(&self) -> Vm {
        Vm::new(self.runtime.clone(), self.unit.clone())
    }

    pub fn classify(&self, from: &str, subject: &str, body: &str) -> Result<String, String> {
        let v = self
            .vm()
            .call(["classify"], (from.to_string(), subject.to_string(), body.to_string()))
            .map_err(|e| e.to_string())?;
        rune::from_value::<String>(v).map_err(|e| e.to_string())
    }

    pub fn follow_up_days(&self) -> i64 {
        self.vm().call(["follow_up_days"], ()).ok().and_then(|v| rune::from_value::<i64>(v).ok()).unwrap_or(7)
    }

    /// Returns (top line, bottom line, color).
    pub fn headline(
        &self,
        overdue: i64,
        active: i64,
        interviews: i64,
        next_company: &str,
        next_due: &str,
        new_mail: i64,
    ) -> Result<(String, String, String), String> {
        let v = self
            .vm()
            .call(["headline"], (overdue, active, interviews, next_company.to_string(), next_due.to_string(), new_mail))
            .map_err(|e| e.to_string())?;
        let s = rune::from_value::<String>(v).map_err(|e| e.to_string())?;
        let mut it = s.splitn(3, '|');
        let top = it.next().unwrap_or("").to_string();
        let bottom = it.next().unwrap_or("").to_string();
        let color = it.next().unwrap_or("#FFFFFF").to_string();
        Ok((top, bottom, color))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_scripts_run() {
        let dir = std::env::temp_dir().join("vsm-no-scripts");
        let mail = Script::load(&dir, "mail_rules.rn", MAIL_RULES);
        assert_eq!(mail.origin, "built-in");
        assert_eq!(mail.classify("a@b.c", "Update", "Unfortunately, we will not move on.").unwrap(), "rejected");
        assert_eq!(mail.classify("a@b.c", "Thank you for applying to Nex", "").unwrap(), "applied");
        assert_eq!(mail.classify("a@b.c", "Hi", "We would like to schedule an interview").unwrap(), "interview");
        assert_eq!(mail.classify("a@b.c", "Weekly digest", "news").unwrap(), "");
        assert_eq!(mail.follow_up_days(), 7);
        let bar = Script::load(&dir, "busybar.rn", BUSYBAR);
        let (top, bottom, color) = bar.headline(3, 5, 0, "Nex", "2026-12-08", 0).unwrap();
        assert_eq!(top, "3 FOLLOW-UP");
        assert!(bottom.contains("Nex"));
        assert_eq!(color, "#FFB020");
    }

    #[test]
    fn broken_script_falls_back() {
        let dir = std::env::temp_dir().join("vsm-broken-scripts");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mail_rules.rn"), "pub fn classify(a, b, c) { let }").unwrap();
        let s = Script::load(&dir, "mail_rules.rn", MAIL_RULES);
        assert_eq!(s.origin, "built-in");
        assert!(s.warning.is_some());
    }
}
