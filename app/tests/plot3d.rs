//! The 3D results view: real engine data, rotate, snapshots in both themes.
//! Snapshots: `UPDATE_SNAPSHOTS=true cargo test --test plot3d`.
use egui_kittest::{Harness, SnapshotOptions, kittest::Queryable};
use hwacha::plot3d::{View, geometry, project};
use hwacha::{HwachaApp, Tab, Task};

fn harness(tag: &str, light: bool) -> Harness<'static, HwachaApp> {
    let dir = std::env::temp_dir().join(format!("hwacha-3d-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = HwachaApp::new(egui::Context::default(), Some(dir));
    app.set_light(light);
    Harness::builder().with_size(egui::vec2(1360.0, 860.0)).with_pixels_per_point(1.0).wgpu()
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app)
}

fn settle(h: &mut Harness<'_, HwachaApp>) {
    for _ in 0..600 {
        h.step();
        if !h.state_mut().is_busy() { break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(4);
    assert!(!h.state_mut().is_busy(), "engine work did not finish");
}

/// Step until the 3D geometry stops moving (the dock settles its layout over a few frames).
fn still(h: &mut Harness<'_, HwachaApp>, which: &str) -> Vec<egui::Pos2> {
    for _ in 0..120 {
        let a = geometry(&h.ctx, which);
        h.step();
        let b = geometry(&h.ctx, which);
        if a == b && !b.is_empty() { return b; }
    }
    panic!("{which}: the 3D view never stopped moving (the window layout keeps changing)");
}

/// Open the 3D switch, check geometry, drag to rotate and check the projection moved.
fn open_and_rotate(h: &mut Harness<'_, HwachaApp>, which: &str) {
    // lines: the 3D dock tab; bars: the "3D" half of Steady State's switch (drawn after the tab strip)
    h.query_all_by_label("3D").last().unwrap().click();
    let before = still(h, which);
    assert!(before.len() > 8, "{which}: no geometry");
    let c = h.get_by_label("3D view").rect().center();
    h.drag_at(c);
    for i in 1..=6 { h.hover_at(c + egui::vec2(12.0 * i as f32, 4.0 * i as f32)); h.step(); }
    h.drop_at(c + egui::vec2(72.0, 24.0));
    let after = still(h, which);
    assert_eq!(before.len(), after.len());
    assert!(before.iter().zip(&after).any(|(a, b)| a.distance(*b) > 5.0), "{which}: rotation did not change the projection");
    // back to the starting view for a stable snapshot
    h.get_by_label("Reset view").click();
    let back = still(h, which);
    let worst = before.iter().zip(&back).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
    assert!(back.len() == before.len() && worst < 0.5, "{which}: Reset view is off by {worst} px");
    // hover the front-most geometry so the snapshot shows the readout
    let n = back.len();
    let p = back[n - 4..].iter().fold(egui::Pos2::ZERO, |a, p| a + p.to_vec2() / 4.0);
    h.hover_at(p);
    h.run_steps(2);
}

fn lines(light: bool, name: &str) {
    let mut h = harness(name, light);
    settle(&mut h);
    h.state_mut().load_example("Simple Three Step Pathway");
    settle(&mut h);
    h.state_mut().run_task(Task::Scan);
    settle(&mut h);
    assert_eq!(h.state().run_error(), None);
    h.state_mut().show_tab(Tab::Plot3d);
    h.state_mut().hide_run_time();
    h.run_steps(3);
    open_and_rotate(&mut h, "lines");
    h.snapshot_options(name, &SnapshotOptions::new().max_failed_pixels(400));
}

fn bars(light: bool, name: &str) {
    let mut h = harness(name, light);
    settle(&mut h);
    h.state_mut().load_example("Simple Three Step Pathway");
    settle(&mut h);
    h.state_mut().run_task(Task::Steady);
    settle(&mut h);
    h.state_mut().hide_run_time();
    h.run_steps(3);
    open_and_rotate(&mut h, "bars");
    h.snapshot_options(name, &SnapshotOptions::new().max_failed_pixels(400));
    // every matrix draws bars; Autoscale Z off shows the Z limits
    for m in ["Flux CC", "Elasticities", "Jacobian"] {
        h.get_by_label(m).click();
        assert!(!still(&mut h, "bars").is_empty(), "{m}: no bars");
    }
    h.get_by_label("Autoscale Z").click();
    h.run_steps(2);
    h.get_by_label("Z Minimum");
}

#[test]
fn scan_lines_dark() { lines(false, "plot3d_scan_dark"); }
#[test]
fn scan_lines_light() { lines(true, "plot3d_scan_light"); }
#[test]
fn steady_bars_dark() { bars(false, "plot3d_bars_dark"); }
#[test]
fn steady_bars_light() { bars(true, "plot3d_bars_light"); }

#[test]
fn projection_math() {
    let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
    let flat = View { yaw: 0.0, pitch: 0.0, zoom: 1.0 };
    assert!(close(project([1.0, 2.0, 3.0], &flat), [1.0, 3.0, 2.0]));
    // a quarter turn sends +x straight away from the viewer
    let q = View { yaw: std::f32::consts::FRAC_PI_2, ..flat };
    assert!(close(project([1.0, 0.0, 0.0], &q), [0.0, 0.0, 1.0]));
    // looking straight down: the top is nearest, a far point appears high
    let down = View { pitch: std::f32::consts::FRAC_PI_2, ..flat };
    assert!(close(project([0.0, 0.0, 1.0], &down), [0.0, 0.0, -1.0]));
    assert!(close(project([0.0, 1.0, 0.0], &down), [0.0, 1.0, 0.0]));
}
