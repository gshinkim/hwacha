//! Calibrate workspace: fit model parameters to measured data (`calib.*`, hwacha-calibration).
//! Four steps, Data -> Parameters -> Run -> Results; every step stays reachable. The engine does
//! the parsing, mapping guesses, validation and fitting; this file only edits the problem
//! (docs/CONTRACTS.md, Calibration) and shows results.
use super::{AppCtx, Job, Workspace, num, series_color};
use egui::RichText;
use egui_plot::{HLine, Legend, Line, Plot, Points};
use elegance::{Accent, Badge, BadgeTone, Button, Callout, CalloutTone, Checkbox, CollapsingSection, SegmentedControl,
               Select, Steps, StepsStyle, TextArea, TextInput, Theme};
use hwacha_engine::serde_json::{self, Value, json};

const STEPS: [&str; 4] = ["Data", "Parameters", "Run", "Results"];
/// Engine fitting core (exact sensitivities) except the three marked as Hwacha's own (finite differences).
const METHODS: [(&str, &str); 11] = [("trf", "Trust-region reflective (local, least squares)"), ("lbfgsb", "L-BFGS-B (local, bounded)"),
    ("de", "Differential evolution (global)"), ("pso", "Particle swarm (global)"), ("shade", "SHADE (global, adaptive DE)"),
    ("multistart", "Multistart (many local fits)"), ("hybrid", "Hybrid (global, then local)"), ("ultra", "Ultra (every global method + 128 starts)"),
    ("lm", "Levenberg-Marquardt (local, unbounded; Hwacha's own)"), ("nelder", "Nelder-Mead (local, derivative-free; Hwacha's own)"),
    ("dual_annealing", "Dual annealing (global; Hwacha's own)")];
const OBJECTIVES: [(&str, &str); 3] = [("sse", "Sum of squared errors"), ("wlsq", "Weighted least squares (needs sd)"), ("gauss_nll", "Gaussian negative log-likelihood")];
/// (name, method, starts, sampler, maxiter, one-line description)
const PRESETS: [(&str, &str, &str, &str, &str, &str); 4] = [
    ("Quick", "trf", "1", "lhs", "200", "One local fit from the start values. Seconds; finds the nearest minimum only."),
    ("Balanced", "multistart", "20", "lhs", "", "Recommended. 20 local fits from spread-out starts; good for most models."),
    ("Thorough", "hybrid", "64", "sobol", "2000", "Global search (differential evolution), then local refinement. Slower."),
    ("Ultra", "ultra", "128", "sobol", "2000", "Every global method plus 128 starts. Slowest; for rugged fits where runs disagree."),
];

struct ColMap { column: String, role: String, of: String, target: String, expr: String, conf: Option<f64>, reason: String, missing: u64 }
struct Experiment { id: String, file: String, parsed: Value, map: Vec<ColMap>, cond: Vec<(String, String)>, map_job: Option<Job> }
#[derive(Clone)]
struct Param { id: String, fit: bool, value: String, lower: String, upper: String, log: bool, source: String }

pub struct Calibrate {
    step: usize,
    seen: Option<String>,
    info: Option<Job>,
    targets: Vec<String>,
    cond_keys: Vec<String>,
    exps: Vec<Experiment>,
    sel: usize,
    parsing: Vec<(String, Job)>,
    paste: String,
    paste_open: bool,
    params: Vec<Param>,
    suggested: Vec<Param>,
    suggest: Option<Job>,
    method: String,
    objective: String,
    starts: String,
    sampler: String,
    seed: String,
    maxiter: String,
    validate: Option<Job>,
    validated: (String, Option<Value>),
    fit: Option<Job>,
    trace: Vec<[f64; 2]>,
    last: Option<Value>,
    ran: Option<Value>,
    result: Option<Value>,
    plot_exp: String,
    script: Option<Job>,
    petab: Option<Job>,
    error: Option<String>,
}

impl Default for Calibrate {
    fn default() -> Self {
        let p = PRESETS[1];
        Calibrate { step: 0, seen: None, info: None, targets: vec![], cond_keys: vec![], exps: vec![], sel: 0, parsing: vec![], paste: String::new(),
            paste_open: false, params: vec![], suggested: vec![], suggest: None, method: p.1.into(), objective: "sse".into(), starts: p.2.into(),
            sampler: p.3.into(), seed: "0".into(), maxiter: p.4.into(), validate: None, validated: (String::new(), None), fit: None,
            trace: vec![], last: None, ran: None, result: None, plot_exp: String::new(), script: None, petab: None, error: None }
    }
}

fn f(v: &Value) -> f64 { v.as_f64().unwrap_or(f64::NAN) }
fn s(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
fn parse_num(t: &str) -> Option<f64> { t.trim().parse::<f64>().ok().filter(|v| v.is_finite()) }
/// Observable id from a header: identifier-safe.
fn obs_id(c: &str) -> String {
    let mut o: String = c.chars().map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' { ch } else { '_' }).collect();
    if o.starts_with(|ch: char| ch.is_ascii_digit()) { o.insert(0, '_'); }
    if o.is_empty() { "obs".into() } else { o }
}
fn exp_id(file: &str, n: usize) -> String {
    let stem = file.rsplit(['/', '\\']).next().unwrap_or(file).split('.').next().unwrap_or("");
    let id = obs_id(stem);
    if id == "obs" || stem.is_empty() { format!("exp{n}") } else { id }
}
fn muted(ui: &egui::Ui, t: impl Into<String>) -> RichText { RichText::new(t.into()).color(Theme::current(ui.ctx()).palette.text_muted) }

impl Param {
    fn from(v: &Value) -> Param {
        Param { id: s(&v["id"]), fit: v["fit"] != false, value: num(f(&v["value"])), lower: num(f(&v["lower"])), upper: num(f(&v["upper"])),
                log: v["scale"] == "log10", source: v["boundSource"].as_str().unwrap_or("user").into() }
    }
    /// The row's own problem, in words (the engine's validation covers the rest).
    fn issue(&self) -> Option<&'static str> {
        if !self.fit { return parse_num(&self.value).is_none().then_some("start value is not a number"); }
        let (v, lo, hi) = (parse_num(&self.value), parse_num(&self.lower), parse_num(&self.upper));
        match (v, lo, hi) {
            (None, _, _) => Some("start value is not a number"),
            (_, None, _) | (_, _, None) => Some("bounds must be numbers"),
            (Some(v), Some(lo), Some(hi)) if lo >= hi => { let _ = v; Some("lower must be below upper") }
            (_, Some(lo), _) if self.log && lo <= 0.0 => Some("log10 scale needs lower > 0"),
            (Some(v), Some(lo), Some(hi)) if v < lo || v > hi => Some("start value is outside the bounds"),
            _ => None,
        }
    }
    fn json(&self) -> Value {
        let n = |t: &str| parse_num(t).map_or(Value::Null, |v| json!(v));
        json!({"id": self.id, "value": n(&self.value), "lower": n(&self.lower), "upper": n(&self.upper),
               "scale": if self.log { "log10" } else { "lin" }, "fit": self.fit, "boundSource": self.source})
    }
}

