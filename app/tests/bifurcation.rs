//! The Bifurcation workspace end to end: real engine, real panel, wgpu snapshots in both themes.
//! `UPDATE_SNAPSHOTS=true cargo test --test bifurcation` rewrites tests/snapshots/bifurcation_*.png.
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, SnapshotOptions};
use hwacha::HwachaApp;

/// Brusselator, a = 1: supercritical Hopf at b = 2. The block picks the parameter and range.
const BRUSSELATOR: &str = "/*\n[bifurcation]\nparameter: b\nmin: 0.5\nmax: 3\n*/\nJ0: -> X; a\nJ1: X -> Y; b*X\nJ2: X -> ; X\nJ3: 2X + Y -> 3X; X^2*Y\na = 1; b = 1; X = 1; Y = 1\n";
/// Bistable switch dx/dt = k + x - x^3: folds at k = ±2/(3√3).
const BISTABLE: &str = "/*\n[bifurcation]\nparameter: k\nmin: -1\nmax: 1\n*/\nJ1: -> x; k + x - x^3\nk = 0; x = 1.5\n";

fn steps_until(h: &mut Harness<'_, HwachaApp>, what: &str, done: impl Fn(&Harness<'_, HwachaApp>) -> bool) {
    for _ in 0..1500 {
        h.step();
        if done(h) { h.run_steps(4); return; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

/// `tag` names the data folder: tests run in parallel, so each needs its own (a shared one
/// let one test see the other's project list and open on the start screen).
fn run(model: &str, light: bool, tag: &str) -> Harness<'static, HwachaApp> { run_with(model, light, tag, false) }

fn run_with(model: &str, light: bool, tag: &str, double: bool) -> Harness<'static, HwachaApp> {
    let dir = std::env::temp_dir().join(format!("hwacha-bif-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = HwachaApp::new(egui::Context::default(), Some(dir));
    app.set_light(light);
    // Short frames when double-clicking, so both clicks fall inside the double-click interval.
    let mut h = Harness::builder().with_size(egui::vec2(1360.0, 860.0)).with_pixels_per_point(1.0).with_step_dt(if double { 0.05 } else { 0.25 }).wgpu()
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app);
    steps_until(&mut h, "start", |h| h.query_by_label("View").is_some());
    h.state_mut().set_editor_text(model);
    // View lists every workspace; its tab may sit in the tab strip's overflow menu at this window width
    h.get_by_label("View").click();
    h.run_steps(2);
    h.query_all_by_label("Bifurcation").last().unwrap().click();
    // Run stays disabled until the setup form has the model's parameters: click it once it is enabled.
    // Only once: the button turns into Stop in the same spot, so a second click would cancel the run.
    steps_until(&mut h, "Run enabled", |h| h.query_by_label("Run bifurcation").is_some_and(|r| !r.accesskit_node().is_disabled()));
    if double {
        // A double-click near the right edge, where Stop appears: the second click lands on Stop.
        let at = h.get_by_label("Run bifurcation").rect().right_center() - egui::vec2(12.0, 0.0);
        let click = |h: &mut Harness<'_, HwachaApp>| for pressed in [true, false] {
            h.input_mut().events.push(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            h.step();
        };
        h.hover_at(at);
        click(&mut h);
        h.step(); // Run's click is handled in that frame; Stop is drawn in the next
        assert!(h.query_by_label("Stop").is_some_and(|s| s.rect().contains(at)), "Stop not under the pointer after the first click");
        click(&mut h);
    } else {
        h.get_by_label("Run bifurcation").click();
    }
    steps_until(&mut h, "the run", |h| h.query_by_label("Export JSON").is_some());
    h
}

fn brusselator(light: bool, t: &str) {
    let mut h = run(BRUSSELATOR, light, &format!("brusselator-{t}"));
    assert!(h.query_by_label("supercritical").is_some(), "the Hopf row says supercritical");
    assert!(h.query_by_label("2").is_some(), "Hopf at b = 2 (6 significant digits)");
    h.get_by_label("H1").click(); // table row -> ring on the diagram
    h.run_steps(4);
    h.snapshot_options(&format!("bifurcation_brusselator_{t}"), &SnapshotOptions::new().max_failed_pixels(400));
}

fn bistable(light: bool, t: &str) {
    let mut h = run(BISTABLE, light, &format!("bistable-{t}"));
    assert!(h.query_by_label("LP1").is_some() && h.query_by_label("LP2").is_some() && h.query_by_label("LP3").is_none(), "two folds in the table");
    assert!(h.query_by_label("-0.3849").is_some() && h.query_by_label("0.3849").is_some(), "folds at ±2/(3√3)");
    h.snapshot_options(&format!("bifurcation_bistable_{t}"), &SnapshotOptions::new().max_failed_pixels(400));
}

#[test]
fn brusselator_dark() { brusselator(false, "dark") }
#[test]
fn brusselator_light() { brusselator(true, "light") }
#[test]
fn bistable_dark() { bistable(false, "dark") }
#[test]
fn bistable_light() { bistable(true, "light") }

/// Issue #19: a pan or zoom of the diagram stuck to every later run, so a new run showed only part of
/// its curve. Each run must refit the view to the whole curve. The step size sits in the main form.
#[test]
fn new_run_refits_the_view() {
    let mut h = run(BISTABLE, false, "refit");
    assert!(h.query_all_by_label("Max step").next().is_some(), "the step size is in the main form, not under Advanced");
    let id = egui::Id::new("bif_plot");
    let fits = |h: &Harness<'_, HwachaApp>| {
        let b = *egui_plot::PlotMemory::load(&h.ctx, id).expect("plot memory").bounds();
        b.min()[0] <= -1.0 && b.max()[0] >= 1.0 && b.min()[1] <= -1.3 && b.max()[1] >= 1.3
    };
    assert!(fits(&h), "the first run shows the whole curve");
    // pan the diagram well away from the curve
    let (from, to) = (egui::pos2(760.0, 500.0), egui::pos2(1000.0, 700.0));
    h.hover_at(from);
    h.input_mut().events.push(egui::Event::PointerButton { pos: from, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
    h.step();
    for i in 1..=8 { h.hover_at(from + (to - from) * (i as f32 / 8.0)); h.step(); }
    h.input_mut().events.push(egui::Event::PointerButton { pos: to, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(2);
    assert!(!fits(&h), "the pan moved the view");
    h.get_by_label("Run bifurcation").click();
    h.run_steps(2);
    steps_until(&mut h, "the second run", |h| h.query_by_label("Export JSON").is_some());
    assert!(fits(&h), "a new run shows the whole curve again");
}

/// Run turns into Stop in place: the second click of a double-click must not cancel the run.
#[test]
fn double_click_run_keeps_running() {
    let h = run_with(BRUSSELATOR, false, "double", true);
    assert!(h.query_by_label("Stopped").is_none(), "the double-click's second click stopped the run");
}
