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
    /// The last screen each function built, and the input it was built from.
    views: Mutex<HashMap<String, (String, Value)>>,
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
        GlassScript { runtime, unit, path, origin, warning, modified, last_check: 0.0, generation: 0, complained: Mutex::default(), problems: Mutex::default(), cache: Mutex::default(), views: Mutex::default() }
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

    /// Asks a screen function for its tree. The same data gives the same tree, so the script
    /// runs again only when something changed.
    pub fn view(&self, function: &str, data: Value, w: f64, h: f64) -> Value {
        let input = format!("{w}x{h} {data}");
        if let Some((_, tree)) = self.views.lock().ok().and_then(|v| v.get(function).filter(|(old, _)| *old == input).cloned()) {
            return tree;
        }
        let tree = self.call(function, (to_rune(data), w, h)).unwrap_or(Value::Null);
        if let Ok(mut views) = self.views.lock() {
            views.insert(function.to_string(), (input, tree.clone()));
        }
        tree
    }

    /// The answer for `input`, kept until the input changes. One answer per `slot`.
    pub fn once(&self, slot: &str, input: &str, make: impl FnOnce(&GlassScript) -> Option<Value>) -> Value {
        if let Some((_, v)) = self.views.lock().ok().and_then(|v| v.get(slot).filter(|(old, _)| old == input).cloned()) {
            return v;
        }
        let v = make(self).unwrap_or(Value::Null);
        if let Ok(mut views) = self.views.lock() {
            views.insert(slot.to_string(), (input.to_string(), v.clone()));
        }
        v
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
        assert_eq!(nav.as_array().unwrap().len(), 10);
        for item in nav.as_array().unwrap() {
            let id = text(&item[0]);
            let theme = s.call("theme", (id.clone(), true, to_rune(serde_json::json!({})))).unwrap();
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
            "repos": [{"kind": "site", "public": true, "name": "vchudaev_site", "branch": "main", "changed": 0}, {"kind": "manager", "public": true, "name": "vchudaev_dashboard", "branch": "main", "changed": 64}],
            "repos_ready": true,
        })
    }

    #[test]
    fn overview_is_built_by_the_script() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        let mut data = sample();
        data["ui"] = serde_json::json!({});
        let view = s.call("overview", (to_rune(data.clone()), 1320.0, 860.0));
        assert!(view.is_some(), "{:?}", s.problem("overview"));
        let view = view.unwrap();
        assert!(text(&view["title"]).contains("morning"));
        assert_eq!(view["tools"][0]["on"][0], "reload");
        let nodes = view["nodes"].as_array().unwrap();
        assert_eq!(nodes.iter().filter(|n| n["kind"] == "stat").count(), 5);
        let panels: Vec<&Value> = nodes.iter().filter(|n| n["kind"] == "panel").collect();
        assert_eq!(panels.len(), 4);
        for n in nodes {
            assert_eq!(n["rect"].as_array().map(|r| r.len()), Some(4), "{n}");
        }
        // A panel is its title, then a scrolling list (or a chart that fills it).
        let body = |p: &Value| p["items"][1]["items"].as_array().cloned().unwrap_or_default();
        assert_eq!(text(&panels[0]["items"][0]["text"]), "Pipeline");
        // Two stages have applications, so two bars; the empty stage is filtered out.
        let bars = body(panels[0]);
        assert_eq!(bars.len(), 2);
        assert_eq!(text(&bars[1]["label"]), "Rejected");
        let share = num(&bars[1]["share"], 0.0);
        assert!(share > 0.3 && share < 19.0 / 21.0, "the bar is still growing: {share}");
        let next = body(panels[1]);
        assert_eq!(text(&next[0]["sub"]), "Engineer");
        assert_eq!(next[0]["on"], serde_json::json!(["go", "applications"]));
        assert_eq!(text(&panels[2]["items"][1][0]["kind"]), "chart");
        let repos = body(panels[3]);
        assert_eq!(text(&repos[1]["right"]), "64 changed");
        assert_eq!(repos[1]["on"][1], "publish");
        // Nothing to show: every panel says so instead of staying empty.
        data["pipeline"] = serde_json::json!([]);
        data["total"] = 0.into();
        data["next"] = serde_json::json!([]);
        data["traffic"] = serde_json::json!([]);
        data["repos"] = serde_json::json!([]);
        data["repos_ready"] = false.into();
        let view = s.call("overview", (to_rune(data), 1320.0, 860.0)).unwrap();
        for p in view["nodes"].as_array().unwrap().iter().filter(|n| n["kind"] == "panel") {
            assert_eq!(text(&body(p)[0]["kind"]), "text", "{p}");
        }
    }

    /// Every node of a tree, however deep.
    fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
        match v {
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => {
                out.push(v);
                o.values().for_each(|x| walk(x, out));
            }
            _ => {}
        }
    }

    fn find<'a>(tree: &'a Value, kind: &str) -> Vec<&'a Value> {
        let mut all = vec![];
        walk(tree, &mut all);
        all.into_iter().filter(|n| n["kind"] == kind).collect()
    }

    fn screen(s: &GlassScript, name: &str, data: Value) -> Value {
        let tree = s.call(name, (to_rune(data), 1320.0, 860.0));
        assert!(tree.is_some(), "{name}: {:?}", s.problem(name));
        let tree = tree.unwrap();
        assert!(!text(&tree["title"]).is_empty(), "{name}");
        for n in tree["nodes"].as_array().unwrap() {
            assert_eq!(n["rect"].as_array().map(|r| r.len()), Some(4), "{name}: {n}");
        }
        tree
    }

    #[test]
    fn applications_screen_filters_and_edits() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        let row = |n: u32, stage: &str, active: bool, hit: bool| serde_json::json!({"number": n, "company": format!("Co {n}"), "role": "", "location": "Tokyo", "stage": stage, "applied": "2026-12-01", "due": if n == 3 { "2026-12-09" } else { "" }, "late": n == 3, "active": active, "hit": hit});
        let mut data = serde_json::json!({
            "since": 2.0, "ui": {}, "rows": [row(3, "applied", true, true), row(2, "rejected", false, true), row(1, "interview", true, false)],
            "total": 3, "active": 2, "editing": -1, "detail": 0.0, "stages": ["applied", "interview", "offer"], "history": [], "locations": ["Berlin", "Remote"],
        });
        let tree = screen(&s, "screen_applications", data.clone());
        assert_eq!(text(&tree["subtitle"]), "2 active of 3");
        // Active rows that match the search: only #3. Its location stands in for the missing role.
        let rows = find(&tree, "row");
        assert_eq!(rows.len(), 1);
        assert_eq!(text(&rows[0]["sub"]), "Tokyo");
        assert_eq!(rows[0]["on"], serde_json::json!(["apps.open", 3]));
        assert_eq!(text(&rows[0]["extra"]["text"]), "2026-12-09");
        data["ui"]["apps.filter"] = 2.into();
        assert_eq!(text(&find(&screen(&s, "screen_applications", data.clone()), "row")[0]["title"]), "Co 2");
        data["ui"]["apps.filter"] = 1.into();
        assert_eq!(find(&screen(&s, "screen_applications", data.clone()), "row").len(), 2);
        // Nothing matches: the list says so.
        data["rows"] = serde_json::json!([]);
        assert_eq!(find(&screen(&s, "screen_applications", data.clone()), "empty").len(), 1);
        // The editor: fields bound to the app's values, one chip per stage, Save off without a company.
        data["rows"] = serde_json::json!([row(3, "applied", true, true)]);
        data["editing"] = 3.into();
        data["detail"] = 1.0.into();
        data["ui"] = serde_json::json!({"app.company": "  ", "app.stage": "interview"});
        data["history"] = serde_json::json!([{"field": "stage", "old": "", "new": "applied", "at": "2026-12-01", "source": "app"}]);
        let tree = screen(&s, "screen_applications", data.clone());
        assert_eq!(tree["nodes"].as_array().unwrap().len(), 2);
        assert_eq!(find(&tree, "field").len(), 5);
        assert_eq!(find(&tree, "date").len(), 2);
        assert_eq!(find(&tree, "chip").iter().filter(|c| c["on"][0] == "do").count(), 2, "the locations in use are offered");
        let stages = find(&tree, "stage");
        assert_eq!(stages.len(), 3);
        assert_eq!(stages.iter().filter(|c| c["strong"] == true).count(), 1);
        let save = find(&tree, "button").into_iter().find(|b| b["text"] == "Save").unwrap();
        assert_eq!(save["enabled"], false);
        assert!(find(&tree, "text").iter().any(|t| text(&t["text"]) == "stage: — → applied"));
        data["ui"]["app.company"] = "Nintendo".into();
        let tree = screen(&s, "screen_applications", data);
        assert_eq!(find(&tree, "button").into_iter().find(|b| b["text"] == "Save").unwrap()["enabled"], true);
        assert_eq!(rect_like(&tree["nodes"][0]["rect"])[2] < 700.0, true, "the list makes room for the editor");
    }

    fn rect_like(v: &Value) -> [f32; 4] {
        nums(v, [0.0; 4])
    }

    #[test]
    fn cards_screen_and_its_dialog() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        let card = |id: &str, kind: &str, private: bool, hit: bool| serde_json::json!({"id": id, "title": id.to_uppercase(), "kind": kind, "private": private, "sub": "", "hit": hit});
        let mut data = serde_json::json!({
            "since": 2.0, "ui": {}, "kinds": ["identity", "skill", "story"],
            "cards": [card("a", "skill", false, true), card("b", "skill", true, true), card("c", "story", false, false)],
            "open": false, "draft_id": "", "dialog_age": 0.0,
        });
        let tree = screen(&s, "screen_cards", data.clone());
        assert_eq!(text(&tree["subtitle"]), "3 facts · 1 private");
        // All, Skills and Story; no pill for a type without cards.
        let pills = find(&tree, "pill");
        assert_eq!(pills.iter().map(|p| text(&p["text"])).collect::<Vec<_>>(), ["All  3", "Skills  2", "Story  1"]);
        let tiles = find(&tree, "grid")[0]["tiles"].as_array().unwrap().clone();
        assert_eq!(tiles.len(), 2, "the card that the search misses is gone");
        assert_eq!(text(&tiles[0]["sub"]), "Skills");
        assert!(tiles[0]["chip"].is_null() && tiles[1]["chip"].is_object());
        assert!(tree["dialog"].is_null());
        data["ui"]["cards.kind"] = "story".into();
        assert_eq!(find(&screen(&s, "screen_cards", data.clone()), "grid")[0]["tiles"].as_array().unwrap().len(), 0);
        // The dialog springs in: small and clear at first, full size at the end.
        data["open"] = true.into();
        data["draft_id"] = "a".into();
        data["ui"] = serde_json::json!({"card.title": "A", "card.type": "skill"});
        let early = screen(&s, "screen_cards", data.clone());
        data["dialog_age"] = 1.0.into();
        let late = screen(&s, "screen_cards", data.clone());
        assert!(num(&early["dialog"]["opacity"], 1.0) < 0.1 && num(&late["dialog"]["opacity"], 0.0) > 0.99);
        assert!(rect_like(&early["dialog"]["rect"])[2] < rect_like(&late["dialog"]["rect"])[2]);
        assert_eq!(find(&late["dialog"], "chip").iter().filter(|c| c["strong"] == true).count(), 1);
        // Trash asks first; a new card has no Trash button at all.
        let trash = |tree: &Value| find(&tree["dialog"], "button").into_iter().find(|b| b["icon"] == "trash").cloned();
        assert_eq!(text(&trash(&late).unwrap()["text"]), "Move to Trash");
        data["ui"]["card.confirm"] = true.into();
        assert_eq!(text(&trash(&screen(&s, "screen_cards", data.clone())).unwrap()["text"]), "Really move to Trash?");
        data["draft_id"] = "".into();
        assert!(trash(&screen(&s, "screen_cards", data)).is_none());
    }

    #[test]
    fn compose_site_publish_and_analytics_build() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        // Compose: the chosen target is lit, Save waits for text.
        let mut data = serde_json::json!({"since": 2.0, "ui": {"compose.target": "site"}, "engine": "Claude", "busy": false, "elapsed": 0,
            "targets": [{"id": "resume", "name": "Resume", "repo": "resume", "path": "a.md"}, {"id": "site", "name": "Site", "repo": "site", "path": "b.toml"}]});
        let tree = screen(&s, "screen_compose", data.clone());
        let rows = find(&tree, "row");
        assert!(rows[0]["selected"].is_null() && rows[1]["selected"].is_array());
        assert_eq!(text(&rows[1]["lead"]["icon"]), "globe");
        let button = |tree: &Value, word: &str| find(tree, "button").into_iter().find(|b| text(&b["text"]).starts_with(word)).cloned().unwrap();
        assert_eq!(button(&tree, "Save")["enabled"], false);
        data["ui"]["compose.output"] = "text".into();
        data["busy"] = true.into();
        data["elapsed"] = 7.into();
        let tree = screen(&s, "screen_compose", data);
        assert_eq!(button(&tree, "Compose")["enabled"], false);
        assert!(find(&tree, "text").iter().any(|t| text(&t["text"]) == "Writing… 7 s"));

        // Site: tables, lists, switches, numbers and words all get the right control.
        let content = serde_json::json!({
            "hero": {"title": "Hello", "show": true, "size": 3, "tags": ["a", "b"]},
            "pages": [{"slug": "story", "title": "Story"}, {"n": 1}],
        });
        let mut data = serde_json::json!({"since": 2.0, "ui": {"site.section": "hero"}, "loaded": true, "content": content, "keys": ["hero", "pages"], "error": "", "report": "", "building": false});
        let tree = screen(&s, "screen_site", data.clone());
        assert_eq!(find(&tree["nodes"][0], "row").iter().map(|r| text(&r["right"])).collect::<Vec<_>>(), ["", "2"]);
        let fields = find(&tree["nodes"][1], "field");
        assert_eq!(fields.iter().map(|f| text(&f["bind"])).collect::<Vec<_>>(), ["site.edit.hero.size", "site.edit.hero.tags", "site.edit.hero.title"]);
        assert_eq!(fields[0]["commit"], serde_json::json!(["site.set", "hero.size", "number"]));
        assert_eq!(text(&fields[0]["original"]), "3");
        assert_eq!(text(&fields[1]["original"]), "a, b");
        assert_eq!(find(&tree, "toggle")[0]["on"], serde_json::json!(["site.set_bool", "hero.show", false]));
        data["ui"] = serde_json::json!({"site.section": "hero", "site.edit.hero.title": "Hi"});
        assert!(find(&screen(&s, "screen_site", data.clone()), "field").iter().any(|f| text(&f["label"]).contains("press Return")));
        // A list of tables: closed rows named by title, an open one shows its fields.
        data["ui"] = serde_json::json!({"site.section": "pages", "site.open.pages[0]": true});
        data["report"] = "Looks good.".into();
        let tree = screen(&s, "screen_site", data.clone());
        let items = find(&tree["nodes"][1], "row");
        assert_eq!(items.iter().map(|r| text(&r["title"])).collect::<Vec<_>>(), ["Story", "#2"]);
        assert_eq!(items[0]["on"], serde_json::json!(["set", "site.open.pages[0]", false]));
        assert_eq!(find(&tree, "field").iter().map(|f| text(&f["bind"])).collect::<Vec<_>>(), ["site.edit.pages[0].slug", "site.edit.pages[0].title"]);
        assert_eq!(find(&tree, "well").len(), 1);
        data["loaded"] = false.into();
        data["content"] = Value::Null;
        data["error"] = "no file".into();
        assert_eq!(text(&find(&screen(&s, "screen_site", data), "empty")[0]["text"]), "no file");

        // Publish: the push button asks first, and the question names the public target.
        let mut data = serde_json::json!({"since": 2.0, "ui": {"publish.msg.site": "Update", "publish.skip.site/b.txt": true}, "ready": true, "confirm": "", "pushing": "", "regenerating": false, "pipeline": false, "deploy": {"open": false},
            "repos": [
                {"kind": "journey", "name": "vchudaev_journey", "exists": true, "branch": "main", "ahead": 0, "behind": 0, "public": false, "changed": []},
                {"kind": "site", "name": "vchudaev_site", "exists": true, "branch": "main", "ahead": 1, "behind": 0, "public": true, "changed": [{"path": "a.txt", "code": "M"}, {"path": "b.txt", "code": "??"}]},
            ]});
        let tree = screen(&s, "screen_publish", data.clone());
        assert_eq!(tree["nodes"].as_array().unwrap().len(), 2);
        assert_eq!(find(&tree, "tick").iter().map(|t| t["value"] == true).collect::<Vec<_>>(), [true, false]);
        let push = button(&tree, "Commit and push");
        assert_eq!(text(&push["text"]), "Commit and push 1 file");
        assert_eq!(push["on"], serde_json::json!(["publish.ask", "site"]));
        assert_eq!(push["enabled"], true);
        assert!(find(&tree, "button").iter().all(|b| b["on"][0] != "publish.push"), "no push without the question");
        data["confirm"] = "site".into();
        let tree = screen(&s, "screen_publish", data.clone());
        let yes = button(&tree, "Yes");
        assert_eq!(text(&yes["text"]), "Yes, push 1 file to public GitHub");
        assert_eq!(yes["on"], serde_json::json!(["publish.push", "site"]));
        data["confirm"] = "".into();
        data["ui"]["publish.msg.site"] = " ".into();
        assert_eq!(button(&screen(&s, "screen_publish", data), "Commit and push")["enabled"], false);

        // Analytics: sums with thousands separators, the chosen line, a reading per day.
        let mut data = serde_json::json!({"since": 0.3, "ui": {"analytics.metric": 2}, "days": [
            {"date": "2026-12-05", "short": "12-05", "visits": 1000, "page_views": 1500, "requests": 20000},
            {"date": "2026-12-06", "short": "12-06", "visits": 234, "page_views": 300, "requests": 5000}],
            "hours": [{"hour": "00", "visits": 3, "page_views": 4, "requests": 50}, {"hour": "01", "visits": 7, "page_views": 9, "requests": 80}],
            "recorded": 2, "fetched_at": "today 20:00", "today": "Monday, December 7", "problems": []});
        let tree = screen(&s, "screen_analytics", data.clone());
        assert_eq!(find(&tree, "stat").iter().map(|t| text(&t["value"])).collect::<Vec<_>>(), ["1,234", "1,800", "25,000", "130"]);
        let plot = find(&tree, "plot")[0].clone();
        assert_eq!(plot["values"], serde_json::json!([20000, 5000]));
        assert_eq!(text(&plot["tips"][0]), "2026-12-05   20,000 requests");
        let reveal = num(&plot["reveal"], 0.0);
        assert!(reveal > 0.1 && reveal < 1.0, "the line is still drawing: {reveal}");
        data["days"] = serde_json::json!([]);
        let tree = screen(&s, "screen_analytics", data);
        assert_eq!(find(&tree, "empty").len(), 1);
        assert_eq!(text(&find(&tree, "stat")[0]["value"]), "0");
    }

    #[test]
    fn settings_change_the_theme_and_the_scene() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        let sets = s.call("palettes", ()).unwrap();
        let sets = sets.as_array().unwrap();
        assert!(sets.len() >= 3 && text(&sets[sets.len() - 1]["name"]) == "Custom");
        let look = |prefs: Value| s.call("theme", ("overview", false, to_rune(prefs))).unwrap_or_else(|| panic!("{:?}", s.problem("theme")));
        let plain = look(serde_json::json!({}));
        assert!(num(&plain["density"], 0.0) > 0.4, "the default glass has enough body for text");
        // Every set gives four colours, and they differ from set to set.
        let first = nums(&plain["palette"][0], [0.0; 3]);
        let other = look(serde_json::json!({"palette": 1}));
        assert_ne!(first, nums(&other["palette"][0], [0.0; 3]));
        for i in 0..sets.len() {
            let t = look(serde_json::json!({"palette": i}));
            assert_eq!(t["palette"].as_array().unwrap().len(), 4);
        }
        // A number from an old file that is out of range falls back to the first set.
        assert_eq!(first, nums(&look(serde_json::json!({"palette": 99}))["palette"][0], [0.0; 3]));
        // Custom takes the hues of the sliders.
        let custom = sets.len() - 1;
        let red = look(serde_json::json!({"palette": custom, "hue.0": 0.0, "vivid": 1.0}));
        let c = nums(&red["palette"][0], [0.0; 3]);
        assert!(c[0] > 0.8 && c[2] < 0.5, "{c:?}");
        // Sliders move the glass.
        assert!(num(&look(serde_json::json!({"density": 1.0}))["density"], 0.0) > num(&look(serde_json::json!({"density": 0.0}))["density"], 1.0));
        assert!(num(&look(serde_json::json!({"blur": 1.0}))["blur"], 0.0) > num(&plain["blur"], 99.0));
        // The scene follows: no bubbles when they are off, a still field without motion.
        let scene = s.call("scene", ("overview", 12.0, 1320.0, 860.0, to_rune(serde_json::json!({"bubbles": false, "motion": 0.0, "palette": 2})))).unwrap();
        assert_eq!(scene["bubbles"].as_array().unwrap().len(), 0);
        assert_eq!(num(&scene["energy"], 1.0), 0.0);
        assert_eq!(nums(&scene["palette"][0], [0.0; 3]), nums(&look(serde_json::json!({"palette": 2}))["palette"][0], [0.0; 3]));

        // The Settings screen itself.
        let data = |ui: Value| serde_json::json!({"engines": [{"id": "claudeAPI", "name": "Claude API"}, {"id": "claudeCLI", "name": "Claude Code CLI"}], "engine": "claudeCLI", "dark": false, "prefs_file": "/tmp/glass.json", "build": "v0.4.0 · commit abc1234", "update": {"line": "Up to date.", "busy": false, "ready": false}, "mcp": "/Applications/vchudaev Dashboard.app/Contents/MacOS/dashboard --mcp", "repo": "/tmp/repo", "repos": [{"kind": "journey", "public": false, "label": "Journey", "blurb": "Private.", "exists": true}], "stored": {"anthropic": true}, "targets": 0, "bar": {"top": "ALL CLEAR", "bottom": "Active applications: 2", "color": "#40E080"}, "data_dir": "/tmp", "since": 2.0, "ui": ui});
        let tree = s.call("screen_settings", (to_rune(data(serde_json::json!({}))), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_settings")));
        assert_eq!(text(&tree["title"]), "Settings");
        let swatches = find(&tree, "swatches");
        assert_eq!(swatches[0]["options"].as_array().unwrap().len(), sets.len());
        assert_eq!(find(&tree, "slider").len(), 6, "no colour sliders until Custom is chosen");
        let tree = s.call("screen_settings", (to_rune(data(serde_json::json!({"prefs.palette": custom, "prefs.hue.1": 0.5}))), 1320.0, 860.0)).unwrap();
        assert_eq!(find(&tree, "slider").len(), 11);
        // The other tabs: the app, mail and the Busy Bar, the compose targets.
        let app = s.call("screen_settings", (to_rune(data(serde_json::json!({"settings.tab": 1, "secret.openai": "sk-test"}))), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_settings")));
        let secrets: Vec<&Value> = find(&app, "field").into_iter().filter(|f| f["secret"] == true).collect();
        assert_eq!(secrets.len(), 2, "Anthropic and OpenAI");
        let saves: Vec<&Value> = find(&app, "button").into_iter().filter(|b| b["on"][0] == "secret.save").collect();
        assert_eq!(saves.iter().map(|b| text(&b["on"][1])).collect::<Vec<_>>(), ["openai"], "only a typed secret can be saved");
        let links = s.call("screen_settings", (to_rune(data(serde_json::json!({"settings.tab": 2}))), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_settings")));
        assert!(find(&links, "button").iter().any(|b| b["on"][0] == "mcp.register"));
        assert!(find(&links, "icon").iter().any(|i| i["icon"] == "lock"), "the private repository has a lock");
        let updates = s.call("screen_settings", (to_rune(data(serde_json::json!({"settings.tab": 6}))), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_settings")));
        assert!(find(&updates, "button").iter().any(|b| b["on"][0] == "update.install" && b["enabled"] == false));
        assert_eq!(find(&updates, "pill").len(), 7, "the tabs are part of every page");
        let mail = s.call("screen_settings", (to_rune(data(serde_json::json!({"settings.tab": 4, "cfg.busyBar.connection": "wifi", "bar.status": "Problem: no answer"}))), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_settings")));
        assert!(find(&mail, "field").iter().any(|f| text(&f["bind"]) == "cfg.busyBar.host"));
        let account = s.call("screen_settings", (to_rune(data(serde_json::json!({"settings.tab": 3}))), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_settings")));
        assert!(find(&account, "field").iter().any(|f| text(&f["bind"]) == "cfg.mail.host"));
        assert!(find(&mail, "chip").iter().any(|c| text(&c["text"]) == "wifi" && c["strong"] == true));
        assert!(find(&mail, "text").iter().any(|t| text(&t["text"]) == "Problem: no answer"));
        let mut two = data(serde_json::json!({"settings.tab": 5, "targets.open": 1, "cfg.targets.0.name": "Resume", "cfg.targets.1.name": "Story", "cfg.targets.1.repo": "site"}));
        two["targets"] = 2.into();
        let targets = s.call("screen_settings", (to_rune(two), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_settings")));
        assert_eq!(find(&targets, "row").len(), 2);
        assert!(find(&targets, "field").iter().any(|f| text(&f["bind"]) == "cfg.targets.1.instructions"));

        // The typeface: the system font as macOS sets it until you change something.
        let face = |prefs: Value| s.call("typeface", (to_rune(prefs),)).unwrap_or_else(|| panic!("{:?}", s.problem("typeface")));
        let plain_face = face(serde_json::json!({}));
        assert_eq!(text(&plain_face["file"]), "SFNS.ttf");
        assert!((num(&plain_face["scale"], 0.0) - 1.0).abs() < 0.001 && num(&plain_face["weight"], 9.0) == 0.0 && plain_face["crisp"] == false);
        let big = face(serde_json::json!({"font": 3, "text_size": 1.0, "text_weight": 1.0, "crisp": true}));
        assert_eq!(text(&big["file"]), "NewYork.ttf");
        assert!(num(&big["scale"], 0.0) > 1.1 && num(&big["weight"], 0.0) == 150.0 && big["crisp"] == true);
        assert_eq!(text(&face(serde_json::json!({"font": 42}))["file"]), "SFNS.ttf");
        for f in s.call("typefaces", ()).unwrap().as_array().unwrap() {
            assert!(std::path::Path::new("/System/Library/Fonts").join(text(&f[1])).exists(), "{f}");
        }
        assert_eq!(num(&plain["window"], 0.0), 1.0, "the window is solid until you ask");
        assert!(num(&look(serde_json::json!({"window": 0.3}))["window"], 1.0) < 0.7);
        // The AI engines are on the App tab.
        let engines = s.call("screen_settings", (to_rune(data(serde_json::json!({"settings.tab": 1}))), 1320.0, 860.0)).unwrap();
        let rows = find(&engines, "row");
        assert_eq!(rows.len(), 2);
        assert!(rows[1]["selected"].is_array() && rows[0]["selected"].is_null());
        assert_eq!(rows[0]["on"], serde_json::json!(["settings.engine", "claudeAPI"]));
    }

    #[test]
    fn the_scene_moves_and_stays_on_screen() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        let mut seen = vec![];
        for t in [0.0, 10.0, 137.5, 4000.0] {
            let scene = s.call("scene", ("overview", t, 1320.0, 860.0, to_rune(serde_json::json!({}))));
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
        assert_eq!(s.call("nav", ()).unwrap().as_array().unwrap().len(), 10);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mail_and_the_pipeline_are_built_from_data() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        let mail = |enabled: bool, pending: Value| serde_json::json!({"enabled": enabled, "account": "me@example.com", "recipient": "", "auto": true, "busy": false, "last_scan": "2026-12-07", "pending": pending, "history": ["2026-12-07  #3 Acme: applied -> interview"], "report": {"has": true, "scanned": 4, "applied": ["#3 Acme: interview"], "queued": 1, "error": ""}, "since": 2.0, "ui": {}});
        let off = s.call("screen_mail", (to_rune(mail(false, serde_json::json!([]))), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_mail")));
        assert!(find(&off, "button").iter().any(|b| b["on"][0] == "mail.check" && b["enabled"] == false), "no check while mail is off");
        let on = s.call("screen_mail", (to_rune(mail(true, serde_json::json!([{"uid": 7, "date": "2026-12-06", "from": "hr@acme.com", "subject": "Interview", "kind": "interview", "row": "#3", "company": "Acme", "role": "Engineer", "summary": "#3 Acme: applied -> interview"}]))), 1320.0, 860.0)).unwrap();
        let actions: Vec<Value> = find(&on, "button").iter().map(|b| b["on"].clone()).collect();
        assert!(actions.contains(&serde_json::json!(["mail.apply", 7])) && actions.contains(&serde_json::json!(["mail.dismiss", 7])));

        let stages: Vec<Value> = ["done", "done", "running", "waiting", "waiting", "waiting"].iter().enumerate().map(|(i, state)| serde_json::json!({"title": format!("Stage {i}"), "place": "somewhere", "about": "what it does", "state": state, "detail": ""})).collect();
        let publish = |deploy: Value, pipeline: bool| serde_json::json!({"repos": [], "ready": true, "confirm": "", "pushing": "", "regenerating": false, "pipeline": pipeline, "deploy": deploy, "since": 2.0, "ui": {}});
        let idle = s.call("screen_publish", (to_rune(publish(serde_json::json!({"open": false}), false)), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_publish")));
        assert!(!idle["dialog"].is_object());
        let running = s.call("screen_publish", (to_rune(publish(serde_json::json!({"kind": "site", "demo": false, "open": true, "stages": stages, "current": 2, "over": false, "failed": false, "age": 1.0}), true)), 1320.0, 860.0)).unwrap_or_else(|| panic!("{:?}", s.problem("screen_publish")));
        let belt = &find(&running["dialog"], "conveyor")[0];
        assert_eq!(belt["stations"].as_array().unwrap().len(), 6);
        assert_eq!(text(&belt["stations"][2]["state"]), "running");
        assert!(belt["moving"] == true && belt["current"] == 2);
    }

    /// The dialogs get their places after the screen's own panels; a shared name would move a panel.
    #[test]
    fn panels_of_every_screen_stay_apart() {
        let s = GlassScript::load(PathBuf::from("/nonexistent/glass.rn"));
        for section in crate::app::SECTIONS {
            let slots = s.call("layout", (section, 1320.0, 860.0, 0.0)).unwrap();
            let own: Vec<(&String, [f32; 4])> = slots.as_object().unwrap().iter().filter(|(name, _)| !["sidebar", "header", "dialog", "deploy", "left", "right", "list", "editor"].contains(&name.as_str())).map(|(name, r)| (name, nums(r, [0.0; 4]))).collect();
            for (i, (a, ra)) in own.iter().enumerate() {
                for (b, rb) in &own[i + 1..] {
                    let apart = ra[0] + ra[2] <= rb[0] + 0.5 || rb[0] + rb[2] <= ra[0] + 0.5 || ra[1] + ra[3] <= rb[1] + 0.5 || rb[1] + rb[3] <= ra[1] + 0.5;
                    assert!(apart, "{section}: {a} {ra:?} lies over {b} {rb:?}");
                }
            }
        }
    }
}