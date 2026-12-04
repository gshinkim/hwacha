//! Stochastic controls and the Plotting tab: engine path (ensemble mean and sd, kept runs, seeds), what the plot draws, and
//! the panel end to end with a wgpu snapshot. `UPDATE_SNAPSHOTS=true cargo test --test stochastic`.
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, SnapshotOptions};
use hwacha::{HwachaApp, Tab};
use hwacha::workspaces::stochastic::{Show, TRACES, request, run, series};
use hwacha_engine::{Ctx, Session, TimeCourse};
use std::sync::{Arc, Mutex};

/// The reference screenshot's model: A decays as 50 e^(-0.35 t) (binomial), C rises toward 50.
const MODEL: &str = "A -> B; k1*A\nB -> C; k2*B\nk1 = 0.35; k2 = 0.2; A = 50\n";

fn ctx(seen: Arc<Mutex<Vec<hwacha_engine::serde_json::Value>>>) -> Ctx {
    let mut session = Session::new();
    session.model(Some(MODEL)).unwrap();
    Ctx::new(Arc::new(Mutex::new(session)), move |v| seen.lock().unwrap().push(v), Arc::default())
}

#[test]
fn ensemble_mean_sd_and_seeds() {
    let seen = Arc::new(Mutex::new(vec![]));
    let ctx = ctx(seen.clone());
    let tc = run(&ctx, MODEL, request(0.0, 20.0, 201, 100, 7), TRACES, false).unwrap();
    assert_eq!(tc.column_names, ["time", "A", "B", "C", "A + sd", "B + sd", "C + sd", "A - sd", "B - sd", "C - sd"]);
    assert_eq!((tc.replicates, tc.runs.len()), (Some(100), TRACES));
    let last = seen.lock().unwrap().last().cloned().unwrap();
    assert_eq!((last["done"].as_u64(), last["total"].as_u64()), (Some(100), Some(100)));
    // t = 0: every run starts at 50 molecules, sd 0
    assert_eq!((tc.rows[0][1], tc.rows[0][4] - tc.rows[0][1]), (50.0, 0.0));
    // t = 2: A ~ Binomial(50, e^-0.7), sd of the mean of 100 runs ~0.35
    let (t, a, sd) = (tc.rows[20][0], tc.rows[20][1], tc.rows[20][4] - tc.rows[20][1]);
    let ode = 50.0 * (-0.35f64 * 2.0).exp();
    assert!((t - 2.0).abs() < 1e-9 && (a - ode).abs() < 4.0 * 3.54 / 10.0, "A mean {a} vs {ode}");
    assert!((sd - 3.54).abs() < 1.0, "A sd {sd}");
    // C rises toward 50 (36 at t = 10, 46 at t = 20)
    assert!(tc.rows[100][3] > 30.0 && tc.rows[200][3] > tc.rows[100][3] && tc.rows[200][3] <= 50.0);

    // same seed, same runs; another seed, other runs
    let a = run(&ctx, MODEL, request(0.0, 20.0, 21, 3, 42), TRACES, false).unwrap();
    assert_eq!(a.runs, run(&ctx, MODEL, request(0.0, 20.0, 21, 3, 42), TRACES, false).unwrap().runs);
    assert_ne!(a.runs, run(&ctx, MODEL, request(0.0, 20.0, 21, 3, 43), TRACES, false).unwrap().runs);
    // without the grid: each run at its own reaction events, A + B + C = 50 throughout
    let e = run(&ctx, MODEL, request(0.0, 20.0, 21, 3, 42), TRACES, true).unwrap();
    assert!(e.runs.iter().all(|r| r.len() > 21 && r.iter().all(|x| x[1] + x[2] + x[3] == 50.0)));
    assert_ne!(e.runs[0].len(), e.runs[1].len());
}

fn names(s: &[hwacha::workspaces::Series]) -> Vec<String> {
    let mut n: Vec<String> = s.iter().map(|s| s.name.clone()).collect();
    n.dedup();
    n
}

