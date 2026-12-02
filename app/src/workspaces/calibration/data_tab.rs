//! Calibrate's Data tab (FMX 6.2): import, paste or clear tables (one experiment each), then the picked experiment's
//! kind, weighting, mapping row and editable grid, its observable expressions and conditions.
use super::{Calibrate, Experiment, WEIGHTINGS, cell, model_name, muted, s};
use crate::workspaces::AppCtx;
use egui::RichText;
use elegance::{Accent, Badge, BadgeTone, Button, Callout, CalloutTone, CollapsingSection, SegmentedControl, Select, TextArea, TextInput, Theme};
use hwacha_engine::serde_json::json;

/// Width of one grid column: its header, mapping select and cells.
const COL_W: f32 = 84.0;

pub(super) fn show(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &mut AppCtx) {
    egui::ScrollArea::vertical().id_salt("cal_data").auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(muted(ui, format!("Model: {}  ·", model_name(ctx.antimony()))));
            if ui.link("Edit model").on_hover_text("Opens the model in the editor").clicked() { ctx.edit_model(); }
        });
        sources(c, ui, ctx);
        if !c.exps.is_empty() { ui.add_space(4.0); experiment(c, ui); }
    });
}

/// Measured columns mapped to a model id (the independent column is not one).
fn mapped(e: &Experiment) -> usize {
    let x = e.indep().map(|j| e.columns()[j].clone());
    e.map.iter().filter(|m| !m.target.is_empty() && !["time", "sd", "se"].contains(&m.role.as_str()) && Some(&m.column) != x.as_ref()).count()
}

fn sources(c: &mut Calibrate, ui: &mut egui::Ui, ctx: &AppCtx) {
    ui.horizontal_wrapped(|ui| {
        if ui.add(Button::new("Import CSV…").accent(Accent::Blue)).on_hover_text("CSV, TSV or JSON; each file becomes one experiment").clicked() { c.import(ctx); }
        if ui.add(Button::new("Paste…").outline()).clicked() { c.paste_open = !c.paste_open; }
        // beside Paste…, not under the table: a long paste would push it out of the panel
        let empty = c.paste.trim().is_empty();
        if c.paste_open && ui.add(Button::new("Add as experiment").enabled(!empty).disabled_reason(empty.then_some("Paste a table first"))).clicked() {
            let text = std::mem::take(&mut c.paste);
            c.parsing.push(("pasted".into(), ctx.spawn("calib.parseData", json!({"text": text}))));
            c.paste_open = false;
        }
        let none = c.exps.is_empty();
        if ui.add(Button::new("Clear").outline().enabled(!none).disabled_reason(none.then_some("No data to clear"))).on_hover_text("Removes every experiment and its data").clicked() {
            (c.exps, c.sel) = (vec![], 0);
        }
        if ui.add(Button::new("Import PEtab…").outline().enabled(c.petab.is_none()))
            .on_hover_text("A PEtab problem YAML: its experiments, observables and parameters, and its SBML model (shown for review before it replaces yours)").clicked() {
            if let Some(p) = rfd::FileDialog::new().add_filter("PEtab problem", &["yaml", "yml"]).pick_file() {
                c.petab = Some(ctx.spawn("calib.importPetab", json!({"path": p.to_string_lossy()})));
            }
        }
        if c.petab.is_some() { ui.spinner(); ui.label(muted(ui, "Reading the PEtab problem")); }
        for (f, _) in &c.parsing { ui.spinner(); ui.label(muted(ui, format!("Reading {f}"))); }
    });
    if c.paste_open { ui.add(TextArea::new(&mut c.paste).label("Table").hint("time,A,B\n0,10,0\n1,7.05,2.66").rows(6).id_salt("cal_paste")); }
    if c.exps.is_empty() {
        ui.add_space(16.0);
        ui.label(muted(ui, "No data yet. Import a table with a time column and one column per measured quantity, or paste one."));
        return;
    }
    // FMX level 1: the dataset list appears with a second dataset
    if c.exps.len() < 2 { return; }
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Experiments").strong());
        for (i, e) in c.exps.iter().enumerate() {
            if ui.selectable_label(c.sel == i, format!("{}  ({} mapped)", e.id, mapped(e))).on_hover_text(&e.file).clicked() { c.sel = i; }
        }
    });
}

