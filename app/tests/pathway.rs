//! Pathway tab, headless: PathwayDesigner embedded, a bundled example dark and light, an SBML
//! import's stored drawing, and one edit made in PathwayDesigner (add a species) that reaches the
//! model only through "Apply to model" and the diff, then loads in the engine and simulates.
//! Glyph positions of imported SBML drawings: engine/features/pathway/tests/parity.rs.
//! Snapshots: `UPDATE_SNAPSHOTS=true cargo test --test pathway` rewrites tests/snapshots/pathway_*.png.
use egui_kittest::{Harness, SnapshotOptions, kittest::Queryable};
use hwacha::HwachaApp;

const EXAMPLE: &str = "Jana Wolf Glycolytic Model";

/// Antimony of the Render fixture (server/tests/data/render-l3v1.xml) with its stored drawing.
fn imported() -> String {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../engine/features/pathway/tests/golden/models.json");
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    v["render_l3v1"].as_str().unwrap().to_string()
}

fn harness(tag: &str, light: bool) -> Harness<'static, HwachaApp> {
    let dir = std::env::temp_dir().join(format!("hwacha-pathway-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = HwachaApp::new(egui::Context::default(), Some(dir));
    app.set_light(light);
    Harness::builder().with_size(egui::vec2(2200.0, 900.0)).with_pixels_per_point(1.0).wgpu()
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app)
}

/// Step until `done` holds (engine work and layout run over frames), at most ~6 s.
fn wait(h: &mut Harness<'_, HwachaApp>, mut done: impl FnMut(&mut Harness<'_, HwachaApp>) -> bool) {
    for _ in 0..300 {
        h.step();
        if done(h) { break }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(4);
}

fn open_tab(h: &mut Harness<'_, HwachaApp>) {
    wait(h, |h| !h.state_mut().is_busy());
    h.get_by_label("Pathway").click();
    wait(h, |h| h.query_by_label("Diagram matches the model").is_some());
    h.remove_cursor();
    h.run_steps(8);
}

fn example(h: &mut Harness<'_, HwachaApp>) {
    wait(h, |h| !h.state_mut().is_busy());
    h.state_mut().load_example(EXAMPLE);
    open_tab(h);
}

fn shot(light: bool, name: &str, model: Option<&str>) {
    let mut h = harness(name, light);
    match model {
        Some(m) => { wait(&mut h, |h| !h.state_mut().is_busy()); h.state_mut().set_editor_text(m); open_tab(&mut h) }
        None => example(&mut h),
    }
    assert!(h.query_by_label("Diagram matches the model").is_some(), "{name}: PathwayDesigner did not open the model");
    h.snapshot_options(name, &SnapshotOptions::new().max_failed_pixels(400));
}

#[test]
fn example_dark() { shot(false, "pathway_example_dark", None); }
#[test]
fn example_light() { shot(true, "pathway_example_light", None); }
#[test]
fn imported_drawing_light() { shot(true, "pathway_sbml_light", Some(&imported())); }

#[test]
fn add_species_then_apply() {
    let mut h = harness("edit", false);
    example(&mut h);
    let before = h.state().editor_text().to_string();
    h.get_by_label("Species").click();
    h.run_steps(2);
    // An empty spot of the canvas, right of the tool palette and below the drawing.
    let tools = h.get_by_label("Select").rect();
    let at = egui::pos2(tools.right() + 280.0, 720.0);
    h.hover_at(at);
    h.step();
    h.drag_at(at);
    h.drop_at(at);
    wait(&mut h, |h| h.query_by_label("Diagram edits not in the model yet").is_some());
    assert_eq!(h.state().editor_text(), before, "the diagram edit reached the model without Apply");
    h.get_by_label("Apply to model").click();
    wait(&mut h, |h| h.query_all_by_label_contains("Proposed model change").next().is_some());
    h.remove_cursor();
    h.run_steps(4);
    h.snapshot_options("pathway_apply_dark", &SnapshotOptions::new().max_failed_pixels(400));
    let applies = h.query_all_by_label("Apply to model").count();
    h.query_all_by_label("Apply to model").nth(applies - 1).unwrap().click(); // the diff dialog's button
    wait(&mut h, |h| h.query_by_label("Diagram matches the model").is_some());
    let after = h.state().editor_text().to_string();
    assert_ne!(after, before);
    assert!(after.contains("/* diagram"), "no PathwayDesigner diagram in the model text");
    let new: Vec<_> = after.lines().filter(|l| !before.contains(*l)).collect();
    println!("model text gained {} lines, e.g. {:?}", new.len(), &new[..new.len().min(3)]);
    let mut rr = hwacha_engine::load(&after).expect("applied text loads in the engine");
    let r = rr.simulate().expect("applied model simulates");
    println!("simulated {} values", r.data.len());
    // the diagram survives a reload from the text (project file round trip)
    h.get_by_label("Model").click();
    h.run_steps(2);
    h.state_mut().set_editor_text(&after);
    h.get_by_label("Pathway").click();
    wait(&mut h, |h| h.query_by_label("Diagram matches the model").is_some());
    assert_eq!(h.state().editor_text(), after);
}
