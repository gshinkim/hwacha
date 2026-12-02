//! Calibrate's lower-left panel: the parameter grid, the optimizer settings and Run.
use super::{Calibrate, METHODS, f, muted, s};
use crate::workspaces::{AppCtx, num};
use egui::RichText;
use elegance::{Accent, Badge, BadgeTone, Button, Callout, CalloutTone, Checkbox, CollapsingSection, SegmentedControl, Select, TextInput, Theme};
use hwacha_engine::serde_json::json;

pub(super) fn show(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &mut AppCtx) {
    egui::ScrollArea::both().id_salt("cal_params").auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Parameters").strong());
            let can = !c.suggested.is_empty();
            if ui.add(Button::new("Reset to suggested").outline().enabled(can)).on_hover_text("Replaces the table with fresh suggestions; your edits are discarded").clicked() {
                // unknown conditions stay: the Data tab's conditions name them
                let cond: Vec<_> = c.params.iter().filter(|p| p.source == "condition").cloned().collect();
                c.params = c.suggested.iter().cloned().chain(cond).collect();
            }
        });
        table(c, ui);
        ui.add_space(6.0);
        run(c, ui, ctx);
    });
}

fn table(c: &mut Calibrate, ui: &mut egui::Ui) {
    if c.params.is_empty() {
        ui.label(muted(ui, if c.suggest.is_some() { "Reading the model's parameters…" } else { "This model has no global parameter set by a plain value." }));
        return;
    }
    egui::Grid::new("cal_pgrid").num_columns(7).spacing([10.0, 6.0]).striped(true).show(ui, |ui| {
        for h in ["Fit", "Parameter", "Start value", "Lower", "Upper", "Scale", "Bounds"] { ui.label(muted(ui, h).small()); }
        ui.end_row();
        for (i, p) in c.params.iter_mut().enumerate() {
            ui.add(Checkbox::new(&mut p.fit, format!("fit {}", p.id)).hide_label());
            ui.label(RichText::new(&p.id).monospace());
            let before = (p.lower.clone(), p.upper.clone());
            let sz = [62.0, 30.0];
            ui.add_sized(sz, TextInput::new(&mut p.value).desired_width(62.0).id_salt(("cal_pv", i)));
            ui.add_enabled_ui(p.fit, |ui| ui.add_sized(sz, TextInput::new(&mut p.lower).desired_width(62.0).id_salt(("cal_pl", i))));
            ui.add_enabled_ui(p.fit, |ui| ui.add_sized(sz, TextInput::new(&mut p.upper).desired_width(62.0).id_salt(("cal_pu", i))));
            let mut sc = p.log as usize;
            ui.add_enabled(p.fit, SegmentedControl::new(&mut sc, ["lin", "log10"]).id_salt(("cal_ps", i)));
            p.log = sc == 1;
            if before != (p.lower.clone(), p.upper.clone()) && p.source != "condition" { p.source = "user".into(); }
            if p.source == "condition" {
                ui.add(Badge::new("condition", BadgeTone::Info)).on_hover_text("An unknown condition of one dataset (Data tab, Conditions), fitted like a parameter");
            } else if p.source == "heuristic" {
                ui.add(Badge::new("heuristic", BadgeTone::Warning)).on_hover_text("Suggested from the model value (value/100 to value*100), not from data. Check it is plausible.");
            } else { ui.add(Badge::new("user", BadgeTone::Neutral)); }
            ui.end_row();
        }
    });
    // a row's own problem goes under the table, so no column of messages runs off the pane
    for p in &c.params {
        if let Some(m) = p.issue() { ui.label(RichText::new(format!("{}: {m}", p.id)).color(Theme::current(ui.ctx()).palette.red)); }
    }
}

