//! Metadata of SBML objects that have no Antimony name (kinetic laws, species references, rules, initial
//! assignments, constraints, event triggers, delays, priorities and assignments, units, the `<sbml>` element,
//! `listOfLayouts`). Antimony cannot annotate them, so import keeps their notes, SBO term and annotation in
//! `// @sbml-meta {json}` lines, as the layout is kept in `@sbml-layout`, and SBML export puts them back.

use sbml_io::{Document, Meta, Rule};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const TAG: &str = "// @sbml-meta ";

/// Every metadata slot without an Antimony subject, as (path, meta). `name` maps an SBML id to the name the
/// model has in Antimony and in its exported SBML. Events without an id count among events with a trigger,
/// the ones import keeps.
fn visit(doc: &mut Document, name: &dyn Fn(&str) -> String, f: &mut dyn FnMut(String, &mut Meta)) {
    f("sbml".into(), &mut doc.meta);
    let Some(m) = doc.model.as_mut() else { return };
    f("listOfLayouts".into(), &mut m.layouts_meta);
    for u in &mut m.unit_definitions {
        for (i, unit) in u.units.iter_mut().enumerate() { f(format!("unitDefinition:{}/unit:{i}", name(&u.id)), &mut unit.meta); }
    }
    for a in &mut m.initial_assignments { f(format!("initialAssignment:{}", name(&a.symbol)), &mut a.meta); }
    let mut algebraic = 0;
    for r in &mut m.rules {
        let (path, meta) = match r {
            Rule::Assignment { variable, meta, .. } | Rule::Rate { variable, meta, .. } => (format!("rule:{}", name(variable)), meta),
            Rule::Algebraic { meta, .. } => { algebraic += 1; (format!("algebraicRule:{}", algebraic - 1), meta) }
        };
        f(path, meta);
    }
    for (i, c) in m.constraints.iter_mut().enumerate() { f(format!("constraint:{i}"), &mut c.meta); }
    for r in &mut m.reactions {
        let path = format!("reaction:{}", name(&r.id));
        if let Some(k) = &mut r.kinetic_law { f(format!("{path}/kineticLaw"), &mut k.meta); }
        // a species listed twice on one side: the second is `species:1`
        let mut seen: HashMap<(&str, String), usize> = HashMap::new();
        let mut key = |role: &'static str, species: &str| {
            let n = seen.entry((role, species.to_owned())).or_default();
            *n += 1;
            format!("{path}/{role}:{}{}", name(species), if *n > 1 { format!(":{}", *n - 1) } else { String::new() })
        };
        for s in &mut r.reactants { f(key("reactant", &s.species), &mut s.meta); }
        for s in &mut r.products { f(key("product", &s.species), &mut s.meta); }
        for s in &mut r.modifiers { f(key("modifier", &s.species), &mut s.meta); }
    }
    let mut kept = 0;
    for e in &mut m.events {
        if e.trigger.as_ref().and_then(|t| t.math.as_ref()).is_none() { continue; }
        let path = match &e.id {
            Some(id) => format!("event:{}", name(id)),
            None => { f(format!("event:#{kept}"), &mut e.meta); format!("event:#{kept}") }
        };
        kept += 1;
        if let Some(t) = &mut e.trigger { f(format!("{path}/trigger"), &mut t.meta); }
        if let Some(d) = &mut e.delay { f(format!("{path}/delay"), &mut d.meta); }
        if let Some(p) = &mut e.priority { f(format!("{path}/priority"), &mut p.meta); }
        for a in &mut e.assignments { f(format!("{path}/assignment:{}", name(&a.variable)), &mut a.meta); }
    }
}

/// The `@sbml-meta` lines for `xml`, its ids renamed by `names` as import renamed them ("" when none).
/// `bare` are modifiers without an SBO term that Antimony will export as SBO:0000019: their line says `"sbo": "none"`.
pub(crate) fn block(xml: &str, names: &HashMap<String, String>, bare: &HashSet<String>) -> String {
    lines(xml, names, bare).into_iter().map(|(_, l)| l).collect()
}

fn lines(xml: &str, names: &HashMap<String, String>, bare: &HashSet<String>) -> Vec<(String, String)> {
    let Ok(read) = sbml_io::read(xml) else { return vec![] };
    let mut doc = read.document;
    let ns = doc.namespaces.clone();
    let own = |xml: &Option<String>| xml.as_deref().map(str::trim).filter(|x| !x.is_empty()).map(|x| crate::annotations::with_namespaces(x, &ns));
    let mut out = vec![];
    visit(&mut doc, &|id| names.get(id).cloned().unwrap_or_else(|| id.into()), &mut |path, meta| {
        let (notes, annotation) = (own(&meta.notes), own(&meta.annotation));
        let sbo = meta.sbo_term.clone().or_else(|| bare.contains(&path).then(|| "none".into()));
        if notes.is_none() && annotation.is_none() && sbo.is_none() { return; }
        let line = json!({ "path": path, "metaid": meta.metaid, "sbo": sbo, "notes": notes, "annotation": annotation });
        out.push((path, format!("{TAG}{line}\n")));
    });
    out
}