impl Experiment {
    /// A contract experiment (PEtab import) as a wide table: time, each observable, its sd column.
    fn from_problem(e: &Value, notes: &Value) -> Experiment {
        let obs: Vec<(String, Value)> = e["observables"].as_object().map_or(vec![], |o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        let (mut cols, mut info, mut map) = (vec![json!("time")], vec![json!({"name": "time", "role": "time", "base": "time"})], vec![]);
        let cm = |column: String, role: &str, of: &str, expr: String| ColMap { column, role: role.into(), of: of.into(), target: expr.clone(), expr, conf: None, reason: String::new(), missing: 0 };
        for (k, o) in &obs {
            cols.push(json!(k));
            info.push(json!({"name": k, "role": "measurement", "base": k}));
            map.push(cm(k.clone(), "measurement", "", s(&o["expr"])));
            if !o["sd"].is_null() {
                cols.push(json!(format!("{k}_sd")));
                info.push(json!({"name": format!("{k}_sd"), "role": "sd", "of": k, "base": format!("{k}_sd")}));
                map.push(cm(format!("{k}_sd"), "sd", k, String::new()));
            }
        }
        let rows: Vec<Value> = e["time"].as_array().into_iter().flatten().enumerate().map(|(i, t)| {
            let mut r = vec![t.clone()];
            for (_, o) in &obs { r.push(o["values"][i].clone()); if !o["sd"].is_null() { r.push(o["sd"][i].clone()); } }
            json!(r)
        }).collect();
        let cond = e["conditions"].as_object().map_or(vec![], |c| c.iter().map(|(k, v)| (k.clone(), num(f(v)))).collect());
        let parsed = json!({"columns": cols, "rows": rows, "layout": "wide", "timeColumn": "time", "columnInfo": info, "notes": notes});
        Experiment { id: s(&e["id"]), file: "PEtab".into(), parsed, map, cond, map_job: None }
    }

    /// The contract experiment: wide tables only, rows without a time value left out.
    fn json(&self) -> Value {
        let p = &self.parsed;
        let cols: Vec<String> = p["columns"].as_array().into_iter().flatten().map(s).collect();
        let rows = p["rows"].as_array().cloned().unwrap_or_default();
        let ti = p["timeColumn"].as_str().and_then(|t| cols.iter().position(|c| c == t));
        let keep: Vec<&Value> = rows.iter().filter(|r| ti.is_some_and(|i| !r[i].is_null())).collect();
        let col = |c: &str| cols.iter().position(|x| x == c).map(|i| keep.iter().map(|r| r[i].clone()).collect::<Vec<_>>());
        let mut obs = serde_json::Map::new();
        for m in self.map.iter().filter(|m| !m.target.is_empty() && !["time", "sd", "se"].contains(&m.role.as_str())) {
            let base = p["columnInfo"].as_array().into_iter().flatten().find(|c| c["name"] == m.column.as_str()).map(|c| s(&c["base"])).unwrap_or_default();
            let sd = self.map.iter().find(|x| (x.role == "sd" || x.role == "se") && x.of == base).and_then(|x| col(&x.column));
            let expr = if m.expr.trim().is_empty() { m.target.clone() } else { m.expr.trim().to_string() };
            obs.insert(obs_id(&m.column), json!({"expr": expr, "values": col(&m.column), "sd": sd}));
        }
        let cond: serde_json::Map<String, Value> = self.cond.iter().map(|(k, v)| (k.clone(), parse_num(v).map_or(json!(v), |x| json!(x)))).collect();
        json!({"id": self.id, "conditions": cond, "time": ti.map(|i| keep.iter().map(|r| r[i].clone()).collect::<Vec<_>>()), "observables": obs})
    }
}

impl Calibrate {
    fn problem(&self) -> Value {
        let n = |t: &str| parse_num(t).map_or(Value::Null, |v| json!(v));
        json!({"experiments": self.exps.iter().map(Experiment::json).collect::<Vec<_>>(), "parameters": self.params.iter().map(Param::json).collect::<Vec<_>>(),
               "objective": self.objective, "method": self.method,
               "options": {"starts": parse_num(&self.starts).unwrap_or(20.0) as u64, "sampler": self.sampler, "seed": parse_num(&self.seed).unwrap_or(0.0) as u64,
                           "maxiter": n(&self.maxiter), "local": "trf"}})
    }

    fn preset(&self) -> Option<usize> {
        PRESETS.iter().position(|p| p.1 == self.method && p.2 == self.starts.trim() && p.3 == self.sampler && p.4 == self.maxiter.trim())
    }