fn experiment(c: &mut Calibrate, ui: &mut egui::Ui) {
    let sel = c.sel.min(c.exps.len().saturating_sub(1));
    let mut drop_exp = false;
    let Some(e) = c.exps.get_mut(sel) else { return };
    let p = e.parsed.clone();
    let (layout, time) = (s(&p["layout"]), p["timeColumn"].as_str().map(String::from));
    if layout == "long" {
        Callout::new(CalloutTone::Warning).title("Long-format table").body(if p["long"]["petab"] == true { "This is a PEtab measurement table. Use Import PEtab… with its YAML file: that brings the conditions, observables and parameters too." }
                else { "This table has one row per measurement. Fitting reads wide tables only (one column per quantity); pivot it to wide and import again." }).tinted().show(ui, |_| {});
    } else if time.is_none() && e.kind == "time" {
        Callout::new(CalloutTone::Warning).title("No time column").body("Name a column time, t, hours, min or sec, or put time first.").tinted().show(ui, |_| {});
    }
    let dose_keys: Vec<String> = c.cond_keys.iter().filter(|k| !k.starts_with("init(")).cloned().collect();
    ui.horizontal_wrapped(|ui| {
        ui.add(TextInput::new(&mut e.id).label("Experiment").desired_width(80.0).id_salt(("cal_eid", sel)));
        let mut k = (e.kind == "dose") as usize;
        ui.add(SegmentedControl::new(&mut k, ["Time course", "Dose response"]).id_salt(("cal_kind", sel)));
        e.kind = if k == 1 { "dose" } else { "time" }.into();
        if e.kind == "dose" {
            // the first column is the swept quantity: its header, if the model has it
            if e.dose.is_empty() { e.dose = e.columns().first().filter(|h| dose_keys.contains(h)).or(dose_keys.first()).cloned().unwrap_or_default(); }
            ui.add(Select::strings(("cal_dose", sel), &mut e.dose, dose_keys.clone()).label("Swept quantity").width(130.0))
                .on_hover_text("The boundary species or parameter the first column sets: one steady state per row");
        }
        ui.add(Select::new(("cal_w", sel), &mut e.weighting).options(WEIGHTINGS.map(|(v, l)| (v.to_string(), l))).label("Weighting").width(150.0))
            .on_hover_text("How each measurement's error is scaled. Imported value +/- error cells take precedence.");
        ui.add(TextInput::new(&mut e.multiplier).label("Multiplier").desired_width(40.0).id_salt(("cal_mult", sel)))
            .on_hover_text("Scales this experiment's weight in the fit");
    });
    ui.label(muted(ui, format!("{} rows, {} mapped", e.cells.len(), mapped(e))))
        .on_hover_text(format!("{}: {layout} layout, time column: {}", e.file, time.as_deref().unwrap_or("none")));
    grid(e, sel, &c.targets, ui);
    expressions(e, sel, ui);
    let notes: Vec<String> = p["notes"].as_array().into_iter().flatten().map(s).collect();
    CollapsingSection::new(("cal_notes", c.sel), format!("Notes from reading the file ({})", notes.len())).show(ui, |ui| {
        for n in &notes { ui.label(muted(ui, n)); }
    });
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

/// The mapping row over the columns, then every cell as a text field. A cell that does not read as a number,
/// `value +/- error` or empty gets a red outline and says why on hover.
fn grid(e: &mut Experiment, sel: usize, targets: &[String], ui: &mut egui::Ui) {
    let cols = e.columns();
    let x = e.indep();
    let errs = e.cell_errors();
    let red = Theme::current(ui.ctx()).palette.red;
    let unmapped = "— unmapped —".to_string();
    let options: Vec<String> = std::iter::once(unmapped.clone()).chain(targets.iter().cloned()).collect();
    // ponytail: every row is laid out each frame; page the rows if tables of thousands of rows get slow
    egui::ScrollArea::both().id_salt(("cal_grid_scroll", sel)).max_height(360.0).show(ui, |ui| egui::Grid::new(("cal_grid", sel)).num_columns(cols.len())
        .min_col_width(COL_W).max_col_width(COL_W).spacing([4.0, 4.0]).striped(true).show(ui, |ui| {
        for c in &cols { ui.add(egui::Label::new(RichText::new(c).strong().monospace()).truncate()).on_hover_text(c); }
        ui.end_row();
        for (j, c) in cols.iter().enumerate() {
            let Some(m) = e.map.iter_mut().find(|m| &m.column == c) else { ui.label(""); continue };
            let numeric = (0..e.cells.len()).any(|i| matches!(cell(e.cells[i].get(j).map_or("", |t| t)), Ok(Some(_))));
            if Some(j) == x { ui.label(muted(ui, if e.kind == "dose" { "dose" } else { "time" })); }
            else if m.role == "sd" || m.role == "se" { ui.label(muted(ui, format!("{} of {}", m.role, m.of))).on_hover_text(if m.role == "sd" { "standard deviation" } else { "standard error" }); }
            else if ["condition", "replicate"].contains(&m.role.as_str()) || (m.role == "label" && !numeric) { ui.label(muted(ui, format!("{}, not fitted", m.role))); }
            else {
                let mut t = if m.target.is_empty() { unmapped.clone() } else { m.target.clone() };
                let r = ui.add(Select::strings(("cal_t", sel, j), &mut t, options.clone()).width(COL_W));
                m.target = if t == unmapped { String::new() } else { t };
                if let Some(conf) = m.conf.filter(|_| !m.reason.is_empty()) { r.on_hover_text(format!("{:.0}% confident: {}", conf * 100.0, m.reason)); }
            }
        }
        ui.end_row();
        for (i, row) in e.cells.iter_mut().enumerate() {
            for (j, text) in row.iter_mut().enumerate() {
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(COL_W).id_salt(("cal_cell", sel, i, j)));
                let label = format!("{} row {i}", cols.get(j).map_or("", |c| c));
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, &label));
                if let Some((.., msg)) = errs.iter().find(|(ei, ej, _)| (*ei, *ej) == (i, j)) {
                    ui.painter().rect_stroke(r.rect, 2.0, egui::Stroke::new(1.5, red), egui::StrokeKind::Inside);
                    r.on_hover_text(msg);
                }
            }
            ui.end_row();
        }
    }));
}

