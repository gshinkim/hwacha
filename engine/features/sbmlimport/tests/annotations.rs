use std::collections::BTreeMap;
use std::path::Path;

use hwacha_engine::Ctx;
use hwacha_sbml_import::{
    annotations::{import_annotations, Qualifier, Review, Subject, Term},
    sbml_to_antimony,
};
use sbml_io::{miriam, Meta};

const GLYCOLYSIS: &str = include_str!("fixtures/pathwayannotator-glycolysis.ant");
const GLUCOSE: &str = "https://identifiers.org/CHEBI:17234";

#[test]
fn edits_read_back_and_preserve_other_model_text() {
    let source = r#"// Preserve this comment.
model other()
  species S1; S1 = 10;
  S1 identity "https://identifiers.org/CHEBI:100";
end
model *current()
  species S1, S2; S1 = 3; S2 = 2;
  S1 biological_entity_is "https://identifiers.org/CHEBI:1",
    "https://identifiers.org/CHEBI:2";
  S1 sboTerm = 250;
  S2 isVersionOf "https://identifiers.org/CHEBI:3"; // kept
  model notes "The model’s notes";
end
current modified "2026-11-14T23:30:00Z"
model modified "2026-12-01T12:00:00Z"
"#;
    let subject = Subject::Element("S1".into());
    let edited = Review::edit(source, &subject, |a| {
        a.terms = vec![Term {
            qualifier: Qualifier::Is,
            uri: GLUCOSE.into(),
        }];
        a.sbo = Some(247);
    })
    .unwrap();
    assert!(edited.contains("  species S1, S2; S1 = 3; S2 = 2;"));
    assert!(edited.contains("https://identifiers.org/CHEBI:100"));
    assert!(!edited.contains("CHEBI:2\""));
    assert!(edited.contains("// kept"));
    assert!(edited.contains(&format!("S1 identity \"{GLUCOSE}\";")));
    assert_eq!(edited.matches("S1.sboTerm").count(), 1, "{edited}");
    let review = Review::read(&edited).unwrap();
    assert_eq!(
        review.model.notes.as_deref(),
        Some("The model’s notes"),
        "{edited}"
    );
    assert_eq!(
        review.model.history.modified,
        ["2026-11-14T23:30:00Z", "2026-12-01T12:00:00Z"]
    );
    assert_eq!(edited.matches("modified").count(), 2);
    let annotation = review.annotation(&subject).unwrap();
    assert_eq!(annotation.terms.len(), 1);
    assert_eq!(annotation.terms[0].uri, GLUCOSE);
    assert_eq!(annotation.sbo, Some(247));
}

#[test]
fn imports_only_annotations_for_matching_ids() {
    let incoming = "species A, C; A = 100; C = 3; A identity \"https://identifiers.org/CHEBI:15422\"; A.sboTerm = 247; C.sboTerm = 247; model creator1.givenName \"Alex\";";
    let xml = hwacha_engine::Ctx::for_source(incoming)
        .unwrap()
        .with_model(|rr| Ok(rr.get_sbml()?))
        .unwrap();
    let target = "species A, B; A = 1; B = 2; // coursework\n";
    let (edited, copied, missing) = import_annotations(target, &xml).unwrap();
    assert_eq!(copied, ["Model", "A"]);
    assert!(missing.iter().any(|id| id == "C"));
    assert!(edited.contains(target));
    assert!(edited.contains("A.sboTerm = 247"));
    assert!(!edited.contains("C.sboTerm"));
    let review = Review::read(&edited).unwrap();
    assert_eq!(
        review.model.history.creators[0].given_name.as_deref(),
        Some("Alex")
    );
}

#[derive(Debug, Default, PartialEq)]
struct Annotations {
    terms: Vec<(bool, String, String)>,
    sbo: Option<u32>,
    notes: Option<String>,
    history: miriam::History,
}

fn canonical_notes(note: &str, namespaces: &[(Option<String>, String)]) -> String {
    let declarations: String = namespaces
        .iter()
        .filter_map(|(prefix, uri)| {
            prefix
                .as_ref()
                .map(|prefix| format!(" xmlns:{prefix}=\"{uri}\""))
        })
        .collect();
    let fragment = format!("<notes{declarations}>{note}</notes>");
    let document = roxmltree::Document::parse(&fragment).unwrap();
    let mut signature = Vec::new();
    for node in document.descendants() {
        if node.is_element() {
            signature.push(format!("{:?}", node.tag_name()));
            for attr in node.attributes() {
                signature.push(format!("{:?}", attr));
            }
        } else if node.is_text() {
            let text = node
                .text()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !text.is_empty() {
                signature.push(text);
            }
        }
    }
    signature.join("\n")
}