    /// Background results, every frame.
    fn poll(&mut self, ctx: &mut AppCtx) {
        if self.seen.as_deref() != Some(ctx.antimony()) && self.info.is_none() {
            self.seen = Some(ctx.antimony().to_string());
            self.info = Some(ctx.spawn("model.info", json!({})));
            if self.params.is_empty() && self.suggest.is_none() { self.suggest = Some(ctx.spawn("calib.suggestParameters", json!({}))); }
        }
        if let Some(Some(r)) = self.info.as_mut().map(Job::take) {
            self.info = None;
            if let Ok(v) = r {
                let ids = |k: &str| v[k].as_array().into_iter().flatten().map(s).collect::<Vec<_>>();
                self.targets = [ids("floating"), ids("boundary"), ids("parameters"), ids("reactions")].concat();
                self.cond_keys = ids("floating").iter().map(|x| format!("init([{x}])")).chain(ids("boundary")).chain(ids("parameters")).collect();
            }
        }
        if let Some(Some(r)) = self.suggest.as_mut().map(Job::take) {
            self.suggest = None;
            match r {
                Ok(v) => {
                    self.suggested = v["parameters"].as_array().into_iter().flatten().map(Param::from).collect();
                    if self.params.is_empty() { self.params = self.suggested.clone(); }
                }
                Err(e) => ctx.error(e),
            }
        }
        let mut done = vec![];
        for (i, (_, job)) in self.parsing.iter_mut().enumerate() { if let Some(r) = job.take() { done.push((i, r)); } }
        for (i, r) in done.into_iter().rev() {
            let (file, _) = self.parsing.remove(i);
            match r {
                Ok(v) => self.add_experiment(ctx, file, v),
                Err(e) => ctx.error(format!("{file}: {e}")),
            }
        }
        for e in &mut self.exps {
            if let Some(Some(r)) = e.map_job.as_mut().map(Job::take) {
                e.map_job = None;
                for (m, g) in e.map.iter_mut().zip(r.ok().and_then(|v| v["mappings"].as_array().cloned()).unwrap_or_default()) {
                    if let Some(t) = g["target"].as_str().filter(|t| *t != "time") { m.target = t.into(); }
                    m.conf = g["confidence"].as_f64();
                    m.reason = s(&g["reason"]);
                }
            }
        }
        // engine validation of the problem as edited (one request at a time; re-sent on change)
        if let Some(Some(r)) = self.validate.as_mut().map(Job::take) {
            self.validate = None;
            self.validated.1 = Some(r.unwrap_or_else(|e| json!({"ok": false, "errors": [e], "warnings": []})));
        }
        let key = self.problem().to_string();
        if self.validate.is_none() && key != self.validated.0 && !self.exps.is_empty() && !self.params.is_empty() {
            self.validated = (key, None);
            self.validate = Some(ctx.spawn("calib.validate", json!({"problem": self.problem()})));
        }
        if let Some(Some(r)) = self.petab.as_mut().map(Job::take) {
            self.petab = None;
            match r {
                Ok(v) => {
                    for e in v["problem"]["experiments"].as_array().into_iter().flatten() { self.exps.push(Experiment::from_problem(e, &v["notes"])); }
                    self.params = v["problem"]["parameters"].as_array().into_iter().flatten().map(Param::from).collect();
                    self.objective = s(&v["problem"]["objective"]);
                    ctx.propose_model("PEtab model", s(&v["antimony"]));
                }
                Err(e) => ctx.error(format!("PEtab: {e}")),
            }
        }
        if let Some(Some(r)) = self.script.as_mut().map(Job::take) {
            self.script = None;
            match r {
                Ok(v) => self.save(ctx, "Python", "py", "calibration_fit.py", s(&v["python"])),
                Err(e) => ctx.error(e),
            }
        }
        if let Some(job) = &mut self.fit {
            for p in job.progress.try_iter() {
                if f(&p["best"]).is_finite() { self.trace.push([f(&p["evals"]), f(&p["best"])]); }
                self.last = Some(p);
            }
            if let Some(r) = job.take() {
                self.fit = None;
                match r {
                    Ok(v) => { self.result = Some(v); self.step = 3; self.error = None; }
                    Err(e) => self.error = Some(e),
                }
            }
        }
    }

    fn add_experiment(&mut self, ctx: &AppCtx, file: String, parsed: Value) {
        let info = parsed["columnInfo"].as_array().cloned().unwrap_or_default();
        let map = info.iter().map(|c| ColMap { column: s(&c["name"]), role: s(&c["role"]), of: s(&c["of"]), target: String::new(), expr: String::new(),
                                               conf: None, reason: String::new(), missing: c["missing"].as_u64().unwrap_or(0) }).collect();
        let mut id = exp_id(&file, self.exps.len() + 1);
        while self.exps.iter().any(|e| e.id == id) { id.push('_'); }
        let map_job = Some(ctx.spawn("calib.suggestMapping", json!({"columns": info})));
        self.exps.push(Experiment { id, file, parsed, map, cond: vec![], map_job });
        self.sel = self.exps.len() - 1;
    }

    fn import(&mut self, ctx: &AppCtx) {
        let Some(files) = rfd::FileDialog::new().add_filter("Data tables", &["csv", "tsv", "tab", "txt", "json"]).pick_files() else { return };
        for p in files {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            match std::fs::read_to_string(&p) {
                Ok(text) => self.parsing.push((name.clone(), ctx.spawn("calib.parseData", json!({"text": text, "filename": name})))),
                Err(e) => ctx.error(format!("{name}: {e}")),
            }
        }
    }

    fn save(&self, ctx: &AppCtx, kind: &str, ext: &str, name: &str, body: String) {
        let Some(path) = rfd::FileDialog::new().add_filter(kind, &[ext]).set_file_name(name).save_file() else { return };
        match std::fs::write(&path, body) {
            Ok(()) => ctx.toast(format!("Saved {}", path.display())),
            Err(e) => ctx.error(format!("Not saved: {e}")),
        }
    }

