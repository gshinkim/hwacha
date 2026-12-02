//! Calibrate's right side: the fit plot (or the cost trace while a fit runs) over the residuals, or over the
//! profile likelihood curves or bootstrap histograms once one has run.
use super::{Calibrate, f, muted, s};
use crate::panels::plot_styled;
use crate::workspaces::{AppCtx, Series, plot, refit, reset_view_button, series_color};
use egui::RichText;
use egui_plot::{Bar, BarChart, Line, Plot, VLine};
use elegance::{Checkbox, SegmentedControl, Select, Theme};
use hwacha_engine::serde_json::Value;

/// Data marks at `xs`, `ys` (missing values skipped), each with the vertical bar `bar(row, y)`.
fn marks(name: String, xs: &Value, ys: &Value, bar: impl Fn(usize, f64) -> [f64; 2]) -> Series {
    let (mut points, mut bars) = (vec![], vec![]);
    for (i, (x, y)) in xs.as_array().into_iter().flatten().zip(ys.as_array().into_iter().flatten()).enumerate().filter(|(_, (_, y))| !y.is_null()) {
        points.push([f(x), f(y)]);
        bars.push(bar(i, f(y)));
    }
    Series { bars, ..Series::markers(name, points) }
}

/// The smallest and largest of `xs`; none when there are none (a line between them would run to infinity).
fn span(xs: impl Iterator<Item = f64>) -> Option<[f64; 2]> {
    let (lo, hi) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
    (lo <= hi).then_some([lo, hi])
}

/// One stem per residual, from the zero line to the residual.
fn stems(name: String, xs: &Value, rs: &Value) -> Series { marks(name, xs, rs, |_, r| [0.0, r]) }