fn snapshot(sbml: &str) -> BTreeMap<String, Annotations> {
    let doc = sbml_io::read(sbml).unwrap().document;
    let model = doc.model.as_ref().unwrap();
    let mut result = BTreeMap::new();
    let mut record = |key: String, meta: &Meta| {
        let data = meta
            .annotation
            .as_ref()
            .map(|xml| miriam::read_annotation(xml, &doc.namespaces))
            .unwrap_or_default();
        let mut terms: Vec<_> = data
            .terms
            .into_iter()
            .flat_map(|t| {
                t.resources
                    .into_iter()
                    .map(move |uri| (t.model, t.qualifier.clone(), uri))
            })
            .collect();
        terms.sort();
        terms.dedup();
        let entry = Annotations {
            terms,
            sbo: meta
                .sbo_term
                .as_deref()
                .and_then(|term| term.trim_start_matches("SBO:").parse().ok()),
            notes: meta
                .notes
                .as_deref()
                .map(|notes| canonical_notes(notes, &doc.namespaces)),
            history: data.history,
        };
        if entry != Annotations::default() {
            result.insert(key, entry);
        }
    };
    record("model".into(), &model.meta);
    for (id, meta) in model
        .species
        .iter()
        .map(|s| (&s.id, &s.meta))
        .chain(model.compartments.iter().map(|c| (&c.id, &c.meta)))
        .chain(model.reactions.iter().map(|r| (&r.id, &r.meta)))
        .chain(model.parameters.iter().map(|p| (&p.id, &p.meta)))
        .chain(model.function_definitions.iter().map(|f| (&f.id, &f.meta)))
        .chain(model.unit_definitions.iter().map(|u| (&u.id, &u.meta)))
        .chain(
            model
                .events
                .iter()
                .filter_map(|e| Some((e.id.as_ref()?, &e.meta))),
        )
    {
        record(format!("element:{id}"), meta);
    }
    for parameter in model
        .reactions
        .iter()
        .filter_map(|r| r.kinetic_law.as_ref())
        .flat_map(|k| &k.parameters)
    {
        // The importer lowers kinetic-law locals to Antimony parameters.
        // The fixture locals with annotations have globally unique ids.
        record(format!("element:{}", parameter.id), &parameter.meta);
    }
    record("sbml".into(), &doc.meta);
    record("listOfLayouts".into(), &model.layouts_meta);
    for (id, meta) in model.compartment_types.iter().map(|x| (&x.id, &x.meta)) {
        record(format!("compartmentType:{id}"), meta);
    }
    for (id, meta) in model.species_types.iter().map(|x| (&x.id, &x.meta)) {
        record(format!("speciesType:{id}"), meta);
    }
    for def in &model.unit_definitions {
        for (i, unit) in def.units.iter().enumerate() {
            record(format!("unitDefinition:{}/unit:{i}", def.id), &unit.meta);
        }
    }
    for assignment in &model.initial_assignments {
        record(format!("initialAssignment:{}", assignment.symbol), &assignment.meta);
    }
    let mut algebraic = 0;
    for rule in &model.rules {
        let key = match rule.variable() {
            Some(variable) => format!("rule:{variable}"),
            None => {
                let key = format!("algebraicRule:{algebraic}");
                algebraic += 1;
                key
            }
        };
        record(key, rule.meta());
    }
    for (i, constraint) in model.constraints.iter().enumerate() {
        record(format!("constraint:{i}"), &constraint.meta);
    }
    for r in &model.reactions {
        let path = format!("reaction:{}", r.id);
        if let Some(law) = &r.kinetic_law {
            record(format!("{path}/kineticLaw"), &law.meta);
        }
        for (role, side) in [
            ("reactant", r.reactants.iter().map(|x| (&x.species, &x.meta)).collect::<Vec<_>>()),
            ("product", r.products.iter().map(|x| (&x.species, &x.meta)).collect()),
            ("modifier", r.modifiers.iter().map(|x| (&x.species, &x.meta)).collect()),
        ] {
            let mut seen = BTreeMap::new();
            for (species, meta) in side {
                let count = seen.entry(species).or_insert(0);
                let suffix = if *count == 0 { String::new() } else { format!(":{count}") };
                record(format!("{path}/{role}:{species}{suffix}"), meta);
                *count += 1;
            }
        }
    }
    for (i, event) in model.events.iter().enumerate() {
        let path = event.id.as_ref().map_or_else(|| format!("event:#{i}"), |id| format!("event:{id}"));
        if event.id.is_none() {
            record(path.clone(), &event.meta);
        }
        for (kind, meta) in [
            ("trigger", event.trigger.as_ref().map(|x| &x.meta)),
            ("delay", event.delay.as_ref().map(|x| &x.meta)),
            ("priority", event.priority.as_ref().map(|x| &x.meta)),
        ] {
            if let Some(meta) = meta {
                record(format!("{path}/{kind}"), meta);
            }
        }
        for assignment in &event.assignments {
            record(format!("{path}/assignment:{}", assignment.variable), &assignment.meta);
        }
    }
    result
}

