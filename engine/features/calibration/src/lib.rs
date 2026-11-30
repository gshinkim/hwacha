//! Calibration (fit model to data): `calib.parseData`, `calib.suggestMapping`, `calib.suggestParameters`,
//! `calib.validate`, `calib.fit`, `calib.importPetab`. Port of server/features/calibration*.py; problem and result shapes in
//! docs/CONTRACTS.md, design and statistics in docs/CALIBRATION.md. `calib.script` returns the
//! standalone Python reproduction script as text (for the user's own Python; Hwacha never runs it).
//!
//! ```
//! use hwacha_engine::{serde_json::json, Ctx};
//! let ctx = Ctx::for_source("J1: S1 -> ; k1*S1; S1 = 10; k1 = 0.3").unwrap();
//! let t: Vec<f64> = (0..11).map(|i| i as f64).collect();
//! let y: Vec<f64> = t.iter().map(|t| 10.0 * (-0.5 * t).exp()).collect();
//! let problem = json!({"experiments": [{"id": "e", "time": t, "observables": {"S1": {"values": y}}}],
//!     "parameters": [{"id": "k1", "value": 0.3, "lower": 0.01, "upper": 10, "scale": "log10"}]});
//! let fit = hwacha_calibration::handlers().into_iter().find(|h| h.0 == "calib.fit").unwrap().1;
//! let r = fit(&ctx, &json!({"problem": problem})).unwrap();
//! assert!((r["parameters"][0]["estimate"].as_f64().unwrap() - 0.5).abs() < 1e-4, "{r}");
//! ```
pub mod data;
pub mod expr;
mod nitro;
pub mod opt;

use hwacha_engine::{serde_json::{json, Map, Value}, Ctx, Error, Handler, RoadRunner};
use opt::{Status, Stop, R};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;

pub const PENALTY: f64 = 1e5;
pub const COND_MAX: f64 = 1e8;
pub const FINE_POINTS: usize = 201;
/// trf, lbfgsb, de, pso, shade, multistart and hybrid (local trf / lbfgsb) run on the engine's fitting core (src/nitro.rs);
/// lm, nelder, dual_annealing and ultra are Hwacha's own implementations (src/opt.rs, finite differences).
pub const METHODS: [&str; 11] = ["trf", "lm", "lbfgsb", "nelder", "de", "dual_annealing", "multistart", "hybrid", "ultra", "pso", "shade"];
pub const OBJECTIVES: [&str; 3] = ["sse", "wlsq", "gauss_nll"];

pub fn handlers() -> Vec<(&'static str, Handler)> {
    vec![("calib.parseData", data::parse_data), ("calib.suggestMapping", data::suggest_mapping),
         ("calib.suggestParameters", h_suggest), ("calib.validate", h_validate), ("calib.fit", h_fit),
         ("calib.script", h_script), ("calib.importPetab", h_import_petab)]
}

// ---------------------------------------------------------------- Python-compatible text

/// printf `%.{prec}g`.
pub fn fmt_g(v: f64, prec: usize) -> String {
    if v == 0.0 { return if v.is_sign_negative() { "-0".into() } else { "0".into() }; }
    if !v.is_finite() { return if v.is_nan() { "nan".into() } else if v > 0.0 { "inf".into() } else { "-inf".into() }; }
    let e = format!("{:.*e}", prec - 1, v);
    let (m, x) = e.split_once('e').unwrap();
    let x: i32 = x.parse().unwrap();
    let strip = |s: &str| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s.to_string() };
    if x >= -4 && x < prec as i32 { strip(&format!("{:.*}", (prec as i32 - 1 - x) as usize, v)) } else { format!("{}e{}{:02}", strip(m), if x < 0 { '-' } else { '+' }, x.abs()) }
}

/// Python repr(float).
pub fn py_float(v: f64) -> String {
    if !v.is_finite() { return fmt_g(v, 6); }
    if v == 0.0 { return if v.is_sign_negative() { "-0.0".into() } else { "0.0".into() }; }
    let e = format!("{v:e}");
    let (m, x) = e.split_once('e').unwrap();
    let x: i32 = x.parse().unwrap();
    if (-4..16).contains(&x) { let s = format!("{v}"); if s.contains('.') { s } else { s + ".0" } } else { format!("{m}e{}{:02}", if x < 0 { '-' } else { '+' }, x.abs()) }
}

/// Python str() of a JSON value (numbers as Python prints int / float).
pub fn py_str(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) if n.is_f64() => py_float(n.as_f64().unwrap()),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Python repr() of a JSON value.
pub fn py_repr(v: &Value) -> String { if let Value::String(s) = v { expr::py_repr(s) } else { py_str(v) } }

fn truthy(v: Option<&Value>, default: bool) -> bool {
    match v {
        None => default,
        Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// Python float(x) of a JSON value.
fn float(v: &Value) -> Result<f64, String> {
    match v {
        Value::Number(n) => Ok(n.as_f64().unwrap()),
        Value::Bool(b) => Ok(*b as u8 as f64),
        Value::String(s) => s.trim().parse().map_err(|_| format!("could not convert string to float: {}", expr::py_repr(s))),
        Value::Null => Err("float() argument must be a string or a real number, not 'NoneType'".into()),
        _ => Err("float() argument must be a string or a real number".into()),
    }
}

/// list of numbers / null -> values with NaN for null
fn arr(v: &Value) -> Result<Vec<f64>, String> {
    v.as_array().map_or(Ok(vec![]), |a| a.iter().map(|x| if x.is_null() { Ok(f64::NAN) } else { float(x) }).collect())
}

fn obj(v: &Value) -> Vec<(&String, &Value)> { v.as_object().map_or(vec![], |o| o.iter().collect()) }

// ---------------------------------------------------------------- model ids

fn model_ids(rr: &RoadRunner) -> HashMap<String, String> {
    let mut ids = HashMap::new();
    for s in rr.floating_ids().into_iter().chain(rr.boundary_ids()) { ids.insert(s.clone(), format!("[{s}]")); }
    for s in rr.global_parameter_ids().into_iter().chain(rr.compartment_ids()).chain(rr.reaction_ids()) { ids.insert(s.clone(), s); }
    ids.insert("time".into(), "time".into());
    ids
}

/// 'init([S1])' / '[S1]' / 'S1' -> 'S1'.
fn base_id(key: &str) -> String {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"\A\s*(?:init\(\s*)?\[?\s*(\w+)\s*\]?\s*\)?\s*\z").unwrap());
    re.captures(key).map_or(key.to_string(), |c| c[1].to_string())
}

// ---------------------------------------------------------------- validation

