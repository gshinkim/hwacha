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
    result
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