fn path_of(line: &str) -> Option<String> {
    let v: Value = serde_json::from_str(line.trim_start().strip_prefix(TAG)?).ok()?;
    Some(v.get("path")?.as_str()?.to_owned())
}

/// Annotate's Import annotations from SBML, for objects with no Antimony name: `source` with the `@sbml-meta`
/// lines of `xml` whose object `source` has, replacing its own lines for them. Returns the text, the paths
/// copied and the paths `source` lacks.
pub(crate) fn merge(source: &str, xml: &str) -> (String, Vec<String>, Vec<String>) {
    // what `source` exports: its paths, and which modifiers Antimony gives the generic term
    let mut have = HashMap::new();
    let exported = antimony::parse(source).into_result().ok().map(|d| antimony::sbml::write_sbml(&d));
    if let Some(Ok(read)) = exported.as_deref().map(sbml_io::read) {
        let mut doc = read.document;
        visit(&mut doc, &|id| id.into(), &mut |path, meta| { have.insert(path, meta.sbo_term.clone()); });
    }
    let bare = have.iter().filter(|(_, sbo)| sbo.as_deref() == Some("SBO:0000019")).map(|(p, _)| p.clone()).collect();
    let (found, missing): (Vec<_>, Vec<_>) = lines(xml, &HashMap::new(), &bare).into_iter().partition(|(p, _)| have.contains_key(p));
    let missing = missing.into_iter().map(|(p, _)| p).filter(|p| p != "sbml" && p != "listOfLayouts").collect();
    if found.is_empty() { return (source.into(), vec![], missing) }
    let replaced: HashSet<&str> = found.iter().map(|(p, _)| p.as_str()).collect();
    let mut text: String = source.lines().filter(|l| path_of(l).is_none_or(|p| !replaced.contains(p.as_str())))
        .map(|l| format!("{l}\n")).collect();
    text = format!("{}\n\n", text.trim_end());
    for (_, line) in &found { text.push_str(line); }
    (text, found.into_iter().map(|(p, _)| p).collect(), missing)
}

/// `sbml` (an exported model) with the metadata `antimony`'s `@sbml-meta` lines keep. Paths whose object is gone
/// (deleted or renamed in the Antimony since import) are skipped.
pub fn graft(sbml: &str, antimony: &str) -> String {
    let mut stored: HashMap<String, Value> = antimony.lines().filter_map(|l| l.trim_start().strip_prefix(TAG))
        .filter_map(|j| serde_json::from_str::<Value>(j).ok())
        .filter_map(|v| Some((v.get("path")?.as_str()?.to_owned(), v))).collect();
    if stored.is_empty() { return sbml.into() }
    let Ok(read) = sbml_io::read(sbml) else { return sbml.into() };
    let mut doc = read.document;
    let mut used = HashSet::new();
    visit(&mut doc, &|id| id.into(), &mut |_, meta| { used.extend(meta.metaid.clone()); });
    for e in doc.model.iter().flat_map(|m| m.species.iter().map(|s| &s.meta).chain(m.reactions.iter().map(|r| &r.meta))
        .chain(m.parameters.iter().map(|p| &p.meta)).chain(m.compartments.iter().map(|c| &c.meta)).chain([&m.meta])) {
        used.extend(e.metaid.clone());
    }
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    // an event the file gave no id has one now (`_E1`): its lines say `event:#k`, k its place among the events
    let place: HashMap<String, usize> = doc.model.iter().flat_map(|m| m.events.iter().enumerate())
        .filter_map(|(k, e)| Some((format!("event:{}", e.id.as_ref()?), k))).collect();
    let anonymous = |path: &str| {
        let (event, rest) = path.split_once('/').map_or((path, ""), |(e, r)| (e, r));
        let k = place.get(event)?;
        Some(if rest.is_empty() { format!("event:#{k}") } else { format!("event:#{k}/{rest}") })
    };
    visit(&mut doc, &|id| id.into(), &mut |path, meta| {
        let Some(v) = stored.remove(&path).or_else(|| stored.remove(&anonymous(&path)?)) else { return };
        meta.sbo_term = match s(&v, "sbo").as_deref() {
            // the file had none: drop Antimony's generic modifier term, but not a role set in the Antimony since
            Some("none") => meta.sbo_term.take().filter(|t| t != "SBO:0000019"),
            Some(t) => Some(t.into()),
            None => meta.sbo_term.take(),
        };
        meta.notes = s(&v, "notes").or(meta.notes.take());
        let Some(mut annotation) = s(&v, "annotation") else { return };
        // the annotation's rdf:about names its element's metaid: keep it, unless the export already uses it
        let old = s(&v, "metaid");
        let id = meta.metaid.clone().or_else(|| old.clone().filter(|o| !used.contains(o))).unwrap_or_else(|| {
            let mut n = used.len();
            while used.contains(&format!("meta_nested_{n}")) { n += 1; }
            format!("meta_nested_{n}")
        });
        if let Some(old) = old.filter(|o| *o != id) { annotation = annotation.replace(&format!("\"#{old}\""), &format!("\"#{id}\"")); }
        used.insert(id.clone());
        meta.metaid = Some(id);
        meta.annotation = Some(annotation);
    });
    sbml_io::write(&doc)
}
