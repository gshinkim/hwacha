//! Annotation search against public REST APIs (EBI OLS4 for ChEBI/GO, UniProt REST).
//! Only the query text leaves the machine. Network failures return {"results": [], "offline": true}; nothing is invented.
//! Results are normalized to identifiers.org URIs, e.g. http://identifiers.org/CHEBI:17234.
use hwacha_engine::serde_json::{json, Value};
use hwacha_engine::{Ctx, Error};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(6); // per request
const OLS: &str = "https://www.ebi.ac.uk/ols4/api/search";
const UNIPROT: &str = "https://rest.uniprot.org/uniprotkb/search";

/// GET a JSON document with the given query parameters.
pub type Fetch = fn(&str, &[(&str, &str)]) -> Result<Value, String>;

pub fn fetch(url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let body = fetch_text(url, query, "application/json")?;
    hwacha_engine::serde_json::from_str(&body).map_err(|e| e.to_string())
}

/// GET a public annotation database response using the same TLS client and timeout.
pub fn fetch_text(url: &str, query: &[(&str, &str)], accept: &str) -> Result<String, String> {
    let agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).build().new_agent();
    let mut response = agent.get(url).query_pairs(query.iter().copied())
        // uncompressed: UniProt answers a gzip request with a body compressed twice under one Content-Encoding
        .header("Accept", accept).header("Accept-Encoding", "identity").header("User-Agent", "hwacha").call().map_err(|e| e.to_string())?;
    response.body_mut().read_to_string().map_err(|e| e.to_string())
}

/// identifiers.org URI for a raw id from OLS/UniProt (CHEBI_17234, CHEBI:17234, GO:0006096, P12345).
pub fn normalize(db: &str, ident: &str) -> Result<String, String> {
    let ident = ident.trim();
    match db {
        "chebi" | "go" => {
            let n = db.len();
            let ok = ident.len() > n + 1 && ident.is_char_boundary(n) && ident[..n].eq_ignore_ascii_case(db)
                && matches!(&ident[n..n + 1], "_" | ":") && ident[n + 1..].bytes().all(|b| b.is_ascii_digit());
            if !ok { return Err(format!("not a {db} id: '{ident}'")); }
            Ok(format!("http://identifiers.org/{}:{}", db.to_uppercase(), &ident[n + 1..]))
        }
        "uniprot" => {
            if !((6..=10).contains(&ident.len()) && ident.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())) {
                return Err(format!("not a UniProt accession: '{ident}'"));
            }
            Ok(format!("http://identifiers.org/uniprot:{ident}"))
        }
        _ => Err(format!("unknown db '{db}'")),
    }
}

fn s(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }

fn ols(f: Fetch, db: &str, query: &str) -> Result<Vec<Value>, String> {
    let data = f(OLS, &[("q", query), ("ontology", db), ("rows", "10"), ("type", "class")])?;
    let docs = data["response"]["docs"].as_array().cloned().unwrap_or_default();
    Ok(docs.iter().filter_map(|d| {
        let id = [&d["obo_id"], &d["short_form"]].into_iter().map(s).find(|x| !x.is_empty()).unwrap_or_default();
        let uri = normalize(db, &id).ok()?; // cross-ontology terms OLS sometimes returns
        let syn: Vec<Value> = ["exact_synonyms", "related_synonyms"].iter()
            .flat_map(|k| d[*k].as_array().cloned().unwrap_or_default()).take(20).collect();
        Some(json!({"uri": uri, "label": s(&d["label"]), "db": db, "synonyms": syn}))
    }).collect())
}

fn uniprot(f: Fetch, query: &str) -> Result<Vec<Value>, String> {
    let data = f(UNIPROT, &[("query", query), ("format", "json"), ("size", "10"), ("fields", "accession,protein_name,gene_names,organism_name")])?;
    let rows = data["results"].as_array().cloned().unwrap_or_default();
    rows.iter().map(|r| {
        let pd = &r["proteinDescription"];
        let named = if pd["recommendedName"].is_object() { &pd["recommendedName"] } else { &pd["submissionNames"][0] };
        let (name, org) = (s(&named["fullName"]["value"]), s(&r["organism"]["scientificName"]));
        let acc = r["primaryAccession"].as_str().ok_or("UniProt result without primaryAccession")?;
        Ok(json!({"uri": normalize("uniprot", acc)?, "label": if org.is_empty() { name } else { format!("{name} ({org})") }, "db": "uniprot"}))
    }).collect()
}

/// {results, offline, error?}; never fabricates rows.
pub fn search_with(f: Fetch, query: &str, db: &str) -> Result<Value, Error> {
    let (query, db) = (query.trim(), db.to_lowercase());
    if !["chebi", "go", "uniprot"].contains(&db.as_str()) {
        return Err(Error::value(format!("db must be chebi, go or uniprot, got '{db}'")));
    }
    if query.is_empty() { return Ok(json!({"results": [], "offline": false})); }
    let r = if db == "uniprot" { uniprot(f, query) } else { ols(f, &db, query) };
    Ok(match r {
        Ok(rows) => json!({"results": rows, "offline": false}),
        Err(e) => json!({"results": [], "offline": true, "error": e}), // network, HTTP or JSON failure: report
    })
}