/// Returns (errors, warnings). `rr` is a scratch RoadRunner (conditions are trial-applied to it).
pub fn validate_problem(problem: &Value, rr: &mut RoadRunner) -> (Vec<String>, Vec<String>) {
    let (mut errors, mut warnings) = (vec![], vec![]);
    let ids = model_ids(rr);
    let exps = problem["experiments"].as_array().cloned().unwrap_or_default();
    let params = problem["parameters"].as_array().cloned().unwrap_or_default();
    let objective = problem.get("objective").cloned().unwrap_or(json!("sse"));
    let method = problem.get("method").cloned().unwrap_or(json!("trf"));
    let (obj_s, meth_s) = (objective.as_str().unwrap_or(""), method.as_str().unwrap_or(""));
    if !OBJECTIVES.contains(&obj_s) { errors.push(format!("objective {} is not one of {}", py_repr(&objective), OBJECTIVES.join(", "))); }
    if !METHODS.contains(&meth_s) { errors.push(format!("method {} is not one of {}", py_repr(&method), METHODS.join(", "))); }
    if exps.is_empty() { errors.push("no experiments".into()); }
    let mut seen = vec![];
    let (mut n_points, mut missing_sd) = (0usize, false);
    let mut defaults: Vec<(String, f64)> = vec![];
    for e in &exps {
        let eid = e.get("id").cloned().unwrap_or(Value::Null);
        if !truthy(Some(&eid), false) || seen.contains(&eid) { errors.push(format!("experiment id {} is missing or duplicated", py_repr(&eid))); }
        seen.push(eid.clone());
        let eid = py_str(&eid);
        let t = match arr(&e["time"]) { Ok(t) => t, Err(m) => { errors.push(format!("{eid}: time: {m}")); continue; } };
        if t.is_empty() { errors.push(format!("{eid}: no time points")); }
        else if !t.iter().all(|v| v.is_finite()) || t.windows(2).any(|w| w[1] - w[0] <= 0.0) || t[0] < 0.0 {
            errors.push(format!("{eid}: time must be finite, non-negative and strictly increasing"));
        }
        for (k, v) in obj(&e["conditions"]) {
            let r = (|| -> Result<(), String> {
                rr.reset_all()?;
                let d = rr.get_value(k)?;
                if !defaults.iter().any(|(x, _)| x == k) { defaults.push((k.clone(), d)); }
                rr.set_value(k, float(v)?)
            })();
            if let Err(ex) = r { errors.push(format!("{eid}: condition {k} = {} cannot be applied ({ex})", py_repr(v))); }
        }
        let obs = obj(&e["observables"]);
        if obs.is_empty() { errors.push(format!("{eid}: no observables")); }
        for (oid, o) in obs {
            let ex = o.get("expr").filter(|x| truthy(Some(x), false)).and_then(Value::as_str).unwrap_or(oid);
            match expr::parse(ex) {
                Ok((_, names)) => {
                    let mut bad: Vec<&String> = names.iter().filter(|n| !ids.contains_key(*n)).collect();
                    bad.sort();
                    if !bad.is_empty() { errors.push(format!("{eid}/{oid}: unknown model id(s) {}", bad.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))); }
                }
                Err(m) => errors.push(format!("{eid}/{oid}: bad expression ({m})")),
            }
            let vals = arr(&o["values"]).unwrap_or_default();
            if vals.len() != t.len() { errors.push(format!("{eid}/{oid}: {} values for {} time points", vals.len(), t.len())); continue; }
            n_points += vals.iter().filter(|v| v.is_finite()).count();
            match o.get("sd").filter(|s| !s.is_null()) {
                None => missing_sd = true,
                Some(sd) => {
                    let sd = arr(sd).unwrap_or_default();
                    if sd.len() != t.len() { errors.push(format!("{eid}/{oid}: sd length {} != {}", sd.len(), t.len())); }
                    else if (0..sd.len()).any(|i| vals[i].is_finite() && !(sd[i] > 0.0 && sd[i].is_finite())) {
                        errors.push(format!("{eid}/{oid}: sd must be positive wherever a value is given"));
                    }
                }
            }
        }
    }
    if obj_s == "wlsq" && missing_sd { errors.push("wlsq needs sd for every observable; use sse or gauss_nll (which estimates sigma) otherwise".into()); }
    if obj_s == "gauss_nll" && missing_sd && (meth_s == "trf" || meth_s == "lm") {
        errors.push("gauss_nll with unknown sd is not a sum of squares; choose lbfgsb, nelder, de, dual_annealing or multistart/hybrid with local lbfgsb".into());
    }
    let local = problem["options"].get("local").and_then(Value::as_str);
    if obj_s == "gauss_nll" && missing_sd && ["multistart", "hybrid", "ultra"].contains(&meth_s) && matches!(local, Some("trf" | "lm")) {
        warnings.push(format!("gauss_nll with unknown sd is not a sum of squares; local optimizer {} replaced by lbfgsb", local.unwrap()));
    }
    let pids: Vec<String> = params.iter().filter(|p| truthy(p.get("fit"), true) || p.get("value").is_some_and(|v| !v.is_null()))
        .map(|p| py_str(p.get("id").unwrap_or(&Value::Null))).collect();
    for e in &exps {
        for (k, _) in obj(&e["conditions"]) {
            let b = base_id(k);
            if pids.contains(&b) {
                errors.push(format!("{}: condition {k} targets parameter {b}, which is fixed or fitted and would overwrite the condition", py_str(e.get("id").unwrap_or(&Value::Null))));
            }
        }
    }
    let globals = rr.global_parameter_ids();
    let mut n_fit = 0;
    for p in &params {
        let pid_v = p.get("id").cloned().unwrap_or(Value::Null);
        let pid = py_str(&pid_v);
        if !(pid_v.is_string() && (globals.contains(&pid) || (ids.contains_key(&pid) && pid != "time"))) {
            errors.push(format!("parameter {} is not in the model", py_repr(&pid_v)));
            continue;
        }
        let r = (|| -> Result<(), String> {
            rr.reset_all()?;
            let cur = rr.get_value(&pid)?;
            rr.set_value(&pid, match p.get("value") { Some(v) => float(v)?, None => cur })
        })();
        if let Err(ex) = r { errors.push(format!("parameter {pid}: cannot be set ({ex})")); }
        if !truthy(p.get("fit"), true) { continue; }
        n_fit += 1;
        let num = |k: &str| p.get(k).filter(|v| !v.is_null());
        let (lo, hi, v) = (num("lower"), num("upper"), num("value"));
        let (lof, hif) = (lo.and_then(|x| float(x).ok()), hi.and_then(|x| float(x).ok()));
        let (Some(lof), Some(hif)) = (lof, hif) else { errors.push(format!("{pid}: need lower < upper")); continue };
        if !(lof < hif) { errors.push(format!("{pid}: need lower < upper")); continue; }
        if p.get("scale").and_then(Value::as_str) == Some("log10") && lof <= 0.0 { errors.push(format!("{pid}: log10 scale needs lower > 0")); }
        if let Some(vf) = v.and_then(|x| float(x).ok()) {
            if !(lof <= vf && vf <= hif) {
                warnings.push(format!("{pid}: start value {} is outside [{}, {}] and will be clipped", py_str(v.unwrap()), py_str(lo.unwrap()), py_str(hi.unwrap())));
            }
        }
        if p.get("boundSource").and_then(Value::as_str) == Some("heuristic") {
            warnings.push(format!("{pid}: bounds [{}, {}] are a heuristic guess, not prior knowledge", fmt_g(lof, 6), fmt_g(hif, 6)));
        }
    }
    if !params.is_empty() && n_fit == 0 { errors.push("no parameter has fit: true".into()); }
    if params.is_empty() { errors.push("no parameters".into()); }
    if n_fit > 0 && n_points > 0 && n_points <= n_fit { errors.push(format!("{n_points} data points for {n_fit} fitted parameters: underdetermined")); }
    if meth_s == "lm" { warnings.push("lm ignores bounds; estimates may leave them".into()); }
    for (k, v) in defaults { let _ = rr.set_value(&k, v); }
    let _ = rr.reset_all();
    (errors, warnings)
}

