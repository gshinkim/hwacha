use annot_online::{Db, Hit, RheaQuery};
use egui::RichText;
use elegance::{Button, Select};

use super::{
    AppCtx, Details, Element, Job, Kind, Qualifier, Suggestions, add_term, edit, identified, input,
    organism_menu, outline, source_link,
};

pub(super) fn search_controls(
    ui: &mut egui::Ui,
    ctx: &mut AppCtx,
    details: &mut Details,
    element: Option<&Element>,
    suggestions: &Suggestions,
    pack: Option<&'static kpack::Pack>,
) {
    if let Some(result) = details.search.as_mut().and_then(Job::take) {
        details.search = None;
        details.results = Some(result);
    }
    let is_model = element.is_none();
    let dbs: &[Db] = match element.map_or(Kind::Other, |element| element.kind) {
        Kind::Molecule => &[Db::Chebi, Db::Uniprot],
        Kind::Reaction => &[Db::Rhea],
        Kind::Compartment => &[Db::Go],
        Kind::Other => &[Db::Go],
    };
    ui.add_space(8.0);
    egui::CollapsingHeader::new(if is_model { "Search GO biological processes" } else { "Search other databases" })
        .default_open(!is_model)
        .show(ui, |ui| {
            let previous = details.database;
            ui.add(Select::new("database", &mut details.database)
                .options(dbs.iter().enumerate().map(|(i, db)| (i, db.label()))));
            if previous != details.database {
                details.search = None;
                details.results = None;
            }
            let db = dbs[details.database];
            let participants = if db == Db::Rhea {
                pack.zip(element).map(|(pack, element)| suggestions.participants(&element.id, pack)).unwrap_or_default()
            } else {
                Vec::new()
            };
            let rhea = RheaQuery::for_reaction(&participants);
            let mut search = false;
            ui.horizontal_wrapped(|ui| {
                input(ui, if db == Db::Rhea { "Optional enzyme name or EC number" } else { "Search query" },
                    &mut details.search_text, 180.0);
                if db == Db::Uniprot {
                    input(ui, "Organism taxonomy ID", &mut details.taxon, 130.0);
                    organism_menu(ui, &mut details.taxon);
                }
                let ready = details.search.is_none()
                    && (rhea.is_some() || !details.search_text.trim().is_empty());
                search = ui.add(Button::new("Search").outline().enabled(ready)).clicked();
            });
            let disclosure = match db {
                Db::Rhea => "Search sends participant names or ChEBI IDs to Rhea. An enzyme name goes to UniProt first, and the resulting EC numbers go to Rhea.",
                Db::Uniprot => "Search sends the query and optional organism taxonomy ID to UniProt.",
                _ => "Search sends the query to EMBL-EBI’s Ontology Lookup Service.",
            };
            ui.label(RichText::new(disclosure).color(ctx.theme().palette.text_muted));
            if search {
                let query = details.search_text.trim().to_owned();
                let taxon = details.taxon.trim();
                let taxonomy = if db == Db::Uniprot && !taxon.is_empty() {
                    match taxon.parse::<u32>() {
                        Ok(id) if id > 0 => Some(id),
                        _ => {
                            ctx.error("Use a positive numeric NCBI taxonomy ID.");
                            return;
                        }
                    }
                } else { None };
                details.results = None;
                details.search = Some(ctx.runner.spawn(move |_| {
                    fetch_hits(db, &query, taxonomy, rhea, &participants, pack, is_model).map_err(hwacha_engine::Error::value)
                }));
            }
            if details.search.is_some() {
                ui.horizontal(|ui| { ui.spinner(); ui.label("Searching…"); });
            }
            match &details.results {
                Some(Err(error)) => { ui.label(error); }
                Some(Ok(rows)) => {
                    if rows.is_empty() { ui.label("No matches."); }
                    for hit in rows {
                        ui.push_id(&hit.uri, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                source_link(ui, &hit.label, &hit.uri);
                                let label = if element.is_some_and(|element| identified(&element.annotation)) { "Use this instead" } else { "Accept" };
                                if outline(ui, label).clicked() {
                                    edit(ctx, &details.subject, |a| {
                                        if is_model {
                                            add_term(a, Qualifier::IsVersionOf, hit.uri.clone());
                                        } else {
                                            a.terms.retain(|t| !matches!(t.qualifier, Qualifier::Is | Qualifier::IsVersionOf));
                                            add_term(a, Qualifier::Is, hit.uri.clone());
                                            a.sbo.get_or_insert(hit.db.sbo());
                                        }
                                    });
                                }
                            });
                            if let Some(detail) = &hit.detail { ui.label(detail); }
                            if let Some(why) = &hit.why { ui.label(why); }
                        });
                    }
                }
                None => {}
            }
        });
}

