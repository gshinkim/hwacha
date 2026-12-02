//! Calibrate workspace: fit model parameters to measured data (`calib.*`, hwacha-calibration).
//! ModelFittingFMX's layout: on the left the Data / Results tabs over the parameter grid and Run
//! (`data_tab`, `results`, `params`), on the right the fit plot over the residuals (`plots`).
//! The engine does the parsing, mapping guesses, validation and fitting; these files only edit
//! the problem (docs/CONTRACTS.md, Calibration) and show results.
mod data_tab;
mod params;
mod plots;
mod results;

use super::{AppCtx, Job, Workspace, num};
use egui::RichText;
use elegance::{SegmentedControl, Theme};
use hwacha_engine::serde_json::{self, Value, json};

/// Engine fitting methods (nitro).
const METHODS: [(&str, &str); 10] = [("trf", "Trust-region reflective (local, least squares)"), ("lbfgsb", "L-BFGS-B (local, bounded)"),
    ("de", "Differential evolution (global)"), ("pso", "Particle swarm (global)"), ("shade", "SHADE (global, adaptive DE)"),
    ("multistart", "Multistart (many local fits)"), ("hybrid", "Hybrid (global, then local)"), ("ultra", "Ultra (every global method + 128 starts)"),
    ("lm", "Levenberg-Marquardt (local, unbounded)"), ("nelder", "Nelder-Mead (local, derivative-free)")];
const OBJECTIVES: [(&str, &str); 3] = [("sse", "Sum of squared errors"), ("wlsq", "Weighted least squares (needs sd)"), ("gauss_nll", "Gaussian negative log-likelihood")];

#[derive(Clone, Copy, PartialEq)]
enum Tab { Data, Results }

struct ColMap { column: String, role: String, of: String, target: String, expr: String, conf: Option<f64>, reason: String, missing: u64 }
struct Experiment { id: String, file: String, parsed: Value, map: Vec<ColMap>, cond: Vec<(String, String)>, map_job: Option<Job> }
#[derive(Clone)]
struct Param { id: String, fit: bool, value: String, lower: String, upper: String, log: bool, source: String }

pub struct Calibrate {
    tab: Tab,
    seen: Option<String>,
    /// Hash of the model text this frame, and of the texts the last result fits: the one it ran on and its fitted one.
    model: u64,
    fit_src: [u64; 2],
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
        Calibrate { tab: Tab::Data, seen: None, model: 0, fit_src: [0; 2], info: None, targets: vec![], cond_keys: vec![], exps: vec![], sel: 0, parsing: vec![],
            paste: String::new(), paste_open: false, params: vec![], suggested: vec![], suggest: None, method: "multistart".into(), objective: "sse".into(),
            starts: "20".into(), sampler: "lhs".into(), seed: "0".into(), maxiter: String::new(), validate: None, validated: (String::new(), None), fit: None,
            trace: vec![], last: None, ran: None, result: None, plot_exp: String::new(), script: None, petab: None, error: None }
    }
}

fn hash(t: &str) -> u64 { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); t.hash(&mut h); h.finish() }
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

    /// The model text changed since the last fit (and is not the fitted model applied).
    fn stale(&self) -> bool { self.result.is_some() && !self.fit_src.contains(&self.model) }

    /// Background results, every frame.
    fn poll(&mut self, ctx: &mut AppCtx) {
        self.model = hash(ctx.antimony());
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
                    Ok(v) => { self.fit_src[1] = hash(&s(&v["antimony"])); self.result = Some(v); self.tab = Tab::Results; self.error = None; }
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
    /// FMX's layout needs the width: the Model pane narrows, as for Pathway.
    fn wide(&self) -> bool { true }
    /// Polls the jobs; the bar above the panels says what the problem is.
    fn controls(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        self.poll(ctx);
        let fitted = self.params.iter().filter(|p| p.fit).count();
        let state = if self.fit.is_some() { "fitting" } else if self.stale() { "model changed since this fit" } else if self.result.is_some() { "fitted" } else { "not fitted yet" };
        ui.label(muted(ui, format!("{} experiment(s)  ·  {fitted} of {} parameters fitted  ·  {}  ·  {state}", self.exps.len(), self.params.len(), self.method)));
    }
    fn output(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        // the window's height, not this tab's: on the first frame the tab may not be laid out yet, and egui keeps the size
        let (w, h) = (ui.available_width(), ui.ctx().content_rect().height());
        // egui keeps each panel's size in its memory: the splitters stay where they were dragged
        egui::Panel::left("cal_left").resizable(true).default_size(w * 0.58).min_size(320.0).max_size(w - 320.0).show(ui, |ui| {
            egui::Panel::bottom("cal_params").resizable(true).default_size(h * 0.26).min_size(160.0).show(ui, |ui| params::show(self, ui, ctx));
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                let mut t = self.tab as usize;
                ui.add(SegmentedControl::new(&mut t, ["Data", "Results"]).id_salt("cal_tab"));
                self.tab = if t == 0 { Tab::Data } else { Tab::Results };
                ui.add_space(6.0);
                match self.tab { Tab::Data => data_tab::show(self, ui, ctx), Tab::Results => results::show(self, ui, ctx) }
            });
        });
        egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(8, 4))).show(ui, |ui| plots::show(self, ui, ctx));
    }
}
