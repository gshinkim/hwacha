//! Stochastic workspace: Gillespie SSA, one run or an ensemble, kept apart from the deterministic
//! time course because its settings differ. The engine does the runs (`gillespie_with_progress`, all
//! cores) and the per-time-point mean and standard deviation; this tab only asks and plots.
//! Variables, X Axis and slider values are the Time Course panel's (its Y Axis list sits under these controls).
use super::{AppCtx, Job, Series, Workspace, series_color};
use elegance::{Accent, Button, Callout, CalloutTone, Checkbox, ProgressBar, TextInput};
use hwacha_engine::serde_json::json;
use hwacha_engine::{Ctx, Error, Stochastic as Ssa, TimeCourse, TimeCourseRequest};

/// ponytail: runs kept and drawn one by one; past ~50 they are a smear, a density plot if more are wanted
pub const TRACES: usize = 50;

pub struct Stochastic {
    start: String,
    end: String,
    points: String,
    runs: String,
    /// used when `random` is off
    seed: String,
    random: bool,
    /// off: each run at its own reaction events (no mean or sd)
    fixed_grid: bool,
    traces: bool,
    show_mean: bool,
    show_sd: bool,
    /// the shown result is at reaction events (Fixed grid was off when it ran)
    events: bool,
    job: Option<Job<TimeCourse>>,
    done: (u64, u64),
    result: Option<TimeCourse>,
    error: Option<String>,
}

impl Default for Stochastic {
    fn default() -> Self {
        Stochastic { start: "0".into(), end: "20".into(), points: "201".into(), runs: "100".into(), seed: String::new(), random: true,
                     fixed_grid: true, traces: true, show_mean: true, show_sd: true, events: false, job: None, done: (0, 0), result: None, error: None }
    }
}

/// The request the tab sends: every floating species (empty selection), `runs` replicates from `seed`.
pub fn request(start: f64, end: f64, points: usize, runs: usize, seed: u64) -> TimeCourseRequest {
    TimeCourseRequest { start_time: start, end_time: end, number_of_points: points,
                        stochastic: Some(Ssa { replicates: runs, seed }), ..Default::default() }
}

/// Run on a worker: progress frames `{"done", "total"}` per finished batch; cancel keeps the runs done.
/// The first `traces` runs come back one by one, at reaction events with `event_times`.
pub fn run(ctx: &Ctx, source: &str, mut req: TimeCourseRequest, traces: usize, event_times: bool) -> Result<TimeCourse, Error> {
    crate::sim::default_selection(ctx, source, &mut req)?;
    hwacha_engine::gillespie_with_progress(source, &req, traces, event_times, ctx.cancel_flag(), &|d, n| ctx.progress(json!({"done": d, "total": n})))
}

impl Stochastic {
    /// The tab's times, runs and seed on the Time Course panel's request (variables, slider values).
    fn parsed(&self, tc: &TimeCourseRequest) -> Result<TimeCourseRequest, String> {
        let f = |s: &str, what: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or(format!("{what} is not a number"));
        let (start, end) = (f(&self.start, "Start time")?, f(&self.end, "End time")?);
        if start >= end { return Err("End time must be after Start time".into()); }
        let points = self.points.trim().parse::<usize>().ok().filter(|p| *p >= 2).ok_or("Points must be a whole number, 2 or more")?;
        let runs = self.runs.trim().parse::<usize>().ok().filter(|r| *r >= 1).ok_or("Repeats must be a whole number, 1 or more")?;
        let seed = if self.random {
            web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64 % 1_000_000)
        } else {
            self.seed.trim().parse::<u64>().map_err(|_| "Seed must be a whole number (or tick Random seed)")?
        };
        // Gillespie always starts from the initial conditions (with slider values applied)
        Ok(TimeCourseRequest { selection_list: tc.selection_list.clone(), variable_values: tc.variable_values.clone(), ..request(start, end, points, runs, seed) })
    }

    fn poll(&mut self) {
        let Some(job) = &mut self.job else { return };
        for p in job.progress.try_iter() { self.done = (p["done"].as_u64().unwrap_or(0), p["total"].as_u64().unwrap_or(0)); }
        match job.take() {
            None => {}
            Some(Ok(tc)) => { self.result = Some(tc); self.job = None; }
            Some(Err(e)) => { self.error = Some(e); self.job = None; }
        }
    }
}

/// What to draw: kept runs, mean, mean ± sd; `steps`: the runs are at their reaction events (no grid), so
/// they are drawn as staircases and there is no mean or sd to draw.
#[derive(Clone, Copy)]
pub struct Show { pub traces: bool, pub mean: bool, pub sd: bool, pub steps: bool }