pub(super) fn show(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &mut AppCtx) {
    let r = c.result.clone().unwrap_or(Value::Null);
    let ids: Vec<String> = r["trajectories"].as_object().map_or(vec![], |o| o.keys().cloned().collect());
    if !ids.contains(&c.plot_exp) { c.plot_exp = ids.first().cloned().unwrap_or_default(); }
    let e = c.plot_exp.clone();
    let tr = &r["trajectories"][&e];
    let exp = c.ran.as_ref().and_then(|p| p["experiments"].as_array()?.iter().find(|x| x["id"] == e.as_str()).cloned()).unwrap_or(Value::Null);
    let dark = crate::workspaces::plot_dark(ui.ctx());
    let obs: Vec<String> = exp["observables"].as_object().map_or(vec![], |o| o.keys().cloned().collect());
    let name = |o: &String| s(&exp["observables"][o]["expr"]);
    // a dose response is drawn against its swept quantity: the data's first column, the model's `dose`
    let dose = exp["kind"] == "dose";
    let (xl, mx) = if dose { (s(&exp["dose"]), &tr["dose"]) } else { ("time".to_string(), &tr["time"]) };
    // the window's height: this tab's may not be laid out on the first frame, and egui keeps the size
    let h = ui.ctx().content_rect().height();
    egui::Panel::bottom("cal_lower").resizable(true).default_size(h * 0.28).min_size(120.0).show(ui, |ui| {
        // egui keeps the size the content took: fill it, or the placeholder text shrinks the panel to its minimum
        ui.set_min_height(ui.available_height());
        ui.add_space(6.0);
        let mut view = false;
        ui.horizontal_wrapped(|ui| {
            match &c.stats {
                Some(st) => {
                    let mut t = c.lower_stats as usize;
                    let label = if st["kind"] == "profile" { "Profile likelihood" } else { "Bootstrap" };
                    ui.add(SegmentedControl::new(&mut t, ["Residuals (model − data)", label]).id_salt("cal_lower_view"));
                    c.lower_stats = t == 1;
                    view = c.lower_stats;
                }
                None => { ui.label(RichText::new("Residuals (model − data)").strong()); }
            }
            if view || obs.is_empty() { return; }
            // the menu stays open while boxes are ticked
            let menu = egui::containers::menu::MenuButton::new("Residuals…")
                .config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside));
            menu.ui(ui, |ui| for o in &obs {
                let n = name(o);
                ui.add(Checkbox::new(c.resid_show.entry(n.clone()).or_insert(true), n));
            }).0.on_hover_text("Which observables the residual plot shows");
        });
        if view && let Some(st) = c.stats.clone() { return stats(c, ui, &st); }
        if r.is_null() { ui.label(muted(ui, "The residuals of a fit appear here.")); return; }
        let res = &r["residuals"][&e];
        let shown: Vec<(usize, &String)> = obs.iter().enumerate().filter(|(_, o)| c.resid_show.get(&name(o)).copied().unwrap_or(true)).collect();
        // all unnamed: no legend on the short residual plot (it would cover stems); Residuals… picks what shows
        let zero = span(exp["time"].as_array().into_iter().flatten().map(f)).map(|[lo, hi]| vec![[lo, 0.0], [hi, 0.0]]).unwrap_or_default();
        let mut series = vec![Series { rgb: Some(Theme::current(ui.ctx()).palette.text_faint), width: 1.0, ..Series::line("", zero) }];
        series.extend(shown.iter().map(|(i, o)| stems(String::new(), &exp["time"], &res[o.as_str()]).styled(*i, 0)));
        // the project's Graph options without its fixed y range (that is for values): grid and grid strength only
        let mut g = ctx.graph.as_mut().map(|g| &mut *g.project);
        let fixed = g.as_mut().map(|p| std::mem::replace(&mut p.y_fixed, false));
        // residuals are signed: never on a log y axis
        let log_y = g.as_mut().map(|p| std::mem::replace(&mut p.log_y, false));
        plot_styled(ui, "cal_res", &xl, "residual", &series, g.as_deref());
        if let (Some(p), Some(f), Some(l)) = (g, fixed, log_y) { (p.y_fixed, p.log_y) = (f, l); }
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
        // while a fit runs, and until its result is in, the best cost so far
        if c.fit.is_some() || (c.result.is_none() && !c.trace.is_empty()) {
            ui.label(RichText::new("Best cost so far").strong());
            let col = series_color(0, dark);
            crate::workspaces::on_plot_bg(ui, |ui| Plot::new("cal_trace").x_axis_label("evaluations").y_axis_label("best cost")
                .show(ui, |p| { if refit(p.ctx(), "cal_trace") { p.set_auto_bounds(true); } p.line(Line::new("best cost", c.trace.clone()).color(col).width(1.5)) }));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Fitted trajectories vs data").strong());
            reset_view_button(ui);
        });
        // on its own row: the plot pane is narrow, a select beside the title runs off its edge
        if ids.len() > 1 { ui.add(Select::strings("cal_pexp", &mut c.plot_exp, ids.clone()).label("Experiment").width(ui.available_width().min(240.0))); }
        if r.is_null() { ui.label(muted(ui, "No fit yet. Import data, choose parameters and run a fit on the left. The result appears here.")); return; }
        if let Some(err) = tr["error"].as_str() { ui.label(RichText::new(err).color(Theme::current(ui.ctx()).palette.red)); }
        // model and data share a name: one legend entry, a click hides both
        let series: Vec<Series> = obs.iter().enumerate().flat_map(|(i, o)| {
            let ob = &exp["observables"][o];
            let model: Vec<[f64; 2]> = mx.as_array().into_iter().flatten().zip(tr[o].as_array().into_iter().flatten())
                .filter(|(_, y)| !y.is_null()).map(|(x, y)| [f(x), f(y)]).collect();
            // a point without its own sd (it took the weighting's sigma) gets no bar
            let data = marks(name(o), &exp["time"], &ob["values"], |k, y| ob["sd"][k].as_f64().map_or([f64::NAN; 2], |e| [y - e, y + e]));
            [Series::line(name(o), model).styled(i, 0), data.styled(i, 0)]
        }).collect();
        // the chart's text alternative: its axes and each observable's model and data point counts
        let text = series.chunks(2).map(|m| format!("{}: model {} points, data {} points", m[0].name, m[0].points.len(), m[1].points.len())).collect::<Vec<_>>().join("; ");
        let resp = plot_styled(ui, "cal_fit", &xl, "value", &series, ctx.graph.as_ref().map(|g| &*g.project)).response;
        resp.widget_info(|| egui::WidgetInfo { current_text_value: Some(text.clone()), ..egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, format!("Fit plot: value against {xl}")) });
    });
}

/// The profile curve cut where it rises past `cap` (a steep walk would flatten the threshold line), so the autoscale
/// shows the curve near its minimum. Unchanged if `cap` is not positive or the cut leaves under two points.
fn clip(pts: Vec<[f64; 2]>, cap: f64) -> Vec<[f64; 2]> {
    let mut cut = vec![];
    for (k, q) in pts.iter().enumerate() {
        if k > 0 && (pts[k - 1][1] > cap) != (q[1] > cap) {
            let a = pts[k - 1];
            cut.push([a[0] + (cap - a[1]) / (q[1] - a[1]) * (q[0] - a[0]), cap]);
        }
        if q[1] <= cap { cut.push(*q); }
    }
    if cap > 0.0 && cut.len() >= 2 { cut } else { pts }
}

