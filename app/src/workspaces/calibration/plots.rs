//! Calibrate's right side: the fit plot (or the cost trace while a fit runs) over the residuals, or over the
//! profile likelihood curves or bootstrap histograms once one has run.
use super::{Calibrate, f, muted, s};
use crate::workspaces::{AppCtx, Series, plot, refit, reset_view_button, series_color};
use egui::RichText;
use egui_plot::{Bar, BarChart, HLine, Legend, Line, Plot, Points, VLine};
use elegance::{SegmentedControl, Select, Theme};
use hwacha_engine::serde_json::Value;

pub(super) fn show(c: &mut Calibrate, ui: &mut egui::Ui, _ctx: &mut AppCtx) {
    let r = c.result.clone().unwrap_or(Value::Null);
    let ids: Vec<String> = r["trajectories"].as_object().map_or(vec![], |o| o.keys().cloned().collect());
    if !ids.contains(&c.plot_exp) { c.plot_exp = ids.first().cloned().unwrap_or_default(); }
    let e = c.plot_exp.clone();
    let tr = &r["trajectories"][&e];
    let exp = c.ran.as_ref().and_then(|p| p["experiments"].as_array()?.iter().find(|x| x["id"] == e.as_str()).cloned()).unwrap_or(Value::Null);
    let dark = ui.visuals().dark_mode;
    let obs: Vec<String> = exp["observables"].as_object().map_or(vec![], |o| o.keys().cloned().collect());
    let pts = |xs: &Value, ys: &Value| -> Vec<[f64; 2]> {
        xs.as_array().into_iter().flatten().zip(ys.as_array().into_iter().flatten()).filter(|(_, y)| !y.is_null()).map(|(x, y)| [f(x), f(y)]).collect()
    };
    // the window's height: this tab's may not be laid out on the first frame, and egui keeps the size
    let h = ui.ctx().content_rect().height();
    egui::Panel::bottom("cal_lower").resizable(true).default_size(h * 0.28).min_size(120.0).show(ui, |ui| {
        // egui keeps the size the content took: fill it, or the placeholder text shrinks the panel to its minimum
        ui.set_min_height(ui.available_height());
        ui.add_space(6.0);
        match c.stats.clone() {
            Some(st) => {
                let mut t = c.lower_stats as usize;
                let name = if st["kind"] == "profile" { "Profile likelihood" } else { "Bootstrap" };
                ui.add(SegmentedControl::new(&mut t, ["Residuals (model − data)", name]).id_salt("cal_lower_view"));
                c.lower_stats = t == 1;
                if c.lower_stats { return stats(c, ui, &st); }
            }
            None => { ui.label(RichText::new("Residuals (model − data)").strong()); }
        }
        if r.is_null() { ui.label(muted(ui, "The residuals of a fit appear here.")); return; }
        // no legend on the short residual plot: the fit plot above names the colours
        Plot::new("cal_res").x_axis_label("time").y_axis_label("residual").show(ui, |p| {
            if refit(p.ctx(), "cal_res") { p.set_auto_bounds(true); }
            p.hline(HLine::new("zero", 0.0).color(Theme::current(p.ctx()).palette.text_faint));
            for (i, o) in obs.iter().enumerate() {
                p.points(Points::new(s(&exp["observables"][o]["expr"]), pts(&exp["time"], &r["residuals"][&e][o])).color(series_color(i, dark)).radius(3.0));
            }
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
        // while a fit runs, and until its result is in, the best cost so far
        if c.fit.is_some() || (c.result.is_none() && !c.trace.is_empty()) {
            ui.label(RichText::new("Best cost so far").strong());
            let col = series_color(0, dark);
            Plot::new("cal_trace").x_axis_label("evaluations").y_axis_label("best cost")
                .show(ui, |p| { if refit(p.ctx(), "cal_trace") { p.set_auto_bounds(true); } p.line(Line::new("best cost", c.trace.clone()).color(col).width(1.5)) });
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Fitted trajectories vs data").strong());
            reset_view_button(ui);
            if ids.len() > 1 { ui.add(Select::strings("cal_pexp", &mut c.plot_exp, ids.clone()).label("Experiment").width(160.0)); }
        });
        if r.is_null() { ui.label(muted(ui, "No fit yet. Import data, choose parameters and run a fit on the left. The result appears here.")); return; }
        if let Some(err) = tr["error"].as_str() { ui.label(RichText::new(err).color(Theme::current(ui.ctx()).palette.red)); }
        Plot::new("cal_fit").legend(Legend::default()).x_axis_label("time").y_axis_label("value").show(ui, |p| {
            if refit(p.ctx(), "cal_fit") { p.set_auto_bounds(true); }
            for (i, o) in obs.iter().enumerate() {
                let col = series_color(i, dark);
                let name = s(&exp["observables"][o]["expr"]);
                p.line(Line::new(name.clone(), pts(&tr["time"], &tr[o])).color(col).width(1.5));
                p.points(Points::new(name, pts(&exp["time"], &exp["observables"][o]["values"])).color(col).radius(3.0));
            }
        });
    });
}

/// Profile curves (objective − optimum against the value, with the threshold line) or bootstrap histograms (with the
/// interval's ends), one plot per parameter, under the verdict lines.
fn stats(c: &Calibrate, ui: &mut egui::Ui, st: &Value) {
    let pal = Theme::current(ui.ctx()).palette;
    if c.stale() { ui.label(RichText::new("Model changed since this fit: these results are for the old model.").color(pal.amber)); }
    for v in super::results::verdicts(st) { ui.label(RichText::new(v).monospace()); }
    let ps = st["params"].as_array().cloned().unwrap_or_default();
    if ps.is_empty() { ui.label(muted(ui, if c.stat.is_some() { "Results appear here as each parameter finishes." } else { "Nothing finished." })); return; }
    let dark = ui.visuals().dark_mode;
    // ponytail: one column per parameter; many parameters get narrow plots, a parameter picker if that bites
    ui.columns(ps.len(), |cols| for (i, (ui, p)) in cols.iter_mut().zip(&ps).enumerate() {
        let id = s(&p["id"]);
        if st["kind"] == "profile" {
            let (f0, thr) = (f(&st["fOpt"]), f(&st["threshold"]));
            let pts: Vec<[f64; 2]> = p["points"].as_array().into_iter().flatten().map(|q| [f(&q[0]), f(&q[1]) - f0]).collect();
            let (lo, hi) = pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q[0]), b.max(q[0])));
            let line = Series { rgb: Some(pal.text_muted), dash: 1, width: 1.0, ..Series::line("threshold", vec![[lo, thr], [hi, thr]]) };
            plot(ui, &format!("cal_prof_{id}"), &id, "Δ objective", &[Series::line(id.clone(), pts).styled(i, 0), line]);
        } else {
            let xs: Vec<f64> = p["values"].as_array().into_iter().flatten().map(f).filter(|x| x.is_finite()).collect();
            let (lo, hi) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
            let nb = ((xs.len() as f64).sqrt() as usize).clamp(5, 30);
            let w = if hi > lo { (hi - lo) / nb as f64 } else { lo.abs().max(1e-12) * 0.01 };
            let mut count = vec![0.0; nb];
            for x in &xs { count[(((x - lo) / w) as usize).min(nb - 1)] += 1.0; }
            let bars = count.iter().enumerate().filter(|(_, n)| **n > 0.0).map(|(k, n)| Bar::new(lo + (k as f64 + 0.5) * w, *n).width(w)).collect();
            Plot::new(format!("cal_boot_{id}")).x_axis_label(id.clone()).y_axis_label("replicates").show(ui, |pl| {
                if refit(pl.ctx(), &format!("cal_boot_{id}")) { pl.set_auto_bounds(true); }
                pl.bar_chart(BarChart::new(id.clone(), bars).color(series_color(i, dark)));
                for k in ["lower", "upper"] { if let Some(x) = p[k].as_f64() { pl.vline(VLine::new("95% interval", x).color(pal.text_muted)); } }
            });
        }
    });
}
