use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use hwacha_engine::annotation_terms;
use sbml_io::{miriam, Meta};

fn unique_metaid(used: &mut HashSet<String>, id: &str) -> String {
    let base = format!("meta_{id}");
    let mut name = base.clone();
    let mut index = 1;
    while !used.insert(name.clone()) {
        name = format!("{base}_{index}");
        index += 1;
    }
    name
}

fn used_metaids(document: &roxmltree::Document<'_>) -> HashSet<String> {
    document
        .descendants()
        .filter_map(|node| node.attribute("metaid"))
        .map(str::to_owned)
        .collect()
}

/// Merge qualifier spellings that Antimony retains but does not convert to RDF.
pub fn supplement<'a>(sbml: &'a str, source: &str) -> Cow<'a, str> {
    let extra = annotation_terms::from_antimony(source);
    let mut units = annotation_terms::units_from_antimony(source);
    if extra.is_empty() && units.is_empty() {
        return Cow::Borrowed(sbml);
    }
    let Ok(read) = sbml_io::read(sbml) else {
        return Cow::Borrowed(sbml);
    };
    let mut document = read.document;
    let Some(model) = document.model.as_mut() else {
        return Cow::Borrowed(sbml);
    };
    let mut standard_by_id: HashMap<_, Vec<_>> = HashMap::new();
    for (id, qualifier, resources) in extra {
        let (model, name) = qualifier.xml();
        standard_by_id.entry(id).or_default().push(miriam::CvTerm {
            model,
            qualifier: name.to_owned(),
            resources,
        });
    }

    let names = &document.namespaces;
    let mut used = roxmltree::Document::parse(sbml)
        .map(|xml| used_metaids(&xml))
        .unwrap_or_default();
    let mut attach = |meta: &mut Meta, id: Option<&str>| {
        let Some(extra) = standard_by_id.remove(&id.map(str::to_owned)) else {
            return;
        };
        let anchor = meta
            .metaid
            .get_or_insert_with(|| unique_metaid(&mut used, id.unwrap_or("model")));
        let mut rdf = meta
            .annotation
            .as_deref()
            .map(|xml| miriam::read_annotation(xml, names))
            .unwrap_or_default();
        for incoming in extra {
            if let Some(old) = rdf
                .terms
                .iter_mut()
                .find(|old| old.qualifier == incoming.qualifier && old.model == incoming.model)
            {
                for uri in incoming.resources {
                    if !old.resources.contains(&uri) {
                        old.resources.push(uri);
                    }
                }
            } else {
                rdf.terms.push(incoming);
            }
        }
        let mut xml = miriam::write_annotation(anchor, &rdf.terms, &rdf.history, &rdf.descriptions)
            .unwrap_or_default();
        for other in rdf.other {
            xml.push_str(&other.xml);
        }
        meta.annotation = Some(xml);
    };
    attach(&mut model.meta, None);
    for (id, meta) in model
        .species
        .iter_mut()
        .map(|item| (&item.id, &mut item.meta))
        .chain(
            model
                .reactions
                .iter_mut()
                .map(|item| (&item.id, &mut item.meta)),
        )
        .chain(
            model
                .compartments
                .iter_mut()
                .map(|item| (&item.id, &mut item.meta)),
        )
        .chain(
            model
                .parameters
                .iter_mut()
                .map(|item| (&item.id, &mut item.meta)),
        )
        .chain(
            model
                .function_definitions
                .iter_mut()
                .map(|item| (&item.id, &mut item.meta)),
        )
        .chain(
            model
                .unit_definitions
                .iter_mut()
                .map(|item| (&item.id, &mut item.meta)),
        )
    {
        attach(meta, Some(id));
    }
    for event in &mut model.events {
        if let Some(id) = &event.id {
            attach(&mut event.meta, Some(id));
        }
    }
    for unit in &mut model.unit_definitions {
        if let Some(metadata) = units.remove(&unit.id) {
            if let Some(notes) = metadata.notes {
                unit.meta.notes = Some(notes);
            }
            if let Some(sbo) = metadata.sbo {
                unit.meta.sbo_term = Some(format!("SBO:{sbo:07}"));
            }
            unit.meta
                .metaid
                .get_or_insert_with(|| unique_metaid(&mut used, &unit.id));
        }
    }
    Cow::Owned(sbml_io::write(&document))
}

/// Notes and explicit SBO terms also need metaids for annotated exports.
pub fn add_metaids<'a>(sbml: &'a str, source: &str) -> Cow<'a, str> {
    let (model, explicit) = annotation_terms::explicit_sbo(source);
    if !model && explicit.is_empty() && !sbml.contains("notes") {
        return sbml.into();
    }
    let Ok(document) = roxmltree::Document::parse(sbml) else {
        return sbml.into();
    };
    let namespace = document.root_element().tag_name().namespace();
    let mut used = used_metaids(&document);
    let mut insertions = Vec::new();
    for node in document.descendants().filter(|node| {
        node.is_element()
            && node.tag_name().namespace() == namespace
            && !node.has_attribute("metaid")
            && (node
                .children()
                .any(|child| child.has_tag_name((namespace.unwrap_or_default(), "notes")))
                || (node.has_attribute("sboTerm")
                    && if node.tag_name().name() == "model" {
                        model
                    } else {
                        node.attribute("id").is_some_and(|id| explicit.contains(id))
                    }))
    }) {
        let name = unique_metaid(
            &mut used,
            node.attribute("id").unwrap_or(node.tag_name().name()),
        );
        let start = node.range().start;
        let offset = sbml[start..].find(|c: char| c.is_whitespace() || c == '/' || c == '>');
        if let Some(offset) = offset {
            insertions.push((start + offset, format!(" metaid=\"{name}\"")));
        }
    }
    if insertions.is_empty() {
        return sbml.into();
    }
    let mut result = sbml.to_owned();
    for (at, attribute) in insertions.into_iter().rev() {
        result.insert_str(at, &attribute);
    }
    result.into()
}
