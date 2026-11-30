//! Parity with the old Python server: golden Reports in tests/golden/python.json were produced by
//! server/features/val_ratelaws.py and val_structure.py (scratchpad golden.py) on the same models.
//! Compared field by field: verdict, summary, findings (severity, where, message, evidence), limitations,
//! associations; numbers within a relative tolerance (1e-9 rate laws, 1e-4 structure, which simulates).
use hwacha_engine::{serde_json::{self, json, Value}, Ctx};
use hwacha_validation::{ratelaws, structure};
use std::path::Path;

fn same(a: &Value, b: &Value, tol: f64, path: &str, diffs: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            if (x - y).abs() > tol * x.abs().max(y.abs()) + 1e-12 { diffs.push(format!("{path}: {x} vs {y}")); }
        }
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                if ["runtimeSec", "userDir", "registry"].contains(&k.as_str()) { continue; }
                same(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), tol, &format!("{path}.{k}"), diffs);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() { same(p, q, tol, &format!("{path}[{i}]"), diffs); }
        }
        _ if a != b => diffs.push(format!("{path}: {a} vs {b}")),
        _ => {}
    }
}

#[test]
fn parity_with_python() {
    // one deliberate wording change: there is no server any more
    let gold: Value = serde_json::from_str(&include_str!("golden/python.json").replace("the server is not told", "the checker is not told")).unwrap();
    let mut failed = vec![];
    for (tool, tol) in [("ratelaws", 1e-9), ("structure", 1e-4)] {
        for (name, case) in gold[tool].as_object().unwrap() {
            let ctx = Ctx::for_source(case["source"].as_str().unwrap()).unwrap();
            let rep = if tool == "ratelaws" { ratelaws::run_with(&ctx, &case["payload"], Path::new("/nonexistent")) }
                      else { structure::run(&ctx, &case["payload"]) }.unwrap();
            let mut diffs = vec![];
            same(&rep, &case["report"], tol, "", &mut diffs);
            println!("{tool}/{name}: {} {}", rep["verdict"], if diffs.is_empty() { "OK".into() } else { format!("{} diffs", diffs.len()) });
            for d in &diffs { println!("    {d}"); }
            if !diffs.is_empty() { failed.push(format!("{tool}/{name}")); }
        }
    }
    assert!(failed.is_empty(), "parity failures: {failed:?}");
}

/// tests/test_val_ratelaws.py section 1 and 10: the registry and the user layer.
#[test]
fn registry_and_user_layer() {
    let (laws, rejected) = ratelaws::load_registry(Path::new("/nonexistent"));
    assert_eq!((laws.len(), rejected.len()), (18, 0), "{rejected:?}");
    let d = std::env::temp_dir().join(format!("hwacha-ratelaws-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let mut mm: Value = serde_json::from_str(include_str!("../ratelaws/michaelis_menten_irrev.json")).unwrap();
    let mut bad = mm.clone();
    bad["id"] = json!("bad_mm");
    bad["invariants"] = json!([{"type": "value_at", "point": {"S": "Km"}, "equals": "Vm/3"}]);
    std::fs::write(d.join("bad.json"), bad.to_string()).unwrap();
    mm["name"] = json!("My MM");
    std::fs::write(d.join("mm.json"), mm.to_string()).unwrap();
    std::fs::write(d.join("broken.json"), "{not json").unwrap();
    let (laws, rejected) = ratelaws::load_registry(&d);
    std::fs::remove_dir_all(&d).ok();
    let mut codes: Vec<&str> = rejected.iter().map(|r| r["code"].as_str().unwrap()).collect();
    codes.sort();
    assert_eq!(codes, ["R001", "R015"], "{rejected:?}");
    let l = laws.iter().find(|l| l.id() == "michaelis_menten_irrev").unwrap();
    assert_eq!((l.spec["name"].as_str(), l.layer), (Some("My MM"), "user"));
}