    // ------------------------------------------------------------ steps

    fn data(&mut self, ui: &mut egui::Ui, ctx: &AppCtx) {
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::new("Import files…").accent(Accent::Blue)).on_hover_text("CSV, TSV or JSON; each file becomes one experiment").clicked() { self.import(ctx); }
            if ui.add(Button::new("Import PEtab problem…").outline().enabled(self.petab.is_none()))
                .on_hover_text("A PEtab problem YAML: its experiments, observables and parameters, and its SBML model (shown for review before it replaces yours)").clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("PEtab problem", &["yaml", "yml"]).pick_file() {
                    self.petab = Some(ctx.spawn("calib.importPetab", json!({"path": p.to_string_lossy()})));
                }
            }
            if self.petab.is_some() { ui.spinner(); ui.label(muted(ui, "Reading the PEtab problem")); }
            if ui.add(Button::new("Paste…").outline()).clicked() { self.paste_open = !self.paste_open; }
            for (f, _) in &self.parsing { ui.spinner(); ui.label(muted(ui, format!("Reading {f}"))); }
        });
        if self.paste_open {
            ui.add(TextArea::new(&mut self.paste).label("Table").hint("time,A,B\n0,10,0\n1,7.05,2.66").rows(6).id_salt("cal_paste"));
            let empty = self.paste.trim().is_empty();
            if ui.add(Button::new("Add as experiment").enabled(!empty).disabled_reason(empty.then_some("Paste a table first"))).clicked() {
                let text = std::mem::take(&mut self.paste);
                self.parsing.push(("pasted".into(), ctx.spawn("calib.parseData", json!({"text": text}))));
                self.paste_open = false;
            }
        }
        if self.exps.is_empty() {
            ui.add_space(16.0);
            ui.label(muted(ui, "No data yet. Import a table with a time column and one column per measured quantity, or paste one."));
            return;
        }
        ui.add_space(6.0);
        // the picked experiment's mapping table is wide: it shows in the output on the right
        ui.label(RichText::new("Experiments").strong());
        for (i, e) in self.exps.iter().enumerate() {
            let n = e.map.iter().filter(|m| !m.target.is_empty() && !["time", "sd", "se"].contains(&m.role.as_str())).count();
            if ui.selectable_label(self.sel == i, format!("{}  ({n} mapped)", e.id)).on_hover_text(&e.file).clicked() { self.sel = i; }
        }
        ui.label(muted(ui, "Its column mapping and conditions are on the right."));
    }

    fn experiment(&mut self, ui: &mut egui::Ui) {
        let sel = self.sel.min(self.exps.len().saturating_sub(1));
        let mut drop_exp = false;
        let Some(e) = self.exps.get_mut(sel) else { return };
        let p = &e.parsed;
        let (layout, time) = (s(&p["layout"]), p["timeColumn"].as_str().map(String::from));
        let rows = p["rows"].as_array().map_or(0, Vec::len);
        ui.horizontal_wrapped(|ui| {
            ui.add(TextInput::new(&mut e.id).label("Experiment id").desired_width(140.0).id_salt(("cal_eid", self.sel)));
            ui.label(muted(ui, format!("{}  ·  {rows} rows, {layout} layout, time: {}", e.file, time.as_deref().unwrap_or("none"))));
        });
        if layout == "long" {
            Callout::new(CalloutTone::Warning).title("Long-format table").body(if p["long"]["petab"] == true { "This is a PEtab measurement table. Use Import PEtab problem… with its YAML file: that brings the conditions, observables and parameters too." }
                    else { "This table has one row per measurement. Fitting reads wide tables only (one column per quantity); pivot it to wide and import again." }).tinted().show(ui, |_| {});
        } else if time.is_none() {
            Callout::new(CalloutTone::Warning).title("No time column").body("Name a column time, t, hours, min or sec, or put time first.").tinted().show(ui, |_| {});
        }
        let notes: Vec<String> = p["notes"].as_array().into_iter().flatten().map(s).collect();
        CollapsingSection::new(("cal_notes", self.sel), format!("Notes from reading the file ({})", notes.len())).show(ui, |ui| {
            for n in &notes { ui.label(muted(ui, n)); }
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Mapping").strong());
        let targets: Vec<String> = std::iter::once("— unmapped —".to_string()).chain(self.targets.iter().cloned()).collect();
        egui::ScrollArea::horizontal().id_salt(("cal_map_scroll", sel)).show(ui, |ui| egui::Grid::new(("cal_map", sel)).num_columns(5).spacing([12.0, 6.0]).striped(true).show(ui, |ui| {
            for h in ["Column", "Model id", "Expression", "Confidence", "Missing"] { ui.label(muted(ui, h).small()); }
            ui.end_row();
            for (i, m) in e.map.iter_mut().enumerate() {
                ui.label(RichText::new(&m.column).monospace());
                match m.role.as_str() {
                    "time" => { ui.label("time"); ui.label(""); }
                    "sd" | "se" => { ui.label(muted(ui, format!("{} of {}", if m.role == "sd" { "standard deviation" } else { "standard error" }, m.of))); ui.label(""); }
                    "label" | "condition" | "replicate" => { ui.label(muted(ui, format!("{} column, not fitted", m.role))); ui.label(""); }
                    _ => {
                        let mut t = if m.target.is_empty() { targets[0].clone() } else { m.target.clone() };
                        ui.add(Select::strings(("cal_t", sel, i), &mut t, targets.clone()).width(130.0));
                        m.target = if t == targets[0] { String::new() } else { t };
                        ui.add_sized([110.0, 30.0], TextInput::new(&mut m.expr).desired_width(110.0).id_salt(("cal_x", sel, i)))
                            .on_hover_text("Optional observable: arithmetic over model ids, for data in arbitrary units. Empty = the model id itself.");
                    }
                }
                match m.conf {
                    Some(c) if !m.reason.is_empty() && !["time", "label", "condition", "replicate"].contains(&m.role.as_str()) => {
                        let (t, tone) = if c >= 0.9 { ("high", BadgeTone::Ok) } else if c >= 0.7 { ("medium", BadgeTone::Warning) } else { ("low", BadgeTone::Danger) };
                        ui.add(Badge::new(format!("{t} {:.0}%", c * 100.0), tone)).on_hover_text(&m.reason);
                    }
                    _ => { ui.label(""); }
                }
                ui.label(if m.missing > 0 { m.missing.to_string() } else { String::new() });
                ui.end_row();
            }
        }));
        ui.add_space(6.0);
        ui.label(RichText::new("Conditions").strong()).on_hover_text("Starting amounts or parameter values for this experiment only");
        let mut remove = None;
        for (i, (k, v)) in e.cond.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add(Select::strings(("cal_ck", sel, i), k, self.cond_keys.clone()).width(150.0));
                ui.add(TextInput::new(v).desired_width(90.0).id_salt(("cal_cv", sel, i)));
                if ui.add(Button::new("Remove").outline()).clicked() { remove = Some(i); }
            });
        }
        if let Some(i) = remove { e.cond.remove(i); }
        let can = !self.cond_keys.is_empty();
        ui.horizontal(|ui| {
            if ui.add(Button::new("Add override").outline().enabled(can).disabled_reason((!can).then_some("The model has nothing to override"))).clicked() {
                e.cond.push((self.cond_keys[0].clone(), "0".into()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(Button::new("Remove experiment").outline().accent(Accent::Red)).on_hover_text("Removes it and its imported data").clicked() {
                    drop_exp = true;
                }
            });
        });
        if drop_exp { self.exps.remove(sel); self.sel = sel.saturating_sub(1); }
    }

    fn no_params(&self, ui: &mut egui::Ui) -> bool {
        if self.params.is_empty() {
            ui.label(muted(ui, if self.suggest.is_some() { "Reading the model's parameters…" } else { "This model has no global parameter set by a plain value." }));
        }
        self.params.is_empty()
    }

    /// The Parameters step in the control panel: the check and the reset; the table is in the output.
    fn parameters(&mut self, ui: &mut egui::Ui) {
        if self.no_params(ui) { return; }
        ui.label(muted(ui, "Pick the parameters to fit and their bounds in the table on the right."));
        ui.add_space(4.0);
        self.validation_line(ui);
        let can = !self.suggested.is_empty();
        if ui.add(Button::new("Reset to suggested").outline().enabled(can)).on_hover_text("Replaces the table with fresh suggestions; your edits are discarded").clicked() {
            self.params = self.suggested.clone();
        }
    }

    fn param_table(&mut self, ui: &mut egui::Ui) {
        if self.no_params(ui) { return; }
        egui::ScrollArea::both().id_salt("cal_params").show(ui, |ui| {
            egui::Grid::new("cal_pgrid").num_columns(7).spacing([10.0, 6.0]).striped(true).show(ui, |ui| {
                for h in ["Fit", "Parameter", "Start value", "Lower", "Upper", "Scale", "Bounds"] { ui.label(muted(ui, h).small()); }
                ui.end_row();
                for (i, p) in self.params.iter_mut().enumerate() {
                    ui.add(Checkbox::new(&mut p.fit, format!("fit {}", p.id)).hide_label());
                    ui.label(RichText::new(&p.id).monospace());
                    let before = (p.lower.clone(), p.upper.clone());
                    let sz = [62.0, 30.0];
                    ui.add_sized(sz, TextInput::new(&mut p.value).desired_width(62.0).id_salt(("cal_pv", i)));
                    ui.add_enabled_ui(p.fit, |ui| ui.add_sized(sz, TextInput::new(&mut p.lower).desired_width(62.0).id_salt(("cal_pl", i))));
                    ui.add_enabled_ui(p.fit, |ui| ui.add_sized(sz, TextInput::new(&mut p.upper).desired_width(62.0).id_salt(("cal_pu", i))));
                    let mut sc = p.log as usize;
                    ui.add_enabled(p.fit, SegmentedControl::new(&mut sc, ["lin", "log10"]).id_salt(("cal_ps", i)));
                    p.log = sc == 1;
                    if before != (p.lower.clone(), p.upper.clone()) { p.source = "user".into(); }
                    if p.source == "heuristic" {
                        ui.add(Badge::new("heuristic", BadgeTone::Warning)).on_hover_text("Suggested from the model value (value/100 to value*100), not from data. Check it is plausible.");
                    } else { ui.add(Badge::new("user", BadgeTone::Neutral)); }
                    ui.end_row();
                }
            });
            // a row's own problem goes under the table, so no column of messages runs off the pane
            for p in &self.params {
                if let Some(m) = p.issue() { ui.label(RichText::new(format!("{}: {m}", p.id)).color(Theme::current(ui.ctx()).palette.red)); }
            }
        });
    }

    fn validation_line(&self, ui: &mut egui::Ui) {
        if self.exps.is_empty() { ui.label(muted(ui, "Import data on the Data step to check the problem.")); return; }
        let Some(v) = &self.validated.1 else { ui.horizontal(|ui| { ui.spinner(); ui.label(muted(ui, "Checking the problem…")); }); return };
        let pal = Theme::current(ui.ctx()).palette;
        if v["ok"] == true { ui.label(RichText::new("Problem is valid.").color(pal.green)); }
        for e in v["errors"].as_array().into_iter().flatten() { ui.label(RichText::new(s(e)).color(pal.red)); }
        for w in v["warnings"].as_array().into_iter().flatten() { ui.label(RichText::new(s(w)).color(pal.amber)); }
    }

    fn run(&mut self, ui: &mut egui::Ui, ctx: &AppCtx) {
        let running = self.fit.is_some();
        let mut preset = self.preset().unwrap_or(usize::MAX);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Preset").strong());
            let mut pick = preset.min(3);
            let r = ui.add_enabled(!running, SegmentedControl::new(&mut pick, PRESETS.map(|p| p.0)).id_salt("cal_preset"));
            if r.changed() || (pick != preset.min(3) && preset != usize::MAX) || (preset == usize::MAX && r.clicked()) { preset = pick; }
            if self.preset().is_none() { ui.label(muted(ui, "custom settings")); }
        });
        if preset < 4 && Some(preset) != self.preset() {
            let p = PRESETS[preset];
            (self.method, self.starts, self.sampler, self.maxiter) = (p.1.into(), p.2.into(), p.3.into(), p.4.into());
        }
        if let Some(i) = self.preset() { ui.label(muted(ui, PRESETS[i].5)); }
        CollapsingSection::new("cal_adv", "Advanced").show(ui, |ui| {
            ui.add_enabled_ui(!running, |ui| {
                ui.add(Select::new("cal_method", &mut self.method).options(METHODS.map(|(v, l)| (v.to_string(), l))).label("Method").width(320.0));
                ui.add(Select::new("cal_obj", &mut self.objective).options(OBJECTIVES.map(|(v, l)| (v.to_string(), l))).label("Objective").width(320.0))
                    .on_hover_text("Sum of squares treats every point equally. Weighted least squares divides each error by its sd. Gaussian NLL is a true likelihood, so AIC and BIC compare likelihoods.");
                ui.horizontal(|ui| {
                    ui.add(TextInput::new(&mut self.starts).label("Starts").desired_width(60.0).id_salt("cal_starts"));
                    ui.add(Select::strings("cal_sampler", &mut self.sampler, ["lhs", "sobol", "random"]).label("Sampler").width(90.0));
                    ui.add(TextInput::new(&mut self.seed).label("Seed").desired_width(60.0).id_salt("cal_seed"));
                    ui.add(TextInput::new(&mut self.maxiter).label("Max iterations").hint("solver default").desired_width(90.0).id_salt("cal_maxit"));
                });
            });
        });
        ui.add_space(6.0);
        self.validation_line(ui);
        ui.horizontal(|ui| {
            if running {
                if crate::jobs::stop_clicked(&ui.add(Button::new("Stop").accent(Accent::Red)).on_hover_text("Keeps the best parameters found so far")) { if let Some(j) = &self.fit { j.cancel(); } }
                let el = self.fit.as_ref().map_or(0.0, |j| j.elapsed().as_secs_f64());
                let l = self.last.as_ref();
                ui.spinner();
                ui.label(format!("{el:.1} s  ·  {} evaluations  ·  best cost {}{}", l.map_or(0.0, |l| f(&l["evals"])) as u64,
                    l.map_or("…".into(), |l| num(f(&l["best"]))), l.and_then(|l| l["start"].as_u64()).map_or(String::new(), |s| format!("  ·  start {}", s + 1))));
            } else {
                let fitn = self.params.iter().filter(|p| p.fit).count();
                let why = if self.exps.is_empty() { Some("Import data on the Data step first".to_string()) }
                    else if fitn == 0 { Some("Tick at least one parameter on the Parameters step".into()) }
                    else { match &self.validated.1 { None => Some("Checking the problem…".into()),
                        Some(v) if v["ok"] != true => Some(format!("Fix the problem first: {}", v["errors"][0].as_str().unwrap_or(""))), _ => None } };
                if ui.add(Button::new("Run fit").accent(Accent::Green).enabled(why.is_none()).disabled_reason(why)).clicked() {
                    let p = self.problem();
                    self.fit = Some(ctx.spawn("calib.fit", json!({"problem": p})));
                    (self.trace, self.last, self.error, self.ran) = (vec![], None, None, Some(p));
                }
            }
        });
        if let Some(e) = &self.error { Callout::new(CalloutTone::Danger).title("The fit did not run").body(e.clone()).tinted().show(ui, |_| {}); }
    }

    /// The best cost so far, while a fit runs and until its result is in.
    fn trace(&self, ui: &mut egui::Ui) {
        let c = series_color(0, ui.visuals().dark_mode);
        Plot::new("cal_trace").x_axis_label("evaluations").y_axis_label("best cost").height(ui.available_height().clamp(160.0, 320.0))
            .show(ui, |p| { if super::refit(p.ctx(), "cal_trace") { p.set_auto_bounds(true); } p.line(Line::new("best cost", self.trace.clone()).color(c).width(1.5)) });
    }

    /// Apply and export, for the result in the output pane (the Results step in the control panel).
    fn result_actions(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        let Some(r) = self.result.clone() else { ui.label(muted(ui, "No fit yet. Run one on the Run step.")); return };
        let status = s(&r["status"]);
        ui.horizontal_wrapped(|ui| {
            if ui.add(Button::new("Apply to model…").accent(Accent::Blue)).on_hover_text("Shows the change as a diff; nothing changes until you apply it").clicked() {
                let t = if status == "converged" { "Fitted parameters".to_string() } else { format!("Fitted parameters (warning: the fit ended {status})") };
                ctx.propose_model(t, s(&r["antimony"]));
            }
            if ui.add(Button::new("Export JSON").outline()).on_hover_text("Problem, result and engine version").clicked() {
                let body = serde_json::to_string_pretty(&json!({"problem": self.ran, "result": r, "engine": concat!("hwacha ", env!("CARGO_PKG_VERSION"))})).unwrap_or_default();
                self.save(ctx, "JSON", "json", "calibration.json", body);
            }
            if ui.add(Button::new("Export CSV").outline()).on_hover_text("Fitted trajectories and data, long format").clicked() {
                self.save(ctx, "CSV", "csv", "calibration.csv", self.csv(&r));
            }
            if ui.add(Button::new("Export Python script").outline().enabled(self.script.is_none()))
                .on_hover_text("A standalone script that repeats this fit with tellurium_nitro and scipy, for your own Python. Hwacha does not run it.").clicked() {
                self.script = Some(ctx.spawn("calib.script", json!({"problem": self.ran})));
            }
        });
    }

    fn results(&mut self, ui: &mut egui::Ui) {
        // the Run step shows the cost trace, as it did beside its settings; the other steps the result
        if (self.step == 2 || self.result.is_none()) && (!self.trace.is_empty() || self.fit.is_some()) { return self.trace(ui); }
        let Some(r) = self.result.clone() else {
            ui.label(muted(ui, "No fit yet. Import data, choose parameters and run a fit in the control panel. The result appears here."));
            return;
        };
        let status = s(&r["status"]);
        let (tone, title) = match status.as_str() {
            "converged" => (CalloutTone::Success, "Converged"),
            "maxiter" => (CalloutTone::Warning, "Stopped: iteration/evaluation limit reached"),
            "cancelled" => (CalloutTone::Warning, "Cancelled: partial result"),
            _ => (CalloutTone::Danger, "Failed"),
        };
        let caveat = if status == "converged" { "The optimizer's own tests were met; this is not a proof of the best possible answer. " } else { "" };
        Callout::new(tone).title(title).body(format!("{caveat}{}", s(&r["message"]))).multiline().tinted().show(ui, |_| {});
        ui.add_space(4.0);
        let stats = [("Cost", num(f(&r["cost"])), "The final score in the units of the objective. Lower is better."),
            ("RMSE", num(f(&r["rmse"])), "Root mean squared error: the typical gap between model and data, in the data's units."),
            ("AIC", num(f(&r["aic"])), "Rewards fit, penalizes fitted parameters. Compare only across runs on the same data and objective."),
            ("AICc", r["aicc"].as_f64().map_or("not available".into(), num), "AIC corrected for few data points; prefer it when points are not many times the parameters."),
            ("BIC", num(f(&r["bic"])), "Like AIC with a stronger penalty for parameters."),
            ("Evaluations", f(&r["nEvals"]).to_string(), "Model simulations run."),
            ("Failures", f(&r["nFailures"]).to_string(), "Evaluations whose simulation failed: rejected by the engine's optimizers, penalized by Hwacha's own."),
            ("Noise σ", r["noise"].as_str().unwrap_or("").to_string(), "How the noise level of each observable was obtained (estimated values are in the exported JSON)."),
            ("Runtime", format!("{:.2} s", f(&r["runtimeSec"])), "Wall-clock time of the fit."),
            ("Condition no.", r["conditionNumber"].as_f64().map_or("not available".into(), num), "cond(JᵀJ). Very large: some parameters cannot be told apart.")];
        egui::Grid::new("cal_stats").num_columns(4).spacing([18.0, 2.0]).show(ui, |ui| {
            for half in stats.chunks(4) {
                for (k, _, d) in half { ui.label(muted(ui, *k).small()).on_hover_text(*d); }
                ui.end_row();
                for (_, v, d) in half { ui.label(RichText::new(v).monospace()).on_hover_text(*d); }
                ui.end_row();
            }
        });
        ui.add_space(6.0);
        let init: Vec<(String, Value)> = self.ran.as_ref().and_then(|p| p["parameters"].as_array().cloned()).unwrap_or_default().into_iter().map(|p| (s(&p["id"]), p)).collect();
        egui::ScrollArea::horizontal().id_salt("cal_est_scroll").show(ui, |ui| egui::Grid::new("cal_est").num_columns(6).spacing([14.0, 4.0]).striped(true).show(ui, |ui| {
            for h in ["Parameter", "Initial", "Estimate", "95% CI", "Bounds", "Notes"] { ui.label(muted(ui, h).small()); }
            ui.end_row();
            for p in r["parameters"].as_array().into_iter().flatten() {
                let id = s(&p["id"]);
                let q = init.iter().find(|x| x.0 == id).map(|x| &x.1);
                ui.label(RichText::new(&id).monospace());
                ui.label(q.map_or(String::new(), |q| num(f(&q["value"]))));
                ui.label(RichText::new(num(f(&p["estimate"]))).monospace().strong());
                match p["ci95"].as_array() {
                    Some(c) => ui.label(RichText::new(format!("{} to {}", num(f(&c[0])), num(f(&c[1])))).monospace()),
                    None => ui.label(muted(ui, "not available")).on_hover_text("Withheld: ill-conditioned, too few points, or failed simulations (see the message above)"),
                };
                ui.label(q.map_or(String::new(), |q| format!("{} to {} ({})", num(f(&q["lower"])), num(f(&q["upper"])), s(&q["scale"]))));
                if p["atBound"] == true {
                    ui.add(Badge::new("at bound", BadgeTone::Warning)).on_hover_text("The estimate sits on a bound: the best value may lie outside. Widen it and fit again.");
                } else { ui.label(""); }
                ui.end_row();
            }
        }));
        ui.add_space(6.0);
        let ids: Vec<String> = r["trajectories"].as_object().map_or(vec![], |o| o.keys().cloned().collect());
        if !ids.contains(&self.plot_exp) { self.plot_exp = ids.first().cloned().unwrap_or_default(); }
        if ids.len() > 1 { ui.add(Select::strings("cal_pexp", &mut self.plot_exp, ids.clone()).label("Experiment").width(160.0)); }
        let e = self.plot_exp.clone();
        let tr = &r["trajectories"][&e];
        let exp = self.ran.as_ref().and_then(|p| p["experiments"].as_array()?.iter().find(|x| x["id"] == e.as_str()).cloned()).unwrap_or(Value::Null);
        let dark = ui.visuals().dark_mode;
        let obs: Vec<String> = exp["observables"].as_object().map_or(vec![], |o| o.keys().cloned().collect());
        let pts = |xs: &Value, ys: &Value| -> Vec<[f64; 2]> {
            xs.as_array().into_iter().flatten().zip(ys.as_array().into_iter().flatten()).filter(|(_, y)| !y.is_null()).map(|(x, y)| [f(x), f(y)]).collect()
        };
        // inside a scroll area the space left can be unbounded: keep the plots a readable height
        let h = (ui.available_height() - 8.0).clamp(180.0, 900.0);
        let w = ui.available_width();
        let fitplot = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| { ui.label(RichText::new("Fitted trajectories vs data").strong()); super::reset_view_button(ui); });
            if let Some(err) = tr["error"].as_str() { ui.label(RichText::new(err).color(Theme::current(ui.ctx()).palette.red)); }
            Plot::new("cal_fit").legend(Legend::default()).x_axis_label("time").y_axis_label("value").show(ui, |p| {
                if super::refit(p.ctx(), "cal_fit") { p.set_auto_bounds(true); }
                for (i, o) in obs.iter().enumerate() {
                    let c = series_color(i, dark);
                    let name = s(&exp["observables"][o]["expr"]);
                    p.line(Line::new(name.clone(), pts(&tr["time"], &tr[o])).color(c).width(1.5));
                    p.points(Points::new(name, pts(&exp["time"], &exp["observables"][o]["values"])).color(c).radius(3.0));
                }
            });
        };
        let resplot = |ui: &mut egui::Ui| {
            ui.label(RichText::new("Residuals (model − data)").strong());
            Plot::new("cal_res").legend(Legend::default()).x_axis_label("time").y_axis_label("residual").show(ui, |p| {
                if super::refit(p.ctx(), "cal_res") { p.set_auto_bounds(true); }
                p.hline(HLine::new("zero", 0.0).color(Theme::current(p.ctx()).palette.text_faint));
                for (i, o) in obs.iter().enumerate() {
                    p.points(Points::new(s(&exp["observables"][o]["expr"]), pts(&exp["time"], &r["residuals"][&e][o])).color(series_color(i, dark)).radius(3.0));
                }
            });
        };
        if w >= 760.0 {
            ui.horizontal_top(|ui| {
                ui.allocate_ui(egui::vec2(w * 0.6 - 6.0, h), |ui| ui.vertical(fitplot));
                ui.allocate_ui(egui::vec2(w * 0.4 - 6.0, h), |ui| ui.vertical(resplot));
            });
        } else {
            ui.allocate_ui(egui::vec2(w, (h * 0.6).max(240.0)), |ui| ui.vertical(fitplot));
            ui.allocate_ui(egui::vec2(w, (h * 0.4).max(200.0)), |ui| ui.vertical(resplot));
        }
    }

    /// experiment,observable,kind,time,value (kind: fit | data)
    fn csv(&self, r: &Value) -> String {
        let mut out = String::from("experiment,observable,kind,time,value\n");
        let q = |t: &str| if t.contains([',', '"', '\n']) { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() };
        for (e, tr) in r["trajectories"].as_object().into_iter().flatten() {
            let exp = self.ran.as_ref().and_then(|p| p["experiments"].as_array()?.iter().find(|x| x["id"] == e.as_str()).cloned()).unwrap_or(Value::Null);
            for (o, v) in tr.as_object().into_iter().flatten().filter(|(k, _)| *k != "time" && *k != "error") {
                for (t, y) in tr["time"].as_array().into_iter().flatten().zip(v.as_array().into_iter().flatten()) { out += &format!("{},{},fit,{},{}\n", q(e), q(o), t, y); }
                for (t, y) in exp["time"].as_array().into_iter().flatten().zip(exp["observables"][o]["values"].as_array().into_iter().flatten()) {
                    if !y.is_null() { out += &format!("{},{},data,{},{}\n", q(e), q(o), t, y); }
                }
            }
        }
        out
    }
}

