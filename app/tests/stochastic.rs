//! Stochastic tab's engine path: ensemble mean tracks the ODE, sd > 0, progress reaches the total,
//! and a fixed seed repeats the same single trajectory.
use hwacha::workspaces::stochastic::{request, run, series};
use hwacha_engine::{Ctx, Session, TimeCourseRequest};
use std::sync::{Arc, Mutex};

/// Immigration-death: d[S1]/dt = 10 - 0.1 S1, so S1(t) = 100 (1 - e^(-t/10)), Poisson at every t.
const MODEL: &str = "J1: -> S1; k1\nJ2: S1 -> ; k2*S1\nk1 = 10; k2 = 0.1; S1 = 0\n";

#[test]
fn ensemble_mean_matches_ode_and_seed_repeats() {
    let seen = Arc::new(Mutex::new(vec![]));
    let s2 = seen.clone();
    let mut session = Session::new();
    session.model(Some(MODEL)).unwrap();
    let ctx = Ctx::new(Arc::new(Mutex::new(session)), move |v| s2.lock().unwrap().push(v), Arc::default());

    let tc = run(&ctx, MODEL, request(0.0, 20.0, 21, 200, 7)).unwrap();
    assert_eq!(tc.column_names, ["time", "S1", "S1 + sd", "S1 - sd"]);
    assert_eq!(tc.replicates, Some(200));
    let last = seen.lock().unwrap().last().cloned().unwrap();
    assert_eq!((last["done"].as_u64(), last["total"].as_u64()), (Some(200), Some(200)));

    let ode = Session::new().time_course(Some(MODEL), &TimeCourseRequest { start_time: 0.0, end_time: 20.0, number_of_points: 21,
        selection_list: vec!["S1".into()], ..Default::default() }, &Default::default()).unwrap();
    for (r, o) in tc.rows.iter().zip(&ode.rows).skip(5) {
        let (mean, sd, det) = (r[1], r[2] - r[1], o[1]);
        assert!((mean - det).abs() < 0.05 * det + 1.0, "t={}: mean {mean} vs ODE {det}", r[0]);
        assert!(sd > 0.0, "t={}: sd {sd}", r[0]);
    }
    // plot toggles (#29): sd band off leaves the mean, an unticked species leaves nothing
    assert_eq!(series(&tc, &[], true).len(), 3);
    assert_eq!(series(&tc, &[], false).iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["S1"]);
    assert!(series(&tc, &["S1".into()], true).is_empty());

    let a = run(&ctx, MODEL, request(0.0, 20.0, 21, 1, 42)).unwrap();
    let b = run(&ctx, MODEL, request(0.0, 20.0, 21, 1, 42)).unwrap();
    let c = run(&ctx, MODEL, request(0.0, 20.0, 21, 1, 43)).unwrap();
    assert_eq!(a.column_names, ["time", "S1"]);
    assert_eq!(a.rows, b.rows);
    assert_ne!(a.rows, c.rows);
}
