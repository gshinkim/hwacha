//! The Calibrate workspace end to end: paste data, accept the suggested mapping and parameters,
//! run a fit on the real engine, read the results, apply them through the proposal review.
//! wgpu snapshots of the FMX layout (Data tab, Results tab) in both themes.
//! `UPDATE_SNAPSHOTS=true cargo test --test calibration` rewrites tests/snapshots/calibration_*.png.
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, SnapshotOptions};
use hwacha::HwachaApp;

const ANT: &str = "model m()\n  J1: S1 -> S2; k1*S1;\n  J2: S2 -> ; k2*S2;\n  S1 = 10; S2 = 0;\n  k1 = 0.3;\n  k2 = 0.1;\nend\n";

/// Noise-free data from the same model with k1 = 0.5, k2 = 0.2.
fn data() -> String {
    let t = [0.0, 1.0, 2.0, 4.0, 6.0, 8.0, 10.0, 15.0];
    let mut rr = hwacha_engine::load(ANT).unwrap();
    // at the engine fit's accuracy (rtol 1e-8); RoadRunner's default 1e-6 leaves ~1e-6 error in the recovered k1
    rr.integrator_mut().set("relative_tolerance", hwacha_engine::roadrunner_nitro::rr::Value::Double(1e-10)).unwrap();
    rr.set_value("k1", 0.5).unwrap();
    rr.set_value("k2", 0.2).unwrap();
    rr.set_selections(&["time".into(), "[S1]".into(), "[S2]".into()]).unwrap();
    rr.times = Some(t.to_vec());
    let m = rr.simulate().unwrap();
    let mut s = String::from("time,S1 (uM),S2 (uM)\n");
    for i in 0..m.nr { s += &format!("{},{},{}\n", m.get(i, 0), m.get(i, 1), m.get(i, 2)); }
    s
}

