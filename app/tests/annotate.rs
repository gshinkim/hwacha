//! In-place annotation review and editor history.
use eframe::App;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use hwacha::HwachaApp;

const GLYCOLYSIS: &str =
    include_str!("../../engine/features/sbmlimport/tests/fixtures/pathwayannotator-glycolysis.ant");

fn harness(tag: &str) -> Harness<'static, HwachaApp> {
    let dir =
        std::env::temp_dir().join(format!("hwacha-annotation-ui-{}-{tag}", std::process::id()));
    let app = HwachaApp::new(egui::Context::default(), Some(dir));
    Harness::builder()
        .with_size(egui::vec2(1360.0, 860.0))
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app)
}

fn settle(h: &mut Harness<'_, HwachaApp>) {
    for _ in 0..500 {
        h.step();
        if !h.state_mut().is_busy() {
            h.run_steps(3);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("model did not load");
}

fn open_annotate(h: &mut Harness<'_, HwachaApp>, source: &str) {
    h.state_mut().set_editor_text(source);
    settle(h);
    show_annotate(h);
}

fn show_annotate(h: &mut Harness<'_, HwachaApp>) {
    h.query_all_by_label("Annotate").next().unwrap().click();
    h.run_steps(4);
    h.get_by_label("Annotation review");
    h.get_by_label("Antimony model");
}

#[test]
fn annotation_workspace_edits_model_and_shares_editor_history() {
    let mut h = harness("manual");
    let source = "model example()\n  species A; A = 1;\nend\n";
    open_annotate(&mut h, source);
    h.get_by_label("Details").click();
    h.run_steps(3);
    h.get_by_label("Database identifier").click();
    h.get_by_label("Database identifier")
        .type_text("CHEBI:17234");
    h.run_steps(3);
    h.get_by_label("Add term").click();
    settle(&mut h);

    let annotated = h.state().editor_text().to_owned();
    assert!(
        annotated.contains("A identity \"https://identifiers.org/CHEBI:17234\""),
        "{annotated}"
    );
    let path = std::env::temp_dir().join(format!("hwacha-annotated-{}.sbml", std::process::id()));
    h.state_mut().export("sbml", path.clone());
    settle(&mut h);
    let sbml = std::fs::read_to_string(&path).unwrap();
    assert!(sbml.contains("bqbiol:is") && sbml.contains("CHEBI:17234"));
    std::fs::remove_file(path).unwrap();

    h.get_by_label("Antimony model").click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    settle(&mut h);
    assert_eq!(h.state().editor_text(), source);
    h.query_all_by_label("Redo").last().unwrap().click();
    settle(&mut h);
    assert_eq!(h.state().editor_text(), annotated);
}

#[test]
fn accepts_an_offline_suggestion_and_reads_it_back() {
    let mut h = harness("suggestion");
    let source = "model example()\n  species ATP; ATP = 1;\nend\n";
    open_annotate(&mut h, source);
    h.get_by_label("Accept").click();
    settle(&mut h);
    let annotated = h.state().editor_text().to_owned();
    assert!(
        annotated.contains("ATP identity \"https://identifiers.org/"),
        "{annotated}"
    );
    assert!(annotated.contains("ATP.sboTerm = 247"), "{annotated}");
    assert_eq!(h.query_all_by_label("Identified").count(), 2);
    h.query_all_by_label("Undo").last().unwrap().click();
    settle(&mut h);
    assert_eq!(h.state().editor_text(), source);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
    settle(&mut h);
    assert_eq!(h.state().editor_text(), annotated);
    h.state_mut().on_exit(None);
    drop(h);
    let mut fresh = harness("suggestion");
    settle(&mut fresh);
    assert_eq!(fresh.state().editor_text(), annotated);
    show_annotate(&mut fresh);
    assert_eq!(fresh.query_all_by_label("Identified").count(), 2);
    assert!(fresh.query_by_label("Accept").is_none());
}

#[test]
fn glycolysis_batch_accepts_only_high_confidence_and_undoes_as_one_edit() {
    let mut h = harness("batch");
    open_annotate(&mut h, GLYCOLYSIS);
    h.get_by_label("Accept all high-confidence").click();
    settle(&mut h);
    let annotated = h.state().editor_text().to_owned();
    assert!(annotated.matches(" identity ").count() > 1, "{annotated}");
    h.query_all_by_label("Undo").last().unwrap().click();
    settle(&mut h);
    assert_eq!(h.state().editor_text(), GLYCOLYSIS);
}

#[test]
fn rejects_and_restores_a_suggestion_in_shared_history() {
    let mut h = harness("reject");
    let source = "species ATP; ATP = 1;\n";
    open_annotate(&mut h, source);
    h.get_by_label("Reject").click();
    settle(&mut h);
    let rejected = h.state().editor_text().to_owned();
    assert!(
        rejected.contains("@hwacha-annotation-rejected ATP "),
        "{rejected}"
    );
    h.get_by_label("Details").click();
    h.run_steps(4);
    h.get_by_label("Rejected suggestions");
    h.get_by_label("Restore").click();
    settle(&mut h);
    assert_eq!(h.state().editor_text(), source);
    assert!(h.query_by_label("Rejected suggestions").is_none());
    h.query_all_by_label("Undo").last().unwrap().click();
    settle(&mut h);
    assert_eq!(h.state().editor_text(), rejected);
}
