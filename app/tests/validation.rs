//! The Validate workspace end to end: real engine, real panel, wgpu snapshots in both themes.
//! `UPDATE_SNAPSHOTS=true cargo test --test validation` rewrites tests/snapshots/validation_*.png.
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, SnapshotOptions};
use hwacha::HwachaApp;

/// Km and Vmax transposed in J1 (rate-law S007); kunused is never used (structure note).
const MODEL: &str = "J1: S -> P; Km*S/(Vmax + S)\nJ2: P -> ; k*P\nS = 10; P = 0; Vmax = 2; Km = 0.5; k = 0.1; kunused = 1\n";

fn steps_until(h: &mut Harness<'_, HwachaApp>, what: &str, done: impl Fn(&Harness<'_, HwachaApp>) -> bool) {
    for _ in 0..3000 {
        h.step();
        if done(h) { h.run_steps(4); return; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

fn validate_panel(light: bool) {
    let t = if light { "light" } else { "dark" };
    let n = hwacha_validation::tool_list()["tools"].as_array().unwrap().len();
    let run_all = format!("Run all {n} tool{}", if n == 1 { "" } else { "s" });
    {
        let dir = std::env::temp_dir().join(format!("hwacha-val-{t}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = HwachaApp::new(egui::Context::default(), Some(dir));
        app.set_light(light);
        let mut h = Harness::builder().with_size(egui::vec2(1360.0, 860.0)).with_pixels_per_point(1.0).wgpu()
            .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app);
        steps_until(&mut h, "start", |h| h.query_by_label("View").is_some());
        h.state_mut().set_editor_text(MODEL);
        // the toolbar entry (topmost "Validate"): tools on the left, the report in its tab on the right
        h.query_all_by_label("Validate").min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).unwrap().click();
        steps_until(&mut h, "the tool list", |h| h.query_by_label(&run_all).is_some());
        assert!(h.query_by_label("Check rate laws").is_some() && h.query_by_label("Structural checks").is_some());
        h.get_by_label(&run_all).click();
        steps_until(&mut h, "the run", |h| h.query_by_label("Export JSON").is_some());
        // the most severe report (the rate-law fail) opens by itself
        h.snapshot_options(&format!("validation_{t}"), &SnapshotOptions::new().max_failed_pixels(400));
        assert!(h.query_by_label_contains("S007: the rate law has the right shape").is_some(), "rate-law transposition reported");
        assert!(h.query_by_label("Limitations").is_some());
    }
}

#[test]
fn validate_panel_dark() { validate_panel(false) }

#[test]
fn validate_panel_light() { validate_panel(true) }
