//! BioModels client against recorded responses; `live` hits the real API (`cargo test -- --ignored live`).
use hwacha_sbml_import::biomodels::{download, main_file, parse_search, search, search_url};

const FX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/");
fn fixture(f: &str) -> String { std::fs::read_to_string(format!("{FX}{f}")).unwrap() }

#[test]
fn recorded_search_and_files() {
    let hits = parse_search(&fixture("biomodels-search-goldbeter.json")).unwrap();
    assert_eq!(hits.len(), 31);
    let h = hits.iter().find(|h| h.id == "BIOMD0000000003").unwrap();
    assert!(h.name.contains("Goldbeter1991"), "{}", h.name);
    assert_eq!(main_file(&fixture("biomodels-files-BIOMD0000000003.json")).unwrap(), "BIOMD0000000003_url.xml");
    // the downloaded file of that hit converts
    assert!(hwacha_sbml_import::sbml_to_antimony(&fixture("BIOMD0000000003.xml")).is_ok());
}

#[test]
fn bad_responses_and_urls() {
    assert!(parse_search("<html>maintenance</html>").unwrap_err().starts_with("Unexpected search response"));
    assert_eq!(parse_search(r#"{"matches":0,"models":[]}"#).unwrap(), vec![]);
    assert_eq!(main_file(r#"{"main":[]}"#).unwrap_err(), "This BioModels entry has no SBML file.");
    assert!(search_url("12").contains("query=BIOMD0000000012&"));
    assert!(search_url("cell cycle").contains("query=cell%20cycle&"));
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
