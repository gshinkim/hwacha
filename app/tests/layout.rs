//! Layout floors on every main screen, at the default window and a small laptop window, both themes:
//! no button, field or tab smaller than the token floor, and workspaces get a wide pane.
//! `MEASURE_DIR=/some/dir cargo test --test layout -- --nocapture` also writes a PNG per screen and prints the numbers.
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable, by};
use egui_kittest::Harness;
use hwacha::{HwachaApp, Tab, Task};

const SIZES: [(f32, f32); 2] = [(1360.0, 860.0), (1280.0, 720.0)];

fn harness(tag: &str, light: bool, size: (f32, f32)) -> Harness<'static, HwachaApp> {
    let dir = std::env::temp_dir().join(format!("hwacha-layout-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = HwachaApp::new(egui::Context::default(), Some(dir));
    app.set_light(light);
    Harness::builder().with_size(egui::vec2(size.0, size.1)).with_pixels_per_point(1.0).wgpu()
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app)
}

fn until(h: &mut Harness<'_, HwachaApp>, what: &str, done: impl Fn(&Harness<'_, HwachaApp>) -> bool) {
    for _ in 0..3000 {
        h.step();
        if done(h) && !h.state_mut().is_busy() { h.run_steps(6); return; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

/// Smallest visible interactive target (height, width, label), and the pane width the tab `tab` sits in.
fn measure(h: &mut Harness<'_, HwachaApp>, name: &str, tab: Option<&str>) -> (f32, f32) {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(h.ctx.content_rect().width(), h.ctx.content_rect().height()));
    let mut all = vec![];
    for n in h.query_all(by().predicate(|n| matches!(n.role(), Role::Button | Role::TextInput | Role::ComboBox | Role::Tab | Role::CheckBox | Role::Slider | Role::RadioButton))) {
        let r = n.rect();
        if r.width() < 1.0 || !screen.contains_rect(r) { continue; }
        let label = format!("{:?} {:?}", n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default());
        all.push((r.height(), r.width(), label));
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let min_h = all.first().map_or(f32::MAX, |a| a.0);
    // buttons, fields, menus and tabs (checkboxes and slider tracks are drawn by elegance at text height)
    let controls: Vec<&(f32, f32, String)> = all.iter().filter(|a| !a.2.starts_with("CheckBox") && !a.2.starts_with("Slider")).collect();
    // a pane runs from the first tab of its group ("Model" or "Plotting") to the next group or the window edge
    let starts: Vec<f32> = h.query_all(by().predicate(|n| n.label().is_some_and(|l| ["Plotting", "Model"].contains(&l.as_str()))))
        .filter(|m| (40.0..100.0).contains(&m.rect().min.y)).map(|m| m.rect().min.x).collect();
    let pane = tab.and_then(|t| h.query_all_by_label(t).find(|n| (40.0..100.0).contains(&n.rect().min.y))).map(|n| {
        let x = n.rect().min.x;
        let x0 = starts.iter().copied().filter(|s| *s <= x).fold(0.0, f32::max);
        starts.iter().copied().filter(|s| *s > x).fold(screen.max.x, f32::min) - x0
    }).unwrap_or(0.0);
    if let Ok(dir) = std::env::var("MEASURE_DIR") {
        h.render().unwrap().save(std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
        let small: Vec<String> = controls.iter().take(4).map(|a| format!("{:.0}x{:.0} {}", a.1, a.0, a.2)).collect();
        let narrow = all.iter().map(|a| a.1).fold(f32::MAX, f32::min);
        let (cb, sl) = (all.iter().filter(|a| a.2.starts_with("CheckBox")).map(|a| a.0).fold(f32::MAX, f32::min), all.iter().filter(|a| a.2.starts_with("Slider")).map(|a| a.0).fold(f32::MAX, f32::min));
        println!("{name}: pane {pane:.0}, min w {narrow:.0}, checkbox h {cb:.0}, slider h {sl:.0}, smallest controls: {}", small.join(" | "));
    }
    (controls.first().map_or(min_h, |a| a.0), pane)
}

fn check(h: &mut Harness<'_, HwachaApp>, name: &str, tab: Option<&str>) {
    let (min_h, pane) = measure(h, name, tab);
    if std::env::var("MEASURE_DIR").is_ok() { return; }
    // floor for buttons, fields, menus and tabs; PathwayDesigner draws its own widgets
    if !name.starts_with("ws_pathway") { assert!(min_h >= 20.0, "{name}: a control is {min_h} px tall"); }
    if tab.is_some_and(|t| t != "Model") { assert!(pane >= 560.0, "{name}: the workspace gets only {pane} px"); }
}

fn screens(light: bool) {
    let t = if light { "light" } else { "dark" };
    for size in SIZES {
        let s = format!("{t}_{}x{}", size.0, size.1);
        let mut h = harness(&s, light, size);
        until(&mut h, "start", |h| h.query_by_label("View").is_some());
        h.state_mut().load_example("Jana Wolf Glycolytic Model");
        h.state_mut().run_task(Task::TimeCourse);
        until(&mut h, "example", |h| !h.state().plotted().is_empty());
        h.state_mut().hide_run_time();
        check(&mut h, &format!("main_{s}"), Some("Model"));
        for (task, label) in [(Task::Steady, "steady"), (Task::Scan, "scan"), (Task::History, "history")] {
            h.state_mut().set_task(task);
            if task != Task::History { h.state_mut().run_task(task); }
            until(&mut h, label, |_| true);
            h.state_mut().hide_run_time();
            if task == Task::Scan { h.state_mut().show_tab(Tab::Plot); h.run_steps(4); }
            check(&mut h, &format!("task_{label}_{s}"), None);
        }
        h.state_mut().show_tab(Tab::Text);
        h.run_steps(4);
        check(&mut h, &format!("text_{s}"), None);
        h.state_mut().show_tab(Tab::Plot3d);
        h.run_steps(6);
        check(&mut h, &format!("plot3d_{s}"), None);
        h.state_mut().set_editor_text("A -> B; k*A\nk = 0.5\nA = = 10\n");
        until(&mut h, "error", |h| matches!(h.state().status(), hwacha::ModelStatus::Error(_)));
        check(&mut h, &format!("error_{s}"), Some("Model"));
        h.state_mut().set_editor_text("J1: S -> P; Km*S/(Vmax + S)\nJ2: P -> ; k*P\nS = 10; P = 0; Vmax = 2; Km = 0.5; k = 0.1; kunused = 1\n");
        until(&mut h, "load", |h| h.state().status() == &hwacha::ModelStatus::Loaded);
        let open = |h: &mut Harness<'_, HwachaApp>, ws: &str| {
            h.query_all_by_label("View").next().unwrap().click();
            h.run_steps(2);
            h.query_all_by_label(ws).last().unwrap().click();
        };
        for ws in ["Bifurcation", "Calibrate", "Validate"] {
            open(&mut h, ws);
            h.run_steps(6);
            check(&mut h, &format!("ws_{}_{s}", ws.to_lowercase()), Some(ws));
        }
        until(&mut h, "tools", |h| h.query_all_by_label_contains("Run all").next().is_some());
        h.query_all_by_label_contains("Run all").next().unwrap().click();
        until(&mut h, "report", |h| h.query_by_label("Export JSON").is_some());
        check(&mut h, &format!("ws_validate_report_{s}"), Some("Validate"));
        open(&mut h, "Pathway");
        h.run_steps(10);
        check(&mut h, &format!("ws_pathway_{s}"), Some("Pathway"));
        h.query_all_by_label("Plotting").last().unwrap().click();
        h.run_steps(4); // the task panel returns and the pill moves with it
        h.get_by_label("Assistant options").click();
        h.run_steps(2);
        until(&mut h, "providers", |h| h.query_all_by_label_contains("Detecting").next().is_none() && h.query_all_by_label("AI provider").next().is_some());
        h.query_all_by_label("AI provider").last().unwrap().click();
        h.run_steps(3);
        h.get_by_label_contains("Anthropic API").click();
        h.run_steps(3);
        h.get_by_label("Assistant settings").click();
        h.run_steps(12);
        check(&mut h, &format!("ws_assistant_{s}"), None);
        h.get_by_label("Assistant options").click();
        h.run_steps(4);
        h.query_all_by_label("Model").find(|n| (40.0..100.0).contains(&n.rect().min.y)).unwrap().click();
        h.state_mut().propose("Raise k to 0.2", "J1: S -> P; Km*S/(Vmax + S)\nJ2: P -> ; k*P\nS = 10; P = 0; Vmax = 2; Km = 0.5; k = 0.2; kunused = 1\n");
        h.run_steps(6);
        check(&mut h, &format!("modal_proposal_{s}"), None);
        h.get_by_label("Discard").click();
        h.state_mut().show_about();
        h.run_steps(6);
        check(&mut h, &format!("modal_about_{s}"), None);
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        let recorded = include_str!("../../engine/features/sbmlimport/tests/fixtures/biomodels-search-goldbeter.json");
        h.state_mut().show_biomodels(hwacha::biomodels::BioModels::with_results("Goldbeter", hwacha_sbml_import::biomodels::parse_search(recorded).unwrap()));
        h.run_steps(6);
        check(&mut h, &format!("modal_biomodels_{s}"), None);
    }
}

#[test]
fn layout_floors_dark() { screens(false) }

#[test]
fn layout_floors_light() { screens(true) }
