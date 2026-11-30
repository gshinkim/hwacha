//! Model validation: the tool collector (`val.tools`, `val.runAll`) and one `val.<id>.run` per ported tool.
//! Every tool module exports `TOOL` and `run`; a tool shows up only once `TOOL.ported` is true.
pub mod biobit;
pub mod bioproof;
pub mod bioreceipt;
pub mod chronocell;
pub mod common;
pub mod modelmri;
pub mod ratelaws;
pub mod structure;

use hwacha_engine::{Ctx, Error, Handler};
use serde_json::{json, Value};
use std::time::Instant;

pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub question: &'static str,
    pub inputs: &'static [&'static str],
    pub status: &'static str,
    pub ported: bool,
}

/// Every tool, in the Python collector's order (module name), with its handler name and run function.
const ALL: [(&Tool, &str, Handler); 7] = [
    (&biobit::TOOL, "val.biobit.run", biobit::run),
    (&bioproof::TOOL, "val.bioproof.run", bioproof::run),
    (&bioreceipt::TOOL, "val.bioreceipt.run", bioreceipt::run),
    (&chronocell::TOOL, "val.chronocell.run", chronocell::run),
    (&modelmri::TOOL, "val.modelmri.run", modelmri::run),
    (&ratelaws::TOOL, "val.ratelaws.run", ratelaws::run),
    (&structure::TOOL, "val.structure.run", structure::run),
];

fn ported() -> impl Iterator<Item = &'static (&'static Tool, &'static str, Handler)> { ALL.iter().filter(|t| t.0.ported) }

pub fn handlers() -> Vec<(&'static str, Handler)> {
    let mut h: Vec<(&'static str, Handler)> = vec![("val.tools", tools), ("val.runAll", run_all)];
    h.extend(ported().map(|t| (t.1, t.2)));
    h
}

fn tool_json(t: &Tool) -> Value {
    json!({"id": t.id, "name": t.name, "question": t.question, "inputs": t.inputs, "status": t.status})
}

/// `val.tools` without an engine call: the GUI lists tools even while the model does not load.
pub fn tool_list() -> Value { json!({"tools": ported().map(|t| tool_json(t.0)).collect::<Vec<_>>()}) }

pub fn tools(_: &Ctx, _: &Value) -> Result<Value, Error> { Ok(tool_list()) }

fn report(tid: &str, verdict: &str, summary: impl Into<String>, t0: Instant, limitations: &[&str]) -> Value {
    json!({"tool": tid, "verdict": verdict, "summary": summary.into(), "findings": [], "limitations": limitations,
           "runtimeSec": t0.elapsed().as_secs_f64()})
}

/// The UI's data shape {time, series:{id:[..]}, sd?:{id:[..]}} (nulls = missing) as ChronoCell's rows.
fn rows(d: &Value) -> Value {
    let time = d["time"].as_array().cloned().unwrap_or_default();
    let mut out = vec![];
    for (k, ys) in d["series"].as_object().into_iter().flatten() {
        for (i, (t, v)) in time.iter().zip(ys.as_array().into_iter().flatten()).enumerate() {
            if !v.is_null() {
                out.push(json!({"species": k, "time": t, "value": v, "sd": d["sd"][k][i]}));
            }
        }
    }
    Value::Array(out)
}

/// ... and as BioBit's experiments.
fn experiments(d: &Value) -> Value {
    let obs: serde_json::Map<String, Value> = d["series"].as_object().into_iter().flatten()
        .map(|(k, v)| (k.clone(), json!({"expr": k, "values": v, "sd": d["sd"][k]}))).collect();
    json!({"experiments": [{"id": "exp1", "conditions": {}, "time": d["time"], "observables": obs}]})
}

/// Inputs a tool needs that the caller did not give: reported as inconclusive, not as a tool error.
fn missing_input(tid: &str, data: &Value, opts: &Value) -> Option<&'static str> {
    let has_target = opts["target"].as_str().is_some_and(|s| !s.is_empty());
    if tid == "biobit" && !has_target {
        return Some("Needs a target species to forecast (options.biobit.target); none was given.");
    }
    let any_sd = data["sd"].as_object().into_iter().flatten()
        .any(|(_, col)| col.as_array().into_iter().flatten().any(|v| !v.is_null()));
    if tid == "chronocell" && truthy(data) && !any_sd {
        return Some("Needs a measurement sd for every value (e.g. an S1_sd column); none was given.");
    }
    None
}

fn truthy(v: &Value) -> bool {
    match v { Value::Null => false, Value::Object(m) => !m.is_empty(), Value::Array(a) => !a.is_empty(), _ => true }
}

pub fn run_all(ctx: &Ctx, payload: &Value) -> Result<Value, Error> {
    let ids: Vec<String> = match payload["tools"].as_array().filter(|a| !a.is_empty()) {
        Some(a) => a.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), String::from)).collect(),
        None => ported().map(|t| t.0.id.to_string()).collect(),
    };
    let data = &payload["data"];
    let mut reports = vec![];
    // ponytail: sequential; tools share ctx and some use the shared model. Thread pool if runAll gets slow.
    for (i, tid) in ids.iter().enumerate() {
        let t0 = Instant::now();
        if ctx.cancelled() {
            return Ok(json!({"reports": reports, "cancelled": true}));
        }
        ctx.progress(json!({"tool": tid, "done": i, "total": ids.len()}));
        let opts = &payload["options"][tid.as_str()];
        let Some(&(tool, _, run)) = ported().find(|t| t.0.id == tid) else {
            reports.push(report(tid, "error", format!("No validation tool '{tid}' is installed."), t0, &[]));
            continue;
        };
        if tool.inputs.contains(&"data") && !truthy(data) {
            reports.push(report(tid, "inconclusive", "Needs experimental data; none was given.", t0,
                                &["Choose a data file in the Data box to run this tool."]));
        } else if let Some(why) = missing_input(tid, data, opts) {
            reports.push(report(tid, "inconclusive", why, t0, &["Not run: a required input was not supplied."]));
        } else {
            let d = match tid.as_str() {
                "chronocell" if truthy(data) => rows(data),
                "biobit" if truthy(data) => experiments(data),
                _ => data.clone(),
            };
            let mut p = opts.as_object().cloned().unwrap_or_default();
            p.insert("data".into(), d);
            // one broken tool must not hide the others' results
            reports.push(run(ctx, &Value::Object(p)).unwrap_or_else(|e| report(tid, "error", e.to_string(), t0, &[])));
        }
    }
    ctx.progress(json!({"done": ids.len(), "total": ids.len()}));
    Ok(json!({"reports": reports}))
}