const NESTED_METADATA: &str = include_str!("fixtures/nested-metadata.xml");

#[test]
fn round_trips_nested_metadata() {
    let expected = snapshot(NESTED_METADATA);
    assert_eq!(expected.len(), 16, "{:?}", expected.keys());
    for (path, annotation) in &expected {
        assert!(annotation.sbo.is_some() && annotation.notes.is_some()
            && !annotation.terms.is_empty() && annotation.history.created.is_some(), "{path}: {annotation:?}");
    }
    let imported = sbml_to_antimony(NESTED_METADATA).unwrap();
    let output = hwacha_export::sbml_of(&Ctx::for_source(&imported.antimony).unwrap()).unwrap();
    let actual = snapshot(&output);
    let mismatches: Vec<_> = expected.keys().chain(actual.keys())
        .filter(|key| actual.get(*key) != expected.get(*key))
        .collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    assert!(mismatches.is_empty(), "Metadata differs at {mismatches:?}");
}

#[test]
fn curated_models_and_glycolysis_round_trip_annotations() {
    let sbml = |text: &str| hwacha_export::sbml_of(&Ctx::for_source(text).unwrap()).unwrap();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let glycolysis = Review::edit(GLYCOLYSIS, &Subject::Element("GLC".into()), |a| {
        a.terms.push(Term {
            qualifier: Qualifier::Is,
            uri: GLUCOSE.into(),
        });
        a.sbo = Some(247);
    })
    .unwrap();
    let mut inputs = vec![("glycolysis".to_owned(), sbml(&glycolysis))];
    let unit_model = r#"model units_example()
  unit custom_time = 60 second;
  X -> Y; X;
  X = 1;
end"#;
    let unit_sbml = sbml(unit_model)
        .replace(
            "<sbml ",
            "<sbml xmlns:xhtml=\"http://www.w3.org/1999/xhtml\" ",
        )
        .replace(
            "<unitDefinition id=\"custom_time\">",
            "<unitDefinition id=\"custom_time\" sboTerm=\"SBO:0000000\">\
            <notes><xhtml:p>Time scale</xhtml:p></notes>",
        );
    assert!(unit_sbml.contains("Time scale"), "{unit_sbml}");
    let (patched, copied, _) = import_annotations(unit_model, &unit_sbml).unwrap();
    assert_eq!(copied, ["custom_time"]);
    assert_eq!(snapshot(&unit_sbml), snapshot(&sbml(&patched)));
    inputs.push(("unit metadata".to_owned(), unit_sbml));
    inputs.extend(
        std::fs::read_dir(dir)
            .unwrap()
            .map(Result::unwrap)
            .filter_map(|file| {
                let path = file.path();
                (path.extension().and_then(|e| e.to_str()) == Some("xml")).then(|| {
                    (
                        file.file_name().to_string_lossy().into_owned(),
                        std::fs::read_to_string(path).unwrap(),
                    )
                })
            }),
    );
    inputs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut mismatches = Vec::new();
    for (name, input) in inputs {
        let model = sbml_to_antimony(&input).unwrap_or_else(|error| panic!("{name}: {error}"));
        let output = sbml(&model.antimony);
        let before = snapshot(&input);
        let after = snapshot(&output);
        for key in before
            .keys()
            .chain(after.keys())
            .collect::<std::collections::BTreeSet<_>>()
        {
            if before.get(key) != after.get(key) {
                mismatches.push(format!(
                    "{name} {key}: terms={} sbo={} notes={} history={}",
                    before.get(key).map(|a| &a.terms) == after.get(key).map(|a| &a.terms),
                    before.get(key).and_then(|a| a.sbo) == after.get(key).and_then(|a| a.sbo),
                    before.get(key).and_then(|a| a.notes.as_ref())
                        == after.get(key).and_then(|a| a.notes.as_ref()),
                    before.get(key).map(|a| &a.history) == after.get(key).map(|a| &a.history)
                ));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn preserves_standard_qualifiers_beyond_native_antimony_and_anchors_sbo() {
    use hwacha_sbml_import::annotations::ExtraQualifier;
    let source = r#"model example()
  species ATP; ATP = 1;
  ATP.sboTerm = 247;
  model hasInstance "https://identifiers.org/biomodels.db:BIOMD0000000012";
  model isInstanceOf "https://identifiers.org/biomodels.db:BIOMD0000000001";
  model biological_entity_isDescribedBy "https://identifiers.org/pubmed:12345";
  model isDescribedBy "https://identifiers.org/doi:10.1234/example";
end
"#;
    let convert = |text: &str| hwacha_export::sbml_of(&Ctx::for_source(text).unwrap()).unwrap();
    let original = convert(source);
    let expected = snapshot(&original);
    let terms = &expected["model"].terms;
    for (model, qualifier) in [
        (true, "hasInstance"),
        (true, "isInstanceOf"),
        (false, "isDescribedBy"),
        (true, "isDescribedBy"),
    ] {
        assert!(
            terms.iter().any(|(m, q, _)| *m == model && q == qualifier),
            "{original}"
        );
    }
    let document = sbml_io::read(&original).unwrap().document;
    assert!(document.model.unwrap().species[0].meta.metaid.is_some());

    let imported = sbml_to_antimony(&original).unwrap();
    let review = Review::read(&imported.antimony).unwrap();
    assert_eq!(review.model.extra_terms.len(), 3, "{}", imported.antimony);
    let edited = Review::edit(&imported.antimony, &Subject::Model, |annotation| {
        annotation
            .extra_terms
            .retain(|(q, _)| *q != ExtraQualifier::HasInstance);
    })
    .unwrap();
    let changed = snapshot(&convert(&edited));
    let mut expected = expected;
    expected
        .get_mut("model")
        .unwrap()
        .terms
        .retain(|(_, q, _)| q != "hasInstance");
    assert_eq!(changed, expected);

    let (patched, copied, _) = import_annotations("species ATP; ATP = 2;\n", &original).unwrap();
    assert_eq!(copied, ["Model", "ATP"]);
    assert_eq!(snapshot(&convert(&patched)), snapshot(&original));
}

/// Exported SBML of `antimony`, as a snapshot.
fn exported(antimony: &str) -> BTreeMap<String, Annotations> {
    snapshot(&hwacha_export::sbml_of(&Ctx::for_source(antimony).unwrap()).unwrap())
}

#[test]
fn nested_metadata_survives_annotate_edits_and_stale_paths() {
    let expected = snapshot(NESTED_METADATA);
    let imported = sbml_to_antimony(NESTED_METADATA).unwrap().antimony;
    assert!(imported.contains("// @sbml-meta "), "{imported}");
    // an Annotate edit rewrites annotation statements only
    let edited = Review::edit(&imported, &Subject::Element("S".into()), |a| {
        a.terms.push(Term { qualifier: Qualifier::Is, uri: GLUCOSE.into() });
    }).unwrap();
    let after = exported(&edited);
    for (path, a) in &expected { assert_eq!(after.get(path), Some(a), "{path} after an Annotate edit"); }
    // a line for an object the model no longer has is skipped, the rest still apply
    let stale = format!("{edited}\n// @sbml-meta {{\"path\":\"reaction:Gone/kineticLaw\",\"sbo\":\"SBO:0000001\"}}\n");
    assert_eq!(exported(&stale), after);
}

#[test]
fn import_annotations_copies_nested_metadata() {
    let expected = snapshot(NESTED_METADATA);
    // the same model without any metadata
    let mut plain = sbml_to_antimony(NESTED_METADATA).unwrap().antimony;
    plain = plain.lines().filter(|l| !l.contains("@sbml-meta")).collect::<Vec<_>>().join("\n");
    assert!(exported(&plain).keys().all(|k| !k.contains('/')), "nothing nested before the import");
    let (patched, copied, missing) = import_annotations(&plain, NESTED_METADATA).unwrap();
    assert!(copied.iter().any(|c| c == "reaction:R/kineticLaw") && copied.iter().any(|c| c == "event:E/assignment:q"), "{copied:?}");
    assert!(missing.is_empty(), "{missing:?}");
    let after = exported(&patched);
    for (path, a) in expected.iter().filter(|(p, _)| p.contains('/') || p.contains(':') && !p.starts_with("element:")) {
        assert_eq!(after.get(path), Some(a), "{path}");
    }
    // copying again replaces the lines instead of adding a second set
    let (again, _, _) = import_annotations(&patched, NESTED_METADATA).unwrap();
    assert_eq!(again.matches("@sbml-meta").count(), patched.matches("@sbml-meta").count());
}

#[test]
fn nested_metadata_of_an_event_without_id() {
    let xml = NESTED_METADATA.replace("<event id=\"E\"", "<event");
    let before = snapshot(&xml);
    let after = exported(&sbml_to_antimony(&xml).unwrap().antimony);
    for part in ["trigger", "delay", "priority", "assignment:q"] {
        let theirs = after.iter().find(|(k, _)| k.starts_with("event:") && k.ends_with(&format!("/{part}"))).map(|(_, a)| a);
        assert_eq!(before.get(&format!("event:#0/{part}")), theirs, "{part}");
    }
}