#[test]
fn plot_draws_what_is_ticked() {
    let ctx = ctx(Arc::default());
    let tc: TimeCourse = run(&ctx, MODEL, request(0.0, 10.0, 11, 4, 1), TRACES, false).unwrap();
    let all = Show { traces: true, mean: true, sd: true, steps: false };
    let s = series(&tc, "time", all, true);
    // runs under the band under the mean, one colour per species
    assert_eq!(names(&s), ["[A]", "[B]", "[C]", "[A] mean", "[B] mean", "[C] mean", "[A] ± SD", "[B] ± SD", "[C] ± SD", "[A] ± SD", "[B] ± SD", "[C] ± SD"]);
    assert_eq!(s.iter().filter(|s| s.name == "[A]").count(), 4);
    assert!(s.iter().filter(|s| s.name.starts_with("[B]")).all(|s| s.color == Some(1)));
    assert!(s.iter().find(|s| s.name == "[A]").unwrap().rgb.unwrap().a() < 255, "runs are faint");
    // traces off: the mean and band only; mean and sd off: the runs only
    assert!(names(&series(&tc, "time", Show { traces: false, ..all }, true)).iter().all(|n| n.contains("mean") || n.contains("SD")));
    assert_eq!(names(&series(&tc, "time", Show { mean: false, sd: false, ..all }, true)), ["[A]", "[B]", "[C]"]);
    // X Axis A: A is not plotted against itself, B's mean is drawn over A's mean
    let x = series(&tc, "A", all, true);
    assert!(!names(&x).iter().any(|n| n.starts_with("[A]")));
    let bm = x.iter().find(|s| s.name == "[B] mean").unwrap();
    assert_eq!(bm.points.iter().map(|p| p[0]).collect::<Vec<_>>(), tc.rows.iter().map(|r| r[1]).collect::<Vec<_>>());
    // event times: staircases, no mean or band
    let e = run(&ctx, MODEL, request(0.0, 10.0, 11, 2, 1), TRACES, true).unwrap();
    let st = series(&e, "time", Show { steps: true, ..all }, true);
    assert_eq!(names(&st), ["[A]", "[B]", "[C]"]);
    let rows = &e.runs[0];
    let corners: Vec<_> = st[0].points.windows(2).filter(|p| p[0][1] != p[1][1]).map(|p| {
        assert_eq!(p[0][0], p[1][0], "count changes at a single time");
        p[1]
    }).collect();
    let changes: Vec<_> = rows.windows(2).filter(|r| r[0][1] != r[1][1]).map(|r| [r[1][0], r[1][1]]).collect();
    assert_eq!(corners, changes);
    assert!(st[0].points.windows(2).all(|p| p[0] != p[1]));

    let one = run(&ctx, MODEL, request(0.0, 10.0, 11, 1, 1), TRACES, false).unwrap();
    let single = series(&one, "time", Show { traces: false, ..all }, true);
    assert_eq!(names(&single), ["A", "B", "C"]);
    assert!(single.iter().all(|s| s.rgb.unwrap().a() == 255));
    assert!(single[0].points.len() > one.rows.len(), "fixed-grid trajectory is also a staircase");
    assert!(single[0].points.windows(2).all(|p| p[0][0] == p[1][0] || p[0][1] == p[1][1]));
}

