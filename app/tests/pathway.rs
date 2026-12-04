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
    Harness::builder().with_size(egui::vec2(2200.0, 900.0)).with_pixels_per_point(1.0)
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

/// The toolbar's Pathway entry (above the output tab of the same name).
fn pick_pathway(h: &mut Harness<'_, HwachaApp>) {
    h.query_all_by_label("Pathway").min_by(|a, b| a.rect().min.y.total_cmp(&b.rect().min.y)).unwrap().click();
}

fn open_tab(h: &mut Harness<'_, HwachaApp>) {
    wait(h, |h| !h.state_mut().is_busy());
    pick_pathway(h);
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
fn reversible_arrowheads_start_hidden_in_the_embedded_editor() {
    let mut pd = pd_app::PathwayApp::embedded(&egui::Context::default());
    assert!(pd.open("model.ant", "\
S2 -> S1+S2; k0*S2;
S0 -> S2+S0; k1*S0;
S1 -> S2+S2; k2*S1;
S2 + S2 -> S0; k3*S2*S2;
S0 + S1 -> S1; k4*S0*S1;
S2 + S1 -> S1; k5*S2*S1;
k0 = 21.68; k1 = 216.9; k2 = 9.04; k3 = 38.9; k4 = 5.15; k5 = 43.5;
S0 = 1.0; S1 = 5.0; S2 = 9.0;
"));
    assert_eq!(pd.view().model().reactions().len(), 6);
    assert!(!pd.view().show_reversible);
}

/// Issue #2: a diagram arranged in the Pathway tab (one node moved, resized and recoloured, then
/// "Apply to model") is exported as SBML Layout + Render and, imported again, opens as arranged.
#[test]
fn arranged_diagram_round_trips_through_sbml_layout_and_render() {
    let src = "model m\n  J1: S1 -> S2; k1*S1\n  J2: S2 -> S3; k2*S2\n  S1 = 10; S2 = 0; S3 = 0; k1 = 0.3; k2 = 0.1\nend\n";
    let mut m = hwacha_pathway::designer(src).unwrap().model().clone();
    let s = m.species_mut().find(|s| s.id == "S2").unwrap();
    s.center.x += 137.0;
    s.center.y -= 59.0;
    (s.width, s.height) = (120.0, 55.0);
    s.style.has_custom_style = true;
    s.style.fill_color.0 = [200, 30, 40, 255];
    s.style.border_color.0 = [10, 90, 20, 255];
    s.style.border_width = 3.0;
    let text = hwacha_pathway::with_diagram(src, &m);
    let sbml = hwacha_pathway::export_sbml(&hwacha_pathway::antimony_to_sbml(&text).unwrap(), &text).unwrap();
    for ns in [hwacha_pathway::layout::LAYOUT, hwacha_pathway::layout::RENDER] { assert!(sbml.contains(ns), "no {ns} in\n{sbml}"); }
    for tag in ["layout:speciesGlyph", "layout:reactionGlyph", "layout:speciesReferenceGlyph", "layout:curve", "layout:textGlyph", "render:style"] {
        assert!(sbml.contains(&format!("<{tag}")), "no {tag} in the export");
    }
    // Open the file again: SBML import, then the Pathway tab's diagram.
    let ant = hwacha_sbml_import::sbml_to_antimony(&sbml).unwrap().antimony;
    let (name, file) = hwacha_pathway::designer_file(&ant);
    assert_eq!(name, "model.xml", "the import kept no drawing:\n{ant}");
    let back = pd_core::sbml::import(&file, &pd_core::antimony::ImportOptions { seed: 1 }).unwrap();
    assert!(back.had_layout);
    for s in m.species() {
        let t = back.model.species().iter().find(|t| t.id == s.id).unwrap();
        let near = |a: f64, b: f64| (a - b).abs() < 0.01;
        assert!(near(s.center.x, t.center.x) && near(s.center.y, t.center.y), "{}: at {:?}, came back at {:?}", s.id, s.center, t.center);
        assert!(near(s.width, t.width) && near(s.height, t.height), "{}: size {}x{} came back {}x{}", s.id, s.width, s.height, t.width, t.height);
        if s.id == "S2" {
            assert_eq!((t.style.fill_color.0, t.style.border_color.0), ([200, 30, 40, 255], [10, 90, 20, 255]), "S2 colours");
            assert!(near(t.style.border_width, 3.0), "S2 border width {}", t.style.border_width);
        }
    }
}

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
    pick_pathway(&mut h);
    wait(&mut h, |h| h.query_by_label("Diagram matches the model").is_some());
    assert_eq!(h.state().editor_text(), after);
}