// ponytail: process-wide cache of successful searches, no expiry or size cap; restart to refresh
static CACHE: Mutex<Option<HashMap<(String, String), Value>>> = Mutex::new(None);

pub fn search(query: &str, db: &str) -> Result<Value, Error> {
    let key = (db.to_lowercase(), query.trim().to_string());
    if let Some(v) = CACHE.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) { return Ok(v.clone()); }
    let r = search_with(fetch, query, db)?;
    if r["offline"] == false { CACHE.lock().unwrap().as_mut().unwrap().insert(key, r.clone()); }
    Ok(r)
}

/// [(id, name)] for every species; name from the SBML when set, else the id.
pub fn species_names(ids: &[String], sbml: &str) -> Vec<(String, String)> {
    let doc = roxmltree::Document::parse(sbml).ok();
    let names: HashMap<&str, &str> = doc.iter().flat_map(|d| d.descendants())
        .filter(|n| n.tag_name().name() == "species")
        .filter_map(|n| Some((n.attribute("id")?, n.attribute("name")?))).collect();
    ids.iter().map(|i| (i.clone(), names.get(i.as_str()).filter(|n| !n.is_empty()).map_or(i.clone(), |n| n.to_string()))).collect()
}

/// S1, X0, A, species_3: not chemical names. `(?i)[a-z]{1,2}_?\d*|species_?\d+|s\d+`
fn generic(n: &str) -> bool {
    let tail = |r: &str, need: bool| { let r = r.strip_prefix('_').unwrap_or(r); r.bytes().all(|b| b.is_ascii_digit()) && (!need || !r.is_empty()) };
    let l = n.to_ascii_lowercase();
    let k = l.bytes().take(2).take_while(u8::is_ascii_lowercase).count();
    (k > 0 && tail(&l[k..], false)) || l.strip_prefix("species").is_some_and(|r| tail(r, true))
}

/// Heuristic 0..1: exact label match > synonym match > prefix > search rank only.
pub fn confidence(name: &str, cand: &Value, rank: usize) -> (f64, &'static str) {
    let norm = |t: &str| t.split(|c: char| c == '_' || c == '-' || c.is_whitespace()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").to_lowercase();
    let (n, label) = (norm(name), norm(cand["label"].as_str().unwrap_or("")));
    let syn = cand["synonyms"].as_array().is_some_and(|a| a.iter().any(|x| norm(x.as_str().unwrap_or("")) == n));
    let (base, why) = if n == label { (0.9, "exact label match") } else if syn { (0.75, "exact synonym match") }
        else if label.starts_with(&n) || n.starts_with(&label) { (0.5, "label prefix match") } else { (0.25, "search rank only") };
    ((base * (1.0 - 0.05 * rank as f64) * 1000.0).round() / 1000.0, why)
}

pub fn suggest_with(search: impl Fn(&str) -> Result<Value, Error> + Sync, species: &[(String, String)]) -> Result<Value, Error> {
    let todo: Vec<&(String, String)> = species.iter().filter(|(_, n)| !generic(n)).collect();
    let mut found: HashMap<&str, Value> = HashMap::new();
    for chunk in todo.chunks(8) {
        let got = std::thread::scope(|sc| {
            let hs: Vec<_> = chunk.iter().map(|(_, n)| sc.spawn(|| search(n))).collect();
            hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err(Error::runtime("search panicked")))).collect::<Vec<_>>()
        });
        for ((id, _), r) in chunk.iter().zip(got) { found.insert(id, r?); }
    }
    let (mut out, mut offline) = (vec![], false);
    for (sid, name) in species {
        let Some(r) = found.get(sid.as_str()) else {
            out.push(json!({"species": sid, "name": name, "candidates": [], "note": "generic id, not searched"}));
            continue;
        };
        let off = r["offline"] == true;
        offline |= off;
        let mut cands: Vec<Value> = r["results"].as_array().into_iter().flatten().take(3).enumerate().map(|(k, c)| {
            let (conf, why) = confidence(name, c, k);
            json!({"uri": c["uri"], "label": c["label"], "db": "chebi", "confidence": conf, "reason": why})
        }).collect();
        cands.sort_by(|a, b| b["confidence"].as_f64().partial_cmp(&a["confidence"].as_f64()).unwrap());
        let mut e = json!({"species": sid, "name": name, "candidates": cands});
        if off { e["note"] = r["error"].clone(); }
        out.push(e);
    }
    Ok(json!({"suggestions": out, "offline": offline,
              "method": "heuristic: ChEBI text search on species name, confidence from string match, not curated"}))
}

pub fn suggest_annotations(ctx: &Ctx, _: &Value) -> Result<Value, Error> {
    let species = ctx.with_model(|rr| {
        let ids = [rr.floating_ids(), rr.boundary_ids()].concat();
        Ok(species_names(&ids, &rr.get_sbml().unwrap_or_default()))
    })?;
    suggest_with(|n| search(n, "chebi"), &species)
}
