//! Behavioural equivalence: the original model and its SBML -> Antimony conversion simulate the
//! same (same grid, max relative difference over all species < 1e-6). Run with `-- --nocapture`
//! for the table.
use hwacha_engine::roadrunner_nitro::rr::{RoadRunner, Value};
use hwacha_sbml_import::sbml_to_antimony;
use std::path::Path;

const TOL: f64 = 1e-6;
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

fn tighten(rr: &mut RoadRunner, rtol: f64) {
    rr.integrator_mut().set("relative_tolerance", Value::Double(rtol)).unwrap();
    (rr.start, rr.end, rr.points) = (0.0, 100.0, 201);
}

/// rtol 1e-10; the delay models (BIOMD 24/25/34) only integrate at the default 1e-6, so retry there.
fn compare(mut a: RoadRunner, mut b: RoadRunner) -> Result<f64, String> {
    compare_at(&mut a, &mut b, 1e-10).or_else(|e| if e.starts_with("original does not simulate") {
        a.reset()?;
        b.reset()?;
        compare_at(&mut a, &mut b, 1e-6)
    } else { Err(e) })
}

/// Max over species of max |a-b| / (max |a| over the run), so values near zero are judged on the species' scale.
fn compare_at(a: &mut RoadRunner, b: &mut RoadRunner, rtol: f64) -> Result<f64, String> {
    let ids: Vec<String> = a.floating_ids().into_iter().chain(a.boundary_ids()).collect();
    let sel: Vec<String> = std::iter::once("time".to_string()).chain(ids.iter().map(|s| format!("[{s}]"))).collect();
    tighten(a, rtol);
    tighten(b, rtol);
    a.set_selections(&sel)?;
    // a species renamed for being an Antimony keyword carries a trailing `_`
    let known: Vec<String> = b.floating_ids().into_iter().chain(b.boundary_ids()).collect();
    let bsel: Vec<String> = sel.iter().map(|s| match s.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some(id) if !known.iter().any(|k| k == id) => format!("[{id}_]"),
        _ => s.clone(),
    }).collect();
    b.set_selections(&bsel).map_err(|e| format!("converted model lacks a species: {e}"))?;
    let x = a.simulate().map_err(|e| format!("original does not simulate: {e}"))?.clone();
    let y = b.simulate().map_err(|e| format!("converted does not simulate: {e}"))?.clone();
    let mut worst: f64 = 0.0;
    for c in 1..x.nc {
        let col = |m: &hwacha_engine::Matrix, r: usize| m.data[r * m.nc + c];
        let scale = (0..x.nr).map(|r| col(&x, r).abs()).fold(0.0, f64::max).max(1e-300);
        for r in 0..x.nr {
            let d = (col(&x, r) - col(&y, r)).abs() / scale;
            if d.is_nan() && !(col(&x, r).is_nan() && col(&y, r).is_nan()) { return Err(format!("NaN in {}", sel[c])); }
            if d > worst { worst = d; }
        }
    }
    Ok(worst)
}

fn load_sbml(xml: &str) -> Result<RoadRunner, String> {
    let mut rr = RoadRunner::new();
    rr.load_sbml(xml, None)?;
    Ok(rr)
}

/// (model, outcome): Ok(max rel diff) or Err(reason).
fn check(name: &str, original: Result<RoadRunner, String>, xml: &str) -> (String, Result<f64, String>) {
    let out = (|| {
        let original = original.map_err(|e| format!("original does not simulate: {e}"))?;
        let imp = sbml_to_antimony(xml).map_err(|e| format!("conversion error: {e}"))?;
        let converted = hwacha_engine::load(&imp.antimony).map_err(|e| format!("converted does not load: {}", e.message))?;
        compare(original, converted)
    })();
    (name.to_string(), out)
}

fn report(rows: &[(String, Result<f64, String>)]) -> usize {
    println!("\n{:<44} {:>12}  result", "model", "max rel diff");
    let mut fails = 0;
    for (n, r) in rows {
        match r {
            Ok(d) if *d < TOL => println!("{n:<44} {d:>12.3e}  pass"),
            Ok(d) => { fails += 1; println!("{n:<44} {d:>12.3e}  FAIL") }
            Err(e) if e.starts_with("original") => println!("{n:<44} {:>12}  n/a: {}", "-", e.lines().next().unwrap_or("")),
            Err(e) => { fails += 1; println!("{n:<44} {:>12}  FAIL: {}", "-", e.lines().next().unwrap_or("")) }
        }
    }
    fails
}

fn files(dir: &str, ext: &[&str]) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(Path::new(ROOT).join(dir)).unwrap().filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| ext.contains(&e))).collect();
    v.sort();
    v
}

