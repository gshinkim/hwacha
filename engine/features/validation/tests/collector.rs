//! Port of server/tests/test_validation.py: structural checks and the val.* collector.
use hwacha_engine::{serde_json::{json, Value}, Ctx, Registry, Session};
use std::sync::{Arc, Mutex};

const MODEL: &str = "
J1: S1 -> S2; k1*S1
J2: S2 -> ; k2*S2
J3: X -> S3; k3*S4
J4: Z -> W; kz*Z
J5: A -> B; -kn
S1=10; S2=0; S3=0; S4=0; X=1; Z=0; W=0; A=1; B=0
k1=0.1; k2=0.2; k3=1; kz=1; kn=1; kunused=5
";

#[test]
fn collector() {
    let reg = Registry::new(vec![hwacha_validation::handlers()]);
    let events = Arc::new(Mutex::new(vec![]));
    let mut s = Session::new();
    s.model(Some(MODEL)).unwrap();
    let ev = events.clone();
    let ctx = Ctx::new(Arc::new(Mutex::new(s)), move |d| ev.lock().unwrap().push(d), Arc::default());

    let r = reg.call("val.structure.run", &ctx, &json!({"timeEnd": 10})).unwrap();
    let place = |sev: &str, w: &str| r["findings"].as_array().unwrap().iter().any(|f| f["severity"] == sev && f["where"] == w);
    assert!(place("info", "species S1") && place("warning", "species S3") && place("warning", "species W"));
    assert!(place("warning", "reaction J4") && place("info", "parameter kunused") && !place("info", "parameter k1"));
    assert!(place("error", "species B") && r["verdict"] == "fail");

    let tools = reg.call("val.tools", &ctx, &json!({})).unwrap()["tools"].as_array().unwrap().clone();
    assert!(tools.iter().any(|t| t["id"] == "structure") && tools.iter().any(|t| t["id"] == "ratelaws"));
    let out = reg.call("val.runAll", &ctx, &json!({"tools": ["structure", "nope"]})).unwrap();
    let verdicts: Vec<&Value> = out["reports"].as_array().unwrap().iter().map(|x| &x["verdict"]).collect();
    assert_eq!(verdicts, [&json!("fail"), &json!("error")]);
    assert_eq!(events.lock().unwrap().last().unwrap(), &json!({"done": 2, "total": 2}));
    let every = reg.call("val.runAll", &ctx, &json!({})).unwrap()["reports"].as_array().unwrap().len();
    assert_eq!(every, tools.len());

    let data = json!({"time": [0, 1, 2, 3, 4, 5, 6, 7], "series": {"S1": [10, 9, 8.2, 7.4, 6.7, 6.1, 5.5, null]}, "sd": {"S1": vec![0.1; 8]}});
    let with = reg.call("val.runAll", &ctx, &json!({"data": data})).unwrap();
    for x in with["reports"].as_array().unwrap() {
        assert!(["pass", "fail", "inconclusive", "error"].contains(&x["verdict"].as_str().unwrap()), "{x}");
    }
}