// ---------------------------------------------------------------- compiled problem

struct Obs { id: String, expr: expr::Expr, cols: Vec<usize>, y: Vec<f64>, sd: Option<Vec<f64>>, mask: Vec<bool> }
struct Exp { id: String, cond: Vec<(String, f64)>, t: Vec<f64>, obs: Vec<Obs>, sel: Vec<String> }

/// residuals (sim - data at observed points) per observable, in experiment order; `fails` failed simulations
struct Raw { r: Vec<Vec<f64>>, fails: usize }

/// theta (fitted parameters in scaled space) -> observables / residuals. Simulations run on private
/// RoadRunners (one per worker thread, from a pool), so batches of points run in parallel.
pub struct Problem<'a> {
    source: String,
    ctx: Option<&'a Ctx>,
    live: AtomicBool,
    objective: String,
    fixed: Vec<(String, f64)>,
    ids: Vec<String>,
    log: Vec<bool>,
    lo: Vec<f64>,
    hi: Vec<f64>,
    theta0: Vec<f64>,
    exps: Vec<Exp>,
    cond_defaults: Vec<(String, f64)>,
    n: usize,
    pool: Mutex<Vec<RoadRunner>>,
    n_evals: AtomicUsize,
    n_failures: AtomicUsize,
    best: Mutex<(f64, Vec<f64>, Instant)>,
}