#[test]
fn bundled_examples_round_trip() {
    let mut rows = vec![];
    for p in files("app/assets/examples", &["ant", "txt"]) {
        let ant = std::fs::read_to_string(&p).unwrap();
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        let xml = antimony::sbml::write_sbml(&antimony::parse(&ant).document);
        rows.push(check(&name, hwacha_engine::load(&ant).map_err(|e| e.message), &xml));
        // structure survives: same species, reactions, parameters, rules, events
        if let Ok(imp) = sbml_to_antimony(&xml) {
            let (a, b) = (antimony::parse(&ant).document, antimony::parse(&imp.antimony).document);
            let (a, b) = (a.main_module(), b.main_module());
            let names = |m: &antimony::model::Module, k| { let mut v: Vec<String> = m.symbols_of(k).map(|s| s.name.clone()).collect(); v.sort(); v };
            let rules = |m: &antimony::model::Module| { let mut v: Vec<String> = m.symbols.iter().filter(|s| s.rule.is_some()).map(|s| s.name.clone()).collect(); v.sort(); v };
            let rx = |m: &antimony::model::Module| { let mut v: Vec<String> = m.reactions.iter().map(|r| r.name.clone()).collect(); v.sort(); v };
            use antimony::model::SymbolKind::*;
            assert_eq!(names(a, Species), names(b, Species), "{name}: species");
            assert_eq!(names(a, Parameter), names(b, Parameter), "{name}: parameters");
            assert_eq!(rx(a), rx(b), "{name}: reactions");
            assert_eq!(rules(a), rules(b), "{name}: rules");
            assert_eq!(a.events.len(), b.events.len(), "{name}: events");
        }
    }
    assert_eq!(report(&rows), 0);
}

fn sbml_set(dirs: &[&str]) -> Vec<(String, Result<f64, String>)> {
    let mut rows = vec![];
    for d in dirs {
        for p in files(d, &["xml"]) {
            let xml = std::fs::read_to_string(&p).unwrap();
            rows.push(check(&p.file_name().unwrap().to_string_lossy(), load_sbml(&xml), &xml));
        }
    }
    rows
}

#[test]
fn curated_biomodels() {
    let rows = sbml_set(&["engine/features/sbmlimport/tests/fixtures"]);
    assert_eq!(report(&rows), 0);
}

#[test]
fn repo_sbml_files() {
    let rows = sbml_set(&["engine/features/pathway/tests/golden", "engine/features/export/tests/fixtures"]);
    assert_eq!(report(&rows), 0);
}

#[test]
fn layout_is_kept_and_keywords_renamed() {
    let xml = std::fs::read_to_string(Path::new(ROOT).join("engine/features/pathway/tests/golden/layout-l3v1.xml")).unwrap();
    assert!(sbml_to_antimony(&xml).unwrap().antimony.contains("/* @sbml-layout "));
    let xml = r#"<?xml version="1.0"?><sbml xmlns="http://www.sbml.org/sbml/level3/version2/core" level="3" version="2"><model id="m">
      <listOfCompartments><compartment id="c" size="2" constant="true"/></listOfCompartments>
      <listOfSpecies><species id="at" compartment="c" initialAmount="4" hasOnlySubstanceUnits="false" boundaryCondition="false" constant="false"/></listOfSpecies>
      <listOfParameters><parameter id="time" value="3" constant="true"/></listOfParameters>
      <listOfReactions><reaction id="J" reversible="false"><listOfReactants><speciesReference species="at" stoichiometry="1" constant="true"/></listOfReactants>
        <kineticLaw><math xmlns="http://www.w3.org/1998/Math/MathML"><apply><times/><ci>k</ci><ci>at</ci><ci>time</ci></apply></math>
        <listOfLocalParameters><localParameter id="k" value="0.1"/></listOfLocalParameters></kineticLaw></reaction></listOfReactions>
    </model></sbml>"#;
    let imp = sbml_to_antimony(xml).unwrap();
    assert!(imp.antimony.contains("J: at_ => ; k * at_ * time_;"), "{}", imp.antimony);
    assert!(imp.antimony.contains("at_ = 2;"), "amount 4 in size 2 is concentration 2:\n{}", imp.antimony);
    assert_eq!(imp.warnings.len(), 2, "{:?}", imp.warnings);
    let (_, r) = check("keywords", load_sbml(xml), xml);
    assert!(r.unwrap() < TOL);
    // the harness does see a difference
    assert!(compare(load_sbml(xml).unwrap(), load_sbml(&xml.replace("0.1", "0.11")).unwrap()).unwrap() > 1e-3);
}

#[test]
#[ignore]
fn show() {
    let f = std::env::var("SHOW").unwrap();
    let imp = sbml_to_antimony(&std::fs::read_to_string(f).unwrap()).unwrap();
    println!("{}\n--- warnings:\n{}", imp.antimony, imp.warnings.join("\n"));
}
