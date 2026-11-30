//! Parity with Python laya 0.3.20 on CPU fp32 (`tests/fixture.json`, made by running `Agent(...).predict` on
//! skill_router.py-shaped inputs). Needs the real checkpoint; skipped with a reason when it is absent.
use std::time::Instant;

#[test]
fn matches_python_laya() {
    let ck = hwacha_layla::home().join("checkpoint");
    let gaps = hwacha_layla::missing(&hwacha_layla::home());
    if !gaps.is_empty() {
        eprintln!("SKIPPED: Layla checkpoint not installed (missing {})", gaps.join(", "));
        return;
    }
    let t = Instant::now();
    let layla = hwacha_layla::Layla::load(&ck).unwrap();
    eprintln!("cold load {:?}", t.elapsed());
    let fixture: Vec<serde_json::Value> = serde_json::from_str(include_str!("fixture.json")).unwrap();
    assert!(fixture.len() >= 12);
    let (mut worst, mut agree, mut n) = (0f64, 0, 0);
    for case in &fixture {
        let t = Instant::now();
        let got = layla.predict(&case["state"], &case["questions"]).unwrap();
        let ms = t.elapsed().as_millis();
        let want = case["expected"].as_object().unwrap();
        assert_eq!(got.len(), want.len());
        let decide = |p: f64| (p >= 0.85, p >= 0.5);
        for (k, w) in want {
            let (g, w) = (got[k], w.as_f64().unwrap());
            worst = worst.max((g - w).abs());
            assert!((g - w).abs() <= 1e-3, "{k}: rust {g} python {w} for {}", case["state"]);
            assert_eq!(decide(g), decide(w), "{k}: decision differs");
        }
        agree += 1;
        n += 1;
        eprintln!("{ms:>5} ms  {:?}", got);
    }
    eprintln!("max |rust - python| = {worst:.5}; decisions identical on {agree}/{n} fixtures");
}
