//! Plot export: vector PDF from the 2D plot and the steady-state 3D view (#14, #16), Copy PNG (#18),
//! and the Python export in Text View (#25). Real engine, headless window.
use egui_kittest::{Harness, kittest::{By, Queryable}};
use hwacha::{HwachaApp, Tab, Task};

/// The app plus the PDF it would export, taken right after each frame is drawn.
type St = (HwachaApp, Vec<u8>);

fn harness(tag: &str) -> Harness<'static, St> {
    let dir = std::env::temp_dir().join(format!("hwacha-exp-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let app = HwachaApp::new(egui::Context::default(), Some(dir.join("unused")));
    let mut h = Harness::builder().with_size(egui::vec2(1360.0, 860.0)).with_pixels_per_point(1.0).wgpu()
        .build_ui_state(|ui, s: &mut St| { s.0.show(ui); s.1 = s.0.plot_pdf(ui.ctx()); }, (app, vec![]));
    // the app's screenshots and clipboard go to the harness's context
    let mut app = HwachaApp::new(h.ctx.clone(), Some(dir));
    app.set_light(true);
    h.state_mut().0 = app;
    h
}

fn settle(h: &mut Harness<'_, St>) {
    for _ in 0..600 {
        h.step();
        if !h.state_mut().0.is_busy() { break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    h.run_steps(4);
    assert!(!h.state_mut().0.is_busy(), "engine work did not finish");
}

fn example(h: &mut Harness<'_, St>, t: Task) {
    settle(h);
    h.state_mut().0.load_example("Simple Three Step Pathway");
    settle(h);
    h.state_mut().0.run_task(t);
    settle(h);
    assert_eq!(h.state().0.run_error(), None);
}

fn check_pdf(pdf: &[u8]) -> String {
    assert!(pdf.starts_with(b"%PDF-1.4\n") && pdf.ends_with(b"%%EOF\n"), "not a PDF");
    String::from_utf8(pdf.to_vec()).unwrap()
}

#[test]
fn plot_pdf_is_vector() {
    let mut h = harness("2d");
    example(&mut h, Task::TimeCourse);
    h.state_mut().0.show_tab(Tab::Plot);
    h.run_steps(4);
    let pdf = check_pdf(&h.state().1);
    // every plotted series is a stroked path in its own colour, with its legend name as text
    for (i, s) in h.state().0.plotted().iter().enumerate() {
        let [r, g, b, _] = hwacha::workspaces::series_color(i, false).to_array();
        let rg = format!("{:.3} {:.3} {:.3} RG /s20 gs", r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        assert!(pdf.contains(&rg), "series {} ({rg}) missing", s.name);
        for c in s.name.chars() { assert!(pdf.contains(&format!("({c}) Tj")), "legend glyph {c} missing"); }
    }
    let n = h.state().0.plotted()[0].points.len();
    assert!(pdf.matches(" l ").count() > n, "curves are not vector paths");
    // the toolbar has the buttons
    h.get_by_label("Export PDF");
    h.get_by_label("Copy PNG");
}

#[test]
fn white_plot_background_on_dark_theme() {
    // #45: Preferences > Plot background white, dark theme: plots and their PDF are white with light-theme colours
    let mut h = harness("bg");
    h.state_mut().0.set_light(false);
    h.state_mut().0.settings_mut().plot_bg = Some([255; 3]);
    example(&mut h, Task::TimeCourse);
    h.state_mut().0.show_tab(Tab::Plot);
    h.run_steps(4);
    let rg = |c: egui::Color32, op: &str| format!("{:.3} {:.3} {:.3} {op}", c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let (white, text) = (rg(egui::Color32::WHITE, "rg"), rg(hwacha::app::theme(true).palette.text, "rg"));
    let pdf = check_pdf(&h.state().1);
    assert!(pdf.contains(&white), "2D plot has no white background");
    assert!(pdf.contains(&format!("BT {text}")), "2D axis text is not dark");
    assert!(pdf.contains(&rg(hwacha::workspaces::series_color(0, false), "RG")), "series not in light-theme colours");
    h.state_mut().0.run_task(Task::Steady);
    settle(&mut h);
    h.state_mut().0.show_tab(Tab::Steady);
    h.run_steps(3);
    h.query_all_by_label("3D").last().unwrap().click();
    h.run_steps(4);
    let pdf = check_pdf(&h.state().1);
    assert!(pdf.contains(&white) && pdf.contains(&format!("BT {text}")), "3D view not on white with dark text");
}

#[test]
fn steady_state_3d_pdf() {
    let mut h = harness("3d");
    example(&mut h, Task::Steady);
    h.state_mut().0.show_tab(Tab::Steady);
    h.run_steps(3);
    h.query_all_by_label("3D").last().unwrap().click();
    h.run_steps(4);
    h.get_by_label("Export PDF");
    let pdf = check_pdf(&h.state().1);
    // bar faces are filled polygons; axis titles are text
    assert!(pdf.matches(" gs b\n").count() >= 4, "no bar faces");
    assert!(pdf.contains("Tj"), "no text");
}

#[test]
fn copy_png_puts_an_image_on_the_clipboard() {
    let mut h = harness("copy");
    example(&mut h, Task::TimeCourse);
    h.state_mut().0.show_tab(Tab::Plot);
    h.run_steps(3);
    h.get_by_label("Copy PNG").click();
    let mut copied = None;
    for _ in 0..4 {
        h.step();
        copied = copied.or(h.output().platform_output.commands.iter().find_map(|c| match c { egui::OutputCommand::CopyImage(i) => Some(i.size), _ => None }));
    }
    let size = copied.expect("no image copied");
    assert!(size[0] > 200 && size[1] > 100, "copied {size:?}");
}

#[test]
fn python_export_in_text_view() {
    let mut h = harness("py");
    example(&mut h, Task::TimeCourse);
    h.state_mut().0.show_tab(Tab::Text);
    h.run_steps(2);
    h.get_by_label("Python").click();
    let mut text = None;
    for _ in 0..300 {
        h.step();
        text = h.query_all(By::new().predicate(|n| n.value().is_some_and(|v| v.contains("import tellurium_nitro"))))
            .filter_map(|n| n.value()).max_by_key(String::len);
        if text.is_some() { break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let text = text.expect("Python script not shown");
    assert!(text.contains("te.loada(model)") && text.contains("S1"), "{text}");
    h.get_by_label("Copy");
    h.get_by_label("Save .py");
}
