//! The Rune side of the interface. `scripts/glass.rn` decides the theme, where every panel sits
//! and how things move; this module runs it, reloads it when the file changes and falls back to
//! the built-in copy when the file is broken.

use rune::runtime::RuntimeContext;
use rune::termcolor::Buffer;
use rune::{Context, Diagnostics, Module, Source, Sources, Unit, Vm};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

pub const BUILTIN: &str = include_str!("../scripts/glass.rn");

pub struct GlassScript {
    runtime: Arc<RuntimeContext>,
    unit: Arc<Unit>,
    pub path: PathBuf,
    /// A file path, or "built-in".
    pub origin: String,
    /// The compile error of the user's file, when the built-in copy runs instead.
    pub warning: Option<String>,
    modified: Option<SystemTime>,
    last_check: f64,
    /// Goes up on every reload, so cached answers can be dropped.
    pub generation: u32,
    complained: Mutex<BTreeSet<String>>,
    /// The last failure of each function, for the screen to show.
    problems: Mutex<HashMap<String, String>>,
    cache: Mutex<HashMap<String, Value>>,
}

fn math() -> Result<Module, rune::ContextError> {
    let mut m = Module::new();
    m.function("sin", |x: f64| x.sin()).build()?;
    m.function("cos", |x: f64| x.cos()).build()?;
    m.function("exp", |x: f64| x.exp()).build()?;
    m.function("lerp", |a: f64, b: f64, t: f64| a + (b - a) * t).build()?;
    m.function("clamp", |x: f64, lo: f64, hi: f64| x.max(lo).min(hi)).build()?;
    m.function("sqrt", |x: f64| x.max(0.0).sqrt()).build()?;
    m.function("floor", |x: f64| x.floor()).build()?;
    m.function("pi", || std::f64::consts::PI).build()?;
    // Colours are [red, green, blue] lists.
    // Taken as shared values, so a script can keep using both colours afterwards.
    m.function("mix", |a: rune::Value, b: rune::Value, t: f64| {
        let list = |v: &rune::Value| nums(&serde_json::to_value(v).unwrap_or(Value::Null), [0.0f32; 3]);
        let (a, b) = (list(&a), list(&b));
        (0..3).map(|i| (a[i] + (b[i] - a[i]) * t as f32) as f64).collect::<Vec<f64>>()
    })
    .build()?;
    m.function("hsl", |h: f64, s: f64, l: f64| {
        let f = |n: f64| {
            let k = (n + h.rem_euclid(1.0) * 12.0) % 12.0;
            l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
        };
        vec![f(0.0), f(8.0), f(4.0)]
    })
    .build()?;
    m.function("capital", |s: &str| {
        let mut c = s.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
    })
    .build()?;
    Ok(m)
}