fn steps_until(h: &mut Harness<'_, HwachaApp>, what: &str, done: impl Fn(&Harness<'_, HwachaApp>) -> bool) {
    for _ in 0..3000 {
        h.step();
        if done(h) { h.run_steps(4); return; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("timed out waiting for {what}");
}

/// The app with MODEL loaded and the Stochastic panel open; `dir` is its fresh settings folder.
fn stochastic_panel(dir: &std::path::Path) -> Harness<'static, HwachaApp> {
    let _ = std::fs::remove_dir_all(dir);
    let app = HwachaApp::new(egui::Context::default(), Some(dir.to_path_buf()));
    let mut h = Harness::builder().with_size(egui::vec2(1360.0, 860.0)).with_pixels_per_point(1.0)
        .build_ui_state(|ui, app: &mut HwachaApp| app.show(ui), app);
    steps_until(&mut h, "start", |h| h.query_by_label("View").is_some());
    h.state_mut().set_editor_text(MODEL);
    steps_until(&mut h, "load", |h| h.state().status() == &hwacha::ModelStatus::Loaded);
    h.get_by_label("Stochastic").click();
    steps_until(&mut h, "the panel", |h| h.query_by_label("Run stochastic").is_some());
    assert!(h.state().shows(Tab::Plot));
    assert_eq!(h.query_all_by_label("Stochastic").count(), 1, "only the toolbar button remains");
    h
}

fn run_stochastic(h: &mut Harness<'_, HwachaApp>, repeats: usize) {
    h.get_by_label("Run stochastic").click();
    let title = format!("Stochastic, {repeats} repeats, seed");
    steps_until(h, "the stochastic result", |h| h.query_by_label_contains(&title).is_some()
        && h.query_by_label("Run stochastic").is_some());
    assert!(h.state().shows(Tab::Plot));
}

fn set_repeats(h: &mut Harness<'_, HwachaApp>, repeats: usize) {
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Repeats").focus();
    h.step();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.get_by_role_and_label(egui::accesskit::Role::TextInput, "Repeats").type_text(&repeats.to_string());
    h.run_steps(2);
}

#[test]
fn results_views_use_the_stochastic_run_and_selection() {
    let dir = std::env::temp_dir().join(format!("hwacha-ssa-results-{}", std::process::id()));
    let mut h = stochastic_panel(&dir);
    for repeats in [1, 100] {
        h.state_mut().project_mut().unwrap().selection.clear();
        if repeats > 1 { set_repeats(&mut h, repeats); }
        run_stochastic(&mut h, repeats);
        h.state_mut().show_tab(Tab::Text);
        h.run_steps(4);
        h.get_by_label("201 rows × 4 columns");
        h.state_mut().project_mut().unwrap().selection = vec!["C".into()];
        h.run_steps(4);
        h.get_by_label("201 rows × 2 columns");
        h.get_by_role_and_label(egui::accesskit::Role::Label, "C");
        let plotted = h.state().plotted();
        if repeats == 1 {
            assert_eq!(names(&plotted), ["C"]);
        } else {
            assert_eq!(names(&plotted), ["[C]", "[C] mean", "[C] ± SD"]);
        }
        h.state_mut().show_tab(Tab::Plot3d);
        h.run_steps(4);
        let expected_points: usize = plotted.iter().map(|s| s.points.len()).sum();
        assert!(expected_points > 0);
        assert_eq!(hwacha::plot3d::geometry(&h.ctx, "lines").len(), expected_points);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The y range the stochastic plot shows.
fn view(h: &Harness<'_, HwachaApp>) -> [f64; 2] { h.ctx.data(|d| d.get_temp(egui::Id::unique("stochastic_plot_view"))).unwrap() }

/// The Plotting tab's Graph options, from the Stochastic plot: a typed y range holds through a run.
#[test]
fn graph_options_fix_y_axis() {
    let dir = std::env::temp_dir().join(format!("hwacha-ssa-y-{}", std::process::id()));
    let mut h = stochastic_panel(&dir);
    run_stochastic(&mut h, 1);
    h.get_by_label("Graph options").click();
    h.run_steps(3);
    h.get_by_label("Axes").click();
    h.run_steps(3);
    h.get_by_label("Fix y-axis").click();
    h.run_steps(3);
    for (l, v) in [("Max", "70"), ("Min", "-5")] {
        h.query_all_by_label(l).last().unwrap().focus();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.query_all_by_label(l).last().unwrap().type_text(v);
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(3);
    }
    let p = h.state_mut().project_mut().unwrap();
    assert!(p.y_fixed && [p.y_min, p.y_max] == [-5.0, 70.0], "{} {} {}", p.y_fixed, p.y_min, p.y_max);
    run_stochastic(&mut h, 1);
    assert_eq!(view(&h), [-5.0, 70.0]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Graph options from the Stochastic plot: Show grid is the project's, the plot still draws without it.
#[test]
fn graph_options_grid() {
    let dir = std::env::temp_dir().join(format!("hwacha-ssa-grid-{}", std::process::id()));
    let mut h = stochastic_panel(&dir);
    run_stochastic(&mut h, 1);
    h.get_by_label("Graph options").click();
    h.run_steps(3);
    h.get_by_label("Grid").click();
    h.run_steps(3);
    h.get_by_label("Show grid").click();
    h.run_steps(3);
    assert!(!h.state_mut().project_mut().unwrap().grid);
    h.ctx.data_mut(|d| d.remove::<[f64; 2]>(egui::Id::unique("stochastic_plot_view")));
    h.run_steps(2);
    view(&h);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The panel: Time Course's Y Axis list under the Gillespie settings, a seeded 100-run ensemble plotted.
#[test]
fn panel_snapshot() {
    let dir = std::env::temp_dir().join(format!("hwacha-ssa-{}", std::process::id()));
    let mut h = stochastic_panel(&dir);
    for l in ["Fixed grid", "Random seed", "Show individual trajectories", "Show mean", "Show +/- SD", "Select All", "Unselect All", "X Axis"] {
        assert!(h.query_all_by_label_contains(l).next().is_some(), "no {l} in the Stochastic panel");
    }
    h.get_by_label("Random seed").click();
    steps_until(&mut h, "the seed field", |h| h.query_all_by_label("Seed").next().is_some());
    set_repeats(&mut h, 100);
    run_stochastic(&mut h, 100);
    h.get_by_label("Stochastic, 100 repeats, seed 0");
    h.snapshot_options("stochastic_dark", &SnapshotOptions::new().max_failed_pixels(400));
    let _ = std::fs::remove_dir_all(&dir);
}

fn curve(h: &Harness<'_, HwachaApp>, name: &str) -> Vec<[f64; 2]> {
    h.state().plotted().into_iter().find(|s| s.name == name).unwrap().points
}

#[test]
fn plotting_switches_between_last_results_without_running() {
    let dir = std::env::temp_dir().join(format!("hwacha-ssa-switch-{}", std::process::id()));
    let mut h = stochastic_panel(&dir);
    assert!(h.query_by_label_contains("No plot yet").is_some());
    h.get_by_label("Time Course").click();
    steps_until(&mut h, "Time Course controls", |h| h.query_by_label("Simulate").is_some());
    h.get_by_label("Simulate").click();
    steps_until(&mut h, "ODE plot", |h| h.query_by_label("Time Course (ODE)").is_some());
    let ode = curve(&h, "A");

    h.get_by_label("Stochastic").click();
    steps_until(&mut h, "empty stochastic plot", |h| h.query_by_label_contains("No plot yet").is_some());
    run_stochastic(&mut h, 1);
    let trajectory = curve(&h, "A");
    let n = h.state_mut().project_mut().unwrap().history.len();

    h.get_by_label("Time Course").click();
    steps_until(&mut h, "previous ODE plot", |h| h.query_by_label("Time Course (ODE)").is_some());
    assert_eq!(curve(&h, "A"), ode);
    h.get_by_label("Stochastic").click();
    steps_until(&mut h, "previous stochastic plot", |h| h.query_by_label_contains("Stochastic, 1 repeats").is_some());
    assert_eq!(curve(&h, "A"), trajectory);
    assert!(h.state().shows(Tab::Plot));
    assert!(!h.state_mut().is_busy());
    assert_eq!(h.state_mut().project_mut().unwrap().history.len(), n);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn history_replays_random_seed_and_keeps_only_settings() {
    let dir = std::env::temp_dir().join(format!("hwacha-ssa-history-{}", std::process::id()));
    let mut h = stochastic_panel(&dir);
    h.state_mut().project_mut().unwrap().x_axis = "B".into();
    set_repeats(&mut h, 100);
    run_stochastic(&mut h, 100);
    let mean = curve(&h, "[A] mean");
    let (summary, seed) = {
        let entry = &h.state_mut().project_mut().unwrap().history[0];
        assert!(hwacha_engine::serde_json::to_value(entry).unwrap().get("result").is_none());
        (entry.summary(), entry.settings.as_ref().unwrap().stochastic.as_ref().unwrap().seed)
    };
    let title = format!("Stochastic, 100 repeats, seed {seed}");
    assert!(h.query_by_label(&title).is_some());
    h.get_by_label("History").click();
    steps_until(&mut h, "stochastic History entry", |h| h.query_by_label("Run again").is_some());
    h.get_by_label_contains(&summary).click();
    steps_until(&mut h, "restored stochastic settings", |h| h.query_all_by_label("Seed").next().is_some());
    assert!(h.state().shows(Tab::Plot));
    assert!(h.query_by_label_contains("No plot yet").is_some());
    run_stochastic(&mut h, 100);
    assert!(h.query_by_label(&title).is_some());
    assert_eq!(curve(&h, "[A] mean"), mean);

    h.get_by_label("History").click();
    steps_until(&mut h, "Run again", |h| h.query_all_by_label("Run again").count() == 2);
    h.query_all_by_label("Run again").last().unwrap().click();
    steps_until(&mut h, "Run again result", |h| h.query_by_label(&title).is_some() && h.query_by_label("Run stochastic").is_some());
    assert_eq!(curve(&h, "[A] mean"), mean);
    let _ = std::fs::remove_dir_all(&dir);
}