impl Workspace for Calibrate {
    fn name(&self) -> &'static str { "calibration" }
    fn tab_label(&self) -> &str { "Calibrate" }
    fn controls(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        self.poll(ctx);
        let w = (ui.available_width() - 48.0).clamp(240.0, 560.0);
        ui.add_space(4.0);
        let r = ui.horizontal(|ui| { ui.add_space(16.0); ui.add(Steps::labeled(STEPS).style(StepsStyle::Numbered).current(self.step).desired_width(w)
            .active_sublabel(match self.step { 2 if self.fit.is_some() => "running", _ => "" })) }).inner;
        // the steps strip is the navigation: one clickable, focusable tab per quarter
        let q = r.rect.width() / 4.0;
        for (i, n) in STEPS.iter().enumerate() {
            let rect = egui::Rect::from_min_size(r.rect.min + egui::vec2(q * i as f32, 0.0), egui::vec2(q, r.rect.height()));
            let t = ui.interact(rect, egui::Id::unique(("cal_step", i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            t.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, self.step == i, format!("{n} step")));
            if t.has_focus() { ui.painter().rect_stroke(rect.shrink(1.0), 4.0, ui.visuals().selection.stroke, egui::StrokeKind::Inside); }
            if t.clicked() { self.step = i; }
        }
        ui.separator();
        match self.step {
            0 => self.data(ui, ctx),
            1 => self.parameters(ui),
            2 => self.run(ui, ctx),
            _ => self.result_actions(ui, ctx),
        }
    }
    /// Wide tables are not controls: the Data step's mapping and the Parameters step's table show here.
    fn output(&mut self, ui: &mut egui::Ui, _ctx: &mut AppCtx) {
        match self.step {
            0 if self.exps.is_empty() => { ui.label(muted(ui, "No data yet. Import or paste a table on the left; its column mapping appears here.")); }
            0 => { egui::ScrollArea::vertical().id_salt("cal_exp").show(ui, |ui| self.experiment(ui)); }
            1 => self.param_table(ui),
            // a short window leaves the residuals below the fold: the result scrolls
            _ => { egui::ScrollArea::vertical().id_salt("cal_res_scroll").show(ui, |ui| self.results(ui)); }
        }
    }
}
