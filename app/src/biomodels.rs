//! File > Open from BioModels: search the BioModels REST API, download the chosen model's SBML.
//! The State opens the returned SBML as a new project through the normal SBML import.
use crate::jobs::{Job, Runner};
use egui::{RichText, Ui};
use elegance::{Accent, Button, Modal, Spinner, TextInput, Theme};
use hwacha_engine::Error;
use hwacha_sbml_import::biomodels::{self, Hit};

#[derive(Default)]
pub struct BioModels {
    pub open: bool,
    query: String,
    searched: String,
    hits: Option<Vec<Hit>>,
    error: Option<String>,
    selected: Option<usize>,
    search: Option<Job<Vec<Hit>>>,
    download: Option<(Job<String>, Hit)>,
}

impl BioModels {
    /// Test hook: a finished search, without the network.
    pub fn with_results(query: &str, hits: Vec<Hit>) -> BioModels {
        BioModels { open: true, query: query.into(), searched: query.into(), hits: Some(hits), selected: Some(0), ..Default::default() }
    }

    fn start_search(&mut self, runner: &Runner) {
        let q = self.query.trim().to_string();
        if q.is_empty() { return; }
        (self.searched, self.error, self.selected) = (q.clone(), None, None);
        self.search = Some(runner.spawn(move |_| biomodels::search(&q).map_err(Error::runtime)));
    }

    fn start_download(&mut self, runner: &Runner, hit: Hit) {
        self.error = None;
        let id = hit.id.clone();
        self.download = Some((runner.spawn(move |_| biomodels::download(&id).map_err(Error::runtime)), hit));
    }

    /// One frame. Returns (project name, SBML) once a download finishes.
    pub fn show(&mut self, ctx: &egui::Context, runner: &Runner) -> Option<(String, String)> {
        if let Some(r) = self.search.as_mut().and_then(Job::take) {
            self.search = None;
            match r { Ok(h) => { self.selected = (!h.is_empty()).then_some(0); self.hits = Some(h) } Err(e) => self.error = Some(e) }
        }
        let mut done = None;
        if let Some((j, hit)) = &mut self.download {
            if let Some(r) = j.take() {
                match r { Ok(sbml) => done = Some((hit.name.clone().chars().take(60).collect::<String>().trim().to_string(), sbml)), Err(e) => self.error = Some(e) }
                self.download = None;
            }
        }
        if done.is_some() { self.open = false; return done; }
        if !self.open { return None; }

        let busy = self.search.is_some() || self.download.is_some();
        let (mut search, mut open_hit) = (false, None);
        let can_open = self.selected.is_some() && !busy;
        let mut open_clicked = false;
        let mut open = true;
        Modal::new("biomodels", &mut open).heading("Open from BioModels").max_width(640.0)
            .footer_left(|ui| { ui.label(RichText::new("Double-click a model to open it as a new project").small().color(Theme::current(ui.ctx()).palette.text_muted)); })
            .footer(|ui| {
                if ui.add(Button::new("Open").accent(Accent::Blue).enabled(can_open)).clicked() { open_clicked = true; }
            })
            .show(ctx, |ui| {
                let pal = Theme::current(ui.ctx()).palette;
                ui.horizontal(|ui| {
                    let r = ui.add(TextInput::new(&mut self.query).hint("Model name, author, or number (e.g. 12)").desired_width(ui.available_width() - 70.0).id_salt("bm-query"));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { search = true; }
                    if ui.add(Button::new("Search").enabled(!busy && !self.query.trim().is_empty())).clicked() { search = true; }
                });
                ui.add_space(6.0);
                let status = |ui: &mut Ui, text: String| { ui.horizontal(|ui| { ui.add(Spinner::new().size(14.0)); ui.label(RichText::new(text).color(pal.text_muted)); }); };
                if self.search.is_some() { status(ui, format!("Searching BioModels for \u{201c}{}\u{201d}…", self.searched)); }
                if let Some((_, h)) = &self.download { status(ui, format!("Downloading {} and converting it to Antimony…", h.id)); }
                if let Some(e) = &self.error { ui.label(RichText::new(e).color(pal.danger)); }
                match &self.hits {
                    None if self.search.is_none() => { ui.label(RichText::new("Search the curated BioModels collection. Needs an internet connection.").color(pal.text_muted)); }
                    Some(h) if h.is_empty() && self.search.is_none() => { ui.label(RichText::new(format!("No SBML models match \u{201c}{}\u{201d}.", self.searched)).color(pal.text_muted)); }
                    Some(hits) => {
                        ui.label(RichText::new(format!("{} model{}", hits.len(), if hits.len() == 1 { "" } else { "s" })).color(pal.text_muted).small());
                        egui::ScrollArea::vertical().max_height(340.0).auto_shrink([false, true]).show(ui, |ui| {
                            for (i, h) in hits.iter().enumerate() {
                                let sel = self.selected == Some(i);
                                let bg = ui.painter().add(egui::Shape::Noop);
                                let r = ui.horizontal(|ui| {
                                    ui.add_sized([150.0, 18.0], egui::Label::new(RichText::new(&h.id).monospace().color(if sel { pal.text } else { pal.text_muted })).selectable(false));
                                    ui.add(egui::Label::new(RichText::new(&h.name).color(pal.text)).truncate().selectable(false));
                                }).response;
                                let r = ui.interact(r.rect.expand2(egui::vec2(4.0, 1.0)), egui::Id::unique(("bm-row", i)), egui::Sense::click());
                                if sel || r.hovered() {
                                    let fill = if sel { pal.focus.gamma_multiply(0.22) } else { pal.text.gamma_multiply(0.05) };
                                    ui.painter().set(bg, egui::Shape::rect_filled(r.rect, 4.0, fill));
                                }
                                if r.clicked() { self.selected = Some(i); }
                                if r.double_clicked() && !busy { open_hit = Some(h.clone()); }
                            }
                        });
                    }
                    _ => {}
                }
            });
        if !open { self.open = false; }
        if search { self.start_search(runner); }
        if open_clicked { open_hit = self.selected.and_then(|i| self.hits.as_ref()?.get(i).cloned()); }
        if let Some(h) = open_hit { self.start_download(runner, h); }
        None
    }
}