impl<'a> Problem<'a> {
    /// `problem` must have passed validate_problem on `rr`, a model loaded from `source`.
    pub fn new(problem: &Value, source: &str, mut rr: RoadRunner, ctx: Option<&'a Ctx>) -> Result<Problem<'a>, String> {
        let ids = model_ids(&rr);
        let objective = problem["objective"].as_str().unwrap_or("sse").to_string();
        let params = problem["parameters"].as_array().cloned().unwrap_or_default();
        let mut fixed = vec![];
        let mut fit = vec![];
        for p in &params {
            if !truthy(p.get("fit"), true) { if let Some(v) = p.get("value").filter(|v| !v.is_null()) { fixed.push((py_str(&p["id"]), float(v)?)); } } else { fit.push(p.clone()); }
        }
        let pids: Vec<String> = fit.iter().map(|p| py_str(&p["id"])).collect();
        let log: Vec<bool> = fit.iter().map(|p| p["scale"].as_str() == Some("log10")).collect();
        let to_t = |x: f64, l: bool| if l { x.log10() } else { x };
        let lo: Vec<f64> = fit.iter().zip(&log).map(|(p, &l)| Ok(to_t(float(&p["lower"])?, l))).collect::<Result<_, String>>()?;
        let hi: Vec<f64> = fit.iter().zip(&log).map(|(p, &l)| Ok(to_t(float(&p["upper"])?, l))).collect::<Result<_, String>>()?;
        let mut theta0 = vec![];
        for (j, p) in fit.iter().enumerate() {
            let x = match p.get("value").filter(|v| !v.is_null()) { Some(v) => float(v)?, None => rr.get_value(&pids[j])? };
            theta0.push(to_t(x, log[j]).clamp(lo[j], hi[j]));
        }
        rr.reset_all()?;
        let mut cond_defaults: Vec<(String, f64)> = vec![];
        let mut exps = vec![];
        for e in problem["experiments"].as_array().cloned().unwrap_or_default() {
            let cond: Vec<(String, f64)> = obj(&e["conditions"]).into_iter().map(|(k, v)| Ok((k.clone(), float(v)?))).collect::<Result<_, String>>()?;
            for (k, _) in &cond { if !cond_defaults.iter().any(|(x, _)| x == k) { cond_defaults.push((k.clone(), rr.get_value(k)?)); } }
            let mut parsed = vec![];
            for (oid, o) in obj(&e["observables"]) {
                let ex = o.get("expr").filter(|x| truthy(Some(x), false)).and_then(Value::as_str).unwrap_or(oid);
                let (tree, names) = expr::parse(ex)?;
                let y = arr(&o["values"])?;
                let sd = match o.get("sd").filter(|s| !s.is_null()) { Some(s) => Some(arr(s)?), None => None };
                parsed.push((oid.clone(), tree, names, y, sd));
            }
            let mut sel: Vec<String> = parsed.iter().flat_map(|p| p.2.iter().map(|n| ids[n].clone())).chain(["time".to_string()]).collect();
            sel.sort();
            sel.dedup();
            let obs = parsed.into_iter().map(|(id, tree, names, y, sd)| Obs {
                cols: names.iter().map(|n| sel.iter().position(|s| *s == ids[n]).unwrap()).collect(),
                mask: y.iter().map(|v| v.is_finite()).collect(), id, expr: tree, y, sd,
            }).collect();
            exps.push(Exp { id: py_str(&e["id"]), cond, t: arr(&e["time"])?, obs, sel });
        }
        let n = exps.iter().flat_map(|e| &e.obs).map(|o| o.mask.iter().filter(|m| **m).count()).sum();
        let best = Mutex::new((f64::INFINITY, theta0.clone(), Instant::now() - std::time::Duration::from_secs(1)));
        Ok(Problem { source: source.into(), ctx, live: AtomicBool::new(true), objective, fixed, ids: pids, log, lo, hi, theta0, exps,
                     cond_defaults, n, pool: Mutex::new(vec![rr]), n_evals: AtomicUsize::new(0), n_failures: AtomicUsize::new(0), best })
    }

    pub fn to_x(&self, theta: &[f64]) -> Vec<f64> { theta.iter().zip(&self.log).map(|(t, &l)| if l { 10f64.powf(*t) } else { *t }).collect() }

    fn with_rr<T>(&self, f: impl FnOnce(&mut RoadRunner) -> Result<T, String>) -> Result<T, String> {
        let rr = self.pool.lock().unwrap().pop();
        let mut rr = match rr { Some(r) => r, None => hwacha_engine::load(&self.source).map_err(|e| e.message)? };
        let out = f(&mut rr);
        self.pool.lock().unwrap().push(rr);
        out
    }

    /// Observables of one experiment at `times` (default: data times). Err on any failure.
    fn simulate(&self, theta: &[f64], e: &Exp, times: Option<&[f64]>) -> Result<Vec<Vec<f64>>, String> {
        let t = times.unwrap_or(&e.t);
        let rows = self.with_rr(|rr| {
            for (k, v) in &self.cond_defaults { rr.set_value(k, *v)?; } // resetAll keeps earlier init(...) overrides
            rr.reset_all()?;
            for (k, v) in e.cond.iter().chain(&self.fixed) { rr.set_value(k, *v)?; }
            for (k, v) in self.ids.iter().zip(self.to_x(theta)) { rr.set_value(k, v)?; }
            rr.set_selections(&e.sel)?;
            let pre = t[0] != 0.0; // always integrate from t = 0
            rr.times = Some(if pre { std::iter::once(0.0).chain(t.iter().copied()).collect() } else { t.to_vec() });
            let m = rr.simulate()?;
            if m.nr != t.len() + pre as usize { return Err(format!("simulation returned {} rows for {} times", m.nr, t.len())); }
            Ok((pre as usize..m.nr).map(|i| m.data[i * m.nc..(i + 1) * m.nc].to_vec()).collect::<Vec<_>>())
        }).map_err(|m| format!("RuntimeError: {m}"))?;
        e.obs.iter().map(|o| {
            let v: Vec<f64> = rows.iter().map(|r| expr::eval(&o.expr, &o.cols.iter().map(|&c| r[c]).collect::<Vec<_>>())).collect();
            if v.iter().all(|x| x.is_finite()) { Ok(v) } else { Err(format!("FloatingPointError: observable {} is not finite", o.id)) }
        }).collect()
    }

    fn raw_many(&self, thetas: &[Vec<f64>]) -> R<Vec<Raw>> {
        if self.live.load(Relaxed) && self.ctx.is_some_and(|c| c.cancelled()) { return Err(Stop); }
        self.n_evals.fetch_add(thetas.len(), Relaxed);
        let out: Vec<Raw> = thetas.par_iter().map(|th| {
            let mut raw = Raw { r: vec![], fails: 0 };
            for e in &self.exps {
                match self.simulate(th, e, None) {
                    Ok(sim) => for (o, s) in e.obs.iter().zip(sim) { raw.r.push((0..s.len()).filter(|&i| o.mask[i]).map(|i| s[i] - o.y[i]).collect()); },
                    Err(_) => { raw.fails += 1; for o in &e.obs { raw.r.push(vec![PENALTY; o.mask.iter().filter(|m| **m).count()]); } }
                }
            }
            raw
        }).collect();
        self.n_failures.fetch_add(out.iter().map(|r| r.fails).sum(), Relaxed);
        Ok(out)
    }

    fn obs_list(&self) -> impl Iterator<Item = &Obs> { self.exps.iter().flat_map(|e| &e.obs) }
    fn sd_masked(o: &Obs) -> Option<Vec<f64>> { o.sd.as_ref().map(|sd| (0..sd.len()).filter(|&i| o.mask[i]).map(|i| sd[i]).collect()) }

    fn cost_of(&self, raw: &Raw) -> f64 {
        let ss = |r: &[f64]| r.iter().map(|x| x * x).sum::<f64>();
        match self.objective.as_str() {
            "sse" => raw.r.iter().map(|r| ss(r)).sum(),
            "wlsq" => self.obs_list().zip(&raw.r).map(|(o, r)| { let sd = Self::sd_masked(o).unwrap(); r.iter().zip(&sd).map(|(a, s)| (a / s).powi(2)).sum::<f64>() }).sum(),
            _ => self.obs_list().zip(&raw.r).filter(|(_, r)| !r.is_empty()).map(|(o, r)| {
                let m = r.len() as f64;
                match Self::sd_masked(o) {
                    Some(sd) => 0.5 * r.iter().zip(&sd).map(|(a, s)| (a / s).powi(2)).sum::<f64>() + sd.iter().map(|s| s.ln()).sum::<f64>() + 0.5 * m * std::f64::consts::TAU.ln(),
                    None => 0.5 * m * ((std::f64::consts::TAU * (ss(r) / m).max(1e-300)).ln() + 1.0),
                }
            }).sum(),
        }
    }

    fn track(&self, theta: &[f64], cost: f64, start: Option<usize>) {
        let mut b = self.best.lock().unwrap();
        if cost < b.0 { b.0 = cost; b.1 = theta.to_vec(); }
        if let Some(ctx) = self.ctx.filter(|_| self.live.load(Relaxed)) {
            if b.2.elapsed().as_secs_f64() > 0.2 {
                b.2 = Instant::now();
                let ev = self.n_evals.load(Relaxed);
                let mut msg = json!({"iter": ev, "best": b.0, "evals": ev});
                if let Some(s) = start { msg["start"] = json!(s); }
                ctx.progress(msg);
            }
        }
    }

    fn residual_many(&self, thetas: &[Vec<f64>], start: Option<usize>) -> R<Vec<Vec<f64>>> {
        Ok(thetas.iter().zip(self.raw_many(thetas)?).map(|(th, raw)| {
            self.track(th, self.cost_of(&raw), start);
            self.obs_list().zip(raw.r).flat_map(|(o, r)| match Self::sd_masked(o) {
                Some(sd) if self.objective != "sse" => r.iter().zip(&sd).map(|(a, s)| a / s).collect::<Vec<_>>(),
                _ => r,
            }).collect()
        }).collect())
    }

    fn cost_many(&self, thetas: &[Vec<f64>], start: Option<usize>) -> R<Vec<f64>> {
        Ok(thetas.iter().zip(self.raw_many(thetas)?).map(|(th, raw)| { let c = self.cost_of(&raw); self.track(th, c, start); c }).collect())
    }

    /// (cost, failed) at theta: a point where a simulation failed is never "converged".
    fn checked(&self, theta: &[f64], status: &str) -> R<(f64, String)> {
        let raw = self.raw_many(&[theta.to_vec()])?.remove(0);
        let c = self.cost_of(&raw);
        self.track(theta, c, None);
        Ok((c, if raw.fails > 0 && (status == "converged" || status == "maxiter") { "failed".into() } else { status.into() }))
    }

    /// Residuals divided by their sigma (given sd, else its estimate): the basis of J^T J.
    fn weighted_for_ci(&self, raw: &Raw, p: usize) -> Vec<f64> {
        let pooled = |o: &Obs| o.sd.is_none() || self.objective == "sse";
        let (mut sse_all, mut n_nosd) = (0.0, 0usize);
        for (o, r) in self.obs_list().zip(&raw.r) { if pooled(o) { sse_all += r.iter().map(|x| x * x).sum::<f64>(); n_nosd += r.len(); } }
        self.obs_list().zip(&raw.r).flat_map(|(o, r)| -> Vec<f64> {
            if !pooled(o) { let sd = Self::sd_masked(o).unwrap(); r.iter().zip(&sd).map(|(a, s)| a / s).collect() }
            else if self.objective == "gauss_nll" { let s = (r.iter().map(|x| x * x).sum::<f64>() / r.len().max(1) as f64).sqrt().max(1e-300); r.iter().map(|a| a / s).collect() }
            else { let s = (sse_all / n_nosd.saturating_sub(p).max(1) as f64).sqrt().max(1e-300); r.iter().map(|a| a / s).collect() }
        }).collect()
    }
}

// ---------------------------------------------------------------- optimizers on the problem

fn status_str(s: Status) -> &'static str { match s { Status::Converged => "converged", Status::MaxIter => "maxiter", Status::Failed => "failed" } }

fn sample(prob: &Problem, k: usize, sampler: &str, seed: u64) -> Vec<Vec<f64>> {
    let d = prob.ids.len();
    let mut rng = opt::Rng::new(seed);
    let u = match sampler {
        "sobol" => opt::sobol(k, d, &mut rng),
        "random" => (0..k).map(|_| (0..d).map(|_| rng.uniform()).collect()).collect(),
        _ => opt::lhs(k, d, &mut rng),
    };
    u.into_iter().map(|u| (0..d).map(|j| prob.lo[j] + u[j] * (prob.hi[j] - prob.lo[j])).collect()).collect()
}

/// One local run -> (theta, status, message).
fn local(prob: &Problem, method: &str, x0: &[f64], maxiter: Option<usize>, start: Option<usize>) -> R<(Vec<f64>, String, String)> {
    let res = |t: &[Vec<f64>]| prob.residual_many(t, start);
    let cost = |t: &[Vec<f64>]| prob.cost_many(t, start);
    let o = if method == "lm" { opt::lm(&res, x0, maxiter)? } else { opt::nelder(&cost, x0, &prob.lo, &prob.hi, maxiter)? };
    Ok((o.x, status_str(o.status).into(), o.message))
}

/// Local runs from each point in parallel -> ([(theta, cost, status) or None if cancelled], cancelled).
type Done = (Vec<f64>, f64, String);
fn locals(prob: &Problem, method: &str, pts: &[Vec<f64>], maxiter: Option<usize>, first: usize) -> (Vec<Option<Done>>, bool) {
    let out: Vec<R<Done>> = pts.par_iter().enumerate().map(|(i, x0)| {
        let (th, st, _) = local(prob, method, x0, maxiter, Some(first + i))?;
        let (c, st) = prob.checked(&th, &st)?;
        Ok((th, c, st))
    }).collect();
    let stop = out.iter().any(|r| r.is_err());
    (out.into_iter().map(Result::ok).collect(), stop)
}

/// Hwacha's dual annealing (the engine has none).
fn global(prob: &Problem, seed: u64, maxiter: Option<usize>, start: Option<usize>) -> R<(Vec<f64>, String, String)> {
    let cost = |t: &[Vec<f64>]| prob.cost_many(t, start);
    let it = maxiter.unwrap_or(1000);
    let o = opt::dual_annealing(&cost, &prob.theta0, &prob.lo, &prob.hi, seed, it)?;
    let hit = o.message.to_lowercase().contains("maximum");
    Ok((o.x, if hit { "maxiter" } else if o.status == Status::Failed { "failed" } else { "converged" }.into(), o.message))
}

fn close_count(starts: &[Value], best: f64) -> usize {
    starts.iter().filter(|s| (s["cost"].as_f64().unwrap_or(f64::INFINITY) - best).abs() <= 1e-6 * best.abs().max(1.0)).count()
}

fn best_of(starts: &[Value]) -> usize {
    (0..starts.len()).fold(0, |b, i| if starts[i]["cost"].as_f64().unwrap_or(f64::INFINITY) < starts[b]["cost"].as_f64().unwrap_or(f64::INFINITY) { i } else { b })
}

fn theta_of(s: &Value) -> Vec<f64> { s["estimate"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect() }

/// Fit a validated problem. Returns the calib.fit result without `antimony`.
pub fn run_fit(problem: &Value, source: &str, rr: RoadRunner, ctx: Option<&Ctx>) -> Result<Value, String> {
    let t0 = Instant::now();
    let prob = Problem::new(problem, source, rr, ctx)?;
    let method = problem["method"].as_str().unwrap_or("trf");
    let opt_ = &problem["options"];
    let seed = opt_["seed"].as_f64().unwrap_or(0.0) as u64;
    let maxiter = opt_["maxiter"].as_f64().filter(|m| *m != 0.0).map(|m| m as usize);
    let asked = opt_["local"].as_str().filter(|s| !s.is_empty()).unwrap_or(if prob.objective == "gauss_nll" { "lbfgsb" } else { "trf" }).to_string();
    let nosd = prob.obs_list().any(|o| o.sd.is_none());
    let local_m = if prob.objective == "gauss_nll" && nosd && (asked == "trf" || asked == "lm") { "lbfgsb".to_string() } else { asked.clone() };
    let local_m = local_m.as_str();
    let replaced = if local_m != asked && ["multistart", "hybrid", "ultra"].contains(&method) {
        format!("; local {asked} replaced by lbfgsb (gauss_nll with unknown sd is not a sum of squares)")
    } else { String::new() };
    // everything but lm, nelder and dual_annealing (and multistart with those as its local method) runs on the
    // engine's fitting core; a problem it cannot express is refused with the reason
    if !matches!(method, "lm" | "nelder" | "dual_annealing") && !(method == "multistart" && matches!(local_m, "lm" | "nelder")) {
        if !matches!(local_m, "trf" | "lbfgsb") && matches!(method, "hybrid" | "ultra") {
            return Err(format!("{method}'s local stage runs on the engine: local must be trf or lbfgsb"));
        }
        let mp = nitro::map(&prob, source).map_err(|e| format!("{method} runs on the engine's fitting core, which cannot express this problem: {e}. \
            Hwacha's own lm, nelder and dual_annealing (RoadRunner, finite differences) can fit it"))?;
        let mut r = nitro::run(&prob, &mp, method, local_m, opt_, ctx, t0)?;
        r["message"] = json!(format!("{}{replaced}", r["message"].as_str().unwrap_or("")));
        return Ok(r);
    }
    let mut starts: Vec<Value> = vec![];
    let run = |starts: &mut Vec<Value>| -> R<(Vec<f64>, String, String)> {
        match method {
            "lm" | "nelder" => {
                let (th, st, msg) = local(&prob, method, &prob.theta0, maxiter, None)?;
                let (c, st) = prob.checked(&th, &st)?;
                starts.push(json!({"cost": c, "status": st}));
                Ok((th, st, msg))
            }
            "dual_annealing" => {
                let (th, st, msg) = global(&prob, seed, maxiter, None)?;
                let (c, st) = prob.checked(&th, &st)?;
                starts.push(json!({"cost": c, "status": st}));
                Ok((th, st, msg + " (stochastic global search; global optimality not guaranteed)"))
            }
            _ => { // multistart with local lm or nelder
                let k = (opt_["starts"].as_f64().filter(|s| *s != 0.0).unwrap_or(20.0) as usize).max(1);
                let mut pts = vec![prob.theta0.clone()];
                if k > 1 { pts.extend(sample(&prob, k - 1, opt_["sampler"].as_str().unwrap_or("lhs"), seed)); }
                let (res, stop) = locals(&prob, local_m, &pts, maxiter, 0);
                for (x0, r) in pts.iter().zip(&res) {
                    if let Some((th, c, st)) = r { starts.push(json!({"cost": c, "status": st, "start": x0, "estimate": th})); }
                }
                if stop { return Err(Stop); }
                let b = best_of(starts);
                let bc = starts[b]["cost"].as_f64().unwrap_or(f64::INFINITY);
                Ok((theta_of(&starts[b]), starts[b]["status"].as_str().unwrap().into(),
                    format!("best of {} {local_m} starts ({} reached the same cost); global optimality not guaranteed", starts.len(), close_count(starts, bc))))
            }
        }
    };
    let (theta, status, mut message) = run(&mut starts).unwrap_or_else(|Stop| {
        (prob.best.lock().unwrap().1.clone(), "cancelled".into(), "cancelled; returning best parameters evaluated so far".into())
    });
    message += &replaced;
    prob.live.store(false, Relaxed); // final evaluations are never cancelled
    Ok(summarize(&prob, &theta, status, message, starts, t0.elapsed().as_secs_f64()))
}

fn summarize(prob: &Problem, theta: &[f64], mut status: String, mut message: String, starts: Vec<Value>, runtime: f64) -> Value {
    let stop = |_| unreachable!("not live");
    let raw = prob.raw_many(&[theta.to_vec()]).unwrap_or_else(stop).remove(0);
    let failed_here = raw.fails;
    if failed_here > 0 && (status == "converged" || status == "maxiter") {
        status = "failed".into();
        message += &format!("; {failed_here} experiment simulation(s) fail at the returned estimate, so it is not a valid fit");
    }
    let cost = prob.cost_of(&raw);
    let (n, p) = (prob.n, prob.ids.len());
    let ss = |r: &[f64]| r.iter().map(|x| x * x).sum::<f64>();
    let rmse = (n > 0).then(|| (raw.r.iter().map(|r| ss(r)).sum::<f64>() / n as f64).sqrt());
    // Gaussian log-likelihood for AIC/BIC; an estimated sigma counts as a parameter
    let (mut k, mut nll) = (p, 0.0);
    let ln2pi = std::f64::consts::TAU.ln();
    let pooled = |o: &Obs| o.sd.is_none() || prob.objective == "sse";
    for (o, r) in prob.obs_list().zip(&raw.r) {
        if !pooled(o) { let sd = Problem::sd_masked(o).unwrap(); nll += 0.5 * r.iter().zip(&sd).map(|(a, s)| (a / s).powi(2)).sum::<f64>() + sd.iter().map(|s| s.ln()).sum::<f64>() + 0.5 * r.len() as f64 * ln2pi; }
    }
    let nosd: Vec<&Vec<f64>> = prob.obs_list().zip(&raw.r).filter(|(o, _)| pooled(o)).map(|(_, r)| r).collect();
    if !nosd.is_empty() {
        if prob.objective == "gauss_nll" {
            for r in &nosd { let m = r.len() as f64; nll += 0.5 * m * ((std::f64::consts::TAU * (ss(r) / m).max(1e-300)).ln() + 1.0); k += 1; }
        } else {
            let m: f64 = nosd.iter().map(|r| r.len() as f64).sum();
            nll += 0.5 * m * ((std::f64::consts::TAU * (nosd.iter().map(|r| ss(r)).sum::<f64>() / m).max(1e-300)).ln() + 1.0);
            k += 1;
        }
    }
    let ic = (n > 0).then(|| hwacha_engine::roadrunner_nitro::fit::optimize::information_criteria(-nll, k, n));
    let (aic, bic) = (ic.map(|c| c.0), ic.map(|c| c.2));
    let aicc = ic.map(|c| c.1).filter(|v| v.is_finite());

    // central finite-difference Jacobian of sigma-weighted residuals in scaled space
    let (mut cond, mut ci, mut why): (Option<f64>, Vec<Value>, Option<String>) = (None, vec![Value::Null; p], None);
    let f0 = prob.weighted_for_ci(&raw, p);
    let mut pts = vec![];
    let hs: Vec<f64> = theta.iter().map(|t| 1e-5 * t.abs().max(1.0)).collect();
    for j in 0..p { for s in [1.0, -1.0] { let mut t = theta.to_vec(); t[j] += s * hs[j]; pts.push(t); } }
    let raws = prob.raw_many(&pts).unwrap_or_else(stop);
    let fd_ok = raws.iter().all(|r| r.fails == 0);
    let cols: Vec<Vec<f64>> = (0..p).map(|j| {
        let (a, b) = (prob.weighted_for_ci(&raws[2 * j], p), prob.weighted_for_ci(&raws[2 * j + 1], p));
        a.iter().zip(&b).map(|(x, y)| (x - y) / (2.0 * hs[j])).collect()
    }).collect();
    let jm = nalgebra::DMatrix::from_fn(f0.len(), p, |i, j| cols[j][i]);
    if !jm.iter().all(|v| v.is_finite()) { why = Some("the Jacobian is not finite".into()); }
    else {
        if jm.iter().all(|v| *v == 0.0) { why = Some("the Jacobian is zero (residuals do not change with any parameter)".into()); }
        let jtj = jm.transpose() * &jm;
        let sv = jtj.clone().svd(false, false).singular_values;
        let c = sv.max() / sv.min();
        cond = Some(c);
        if fd_ok && c.is_finite() && c < COND_MAX && n > p {
            match jtj.try_inverse() {
                Some(inv) => for j in 0..p {
                    let se = inv[(j, j)].sqrt();
                    let (mut tl, mut th) = (theta.to_vec(), theta.to_vec());
                    tl[j] -= 1.96 * se;
                    th[j] += 1.96 * se;
                    ci[j] = json!([prob.to_x(&tl)[j], prob.to_x(&th)[j]]);
                },
                None => { cond = None; why = Some("the Jacobian could not be computed (LinAlgError: Singular matrix)".into()); }
            }
        }
    }
    if cond.is_some_and(|c| !c.is_finite()) { cond = None; why = why.or(Some("J^T J is singular (condition number not finite)".into())); }
    let x = prob.to_x(theta);
    let params: Vec<Value> = prob.ids.iter().enumerate().map(|(j, pid)| {
        let span = prob.hi[j] - prob.lo[j];
        json!({"id": pid, "estimate": x[j], "ci95": ci[j], "atBound": theta[j] - prob.lo[j] <= 1e-3 * span || prob.hi[j] - theta[j] <= 1e-3 * span})
    }).collect();
    if failed_here > 0 { message += "; confidence intervals withheld: simulations failed at the estimate"; }
    else if let Some(c) = cond {
        if c >= COND_MAX { message += &format!("; confidence intervals withheld: J^T J is ill-conditioned (cond {} >= {}; parameters not locally identifiable)", fmt_g(c, 3), fmt_g(COND_MAX, 6)); }
        else if !fd_ok { message += "; confidence intervals withheld: simulations failed near the estimate"; }
    } else { message += &format!("; confidence intervals withheld: {}", why.as_deref().unwrap_or("no condition number")); }

    let (mut traj, mut resid) = (Map::new(), Map::new());
    for e in &prob.exps {
        let tmax = *e.t.last().unwrap();
        let grid: Vec<f64> = if tmax > 0.0 {
            let mut g: Vec<f64> = (0..FINE_POINTS).map(|i| tmax * i as f64 / (FINE_POINTS - 1) as f64).chain(e.t.iter().copied()).collect();
            g.sort_by(f64::total_cmp);
            g.dedup();
            g
        } else { e.t.clone() };
        traj.insert(e.id.clone(), match prob.simulate(theta, e, Some(&grid)) {
            Ok(sim) => { let mut m = Map::new(); m.insert("time".into(), json!(grid)); for (o, v) in e.obs.iter().zip(sim) { m.insert(o.id.clone(), json!(v)); } Value::Object(m) }
            Err(ex) => json!({"time": [], "error": ex}),
        });
        let sim = prob.simulate(theta, e, None);
        resid.insert(e.id.clone(), Value::Object(e.obs.iter().enumerate().map(|(i, o)| (o.id.clone(), match &sim {
            Ok(s) => json!((0..o.y.len()).map(|t| if o.mask[t] { json!(s[i][t] - o.y[t]) } else { Value::Null }).collect::<Vec<_>>()),
            Err(_) => json!(vec![Value::Null; o.y.len()]),
        })).collect()));
    }
    let nf = prob.n_failures.load(Relaxed);
    if nf > 0 { message += &format!("; {nf} simulation(s) failed and were penalized"); }
    json!({"status": status, "message": message, "parameters": params, "cost": cost, "rmse": rmse, "aic": aic, "aicc": aicc, "bic": bic,
           "nEvals": prob.n_evals.load(Relaxed), "nFailures": nf, "runtimeSec": runtime, "conditionNumber": cond, "starts": starts,
           "trajectories": traj, "residuals": resid, "nPoints": n, "objective": prob.objective})
}

// ---------------------------------------------------------------- antimony substitution

/// Replace top-level `id = value` assignments (not `:=` rules, not inside comments) with new values;
/// append missing ones before the final `end` (or at the end of a flat model).
pub fn substitute_antimony(src: &str, values: &[(String, f64)]) -> String {
    let comment = regex::Regex::new(r"//|#|/\*").unwrap();
    let end = regex::Regex::new(r"\A\s*end\s*\z").unwrap();
    let res: Vec<(regex::Regex, &String, f64)> = values.iter().map(|(k, v)| (regex::Regex::new(&format!(
        r"\A(\s*(?:(?:const|var|species|compartment|formula|substanceOnly)\s+)*){}(\s*=)(.*)\z", regex::escape(k))).unwrap(), k, *v)).collect();
    let mut done = vec![];
    let (mut out, mut in_block) = (vec![], false);
    for line in src.split('\n') {
        let (mut prefix, mut code, mut cmt) = ("", line, "");
        if in_block {
            let Some(i) = line.find("*/") else { out.push(line.to_string()); continue };
            (prefix, code) = line.split_at(i + 2);
            in_block = false;
        }
        if let Some(m) = comment.find(code) {
            (code, cmt) = code.split_at(m.start());
            if m.as_str() == "/*" && !cmt.contains("*/") { in_block = true; }
        }
        let stmts: Vec<String> = code.split(';').map(|s| {
            let mut s = s.to_string();
            for (re, k, v) in &res {
                if let Some(c) = re.captures(&s.clone()) {
                    let rest = &c[3];
                    if rest.starts_with('=') { continue; } // `==`
                    let tail = &rest[rest.trim_end().len()..];
                    s = format!("{}{k}{} {}{tail}", &c[1], &c[2], fmt_g(*v, 10));
                    if !done.contains(*k) { done.push((*k).clone()); }
                }
            }
            s
        }).collect();
        out.push(format!("{prefix}{}{cmt}", stmts.join(";")));
    }
    let add: Vec<String> = values.iter().filter(|(k, _)| !done.contains(k)).map(|(k, v)| format!("  {k} = {};  // fitted", fmt_g(*v, 10))).collect();
    if !add.is_empty() {
        match (0..out.len()).rev().find(|&i| end.is_match(&out[i])) {
            Some(i) => { out.splice(i..i, add); }
            None => out.extend(add.iter().map(|a| a.trim().to_string())),
        }
    }
    out.join("\n")
}

// ---------------------------------------------------------------- handlers

fn problem_of(payload: &Value) -> Result<&Value, Error> {
    payload.get("problem").filter(|p| p.is_object()).ok_or_else(|| Error::value("payload.problem must be an object"))
}

fn h_validate(ctx: &Ctx, payload: &Value) -> Result<Value, Error> {
    let (errors, warnings) = validate_problem(problem_of(payload)?, &mut ctx.fresh_model()?);
    Ok(json!({"ok": errors.is_empty(), "errors": errors, "warnings": warnings}))
}

pub fn suggest_parameters(rr: &mut RoadRunner) -> Result<Vec<Value>, String> {
    let mut rules = hwacha_engine::assignment_rule_ids(rr);
    rules.extend(rr.rate_rule_ids());
    let mut out = vec![];
    for pid in rr.global_parameter_ids() {
        if rules.contains(&pid) { continue; }
        let v = rr.get_value(&pid)?;
        let g4 = |x: f64| fmt_g(x, 4).parse::<f64>().unwrap(); // rounded: 0.0035, not 0.0034999999
        out.push(if v > 0.0 {
            json!({"id": pid, "value": v, "lower": g4(v / 100.0), "upper": g4(v * 100.0), "scale": "log10", "fit": true, "boundSource": "heuristic"})
        } else { // zero or negative: log scale impossible, a sign-preserving linear box is only a guess
            let w = if v == 0.0 { 1.0 } else { v.abs() * 10.0 };
            json!({"id": pid, "value": v, "lower": v.min(0.0) - if v < 0.0 { w } else { 0.0 }, "upper": v.max(0.0) + if v == 0.0 { w } else { 0.0 },
                   "scale": "lin", "fit": false, "boundSource": "heuristic"})
        });
    }
    Ok(out)
}

fn h_suggest(ctx: &Ctx, _: &Value) -> Result<Value, Error> {
    Ok(json!({"parameters": suggest_parameters(&mut ctx.fresh_model()?)?,
              "note": "Bounds are heuristic (value/100 .. value*100 on log10); replace with prior knowledge where you have it."}))
}

fn h_fit(ctx: &Ctx, payload: &Value) -> Result<Value, Error> {
    let problem = problem_of(payload)?;
    let src = ctx.source().unwrap_or_default(); // snapshot the text with the model
    let mut rr = hwacha_engine::load(&src)?;
    let (errors, _) = validate_problem(problem, &mut rr);
    if !errors.is_empty() { return Err(Error::value(format!("invalid calibration problem: {}", errors.join("; ")))); }
    let mut res = run_fit(problem, &src, rr, Some(ctx))?;
    if res["status"] == "cancelled" { res["cancelled"] = json!(true); }
    let est: Vec<(String, f64)> = res["parameters"].as_array().unwrap().iter().map(|p| (p["id"].as_str().unwrap().to_string(), p["estimate"].as_f64().unwrap())).collect();
    res["antimony"] = json!(substitute_antimony(&src, &est));
    Ok(res)
}

// ---------------------------------------------------------------- calib.script

/// Python repr() of a str: printable characters kept, quote chosen as CPython does.
pub fn py_repr_full(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut o = String::from(q);
    for c in s.chars() {
        match c {
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            '\r' => o += "\\r",
            '\t' => o += "\\t",
            c if c == q => { o.push('\\'); o.push(c); }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => o += &format!("\\x{:02x}", c as u32),
            c if (0x80..0xa0).contains(&(c as u32)) || c == '\u{ad}' => o += &format!("\\x{:02x}", c as u32),
            c if matches!(c as u32, 0x2028 | 0x2029 | 0x200b..=0x200f | 0xfeff) => o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o.push(q);
    o
}

/// Python json.dumps(v) with its defaults (", " / ": " separators, ensure_ascii, float repr).
pub fn py_json(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) if n.is_f64() => { let x = n.as_f64().unwrap(); if x.is_finite() { py_float(x) } else { fmt_g(x, 6) } }
        Value::Number(n) => n.to_string(),
        Value::String(s) => {
            let mut o = String::from('"');
            for c in s.chars() {
                match c {
                    '"' => o += "\\\"", '\\' => o += "\\\\", '\n' => o += "\\n", '\r' => o += "\\r", '\t' => o += "\\t",
                    '\u{8}' => o += "\\b", '\u{c}' => o += "\\f",
                    c if (c as u32) < 0x20 || (c as u32) > 0x7e => { let mut b = [0u16; 2]; for u in c.encode_utf16(&mut b) { o += &format!("\\u{:04x}", u); } }
                    c => o.push(c),
                }
            }
            o + "\""
        }
        Value::Array(a) => format!("[{}]", a.iter().map(py_json).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => format!("{{{}}}", m.iter().map(|(k, v)| format!("{}: {}", py_json(&json!(k)), py_json(v))).collect::<Vec<_>>().join(", ")),
    }
}

/// The text calib.script returned in Python: header, server/features/calibration.py verbatim (frozen
/// copy in src/calibration.py), and a __main__ block with the model and the problem.
pub fn python_script(antimony: &str, problem: &Value) -> String {
    let main = include_str!("script_main.py").replace("{{", "{").replace("}}", "}")
        .replace("{antimony!r}", &py_repr_full(antimony)).replace("{problem!r}", &py_repr_full(&py_json(problem)));
    format!("#!/usr/bin/env python3\n# Standalone reproduction of an Hwacha calibration run.\n# Needs: numpy, scipy, tellurium_nitro. Run: python3 this_file.py\n{}{main}",
            include_str!("calibration.py"))
}

fn h_import_petab(_: &Ctx, payload: &Value) -> Result<Value, Error> {
    nitro::import_petab(payload["path"].as_str().ok_or_else(|| Error::value("payload.path must be the PEtab YAML file"))?).map_err(Error::value)
}

fn h_script(ctx: &Ctx, payload: &Value) -> Result<Value, Error> {
    let m = problem_of(payload)?["method"].as_str().unwrap_or("");
    if m == "pso" || m == "shade" { return Err(Error::value(format!("the Python reproduction (scipy) has no {m}; export the JSON instead"))); }
    Ok(json!({"python": python_script(&ctx.source().unwrap_or_default(), problem_of(payload)?)}))
}