fn validation_line(c: &Calibrate, ui: &mut egui::Ui) {
    if c.exps.is_empty() { ui.label(muted(ui, "Import data on the Data tab to check the problem.")); return; }
    let Some(v) = &c.validated.1 else { ui.horizontal(|ui| { ui.spinner(); ui.label(muted(ui, "Checking the problem…")); }); return };
    let pal = Theme::current(ui.ctx()).palette;
    for e in v["errors"].as_array().into_iter().flatten() { ui.label(RichText::new(s(e)).color(pal.red)); }
    // warnings do not block Run: one line, the list on hover
    let warn: Vec<String> = v["warnings"].as_array().into_iter().flatten().map(s).collect();
    ui.horizontal(|ui| {
        if v["ok"] == true { ui.label(RichText::new("Problem is valid.").color(pal.green)); }
        if !warn.is_empty() {
            ui.label(RichText::new(format!("{} warning{}", warn.len(), if warn.len() == 1 { "" } else { "s" })).color(pal.amber)).on_hover_text(warn.join("\n"));
        }
    });
}

fn run(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &AppCtx) {
    let running = c.fit.is_some();
    ui.add_enabled_ui(!running, |ui| ui.horizontal(|ui| {
        ui.label("Optimizer");
        ui.add(Select::new("cal_method", &mut c.method).options(METHODS.map(|(v, l)| (v.to_string(), l))).width(320.0));
    }));
    ui.horizontal(|ui| {
        if running {
            if crate::jobs::stop_clicked(&ui.add(Button::new("Stop").accent(Accent::Red)).on_hover_text("Keeps the best parameters found so far")) { if let Some(j) = &c.fit { j.cancel(); } }
            let el = c.fit.as_ref().map_or(0.0, |j| j.elapsed().as_secs_f64());
            let l = c.last.as_ref();
            ui.spinner();
            ui.label(format!("{el:.1} s  ·  {} evaluations  ·  best cost {}{}", l.map_or(0.0, |l| f(&l["evals"])) as u64,
                l.map_or("…".into(), |l| num(f(&l["best"]))), l.and_then(|l| l["start"].as_u64()).map_or(String::new(), |s| format!("  ·  start {}", s + 1))));
        } else {
            let fitn = c.params.iter().filter(|p| p.fit).count();
            let why = if c.exps.is_empty() { Some("Import data on the Data tab first".to_string()) }
                else if fitn == 0 { Some("Tick at least one parameter to fit".into()) }
                else if let Some(e) = c.cell_error() { Some(e) }
                else { match &c.validated.1 { None => Some("Checking the problem…".into()),
                    Some(v) if v["ok"] != true => Some(format!("Fix the problem first: {}", v["errors"][0].as_str().unwrap_or(""))), _ => None } };
            if ui.add(Button::new("Run").accent(Accent::Green).enabled(why.is_none()).disabled_reason(why)).clicked() {
                let p = c.problem();
                c.fit = Some(ctx.spawn("calib.fit", json!({"problem": p})));
                (c.trace, c.last, c.error, c.ran, c.fit_src) = (vec![], None, None, Some(p), [c.model, c.model]);
            }
            // beside Run: what still blocks it, or that nothing does
            ui.vertical(|ui| validation_line(c, ui));
        }
    });
    if let Some(e) = &c.error { Callout::new(CalloutTone::Danger).title("The fit did not run").body(e.clone()).tinted().show(ui, |_| {}); }
    ui.add_enabled_ui(!running, |ui| {
        CollapsingSection::new("cal_adv", "Advanced").show(ui, |ui| {
            ui.add(Checkbox::new(&mut c.estimate, "Estimate noise per observable"))
                .on_hover_text("Fits one noise SD per observable instead of the Data tab's weighting: a true likelihood, so AIC and BIC compare likelihoods.");
            ui.horizontal(|ui| {
                ui.add(TextInput::new(&mut c.starts).label("Starts").desired_width(60.0).id_salt("cal_starts"));
                ui.add(Select::strings("cal_sampler", &mut c.sampler, ["lhs", "sobol", "random"]).label("Sampler").width(90.0));
                ui.add(TextInput::new(&mut c.seed).label("Seed").desired_width(60.0).id_salt("cal_seed"));
                ui.add(TextInput::new(&mut c.maxiter).label("Max iterations").hint("solver default").desired_width(90.0).id_salt("cal_maxit"));
            });
        });
    });
}
