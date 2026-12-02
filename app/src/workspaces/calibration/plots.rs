//! Calibrate's right side: the fit plot (or the cost trace while a fit runs) over the residuals.
use super::{Calibrate, f, muted, s};
use crate::workspaces::{AppCtx, refit, reset_view_button, series_color};
use egui::RichText;
use egui_plot::{HLine, Legend, Line, Plot, Points};
use elegance::{Select, Theme};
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
        ui.label(RichText::new("Residuals (model − data)").strong());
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
