//! Annotate (#46): the picked term lands in the Antimony and comes out of SBML export.
use hwacha::annotate::set_identity;
use hwacha_engine::Ctx;
use hwacha_engine::serde_json::json;

#[test]
fn identity_written_and_exported() {
    let glc = "http://identifiers.org/CHEBI:17234";
    // flat model: appended; a second pick replaces the first
    let t = set_identity("A -> B; k1*A\nk1 = 1; A = 10\n", "A", "http://identifiers.org/CHEBI:1");
    let t = set_identity(&t, "A", glc);
    assert_eq!(t.matches("A identity").count(), 1, "{t}");
    // model block: goes before `end`
    let m = set_identity("model m\n  J1: S1 -> S2; k*S1\n  k = 1; S1 = 1\nend\n", "J1", "http://identifiers.org/GO:0006096");
    assert!(m.ends_with("  J1 identity \"http://identifiers.org/GO:0006096\"\nend\n"), "{m}");

    for (src, id, uri) in [(t.as_str(), "A", glc), (m.as_str(), "J1", "GO:0006096")] {
        let ctx = Ctx::for_source(src).unwrap();
        let sbml = hwacha_export::handlers().into_iter().find(|(n, _)| *n == "export.sbml").unwrap().1(&ctx, &json!({})).unwrap();
        let sbml = sbml["sbml"].as_str().unwrap();
        let el = sbml.find(&format!("id=\"{id}\"")).expect("element in SBML");
        let ann = &sbml[el..el + sbml[el..].find("</annotation>").expect("no annotation")];
        assert!(ann.contains("bqbiol:is") && ann.contains(uri), "{id} annotation missing:\n{sbml}");
    }
}
