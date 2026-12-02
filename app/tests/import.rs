//! SBML import end to end (file -> Antimony project -> time course), the BioModels dialog and toolbar box.
//! `UPDATE_SNAPSHOTS=true cargo test --test import` rewrites tests/snapshots/biomodels_*.png.
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, SnapshotOptions};
use hwacha::biomodels::BioModels;
use hwacha_sbml_import::biomodels;
use hwacha::{HwachaApp, ModelStatus};

fn harness(tag: &str, light: bool) -> Harness<'static, HwachaApp> {
    let dir = std::env::temp_dir().join(format!("hwacha-import-{tag}-{}", std::process::id()));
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

/// 4 mol of S in a volume of 2 (so [S] = 2), J: S -> ; k*S with a local k = 0.2: d[S]/dt = -k[S]/V,
/// so [S](t) = 2 exp(-0.1 t). Checks amount -> concentration and local parameters on the way.
const SBML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<sbml xmlns="http://www.sbml.org/sbml/level3/version2/core" level="3" version="2"><model id="decay">
  <listOfCompartments><compartment id="V" size="2" constant="true"/></listOfCompartments>
  <listOfSpecies><species id="S" compartment="V" initialAmount="4" hasOnlySubstanceUnits="false" boundaryCondition="false" constant="false"/></listOfSpecies>
  <listOfReactions><reaction id="J" reversible="false">
    <listOfReactants><speciesReference species="S" stoichiometry="1" constant="true"/></listOfReactants>
    <kineticLaw><math xmlns="http://www.w3.org/1998/Math/MathML"><apply><times/><ci>k</ci><ci>S</ci></apply></math>
      <listOfLocalParameters><localParameter id="k" value="0.2"/></listOfLocalParameters></kineticLaw>
  </reaction></listOfReactions>
</model></sbml>"#;

#[test]
fn sbml_file_imports_and_simulates() {
    let path = std::env::temp_dir().join(format!("hwacha-decay-{}.xml", std::process::id()));
    std::fs::write(&path, SBML).unwrap();
    let mut h = harness("decay", false);
    settle(&mut h);
    h.state_mut().import_file(&path);
    settle(&mut h);
    assert_eq!(h.state().status(), &ModelStatus::Loaded);
    assert!(h.state().editor_text().contains("J: S => ; k * S;"), "{}", h.state().editor_text());
    assert_eq!(h.state().run_error(), None);
    let s = h.state().plotted().into_iter().find(|s| s.name == "S").expect("S plotted");
    assert!(s.points.len() > 10);
    for p in &s.points {
        let exact = 2.0 * (-0.1 * p[0]).exp();
        assert!((p[1] - exact).abs() < 1e-5, "[S]({}) = {} vs {exact}", p[0], p[1]);
    }
}

/// A file the OS dropped on the window (egui-winit's own type is private to it).
#[derive(Debug)]
struct Dropped(std::path::PathBuf);
impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path { &self.0 }
    fn bytes(&self) -> Result<Vec<u8>, String> { std::fs::read(&self.0).map_err(|e| e.to_string()) }
}

/// A file dropped on the window opens like Import File.
#[test]
fn dropped_file_imports() {
    let path = std::env::temp_dir().join(format!("hwacha-dropped-{}.ant", std::process::id()));
    std::fs::write(&path, "model dropped\n  J1: S1 -> S2; k1*S1\n  S1 = 10; S2 = 0; k1 = 0.3\nend\n").unwrap();
    let mut h = harness("drop", false);
    settle(&mut h);
    h.input_mut().dropped_files.push(std::sync::Arc::new(Dropped(path)));
    settle(&mut h);
    assert_eq!(h.state().status(), &ModelStatus::Loaded);
    assert!(h.state().editor_text().contains("k1 = 0.3"), "{}", h.state().editor_text());
}

fn dialog(light: bool) {
    let t = if light { "light" } else { "dark" };
    let recorded = include_str!("../../engine/features/sbmlimport/tests/fixtures/biomodels-index.json");
    let hits = biomodels::filter(&biomodels::parse_index(recorded).unwrap(), "Goldbeter", 50);
    let mut h = harness(&format!("bm-{t}"), light);
    settle(&mut h);
    h.state_mut().show_biomodels(BioModels::with_results("Goldbeter", hits));
    h.run_steps(6);
    h.snapshot_options(&format!("biomodels_{t}"), &SnapshotOptions::new().max_failed_pixels(400));
}

#[test]
fn biomodels_dialog_dark() { dialog(false) }

#[test]
fn biomodels_dialog_light() { dialog(true) }

#[test]
fn biomodels_toolbar_box_lists_matches() {
    biomodels::set_index(biomodels::parse_index(include_str!("../../engine/features/sbmlimport/tests/fixtures/biomodels-index.json")).unwrap());
    let mut h = harness("bm-bar", false);
    settle(&mut h);
    h.get_by(|n| n.placeholder() == Some("Search BioModels")).click();
    h.run_steps(2);
    h.event(egui::Event::Text("repressilator".into()));
    h.run_steps(4);
    h.snapshot("biomodels_toolbar");
    assert!(h.query_by_label("BIOMD0000000012  Elowitz2000 - Repressilator").is_some(), "the match drops down under the box");
    assert!(h.query_by_label_contains("Goldbeter").is_none(), "only matches are listed");
}
