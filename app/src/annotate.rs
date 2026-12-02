//! Toolbar > Annotate (#46): pick a species, reaction or compartment, search ChEBI, GO or UniProt
//! (EBI OLS4 / UniProt REST, via hwacha-export's annotate::search), and pick a term. The State writes
//! `id identity "uri"` into the Antimony, so SBML export carries it as a bqbiol:is annotation.
use crate::jobs::{Job, Runner};
use egui::RichText;
use elegance::{Button, Modal, Select, Spinner, TextInput, Theme};
use hwacha_engine::serde_json::Value;

const DBS: [&str; 3] = ["chebi", "go", "uniprot"];

#[derive(Default)]
pub struct Annotate {
    pub open: bool,
    /// (kind, id) of every species, reaction and compartment.
    items: Vec<(&'static str, String)>,
    list: Option<Job<Vec<(&'static str, String)>>>,
    selected: Option<usize>,
    db: usize,
    query: String,
    results: Option<Value>,
    search: Option<Job<Value>>,
}

/// `text` with `id identity "uri"`: replaces the element's identity line, else goes before the
/// model's closing `end`, else at the end.
pub fn set_identity(text: &str, id: &str, uri: &str) -> String {
    let line = format!("{id} identity \"{uri}\"");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let head = format!("{id} identity ");
    if let Some(l) = lines.iter_mut().find(|l| l.trim_start().starts_with(&head)) {
        let indent = &l[..l.len() - l.trim_start().len()];
        *l = format!("{indent}{line}");
    } else {
        let at = lines.iter().rposition(|l| !l.trim().is_empty()).filter(|&i| lines[i].trim() == "end").unwrap_or(lines.len());
        let indent = if at < lines.len() { "  " } else { "" };
        lines.insert(at, format!("{indent}{line}"));
    }
    lines.join("\n") + "\n"
}

impl Annotate {
    /// Open the dialog on the model now loaded in the session.
    pub fn start(&mut self, runner: &Runner) {
        *self = Annotate { open: true, ..Default::default() };
        self.list = Some(runner.spawn(|c| c.with_model(|rr| {
            let mut v: Vec<(&'static str, String)> = vec![];
            v.extend(rr.floating_ids().into_iter().chain(rr.boundary_ids()).map(|i| ("Species", i)));
            v.extend(rr.reaction_ids().into_iter().map(|i| ("Reaction", i)));
            v.extend(rr.compartment_ids().into_iter().map(|i| ("Compartment", i)));
            Ok(v)
        })));
    }

    fn pick(&mut self, i: usize) {
        self.selected = Some(i);
        self.query = self.items[i].1.clone();
        self.db = if self.items[i].0 == "Species" { 0 } else { 1 }; // ChEBI for species, GO otherwise
        self.results = None;
    }

    /// One frame. Returns (element id, identifiers.org URI) when a term is picked.
    pub fn show(&mut self, ctx: &egui::Context, runner: &Runner) -> Option<(String, String)> {
        if let Some(r) = self.list.as_mut().and_then(Job::take) { self.list = None; self.items = r.unwrap_or_default(); }
        if let Some(r) = self.search.as_mut().and_then(Job::take) {
            self.search = None;
            self.results = Some(r.unwrap_or_else(|e| hwacha_engine::serde_json::json!({"results": [], "offline": true, "error": e})));
        }
        if !self.open { return None; }
        let (mut open, mut picked, mut search, mut select) = (true, None, false, None);
        Modal::new("annotate", &mut open).heading("Annotate model").max_width(720.0).show(ctx, |ui| {
            let pal = Theme::current(ui.ctx()).palette;
            ui.label(RichText::new("Pick an element, search a database, then click a term. It is written into the model as an identity annotation and kept in SBML export.").color(pal.text_muted));
            ui.add_space(6.0);
            if self.list.is_some() { ui.add(Spinner::new().size(14.0)); }
            if self.list.is_none() && self.items.is_empty() { ui.label(RichText::new("The model has no species, reactions or compartments (or did not load).").color(pal.text_muted)); }
            egui::ScrollArea::vertical().id_salt("ann-items").max_height(200.0).auto_shrink([false, true]).show(ui, |ui| {
                for (i, (kind, id)) in self.items.iter().enumerate() {
                    let r = ui.selectable_label(self.selected == Some(i), format!("{kind}: {id}"));
                    if r.clicked() { select = Some(i); }
                }
            });
            let Some(i) = self.selected else { return };
            ui.separator();
            ui.horizontal(|ui| {
                ui.add(Select::new("ann-db", &mut self.db).options(DBS.iter().enumerate().map(|(k, d)| (k, *d))).width(110.0));
                let r = ui.add(TextInput::new(&mut self.query).hint("Name to search for").desired_width(ui.available_width() - 80.0).id_salt("ann-query"));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { search = true; }
                if ui.add(Button::new("Search").enabled(self.search.is_none() && !self.query.trim().is_empty())).clicked() { search = true; }
            });
            if self.search.is_some() { ui.add(Spinner::new().size(14.0)); }
            let Some(res) = &self.results else { return };
            if let Some(e) = res["error"].as_str() { ui.label(RichText::new(format!("Search failed (offline?): {e}")).color(pal.danger)); }
            let rows = res["results"].as_array().cloned().unwrap_or_default();
            if rows.is_empty() && res["error"].is_null() { ui.label(RichText::new("No matches.").color(pal.text_muted)); }
            egui::ScrollArea::vertical().id_salt("ann-results").max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                for row in &rows {
                    let (uri, label) = (row["uri"].as_str().unwrap_or(""), row["label"].as_str().unwrap_or(""));
                    if ui.selectable_label(false, format!("{label}   {uri}")).on_hover_text("Annotate with this term").clicked() {
                        picked = Some((self.items[i].1.clone(), uri.to_string()));
                    }
                }
            });
        });
        if let Some(i) = select { self.pick(i); }
        if search {
            let (q, db) = (self.query.trim().to_string(), DBS[self.db]);
            self.search = Some(runner.spawn(move |_| hwacha_export::annotate::search(&q, db)));
        }
        if !open { self.open = false; }
        picked
    }
}
