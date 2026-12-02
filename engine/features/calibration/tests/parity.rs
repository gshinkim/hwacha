//! Parity with the Python handlers (server/features/calibration*.py): tests/fixtures/golden.json was
//! made by the old Python (scratchpad script make.py: calibration handlers on a fake ctx).
//! Data handling is compared exactly; fits by final cost and estimates within a stated tolerance.
//! Three validate texts in golden.json were edited when the engine took over lm (bounded, so no warning) and
//! dual_annealing was removed (no longer suggested or listed).
use hwacha_calibration::handlers;
use hwacha_engine::{serde_json::{self, json, Value}, Ctx, Handler};

fn golden() -> Value { serde_json::from_str(include_str!("fixtures/golden.json")).unwrap() }
fn h(name: &str) -> Handler { handlers().into_iter().find(|x| x.0 == name).unwrap().1 }
fn ctx(src: &Value) -> Ctx { Ctx::for_source(src.as_str().unwrap()).unwrap() }
fn rel(a: f64, b: f64) -> f64 { (a - b).abs() / b.abs().max(1e-300) }

#[test]
fn parse_data_matches_python_exactly() {
    let c = Ctx::for_source("S1 -> ; k1*S1; k1 = 1").unwrap();
    for case in golden()["parseData"].as_array().unwrap() {
        let mut r = h("calib.parseData")(&c, &case["payload"]).unwrap();
        // cells and errors were added after the Python port; every other field must still match
        for k in ["cells", "errors"] { r.as_object_mut().unwrap().remove(k); }
        assert_eq!(r, case["result"], "payload {}", case["payload"]);
    }
}

#[test]
fn suggest_mapping_matches_python_exactly() {
    let g = golden();
    let c = ctx(&g["suggestMapping"]["antimony"]);
    for case in g["suggestMapping"]["cases"].as_array().unwrap() {
        let r = h("calib.suggestMapping")(&c, &case["payload"]).unwrap();
        for (a, b) in r["mappings"].as_array().unwrap().iter().zip(case["result"]["mappings"].as_array().unwrap()) { assert_eq!(a, b); }
    }
}

#[test]
fn suggest_parameters_and_validate_match_python_exactly() {
    let g = golden();
    for case in g["suggestParameters"].as_array().unwrap() {
        assert_eq!(h("calib.suggestParameters")(&ctx(&case["antimony"]), &json!({})).unwrap(), case["result"]);
    }
    let c = ctx(&g["validate"]["antimony"]);
    for case in g["validate"]["cases"].as_array().unwrap() {
        let r = h("calib.validate")(&c, &json!({"problem": case["problem"]})).unwrap();
        assert_eq!(r, case["result"], "problem {}", case["problem"]);
    }
}

/// Tolerances (relative). trf and L-BFGS-B run on the engine's fitting core, whose simulations are more accurate
/// (rtol 1e-8) than the RoadRunner default (1e-6) the Python golden used, so the objective itself moved: cost 1e-5,
/// estimates and intervals 1e-5 (measured: trf cost 2.65e-6, estimates 1.14e-6, interval 9.7e-7; lbfgsb cost
/// 2.55e-7, estimates 1.12e-6, interval 2.6e-6). The golden's lm and nelder cases are skipped: they compared Hwacha's
/// own finite-difference implementations, now replaced by the engine's (tests/fit.rs checks them against trf).
#[test]
fn fits_match_python_within_tolerance() {
    let g = golden();
    let c = ctx(&g["fit"]["antimony"]);
    for case in g["fit"]["cases"].as_array().unwrap().iter().filter(|c| matches!(c["problem"]["method"].as_str(), Some("trf" | "lbfgsb"))) {
        let (p, want) = (&case["problem"], &case["result"]);
        let method = p["method"].as_str().unwrap();
        let r = h("calib.fit")(&c, &json!({"problem": p})).unwrap();
        let (ct, et) = (1e-5, 1e-5);
        let (cr, cw) = (r["cost"].as_f64().unwrap(), want["cost"].as_f64().unwrap());
        println!("{method}: cost rust {cr:.12} python {cw:.12} (rel {:.2e})", rel(cr, cw));
        assert!(rel(cr, cw) < ct, "{method} cost {cr} vs {cw}: {}", r["message"]);
        assert_eq!(r["status"], want["status"], "{}", r["message"]);
        for (a, b) in r["parameters"].as_array().unwrap().iter().zip(want["parameters"].as_array().unwrap()) {
            let (ea, eb) = (a["estimate"].as_f64().unwrap(), b["estimate"].as_f64().unwrap());
            println!("  {} rust {ea:.10} python {eb:.10} (rel {:.2e}) ci {} vs {}", a["id"], rel(ea, eb), a["ci95"], b["ci95"]);
            assert!(rel(ea, eb) < et, "{method} {} {ea} vs {eb}", a["id"]);
            assert_eq!(a["ci95"].is_null(), b["ci95"].is_null());
            if let (Some(x), Some(y)) = (a["ci95"].as_array(), b["ci95"].as_array()) {
                for k in 0..2 { assert!(rel(x[k].as_f64().unwrap(), y[k].as_f64().unwrap()) < et); }
            }
        }
        for k in ["rmse", "aic", "bic", "conditionNumber"] { println!("  {k}: rust {} python {} (rel {:.2e})", r[k], want[k], rel(r[k].as_f64().unwrap(), want[k].as_f64().unwrap())); }
        for k in ["rmse", "aic", "bic"] {
            assert!((r[k].as_f64().unwrap() - want[k].as_f64().unwrap()).abs() < 1e-4 * want[k].as_f64().unwrap().abs().max(1.0), "{k}");
        }
        assert!(rel(r["conditionNumber"].as_f64().unwrap(), want["conditionNumber"].as_f64().unwrap()) < 1e-2);
        assert_eq!(r["nPoints"], want["nPoints"]);
    }
}

/// calib.script: the standalone Python reproduction text, byte for byte.
#[test]
fn script_matches_python_exactly() {
    for case in golden()["script"].as_array().unwrap() {
        let r = h("calib.script")(&ctx(&case["antimony"]), &json!({"problem": case["problem"]})).unwrap();
        let (a, b) = (r["python"].as_str().unwrap(), case["python"].as_str().unwrap());
        if a != b {
            let i = a.chars().zip(b.chars()).position(|(x, y)| x != y).unwrap_or(a.len().min(b.len()));
            panic!("differs at char {i}: rust {:?} python {:?}", a.chars().skip(i.saturating_sub(40)).take(120).collect::<String>(), b.chars().skip(i.saturating_sub(40)).take(120).collect::<String>());
        }
    }
}
