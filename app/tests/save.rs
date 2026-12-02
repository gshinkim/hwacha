//! Project autosave and app settings: what opening, editing and closing write to disk.
use eframe::App;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use hwacha::HwachaApp;
use hwacha_engine::serde_json::{self, Value, json};
use std::path::{Path, PathBuf};

const ANT: &str = "model m()\n  J1: S1 -> S2; k1*S1;\n  S1 = 10; S2 = 0;\n  k1 = 0.3;\nend\n";

/// A data dir holding project `old` (fields `extra` on top), opened at startup, with `settings` on top.
fn dir_with(tag: &str, extra: Value, settings: Value) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("hwacha-save-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("projects")).unwrap();
    let mut p = json!({"id": "old", "name": "Old", "created": 5, "updated": 5, "model": ANT});
    p.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    std::fs::write(dir.join("projects/old.json"), p.to_string()).unwrap();
    let mut s = json!({"last_project": "old"});
    s.as_object_mut().unwrap().extend(settings.as_object().unwrap().clone());
    std::fs::write(dir.join("settings.json"), s.to_string()).unwrap();
    dir
}

fn read(path: &Path) -> Value { serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap() }

fn start(dir: PathBuf) -> Harness<'static, HwachaApp> {
    let app = HwachaApp::new(egui::Context::default(), Some(dir));
    let mut h = Harness::builder().with_size(egui::vec2(1360.0, 900.0)).with_pixels_per_point(1.0).wgpu()
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app);
    h.run_steps(4);
    h
}

fn open_calibrate(h: &mut Harness<'_, HwachaApp>) {
    h.query_all_by_label("Calibrate").min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).unwrap().click();
    h.run_steps(6);
}

/// Opening a project saved before Calibrate existed, or by an older Calibrate, changes nothing on disk.
#[test]
fn opening_old_project_keeps_updated() {
    let dir = dir_with("old", json!({}), json!({}));
    let mut app = HwachaApp::new(egui::Context::default(), Some(dir.clone()));
    app.on_exit(None);
    assert_eq!(read(&dir.join("projects/old.json"))["updated"], 5);
}

/// An edit in Calibrate reaches the project file.
#[test]
fn calibrate_edit_is_saved() {
    let dir = dir_with("caledit", json!({}), json!({}));
    let mut h = start(dir.clone());
    open_calibrate(&mut h);
    h.get_by_label("Max iterations").click();
    h.run_steps(2);
    h.get_by_label("Max iterations").type_text("77");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    h.state_mut().on_exit(None);
    assert_eq!(read(&dir.join("projects/old.json"))["calibration"]["maxiter"], "77");
}

/// Calibrate's splitters open where the settings put them, and the sizes egui settles on are written back.
#[test]
fn splitters_persist_in_settings() {
    let dir = dir_with("split", json!({}), json!({"splitters": {"cal_left": 420.0}}));
    let mut h = start(dir.clone());
    open_calibrate(&mut h);
    let x = |h: &Harness<'_, HwachaApp>, l: &str| h.query_all_by_label(l).map(|n| n.rect().min.x).fold(f32::MAX, f32::min);
    let left = x(&h, "Residuals (model − data)") - x(&h, "Data");
    assert!((left - 420.0).abs() < 30.0, "left panel {left} wide");
    let s = read(&dir.join("settings.json"));
    assert_eq!(s["splitters"]["cal_left"], 420.0, "{s}");
    assert!(s["splitters"]["cal_params"].as_f64().is_some() && s["splitters"]["cal_lower"].as_f64().is_some(), "{s}");
}
