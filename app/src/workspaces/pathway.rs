//! Pathway workspace: PathwayDesigner (sys-bio/PathwayDesigner-rs, by Herbert Sauro) embedded whole,
//! from `vendor/pathway-designer` (pd-app with a small embedding patch, drawn with Hwacha's renderer).
//! The tab opens the model text (its PathwayDesigner diagram comment, or a drawing SBML import
//! stored); diagram edits stay in the diagram until "Apply to model", which proposes them as one
//! diff (`hwacha_pathway::with_diagram`). The model never changes without that confirmation.
use super::{AppCtx, Workspace};
use elegance::{Accent, Button, Theme};
use pd_app::PathwayApp;

#[derive(Default)]
pub struct Pathway {
    pd: Option<PathwayApp>,
    /// The model text the diagram was opened from.
    opened: String,
    /// Opened and laying out: that first layout is the drawing, not an edit.
    settling: bool,
    /// The text proposed by the last Apply, until the editor has it.
    proposed: Option<String>,
}

impl Pathway {
    fn open(&mut self, text: &str) {
        let Some(pd) = &mut self.pd else { return };
        let (name, file) = hwacha_pathway::designer_file(text);
        // A text that doesn't read (half-typed) leaves the diagram as it was; PathwayDesigner says why.
        pd.open(name, &file);
        pd.view_mut().mark_saved();
        (self.opened, self.settling) = (text.to_string(), true);
    }
}

impl Workspace for Pathway {
    fn name(&self) -> &'static str { "pathway" }
    fn tab_label(&self) -> &str { "Pathway" }
    /// PathwayDesigner's palette and inspector take about 470 px; the canvas needs the rest.
    fn wide(&self) -> bool { true }

    /// Apply and Reload: the diagram's edits against the model text, in a bar above the canvas.
    fn controls(&mut self, ui: &mut egui::Ui, ctx: &mut AppCtx) {
        let Some(pd) = &mut self.pd else {
            // Its diagram fonts are added now and usable from the next frame.
            self.pd = Some(PathwayApp::embedded(ui.ctx()));
            ui.ctx().request_repaint();
            return;
        };
        if self.settling && !pd.view().is_laying_out() {
            pd.view_mut().mark_saved();
            self.settling = false;
        }
        let text = ctx.antimony().to_string();
        let edited = pd.view().is_modified() && !self.settling;
        if self.proposed.as_deref() == Some(text.as_str()) {
            // Our own Apply landed: the diagram already shows it.
            pd.view_mut().mark_saved();
            (self.opened, self.proposed) = (text.clone(), None);
        } else if text != self.opened && !edited {
            self.open(&text);
        }
        let pd = self.pd.as_mut().unwrap();
        let edited = pd.view().is_modified() && !self.settling;
        let pal = Theme::current(ui.ctx()).palette;
        let mut reload = false;
        ui.horizontal_wrapped(|ui| {
            let apply = ui.add_enabled(edited, Button::new("Apply to model").accent(Accent::Green))
                .on_hover_text("Propose the diagram's edits as one change to the model text (shown as a diff first)");
            if apply.clicked() {
                let new = hwacha_pathway::with_diagram(ctx.antimony(), pd.view().model());
                match hwacha_engine::load(&new) {
                    Ok(_) => { ctx.propose_model("Diagram edits", new.clone()); self.proposed = Some(new); }
                    Err(e) => ctx.error(format!("The diagram's model does not load in the engine, so it was not proposed: {e}")),
                }
            }
            if text != self.opened {
                ui.colored_label(pal.warning, "The model text changed since the diagram opened.");
                reload = ui.add(Button::new("Reload diagram").outline()).on_hover_text("Drop the diagram's edits and open the model text").clicked();
            } else {
                ui.label(egui::RichText::new(if edited { "Diagram edits not in the model yet" } else { "Diagram matches the model" }).color(pal.text_muted));
            }
        });
        if reload { self.open(&text); }
    }

    fn output(&mut self, ui: &mut egui::Ui, _ctx: &mut AppCtx) {
        // the bar above (controls) opens PathwayDesigner on the first frame
        let Some(pd) = &mut self.pd else { return };
        ui.push_id("pathway-designer", |ui| pd.show(ui));
    }
}