/// Against column `x` (time if the run lacks it), per variable in one colour: each kept run thin and faint
/// ("[A]"), the ± 1 sd band edges dashed ("[A] ± SD"), the mean thicker on top ("[A] mean").
pub fn series(tc: &TimeCourse, x: &str, show: Show, dark: bool) -> Vec<Series> {
    let xi = tc.column_names.iter().position(|c| c == x).unwrap_or(0);
    let n = tc.runs.first().map_or(0, |r| r.first().map_or(0, Vec::len));
    let ys: Vec<usize> = (1..tc.column_names.len()).filter(|&c| c != xi && !tc.column_names[c].ends_with(" sd")).collect();
    let slot = |name: &str| ys.iter().position(|&c| tc.column_names[c] == name).unwrap_or(0);
    let pts = |rows: &[Vec<f64>], c: usize| rows.iter().map(|r| [r[xi], r[c]]).collect::<Vec<_>>();
    // a Gillespie state holds until the next event: step to each new value at its event time
    let stairs = |p: Vec<[f64; 2]>| p.iter().enumerate().flat_map(|(i, q)| (i > 0).then(|| [q[0], p[i - 1][1]]).into_iter().chain([*q])).collect();
    let mut out = vec![];
    if show.traces {
        for (k, &c) in ys.iter().enumerate().filter(|(_, c)| **c < n) {
            let rgb = series_color(k, dark).gamma_multiply(0.35);
            // one legend entry per variable: egui_plot groups lines of the same name
            out.extend(tc.runs.iter().map(|r| {
                let p = if show.steps && xi == 0 { stairs(pts(r, c)) } else { pts(r, c) };
                Series { rgb: Some(rgb), width: 1.0, ..Series::line(format!("[{}]", tc.column_names[c]), p).styled(k, 0) }
            }));
        }
    }
    if show.steps { return out; }
    for (c, name) in tc.column_names.iter().enumerate().skip(1).filter(|(c, _)| *c != xi) {
        let base = name.strip_suffix(" + sd").or_else(|| name.strip_suffix(" - sd"));
        if !(if base.is_some() { show.sd } else { show.mean }) || base == Some(x) { continue; }
        let label = match base { Some(b) => format!("[{b}] ± SD"), None => format!("[{name}] mean") };
        let s = Series::line(label, pts(&tc.rows, c)).styled(slot(base.unwrap_or(name)), base.is_some() as u8);
        out.push(if base.is_some() { s } else { Series { width: 2.5, ..s } });
    }
    out
}

/// The Graph options on `series`: line widths scale with Line width (2 is the default), and a species' picked
/// colour (keyed by its name, as on the Plotting tab) colours its runs, band and mean. Returns one colour row per species.
pub(crate) fn style(series: &mut [Series], p: &crate::project::Project) -> Vec<Series> {
    let mut rows: Vec<Series> = vec![];
    for s in series {
        let name = s.name.trim_start_matches('[').split(']').next().unwrap_or_default().to_string();
        let c = p.colors.get(&name).map(|c| egui::Color32::from_rgb(c[0], c[1], c[2]));
        // a run is "[A]", faint as in `series`
        if let Some(c) = c { s.rgb = Some(if s.name.ends_with(']') { c.gamma_multiply(0.35) } else { c }); }
        // a species' own width and dash (Graph options, Lines) apply to its runs and mean; the sd band keeps its dash
        let own = p.line_styles.get(&name).copied().unwrap_or_default();
        s.width *= own.width.unwrap_or(p.line_width) / 2.0;
        if let Some(d) = own.dash && !s.name.ends_with(" SD") { s.dash = d; }
        if !rows.iter().any(|r| r.name == name) { rows.push(Series { rgb: c, ..Series::line(name, vec![]).styled(s.color.unwrap_or(0), 0) }); }
    }
    rows
}

impl Workspace for Stochastic {
    fn name(&self) -> &'static str { "stochastic" }
    fn tab_label(&self) -> &str { "Stochastic" }

