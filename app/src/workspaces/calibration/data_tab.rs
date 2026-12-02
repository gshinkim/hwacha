//! Calibrate's Data tab: import or paste tables (one experiment each), then the picked experiment's
//! column mapping and conditions.
use super::{Calibrate, muted, s};
use crate::workspaces::AppCtx;
use egui::RichText;
use elegance::{Accent, Badge, BadgeTone, Button, Callout, CalloutTone, CollapsingSection, Select, TextArea, TextInput};
use hwacha_engine::serde_json::json;

pub(super) fn show(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &mut AppCtx) {
    egui::ScrollArea::vertical().id_salt("cal_data").auto_shrink([false, false]).show(ui, |ui| {
        sources(c, ui, ctx);
        if !c.exps.is_empty() { ui.separator(); experiment(c, ui); }
    });
}

fn sources(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &AppCtx) {
    ui.horizontal_wrapped(|ui| {
        if ui.add(Button::new("Import files…").accent(Accent::Blue)).on_hover_text("CSV, TSV or JSON; each file becomes one experiment").clicked() { c.import(ctx); }
        if ui.add(Button::new("Import PEtab problem…").outline().enabled(c.petab.is_none()))
            .on_hover_text("A PEtab problem YAML: its experiments, observables and parameters, and its SBML model (shown for review before it replaces yours)").clicked() {
            if let Some(p) = rfd::FileDialog::new().add_filter("PEtab problem", &["yaml", "yml"]).pick_file() {
                c.petab = Some(ctx.spawn("calib.importPetab", json!({"path": p.to_string_lossy()})));
            }
        }
        if c.petab.is_some() { ui.spinner(); ui.label(muted(ui, "Reading the PEtab problem")); }
        if ui.add(Button::new("Paste…").outline()).clicked() { c.paste_open = !c.paste_open; }
        // beside Paste…, not under the table: a long paste would push it out of the panel
        let empty = c.paste.trim().is_empty();
        if c.paste_open && ui.add(Button::new("Add as experiment").enabled(!empty).disabled_reason(empty.then_some("Paste a table first"))).clicked() {
            let text = std::mem::take(&mut c.paste);
            c.parsing.push(("pasted".into(), ctx.spawn("calib.parseData", json!({"text": text}))));
            c.paste_open = false;
        }
        for (f, _) in &c.parsing { ui.spinner(); ui.label(muted(ui, format!("Reading {f}"))); }
    });
    if c.paste_open { ui.add(TextArea::new(&mut c.paste).label("Table").hint("time,A,B\n0,10,0\n1,7.05,2.66").rows(6).id_salt("cal_paste")); }
    if c.exps.is_empty() {
        ui.add_space(16.0);
        ui.label(muted(ui, "No data yet. Import a table with a time column and one column per measured quantity, or paste one."));
        return;
    }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Experiments").strong());
        for (i, e) in c.exps.iter().enumerate() {
            let n = e.map.iter().filter(|m| !m.target.is_empty() && !["time", "sd", "se"].contains(&m.role.as_str())).count();
            if ui.selectable_label(c.sel == i, format!("{}  ({n} mapped)", e.id)).on_hover_text(&e.file).clicked() { c.sel = i; }
        }
    });
}

