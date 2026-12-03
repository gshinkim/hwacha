//! BioModels client against recorded data (a slice of the sys-bio index, a BiomodelsStore listing);
//! `live` hits the network (`cargo test -- --ignored live`).
use hwacha_sbml_import::biomodels::{download, filter, parse_index, sbml_url, search};

const FX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");
fn fixture(f: &str) -> String { std::fs::read_to_string(format!("{FX}{f}")).unwrap() }

#[test]
fn recorded_index_and_listing() {
    let ix = parse_index(&fixture("biomodels-index.json")).unwrap();
    assert_eq!(ix.len(), 30);
    let hits = filter(&ix, "Goldbeter", 50);
    assert_eq!(hits.len(), 29);
    assert_eq!(hits[0].id, "BIOMD0000000003"); // sorted by id
    assert!(hits[0].name.contains("Goldbeter1991"), "{}", hits[0].name);
    assert_eq!(filter(&ix, "goldbeter 1991 mitotic", 50).len(), filter(&ix, "1991 mitotic goldbeter", 50).len()); // all words, any order
    assert_eq!(filter(&ix, "Goldbeter", 5).len(), 5);
    assert_eq!(filter(&ix, "12", 50)[0].name, "Elowitz2000 - Repressilator"); // a number is a model id
    assert_eq!(filter(&ix, "Elowitz", 50)[0].id, "BIOMD0000000012"); // authors are searched
    assert!(filter(&ix, "  ", 50).is_empty());
    // store file names vary by model: take the listed .xml
    assert!(sbml_url(&fixture("store-BIOMD0000001000.json")).unwrap().ends_with("/BIOMD0000001000/MODEL1712050009.xml"));
    // the SBML of a hit converts
    assert!(hwacha_sbml_import::sbml_to_antimony(&fixture("BIOMD0000000003.xml")).is_ok());
}

#[test]
fn searches_synopsis() {
    let ix = parse_index(r#"{"BIOMD0000000042":{"name":"Example","synopsis":"Models yeast Glycolysis."}}"#).unwrap();
    assert_eq!(filter(&ix, "glycolysis yeast", 100), vec![ix[0].0.clone()]);
}

#[test]
fn bad_responses() {
    assert!(parse_index("<html>maintenance</html>").unwrap_err().starts_with("Unexpected BioModels index"));
    assert_eq!(sbml_url("[]").unwrap_err(), "This BioModels entry has no SBML file.");
    assert!(download("../x").unwrap_err().starts_with("Not a BioModels id"));
}

#[test]
#[ignore]
fn live() {
    let _ = rustls_rustcrypto::provider().install_default(); // the app does this in main
    let hits = search("repressilator").unwrap();
    println!("live search: {} hits, first {:?}", hits.len(), hits.first());
    assert!(hits.iter().any(|h| h.id == "BIOMD0000000012"));
    let xml = download("BIOMD0000000012").unwrap();
    let imp = hwacha_sbml_import::sbml_to_antimony(&xml).unwrap();
    println!("live download: {} bytes SBML -> {} bytes Antimony, {} warnings", xml.len(), imp.antimony.len(), imp.warnings.len());
    assert!(hwacha_engine::load(&imp.antimony).is_ok());
}