/// Each measured column's optional observable expression, the mapping guess's confidence and its missing cells.
fn expressions(e: &mut Experiment, sel: usize, ui: &mut egui::Ui) {
    CollapsingSection::new(("cal_expr", sel), "Observable expressions").show(ui, |ui| {
        egui::Grid::new(("cal_map", sel)).num_columns(4).spacing([12.0, 6.0]).striped(true).show(ui, |ui| {
            for h in ["Column", "Expression", "Confidence", "Missing"] { ui.label(muted(ui, h).small()); }
            ui.end_row();
            for (i, m) in e.map.iter_mut().enumerate().filter(|(_, m)| !m.target.is_empty() && !["time", "sd", "se"].contains(&m.role.as_str())) {
                ui.label(RichText::new(&m.column).monospace());
                ui.add_sized([110.0, 30.0], TextInput::new(&mut m.expr).hint(m.target.as_str()).desired_width(110.0).id_salt(("cal_x", sel, i)))
                    .on_hover_text("Optional observable: arithmetic over model ids, for data in arbitrary units. Empty = the model id itself.");
                match m.conf {
                    Some(c) if !m.reason.is_empty() => {
                        let (t, tone) = if c >= 0.9 { ("high", BadgeTone::Ok) } else if c >= 0.7 { ("medium", BadgeTone::Warning) } else { ("low", BadgeTone::Danger) };
                        ui.add(Badge::new(format!("{t} {:.0}%", c * 100.0), tone)).on_hover_text(&m.reason);
                    }
                    _ => { ui.label(""); }
                }
                ui.label(if m.missing > 0 { m.missing.to_string() } else { String::new() });
                ui.end_row();
            }
        });
    });
}