fn experiment(c: &mut Calibrate, ui: &mut egui::Ui) {
    let sel = c.sel.min(c.exps.len().saturating_sub(1));
    let mut drop_exp = false;
    let Some(e) = c.exps.get_mut(sel) else { return };
    let p = &e.parsed;
    let (layout, time) = (s(&p["layout"]), p["timeColumn"].as_str().map(String::from));
    let rows = p["rows"].as_array().map_or(0, Vec::len);
    ui.horizontal_wrapped(|ui| {
        ui.add(TextInput::new(&mut e.id).label("Experiment id").desired_width(140.0).id_salt(("cal_eid", c.sel)));
        ui.label(muted(ui, format!("{}  ·  {rows} rows, {layout} layout, time: {}", e.file, time.as_deref().unwrap_or("none"))));
    });
    if layout == "long" {
        Callout::new(CalloutTone::Warning).title("Long-format table").body(if p["long"]["petab"] == true { "This is a PEtab measurement table. Use Import PEtab problem… with its YAML file: that brings the conditions, observables and parameters too." }
                else { "This table has one row per measurement. Fitting reads wide tables only (one column per quantity); pivot it to wide and import again." }).tinted().show(ui, |_| {});
    } else if time.is_none() {
        Callout::new(CalloutTone::Warning).title("No time column").body("Name a column time, t, hours, min or sec, or put time first.").tinted().show(ui, |_| {});
    }
    let notes: Vec<String> = p["notes"].as_array().into_iter().flatten().map(s).collect();
    CollapsingSection::new(("cal_notes", c.sel), format!("Notes from reading the file ({})", notes.len())).show(ui, |ui| {
        for n in &notes { ui.label(muted(ui, n)); }
    });
    ui.add_space(4.0);
    ui.label(RichText::new("Mapping").strong());
    let targets: Vec<String> = std::iter::once("— unmapped —".to_string()).chain(c.targets.iter().cloned()).collect();
    egui::ScrollArea::horizontal().id_salt(("cal_map_scroll", sel)).show(ui, |ui| egui::Grid::new(("cal_map", sel)).num_columns(5).spacing([12.0, 6.0]).striped(true).show(ui, |ui| {
        for h in ["Column", "Model id", "Expression", "Confidence", "Missing"] { ui.label(muted(ui, h).small()); }
        ui.end_row();
        for (i, m) in e.map.iter_mut().enumerate() {
            ui.label(RichText::new(&m.column).monospace());
            match m.role.as_str() {
                "time" => { ui.label("time"); ui.label(""); }
                "sd" | "se" => { ui.label(muted(ui, format!("{} of {}", if m.role == "sd" { "standard deviation" } else { "standard error" }, m.of))); ui.label(""); }
                "label" | "condition" | "replicate" => { ui.label(muted(ui, format!("{} column, not fitted", m.role))); ui.label(""); }
                _ => {
                    let mut t = if m.target.is_empty() { targets[0].clone() } else { m.target.clone() };
                    ui.add(Select::strings(("cal_t", sel, i), &mut t, targets.clone()).width(130.0));
                    m.target = if t == targets[0] { String::new() } else { t };
                    ui.add_sized([110.0, 30.0], TextInput::new(&mut m.expr).desired_width(110.0).id_salt(("cal_x", sel, i)))
                        .on_hover_text("Optional observable: arithmetic over model ids, for data in arbitrary units. Empty = the model id itself.");
                }
            }
            match m.conf {
                Some(c) if !m.reason.is_empty() && !["time", "label", "condition", "replicate"].contains(&m.role.as_str()) => {
                    let (t, tone) = if c >= 0.9 { ("high", BadgeTone::Ok) } else if c >= 0.7 { ("medium", BadgeTone::Warning) } else { ("low", BadgeTone::Danger) };
                    ui.add(Badge::new(format!("{t} {:.0}%", c * 100.0), tone)).on_hover_text(&m.reason);
                }
                _ => { ui.label(""); }
            }
            ui.label(if m.missing > 0 { m.missing.to_string() } else { String::new() });
            ui.end_row();
        }
    }));
    ui.add_space(6.0);
    ui.label(RichText::new("Conditions").strong()).on_hover_text("Starting amounts or parameter values for this experiment only");
    let mut remove = None;
    for (i, (k, v)) in e.cond.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add(Select::strings(("cal_ck", sel, i), k, c.cond_keys.clone()).width(150.0));
            ui.add(TextInput::new(v).desired_width(90.0).id_salt(("cal_cv", sel, i)));
            if ui.add(Button::new("Remove").outline()).clicked() { remove = Some(i); }
        });
    }
    if let Some(i) = remove { e.cond.remove(i); }
    let can = !c.cond_keys.is_empty();
    ui.horizontal(|ui| {
        if ui.add(Button::new("Add override").outline().enabled(can).disabled_reason((!can).then_some("The model has nothing to override"))).clicked() {
            e.cond.push((c.cond_keys[0].clone(), "0".into()));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(Button::new("Remove experiment").outline().accent(Accent::Red)).on_hover_text("Removes it and its imported data").clicked() {
                drop_exp = true;
            }
        });
    });
    if drop_exp { c.exps.remove(sel); c.sel = sel.saturating_sub(1); }
}