fn compile(name: &str, code: &str) -> Result<(Arc<RuntimeContext>, Arc<Unit>), String> {
    let mut context = Context::with_default_modules().map_err(|e| e.to_string())?;
    context.install(math().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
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

impl GlassScript {
    pub fn load(path: PathBuf) -> GlassScript {
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let mut warning = None;
        let mut loaded = None;
        if let Ok(code) = std::fs::read_to_string(&path) {
            match compile("glass.rn", &code) {
                Ok(pair) => loaded = Some(pair),
                Err(e) => warning = Some(e),
            }
        }
        let origin = if loaded.is_some() { path.to_string_lossy().to_string() } else { "built-in".to_string() };
        let (runtime, unit) = loaded.unwrap_or_else(|| compile("glass.rn", BUILTIN).expect("the built-in glass.rn compiles"));
        GlassScript { runtime, unit, path, origin, warning, modified, last_check: 0.0, generation: 0, complained: Mutex::default(), problems: Mutex::default(), cache: Mutex::default() }
    }

    /// Looks at the file twice a second and reloads it after a save. Returns a line for a toast.
    pub fn watch(&mut self, now: f64) -> Option<(String, bool)> {
        if now - self.last_check < 0.5 {
            return None;
        }
        self.last_check = now;
        let modified = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        if modified == self.modified {
            return None;
        }
        let generation = self.generation + 1;
        *self = GlassScript::load(self.path.clone());
        self.generation = generation;
        self.last_check = now;
        Some(match &self.warning {
            Some(e) => (format!("glass.rn has an error, the built-in look is on. {}", e.lines().next().unwrap_or("")), true),
            None => ("glass.rn reloaded".to_string(), false),
        })
    }

    /// Calls a script function and returns its answer as JSON. None when the call fails.
    pub fn call(&self, name: &str, args: impl rune::runtime::GuardedArgs) -> Option<Value> {
        let result = Vm::new(self.runtime.clone(), self.unit.clone()).call([name], args);
        match result {
            Ok(v) => {
                if let Ok(mut p) = self.problems.lock() {
                    p.remove(name);
                }
                serde_json::to_value(&v).ok()
            }
            Err(e) => {
                if let Ok(mut p) = self.problems.lock() {
                    p.insert(name.to_string(), e.to_string());
                }
                if self.complained.lock().is_ok_and(|mut c| c.insert(name.to_string())) {
                    eprintln!("glass.rn: {name} failed: {e}");
                }
                None
            }
        }
    }

    /// Why the last call of `name` failed, if it did.
    pub fn problem(&self, name: &str) -> Option<String> {
        self.problems.lock().ok().and_then(|p| p.get(name).cloned())
    }

    /// Like `call`, but remembers the answer for `key` until the script is reloaded.
    pub fn cached(&self, key: &str, make: impl FnOnce(&GlassScript) -> Option<Value>) -> Value {
        if let Some(v) = self.cache.lock().ok().and_then(|c| c.get(key).cloned()) {
            return v;
        }
        let v = make(self).unwrap_or(Value::Null);
        if let Ok(mut c) = self.cache.lock() {
            c.insert(key.to_string(), v.clone());
        }
        v
    }
}

/// App data for a script: JSON in, a Rune value out (objects, lists, numbers, strings).
pub fn to_rune(data: Value) -> rune::Value {
    serde_json::from_value(data).unwrap_or(rune::Value::empty())
}

// Tolerant readers: a script may write 1 where 1.0 is meant.

pub fn num(v: &Value, default: f32) -> f32 {
    v.as_f64().map(|x| x as f32).unwrap_or(default)
}

pub fn nums<const N: usize>(v: &Value, default: [f32; N]) -> [f32; N] {
    let mut out = default;
    if let Some(a) = v.as_array() {
        for (i, x) in a.iter().take(N).enumerate() {
            out[i] = num(x, default[i]);
        }
    }
    out
}

pub fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_script_answers() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        assert_eq!(s.origin, "built-in");
        let nav = s.call("nav", ()).unwrap();
        assert_eq!(nav.as_array().unwrap().len(), 7);
        for item in nav.as_array().unwrap() {
            let id = text(&item[0]);
            let theme = s.call("theme", (id.clone(), true)).unwrap();
            assert!(num(&theme["blur"], 0.0) > 0.0);
            let layout = s.call("layout", (id.clone(), 1320.0, 860.0, 0.0)).unwrap();
            assert!(layout["sidebar"].is_array(), "{id}");
            assert!(layout["dialog"].is_array());
        }
        let e = nums(&s.call("enter", (2i64, 0.2)).unwrap(), [0.0; 3]);
        assert!(e[1] > 0.0 && e[1] <= 1.0);
        assert!(text(&s.call("greeting", (9i64, "Slava")).unwrap()).contains("morning"));
        assert_eq!(s.call("stats", (2i64, 0i64, 0i64, 38i64, 53i64)).unwrap().as_array().unwrap().len(), 5);
        assert!(s.call("stage", ("offer",)).unwrap()[1].is_array());
        assert_eq!(text(&s.call("card_kind", ("skill",)).unwrap()[0]), "Skills");
        assert_eq!(nums(&s.call("card_tile", ()).unwrap(), [0.0; 3])[0], 236.0);
        assert!(num(&s.call("spring", (1.0,)).unwrap(), 0.0) > 0.99);
        assert!(s.call("hover", (0.5,)).is_some() && s.call("press", (1.0,)).is_some() && s.call("toast", (0.2, 3.0)).is_some() && s.call("slide", (0.5,)).is_some());
    }

    fn sample() -> Value {
        serde_json::json!({
            "name": "Slava", "hour": 9, "date": "Monday", "since": 0.35,
            "counts": {"active": 2, "talks": 0, "offers": 0, "reply_rate": 38, "cards": 53},
            "pipeline": [{"stage": "applied", "count": 2}, {"stage": "offer", "count": 0}, {"stage": "rejected", "count": 19}],
            "total": 21,
            "next": [{"company": "Nintendo", "role": "Engineer", "next_step": "", "due": "2026-12-12", "stage": "applied", "late": false}],
            "visits": 50, "traffic": [1, 4, 2, 8],
            "repos": [{"name": "vchudaev_site", "branch": "main", "changed": 0}, {"name": "vchudaev_dashboard", "branch": "main", "changed": 64}],
            "repos_ready": true,
        })
    }

    #[test]
    fn overview_is_built_by_the_script() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        let view = s.call("overview", (to_rune(sample()), 1320.0, 860.0));
        assert!(view.is_some(), "{:?}", s.problem("overview"));
        let view = view.unwrap();
        assert!(text(&view["title"]).contains("morning"));
        let nodes = view["nodes"].as_array().unwrap();
        assert_eq!(nodes.iter().filter(|n| n["kind"] == "stat").count(), 5);
        let panels: Vec<&Value> = nodes.iter().filter(|n| n["kind"] == "panel").collect();
        assert_eq!(panels.len(), 4);
        for n in nodes {
            assert_eq!(n["rect"].as_array().map(|r| r.len()), Some(4), "{n}");
        }
        // Two stages have applications, so two bars; the empty stage is filtered out.
        let bars = panels[0]["items"].as_array().unwrap();
        assert_eq!(bars.len(), 2);
        assert_eq!(text(&bars[1]["label"]), "Rejected");
        let share = num(&bars[1]["share"], 0.0);
        assert!(share > 0.3 && share < 19.0 / 21.0, "the bar is still growing: {share}");
        assert_eq!(text(&panels[1]["items"][0]["sub"]), "Engineer");
        assert_eq!(text(&panels[2]["items"][0]["kind"]), "chart");
        assert_eq!(text(&panels[3]["items"][1]["right"]), "64 changed");
        assert_eq!(text(&panels[3]["go"]), "publish");
        // Nothing to show: every panel says so instead of staying empty.
        let mut empty = sample();
        empty["pipeline"] = serde_json::json!([]);
        empty["total"] = 0.into();
        empty["next"] = serde_json::json!([]);
        empty["traffic"] = serde_json::json!([]);
        empty["repos"] = serde_json::json!([]);
        empty["repos_ready"] = false.into();
        let view = s.call("overview", (to_rune(empty), 1320.0, 860.0)).unwrap();
        for p in view["nodes"].as_array().unwrap().iter().filter(|n| n["kind"] == "panel") {
            assert_eq!(text(&p["items"][0]["kind"]), "text", "{p}");
        }
    }

    #[test]
    fn the_scene_moves_and_stays_on_screen() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        let mut seen = vec![];
        for t in [0.0, 10.0, 137.5, 4000.0] {
            let scene = s.call("scene", ("overview", t, 1320.0, 860.0));
            assert!(scene.is_some(), "{:?}", s.problem("scene"));
            let scene = scene.unwrap();
            let bubbles = scene["bubbles"].as_array().unwrap();
            assert_eq!(bubbles.len(), 6);
            for b in bubbles {
                let b = nums(b, [0.0; 3]);
                assert!(b[0] > -60.0 && b[0] < 1380.0 && b[1] > -120.0 && b[1] < 980.0 && b[2] > 8.0 && b[2] < 40.0, "{b:?}");
            }
            for c in scene["palette"].as_array().unwrap() {
                assert!(nums(c, [-1.0; 3]).iter().all(|x| (0.0..=1.0).contains(x)), "{c}");
            }
            assert_eq!(scene["palette"].as_array().unwrap().len(), 4);
            seen.push(nums(&bubbles[0], [0.0; 3])[1]);
        }
        assert!(seen[0] != seen[1], "bubbles rise");
    }

    #[test]
    fn a_saved_file_is_picked_up_and_a_broken_one_falls_back() {
        let dir = std::env::temp_dir().join(format!("glass-rn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("glass.rn");
        std::fs::write(&path, BUILTIN).unwrap();
        let mut s = GlassScript::load(path.clone());
        assert_ne!(s.origin, "built-in");
        assert!(s.watch(1.0).is_none());
        // A new greeting, saved a moment later.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&path, BUILTIN.replace("Good morning", "Dobroe utro")).unwrap();
        let (line, error) = s.watch(2.0).unwrap();
        assert!(!error, "{line}");
        assert_eq!(s.generation, 1);
        assert!(text(&s.call("greeting", (9i64, "Slava")).unwrap()).contains("Dobroe utro"));
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&path, "pub fn nav() { let }").unwrap();
        let (_, error) = s.watch(3.0).unwrap();
        assert!(error);
        assert_eq!(s.origin, "built-in");
        assert_eq!(s.call("nav", ()).unwrap().as_array().unwrap().len(), 7);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
