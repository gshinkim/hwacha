//! Calibrate's Results tab: apply and export, the fit's status, its statistics and estimates.
use super::{Calibrate, f, muted, s};
use crate::workspaces::{AppCtx, num};
use egui::RichText;
use elegance::{Accent, Badge, BadgeTone, Button, Callout, CalloutTone};
use hwacha_engine::serde_json::{self, Value, json};

pub(super) fn show(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &mut AppCtx) {
    let Some(r) = c.result.clone() else { ui.label(muted(ui, "No fit yet. Run one below; the result appears here.")); return };
    egui::ScrollArea::both().id_salt("cal_results").auto_shrink([false, false]).show(ui, |ui| {
        if c.stale() {
            Callout::new(CalloutTone::Warning).title("Model changed since this fit").body("The model text is not the one this fit ran on. Run again to fit the current model.").tinted().show(ui, |_| {});
            ui.add_space(4.0);
        }
        actions(c, ui, ctx, &r);
        ui.add_space(4.0);
        report(c, ui, &r);
    });
}

/// Apply and export.
fn actions(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &mut AppCtx, r: &Value) {
    let status = s(&r["status"]);
    ui.horizontal_wrapped(|ui| {
        if ui.add(Button::new("Apply to model…").accent(Accent::Blue)).on_hover_text("Shows the change as a diff; nothing changes until you apply it").clicked() {
            let t = if status == "converged" { "Fitted parameters".to_string() } else { format!("Fitted parameters (warning: the fit ended {status})") };
            ctx.propose_model(t, s(&r["antimony"]));
        }
        if ui.add(Button::new("Export JSON").outline()).on_hover_text("Problem, result and engine version").clicked() {
            let body = serde_json::to_string_pretty(&json!({"problem": c.ran, "result": r, "engine": concat!("hwacha ", env!("CARGO_PKG_VERSION"))})).unwrap_or_default();
            c.save(ctx, "JSON", "json", "calibration.json", body);
        }
        if ui.add(Button::new("Export CSV").outline()).on_hover_text("Fitted trajectories and data, long format").clicked() {
            c.save(ctx, "CSV", "csv", "calibration.csv", c.csv(r));
        }
        if ui.add(Button::new("Export Python script").outline().enabled(c.script.is_none()))
            .on_hover_text("A standalone script that repeats this fit with tellurium_nitro and scipy, for your own Python. Hwacha does not run it.").clicked() {
            c.script = Some(ctx.spawn("calib.script", json!({"problem": c.ran})));
        }
    });
}

fn report(c: &Calibrate, ui: &mut egui::Ui, r: &Value) {
    let status = s(&r["status"]);
    let (tone, title) = match status.as_str() {
        "converged" => (CalloutTone::Success, "Converged"),
        "maxiter" => (CalloutTone::Warning, "Stopped: iteration/evaluation limit reached"),
        "cancelled" => (CalloutTone::Warning, "Cancelled: partial result"),
        _ => (CalloutTone::Danger, "Failed"),
    };
    let caveat = if status == "converged" { "The optimizer's own tests were met; this is not a proof of the best possible answer. " } else { "" };
    Callout::new(tone).title(title).body(format!("{caveat}{}", s(&r["message"]))).multiline().tinted().show(ui, |_| {});
    ui.add_space(4.0);
    // the estimates first: they are what a fit is for
    let init: Vec<(String, Value)> = c.ran.as_ref().and_then(|p| p["parameters"].as_array().cloned()).unwrap_or_default().into_iter().map(|p| (s(&p["id"]), p)).collect();
    egui::ScrollArea::horizontal().id_salt("cal_est_scroll").show(ui, |ui| egui::Grid::new("cal_est").num_columns(6).spacing([14.0, 4.0]).striped(true).show(ui, |ui| {
        for h in ["Parameter", "Initial", "Estimate", "95% CI", "Bounds", "Notes"] { ui.label(muted(ui, h).small()); }
        ui.end_row();
        for p in r["parameters"].as_array().into_iter().flatten() {
            let id = s(&p["id"]);
            let q = init.iter().find(|x| x.0 == id).map(|x| &x.1);
            ui.label(RichText::new(&id).monospace());
            ui.label(q.map_or(String::new(), |q| num(f(&q["value"]))));
            ui.label(RichText::new(num(f(&p["estimate"]))).monospace().strong());
            match p["ci95"].as_array() {
                Some(c) => ui.label(RichText::new(format!("{} to {}", num(f(&c[0])), num(f(&c[1])))).monospace()),
                None => ui.label(muted(ui, "not available")).on_hover_text("Withheld: ill-conditioned, too few points, or failed simulations (see the message above)"),
            };
            ui.label(q.map_or(String::new(), |q| format!("{} to {} ({})", num(f(&q["lower"])), num(f(&q["upper"])), s(&q["scale"]))));
            if p["atBound"] == true {
                ui.add(Badge::new("at bound", BadgeTone::Warning)).on_hover_text("The estimate sits on a bound: the best value may lie outside. Widen it and fit again.");
            } else { ui.label(""); }
            ui.end_row();
        }
    }));
    ui.add_space(6.0);
    let stats = [("Cost", num(f(&r["cost"])), "The final score in the units of the objective. Lower is better."),
        ("RMSE", num(f(&r["rmse"])), "Root mean squared error: the typical gap between model and data, in the data's units."),
        ("AIC", num(f(&r["aic"])), "Rewards fit, penalizes fitted parameters. Compare only across runs on the same data and objective."),
        ("AICc", r["aicc"].as_f64().map_or("not available".into(), num), "AIC corrected for few data points; prefer it when points are not many times the parameters."),
        ("BIC", num(f(&r["bic"])), "Like AIC with a stronger penalty for parameters."),
        ("Evaluations", f(&r["nEvals"]).to_string(), "Model simulations run."),
        ("Failures", f(&r["nFailures"]).to_string(), "Evaluations whose simulation failed: rejected by the engine's optimizers, penalized by Hwacha's own."),
        ("Noise σ", r["noise"].as_str().unwrap_or("").to_string(), "How the noise level of each observable was obtained (estimated values are in the exported JSON)."),
        ("Runtime", format!("{:.2} s", f(&r["runtimeSec"])), "Wall-clock time of the fit."),
        ("Condition no.", r["conditionNumber"].as_f64().map_or("not available".into(), num), "cond(JᵀJ). Very large: some parameters cannot be told apart.")];
    egui::Grid::new("cal_stats").num_columns(4).spacing([18.0, 2.0]).show(ui, |ui| {
        for half in stats.chunks(4) {
            for (k, _, d) in half { ui.label(muted(ui, *k).small()).on_hover_text(*d); }
            ui.end_row();
            for (_, v, d) in half { ui.label(RichText::new(v).monospace()).on_hover_text(*d); }
            ui.end_row();
        }
    });
}