fn steps_until(h: &mut Harness<'_, HwachaApp>, what: &str, done: impl Fn(&Harness<'_, HwachaApp>) -> bool) {
    for _ in 0..3000 {
        h.step();
        if done(h) { h.run_steps(4); return; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

/// The pointer leaves the window, so no cursor or hover is baked into a snapshot.
fn away(h: &mut Harness<'_, HwachaApp>) { h.event(egui::Event::PointerGone); h.run_steps(3); }

/// Wide tables are not controls: a table's last column header sits in the output, right of the Model pane, inside the window.
fn in_output(h: &Harness<'_, HwachaApp>, header: &str) {
    let m = h.query_all_by_label("Model").find(|n| (75.0..130.0).contains(&n.rect().min.y)).expect("Model tab").rect();
    let r = h.get_by_label(header).rect();
    assert!(r.min.x > m.min.x + 320.0 && r.max.x <= h.ctx.content_rect().max.x - 8.0, "{header} column at {r:?} is not in the output (Model tab {m:?})");
}

/// Paste data, fit, apply. `snap`: take the Data and Results snapshots.
fn fit(light: bool, snap: bool) -> Harness<'static, HwachaApp> {
    let t = if light { "light" } else { "dark" };
    let dir = std::env::temp_dir().join(format!("hwacha-cal-{t}-{snap}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = HwachaApp::new(egui::Context::default(), Some(dir));
    app.set_light(light);
    let mut h = Harness::builder().with_size(egui::vec2(1360.0, 900.0)).with_pixels_per_point(1.0).wgpu()
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app);
    let shot = |h: &mut Harness<'_, HwachaApp>, name: &str| if snap { away(h); h.snapshot_options(&format!("calibration_{name}_{t}"), &SnapshotOptions::new().max_failed_pixels(400)) };
    steps_until(&mut h, "start", |h| h.query_by_label("View").is_some());
    h.state_mut().set_editor_text(ANT);
    // the toolbar entry (topmost "Calibrate"): FMX's panels in its tab, beside a narrow Model pane
    h.query_all_by_label("Calibrate").min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).unwrap().click();
    h.run_steps(4);
    h.get_by_label("Paste…").click();
    h.run_steps(3);
    h.query_all_by_label("Table").last().unwrap().click();
    h.run_steps(2);
    h.query_all_by_label("Table").last().unwrap().type_text(&data());
    h.run_steps(2);
    h.get_by_label("Add as experiment").click();
    steps_until(&mut h, "parse and mapping", |h| h.query_by_label_contains("(2 mapped)").is_some());
    assert_eq!(h.query_all_by_label("high 95%").count(), 2, "both columns map with high confidence");
    in_output(&h, "Missing");
    // the parameter grid sits under the Data tab: validation runs without leaving it
    steps_until(&mut h, "suggested parameters and validation", |h| h.query_by_label("Problem is valid.").is_some());
    in_output(&h, "Bounds");
    shot(&mut h, "data");
    // Run stays disabled until the engine has validated the problem: click until it starts
    for _ in 0..1000 {
        h.step();
        // once it runs, Stop takes Run's place: a second click there would cancel the fit
        if h.query_by_label("Export JSON").is_some() || h.query_by_label("Stop").is_some() { break; }
        // Calibrate's Run button, not the menu bar's Run menu (gone while the fit runs)
        let run = h.query_all_by_label("Run").find(|n| n.rect().min.y > 200.0).map(|r| r.click()).is_some();
        if run { h.run_steps(2); }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // a finished fit opens the Results tab
    steps_until(&mut h, "the fit", |h| h.query_by_label("Export JSON").is_some());
    assert!(h.query_by_label("0.5").is_some() && h.query_by_label("0.2").is_some(), "recovers k1 = 0.5 and k2 = 0.2");
    assert!(h.query_all_by_label("Converged").next().is_some());
    shot(&mut h, "results");

    // Apply goes through the shell's proposal review; the editor changes only on Apply.
    h.get_by_label("Apply to model…").click();
    h.run_steps(4);
    assert!(!h.state().editor_text().contains("k1 = 0.5"));
    h.get_by_label("Apply to model").click();
    h.run_steps(4);
    // the engine fit stops within its tolerances (~1e-8 relative), so compare values, not text
    let mut rr = hwacha_engine::load(h.state().editor_text()).unwrap();
    assert!((rr.get_value("k1").unwrap() - 0.5).abs() < 1e-6 && (rr.get_value("k2").unwrap() - 0.2).abs() < 1e-6, "{}", h.state().editor_text());
    h
}

#[test]
fn calibrate_dark() { fit(false, true); }

#[test]
fn calibrate_light() { fit(true, true); }

/// The applied fit is the fit's own model; any other edit marks the result stale.
#[test]
fn model_change_marks_stale() {
    let mut h = fit(false, false);
    assert!(h.query_by_label("Model changed since this fit").is_none(), "applying the fit's own values is not a change");
    let text = format!("{}\n// edited\n", h.state().editor_text());
    h.state_mut().set_editor_text(&text);
    h.run_steps(3);
    assert!(h.query_by_label("Model changed since this fit").is_some());
}

/// FMX's layout: Data/Results tabs over the parameter grid and Run on the left, the plots on the right.
fn layout(light: bool) -> egui_kittest::SnapshotResults {
    let t = if light { "light" } else { "dark" };
    let dir = std::env::temp_dir().join(format!("hwacha-cal-layout-{t}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = HwachaApp::new(egui::Context::default(), Some(dir));
    app.set_light(light);
    let mut h = Harness::builder().with_size(egui::vec2(1360.0, 900.0)).with_pixels_per_point(1.0).wgpu()
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app);
    steps_until(&mut h, "start", |h| h.query_by_label("View").is_some());
    h.query_all_by_label("Calibrate").min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).unwrap().click();
    steps_until(&mut h, "suggested parameters", |h| h.query_by_label("k1").is_some());
    for l in ["Data", "Results", "Parameters", "Run"] { assert!(h.query_all_by_label(l).next().is_some(), "{l} is missing"); }
    for l in ["Step 1", "Balanced"] { assert!(h.query_all_by_label_contains(l).next().is_none(), "{l} is still shown"); }
    away(&mut h);
    h.snapshot_options(&format!("calibrate_layout_{t}"), &SnapshotOptions::new().max_failed_pixels(400));
    h.take_snapshot_results()
}

#[test]
fn calibrate_fmx_layout() {
    // two harnesses in one test: one set of snapshot results
    let mut r = layout(false);
    r.extend(layout(true));
}