    fn controls(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        self.poll();
        let running = self.job.is_some();
        // two rows, so the fields fit the control panel
        ui.horizontal(|ui| {
            for (v, label, id) in [(&mut self.start, "Start time", "ssa_start"), (&mut self.end, "End time", "ssa_end"), (&mut self.points, "Points", "ssa_points")] {
                ui.add_enabled(!running, TextInput::new(v).label(label).desired_width(70.0).id_salt(id));
            }
        });
        ui.horizontal(|ui| {
            ui.add_enabled(!running, TextInput::new(&mut self.runs).label("Repeats").desired_width(70.0).id_salt("ssa_runs"));
            if !self.random {
                ui.add_enabled(!running, TextInput::new(&mut self.seed).label("Seed").desired_width(90.0).id_salt("ssa_seed"))
                    .on_hover_text("Same seed, same runs. Run i of an ensemble uses seed + i.");
            }
        });
        ui.add(Checkbox::new(&mut self.fixed_grid, "Fixed grid"))
            .on_hover_text("On: every run on the Points grid. Off: each run at its own reaction events, as a staircase (no mean or SD).");
        if ui.add(Checkbox::new(&mut self.random, "Random seed")).changed() && !self.random && self.seed.trim().is_empty() {
            // start from the last run's seed, so unticking reproduces what is on screen
            self.seed = self.result.as_ref().and_then(|t| t.seed).unwrap_or(0).to_string();
        }
        ui.add(Checkbox::new(&mut self.traces, "Show individual trajectories"))
            .on_hover_text(format!("Each run thin and faint under the mean (the first {TRACES})"));
        // runs at their own reaction events share no time points: nothing to average
        for (v, label) in [(&mut self.show_mean, "Show mean"), (&mut self.show_sd, "Show +/- SD")] {
            let r = ui.add_enabled(self.fixed_grid, Checkbox::new(v, label));
            if !self.fixed_grid { r.on_disabled_hover_text("Needs Fixed grid"); }
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(job) = &self.job {
                if crate::jobs::stop_clicked(&ui.add(Button::new("Stop").accent(Accent::Red))) { job.cancel(); }
                let (d, n) = self.done;
                ui.add(ProgressBar::new(if n > 0 { d as f32 / n as f32 } else { 0.0 }).desired_width(200.0));
                ui.label(format!("{d} of {n} runs"));
            } else {
                let p = self.parsed(&ctx.time_course);
                let why = p.as_ref().err().cloned();
                if ui.add(Button::new("Run stochastic").accent(Accent::Green).enabled(why.is_none()).disabled_reason(why)).clicked() {
                    if let Ok(req) = p {
                        let src = ctx.antimony().to_string();
                        self.done = (0, req.stochastic.as_ref().map_or(1, |s| s.replicates) as u64);
                        (self.result, self.error) = (None, None);
                        let events = !self.fixed_grid;
                        self.events = events;
                        self.job = Some(ctx.runner.spawn(move |c| run(c, &src, req, TRACES, events)));
                    }
                }
            }
            if let Some(tc) = &self.result {
                let k = tc.replicates.unwrap_or(1);
                ui.label(format!("{k} run{}, seed {}{}{}", if k == 1 { "" } else { "s" }, tc.seed.unwrap_or(0),
                                 if k > 1 && !self.events { ": mean ± 1 sd" } else { "" }, if tc.cancelled == Some(true) { " (stopped early)" } else { "" }));
            }
        });
    }

    fn output(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        if let Some(e) = &self.error {
            Callout::new(CalloutTone::Danger).title("Stochastic run failed").body(e.clone()).tinted().show(ui, |_| {});
        }
        let dark = crate::workspaces::plot_dark(ui.ctx());
        // an X Axis variable picked after the run is not in it yet: time until the next run
        let x = self.result.as_ref().and_then(|tc| tc.column_names.iter().find(|c| **c == ctx.x_axis)).map_or("time", |c| c.as_str());
        let mut series = self.result.as_ref().map_or(vec![], |tc| series(tc, x, Show { traces: self.traces, mean: self.show_mean, sd: self.show_sd, steps: self.events }, dark));
        // the Plotting tab's Graph options: one colour row per species, measured data over the runs
        let mut rows = vec![];
        if let Some(g) = &ctx.graph {
            rows = style(&mut series, g.project);
            if x == "time" && !g.project.datasets.is_empty() {
                crate::panels::data_series(&mut rows, &g.project.datasets);
                series.extend(rows.iter().filter(|r| r.markers).cloned());
            }
        }
        if !series.is_empty() {
            ui.horizontal(|ui| { super::reset_view_button(ui); crate::panels::graph_options_button(ui, "stochastic_plot") });
            if let Some(g) = &mut ctx.graph && let Err(e) = crate::panels::graph_options(ui, "stochastic_plot", g.project, g.fields, g.font, &rows, false) {
                ctx.error(e);
            }
        }
        crate::panels::plot_styled(ui, "stochastic_plot", x, "molecules", &series, ctx.graph.as_ref().map(|g| &*g.project));
    }
}
