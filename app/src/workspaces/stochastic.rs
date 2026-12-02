//! Stochastic workspace: Gillespie SSA, one run or an ensemble, kept apart from the deterministic
//! time course because its settings differ. The engine does the runs (`gillespie_with_progress`, all
//! cores) and the per-time-point mean and standard deviation; this tab only asks and plots.
use super::{AppCtx, Job, Series, Workspace, plot};
use elegance::{Accent, Button, Callout, CalloutTone, Checkbox, ProgressBar, TextInput};
use hwacha_engine::serde_json::json;
use hwacha_engine::{Ctx, Error, Stochastic as Ssa, TimeCourse, TimeCourseRequest};

pub struct Stochastic {
    start: String,
    end: String,
    points: String,
    runs: String,
    /// blank = a new random seed each run
    seed: String,
    /// species unticked under "Plot" (kept across runs); the ±sd band on or off
    hidden: Vec<String>,
    show_sd: bool,
    job: Option<Job<TimeCourse>>,
    done: (u64, u64),
    result: Option<TimeCourse>,
    error: Option<String>,
}

impl Default for Stochastic {
    fn default() -> Self {
        Stochastic { start: "0".into(), end: "20".into(), points: "201".into(), runs: "1".into(), seed: String::new(), hidden: vec![], show_sd: true,
                     job: None, done: (0, 0), result: None, error: None }
    }
}

/// The request the tab sends: every floating species (empty selection), `runs` replicates from `seed`.
pub fn request(start: f64, end: f64, points: usize, runs: usize, seed: u64) -> TimeCourseRequest {
    TimeCourseRequest { start_time: start, end_time: end, number_of_points: points,
                        stochastic: Some(Ssa { replicates: runs, seed }), ..Default::default() }
}

/// Run on a worker: progress frames `{"done", "total"}` per finished batch; cancel keeps the runs done.
pub fn run(ctx: &Ctx, source: &str, mut req: TimeCourseRequest) -> Result<TimeCourse, Error> {
    crate::sim::default_selection(ctx, source, &mut req)?;
    hwacha_engine::gillespie_with_progress(source, &req, ctx.cancel_flag(), &|d, n| ctx.progress(json!({"done": d, "total": n})))
}

impl Stochastic {
    fn parsed(&self) -> Result<TimeCourseRequest, String> {
        let f = |s: &str, what: &str| s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).ok_or(format!("{what} is not a number"));
        let (start, end) = (f(&self.start, "Start time")?, f(&self.end, "End time")?);
        if start >= end { return Err("End time must be after Start time".into()); }
        let points = self.points.trim().parse::<usize>().ok().filter(|p| *p >= 2).ok_or("Points must be a whole number, 2 or more")?;
        let runs = self.runs.trim().parse::<usize>().ok().filter(|r| (1..=1000).contains(r)).ok_or("Runs must be a whole number from 1 to 1000")?;
        let seed = match self.seed.trim() {
            "" => web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64 % 1_000_000),
            s => s.parse::<u64>().map_err(|_| "Seed must be a whole number, or blank for a random one")?,
        };
        Ok(request(start, end, points, runs, seed))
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

    /// The mean columns: one per species.
    fn means(tc: &TimeCourse) -> Vec<&String> { tc.column_names.iter().skip(1).filter(|c| !c.ends_with(" sd")).collect() }
}

/// Mean lines solid; "X + sd" / "X - sd" dashed in X's colour (the band's edges). Species in
/// `hidden` are left out, and the sd edges too unless `show_sd`; colours stay put either way.
pub fn series(tc: &TimeCourse, hidden: &[String], show_sd: bool) -> Vec<Series> {
    let means = Stochastic::means(tc);
    tc.column_names.iter().enumerate().skip(1).filter_map(|(c, name)| {
        let base = name.strip_suffix(" + sd").or_else(|| name.strip_suffix(" - sd"));
        let sp = base.unwrap_or(name);
        if hidden.iter().any(|h| h == sp) || (base.is_some() && !show_sd) { return None; }
        let slot = means.iter().position(|m| m.as_str() == sp).unwrap_or(0);
        Some(Series::line(name.clone(), tc.rows.iter().map(|r| [r[0], r[c]]).collect()).styled(slot, base.is_some() as u8))
    }).collect()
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
            ui.add_enabled(!running, TextInput::new(&mut self.runs).label("Runs").desired_width(70.0).id_salt("ssa_runs"));
            ui.add_enabled(!running, TextInput::new(&mut self.seed).label("Seed").hint("random").desired_width(90.0).id_salt("ssa_seed"))
                .on_hover_text("Same seed, same runs. Run i of an ensemble uses seed + i.");
        });
        ui.horizontal_wrapped(|ui| {
            if let Some(job) = &self.job {
                if crate::jobs::stop_clicked(&ui.add(Button::new("Stop").accent(Accent::Red))) { job.cancel(); }
                let (d, n) = self.done;
                ui.add(ProgressBar::new(if n > 0 { d as f32 / n as f32 } else { 0.0 }).desired_width(200.0));
                ui.label(format!("{d} of {n} runs"));
            } else {
                let p = self.parsed();
                let why = p.as_ref().err().cloned();
                if ui.add(Button::new("Run stochastic").accent(Accent::Green).enabled(why.is_none()).disabled_reason(why)).clicked() {
                    if let Ok(req) = p {
                        let src = ctx.antimony().to_string();
                        self.done = (0, req.stochastic.as_ref().map_or(1, |s| s.replicates) as u64);
                        (self.result, self.error) = (None, None);
                        self.job = Some(ctx.runner.spawn(move |c| run(c, &src, req)));
                    }
                }
            }
            if let Some(tc) = &self.result {
                let k = tc.replicates.unwrap_or(1);
                ui.label(format!("{k} run{}, seed {}{}{}", if k == 1 { "" } else { "s" }, tc.seed.unwrap_or(0),
                                 if k > 1 { ": mean ± 1 sd" } else { "" }, if tc.cancelled == Some(true) { " (stopped early)" } else { "" }));
            }
        });
        // what to plot: every species runs (the engine returns them all), ticks pick the lines
        if let Some(tc) = &self.result {
            ui.label("Plot");
            ui.horizontal_wrapped(|ui| {
                for m in Self::means(tc) {
                    let mut on = !self.hidden.contains(m);
                    if ui.add(Checkbox::new(&mut on, m.as_str())).changed() {
                        if on { self.hidden.retain(|h| h != m); } else { self.hidden.push(m.clone()); }
                    }
                }
            });
            if tc.replicates.unwrap_or(1) > 1 { ui.add(Checkbox::new(&mut self.show_sd, "± 1 sd band")); }
        }
    }

    fn output(&mut self, ui: &mut egui::Ui, _ctx: &mut AppCtx) {
        if let Some(e) = &self.error {
            Callout::new(CalloutTone::Danger).title("Stochastic run failed").body(e.clone()).tinted().show(ui, |_| {});
        }
        let series = self.result.as_ref().map_or(vec![], |tc| series(tc, &self.hidden, self.show_sd));
        if !series.is_empty() { super::reset_view_button(ui); }
        plot(ui, "stochastic_plot", "time", "concentration", &series);
    }
}