/// Profile curves (objective − optimum against the value, with the threshold line) or bootstrap histograms (with the
/// interval's ends), one plot per parameter, under the verdict lines.
fn stats(c: &Calibrate, ui: &mut egui::Ui, st: &Value) {
    let pal = Theme::current(ui.ctx()).palette;
    if c.stale() { ui.label(RichText::new("Model changed since this fit: these results are for the old model.").color(pal.amber)); }
    for v in super::results::verdicts(st) { ui.label(RichText::new(v).monospace()); }
    let ps = st["params"].as_array().cloned().unwrap_or_default();
    if ps.is_empty() { ui.label(muted(ui, if c.stat.is_some() { "Results appear here as each parameter finishes." } else { "Nothing finished." })); return; }
    let dark = crate::workspaces::plot_dark(ui.ctx());
    // ponytail: one column per parameter; many parameters get narrow plots, a parameter picker if that bites
    ui.columns(ps.len(), |cols| for (i, (ui, p)) in cols.iter_mut().zip(&ps).enumerate() {
        let id = s(&p["id"]);
        if st["kind"] == "profile" {
            let (f0, thr) = (f(&st["fOpt"]), f(&st["threshold"]));
            let pts: Vec<[f64; 2]> = p["points"].as_array().into_iter().flatten().map(|q| [f(&q[0]), f(&q[1]) - f0]).collect();
            let pts = clip(pts, 5.0 * thr);
            // unnamed, so no legend over the curve's right arm: the x axis names the parameter
            let line = span(pts.iter().map(|q| q[0])).map(|[lo, hi]| Series { rgb: Some(pal.text_muted), dash: 1, width: 1.0, ..Series::line("", vec![[lo, thr], [hi, thr]]) });
            let text = format!("curve {} points{}", pts.len(), if line.is_some() { format!(", threshold at {}", crate::workspaces::num(thr)) } else { String::new() });
            let series: Vec<Series> = std::iter::once(Series::line("", pts).styled(i, 0)).chain(line).collect();
            let resp = plot(ui, &format!("cal_prof_{id}"), &id, "Δ objective", &series).response;
            resp.widget_info(|| egui::WidgetInfo { current_text_value: Some(text.clone()), ..egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, format!("Profile plot: {id}")) });
        } else {
            let xs: Vec<f64> = p["values"].as_array().into_iter().flatten().map(f).filter(|x| x.is_finite()).collect();
            let (lo, hi) = xs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
            let nb = ((xs.len() as f64).sqrt() as usize).clamp(5, 30);
            let w = if hi > lo { (hi - lo) / nb as f64 } else { lo.abs().max(1e-12) * 0.01 };
            let mut count = vec![0.0; nb];
            for x in &xs { count[(((x - lo) / w) as usize).min(nb - 1)] += 1.0; }
            let bars = count.iter().enumerate().filter(|(_, n)| **n > 0.0).map(|(k, n)| Bar::new(lo + (k as f64 + 0.5) * w, *n).width(w)).collect();
            let text = format!("{} replicates in {} bars", xs.len(), count.iter().filter(|n| **n > 0.0).count());
            let resp = crate::workspaces::on_plot_bg(ui, |ui| Plot::new(format!("cal_boot_{id}")).x_axis_label(id.clone()).y_axis_label("replicates").show(ui, |pl| {
                if refit(pl.ctx(), &format!("cal_boot_{id}")) { pl.set_auto_bounds(true); }
                pl.bar_chart(BarChart::new(id.clone(), bars).color(series_color(i, dark)));
                for k in ["lower", "upper"] { if let Some(x) = p[k].as_f64() { pl.vline(VLine::new("95% interval", x).color(pal.text_muted)); } }
            })).response;
            resp.widget_info(|| egui::WidgetInfo { current_text_value: Some(text.clone()), ..egui::WidgetInfo::labeled(egui::accesskit::Role::Image, true, format!("Bootstrap histogram: {id}")) });
        }
    });
}

#[cfg(test)]
mod tests {
    use hwacha_engine::serde_json::json;

    /// One stem per measured residual, from zero to the residual; a missing residual has none.
    #[test]
    fn residual_stems_drawn() {
        let s = super::stems("S1".into(), &json!([0.0, 1.0, 2.0, 4.0]), &json!([0.5, null, -0.25, 0.1]));
        assert_eq!(s.points, vec![[0.0, 0.5], [2.0, -0.25], [4.0, 0.1]]);
        assert_eq!(s.bars, vec![[0.0, 0.5], [0.0, -0.25], [0.0, 0.1]]);
    }

    /// A steep profile is cut where it crosses the cap, both sides.
    #[test]
    fn profile_clipped_at_cap() {
        let c = super::clip(vec![[0.0, 100.0], [1.0, 0.0], [2.0, 20.0]], 10.0);
        assert_eq!(c, vec![[0.9, 10.0], [1.0, 0.0], [1.5, 10.0]]);
    }

    /// No x values, no span: the residual zero line and the profile threshold are left out, not drawn to ±inf.
    #[test]
    fn span_of_nothing_is_none() {
        assert_eq!(super::span([].into_iter()), None);
        assert_eq!(super::span([2.0, 0.5, 1.0].into_iter()), Some([0.5, 2.0]));
    }

    /// A profiled parameter with no points draws no threshold line.
    #[test]
    fn empty_profile_has_no_threshold() {
        use egui_kittest::{Harness, kittest::{NodeT, Queryable}};
        let st = json!({"kind": "profile", "fOpt": 1.0, "threshold": 1.92, "params": [{"id": "k1", "points": []}]});
        let h = Harness::new_ui(|ui| super::stats(&super::super::Calibrate::default(), ui, &st));
        assert_eq!(h.get_by_label("Profile plot: k1").accesskit_node().value(), Some("curve 0 points".into()));
    }
}