fn fetch_hits(
    db: Db,
    query: &str,
    taxon: Option<u32>,
    rhea: Option<RheaQuery>,
    participants: &[annot_online::Participant],
    pack: Option<&kpack::Pack>,
    is_model: bool,
) -> Result<Vec<Hit>, String> {
    // queries are percent-encoded, so whitespace is only from a URL template's line breaks
    // (annot-online's go_process_url at ab6e5bb lost its `\` continuations; a browser forgives that, ureq does not)
    let fetch = |url: String, accept| hwacha_export::annotate::fetch_text(&url.split_whitespace().collect::<String>(), &[], accept);
    match db {
        Db::Chebi => annot_online::parse_chebi(
            &fetch(annot_online::chebi_url(query), "application/json")?,
            query,
        ),
        Db::Go => {
            let url = if is_model {
                annot_online::go_process_url(query)
            } else {
                annot_online::go_url(query)
            };
            annot_online::parse_go(&fetch(url, "application/json")?, query)
        }
        Db::Uniprot => annot_online::parse_uniprot(
            &fetch(
                annot_online::uniprot_url(query, taxon),
                "text/tab-separated-values",
            )?,
            query,
        ),
        Db::Rhea => {
            let query = if query.is_empty() {
                rhea.ok_or("Supply an enzyme name, EC number or reaction with participants.")?
            } else if let Some(ec) = annot_online::ec_from_text(query) {
                RheaQuery::ByEc(vec![ec])
            } else {
                let text = fetch(
                    annot_online::uniprot_ec_url(query, None),
                    "text/tab-separated-values",
                )?;
                let proteins = annot_online::parse_uniprot(&text, query)?;
                let numbers = annot_online::ecs_of_proteins(&proteins);
                if numbers.is_empty() {
                    return Ok(Vec::new());
                }
                RheaQuery::ByEc(numbers)
            };
            let currency = |id: &str| {
                pack.is_some_and(|pack| {
                    pack.find_resource(&annot_model::uri("chebi", id))
                        .iter()
                        .any(|(target, _)| {
                            matches!(target, kpack::Target::Entity(id)
                    if pack.entity(*id).flags.contains(kpack::EntityFlags::CURRENCY))
                        })
                })
            };
            let mut hits = annot_online::rank_rhea(
                &fetch(annot_online::rhea_url(&query), "text/tab-separated-values")?,
                participants,
                currency,
            )?;
            if hits.is_empty() {
                for alternative in query.relaxed() {
                    let more = annot_online::rank_rhea(
                        &fetch(
                            annot_online::rhea_url(&alternative),
                            "text/tab-separated-values",
                        )?,
                        participants,
                        currency,
                    )?;
                    hits = annot_online::merge_ranked(vec![hits, more]);
                }
            }
            hits.truncate(10);
            Ok(hits)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four databases answer and parse (network; run with --ignored).
    #[test]
    #[ignore]
    fn live() {
        let _ = rustls_rustcrypto::provider().install_default(); // the app does this in main
        for (db, query, is_model) in [(Db::Chebi, "glucose", false), (Db::Go, "cytosol", false), (Db::Go, "glycolysis", true),
            (Db::Uniprot, "hexokinase", false), (Db::Rhea, "2.7.1.1", false), (Db::Rhea, "hexokinase", false)] {
            let hits = fetch_hits(db, query, Some(9606), None, &[], None, is_model).unwrap_or_else(|e| panic!("{query}: {e}"));
            println!("{query}: {} hits, first {:?}", hits.len(), hits.first().map(|h| &h.uri));
            assert!(!hits.is_empty(), "{query}: no hits");
        }
    }
}
