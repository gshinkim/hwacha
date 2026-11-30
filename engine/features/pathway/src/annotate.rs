//! Annotation search against public REST APIs (EBI OLS4 for ChEBI/GO, UniProt REST), port of
//! server/features/annotate.py. Only the query text leaves the machine; network failures return
//! `{"results": [], "offline": true}`, nothing is invented. URIs are identifiers.org URIs.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

const OLS: &str = "https://www.ebi.ac.uk/ols4/api/search?";
const UNIPROT: &str = "https://rest.uniprot.org/uniprotkb/search?";

fn fetch(url: &str) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(6))).build().into();
    let mut r = agent.get(url).header("Accept", "application/json").header("User-Agent", "hwacha")
        // UniProt gzips bodies without saying so when asked for gzip; urllib never asked
        .header("Accept-Encoding", "identity").call().map_err(|e| e.to_string())?;
    let text = r.body_mut().read_to_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// application/x-www-form-urlencoded, as Python's urlencode (quote_plus).
fn urlencode(pairs: &[(&str, &str)]) -> String {
    let enc = |s: &str| s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => (b as char).to_string(),
        b' ' => "+".into(),
        _ => format!("%{b:02X}"),
    }).collect::<String>();
    pairs.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&")
}

/// identifiers.org URI for a raw id from OLS/UniProt (CHEBI_17234, CHEBI:17234, GO:0006096, P12345).
pub fn normalize(db: &str, ident: &str) -> Option<String> {
    let ident = ident.trim();
    match db {
        "chebi" | "go" => {
            let (p, n) = ident.split_once(['_', ':'])?;
            (p.eq_ignore_ascii_case(db) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                .then(|| format!("http://identifiers.org/{}:{n}", p.to_uppercase()))
        }
        "uniprot" => ((6..=10).contains(&ident.len()) && ident.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
            .then(|| format!("http://identifiers.org/uniprot:{ident}")),
        _ => None,
    }
}

fn ols(db: &str, query: &str) -> Result<Vec<Value>, String> {
    let data = fetch(&(OLS.to_string() + &urlencode(&[("q", query), ("ontology", db), ("rows", "10"), ("type", "class")])))?;
    let docs = data["response"]["docs"].as_array().cloned().unwrap_or_default();
    Ok(docs.iter().filter_map(|d| {
        let id = d["obo_id"].as_str().filter(|s| !s.is_empty()).or(d["short_form"].as_str()).unwrap_or("");
        // cross-ontology terms OLS sometimes returns are skipped
        Some(json!({"uri": normalize(db, id)?, "label": d["label"].as_str().unwrap_or(""), "db": db}))
    }).collect())
}

fn uniprot(query: &str) -> Result<Vec<Value>, String> {
    let data = fetch(&(UNIPROT.to_string() + &urlencode(&[("query", query), ("format", "json"), ("size", "10"),
        ("fields", "accession,protein_name,gene_names,organism_name")])))?;
    let mut out = vec![];
    for r in data["results"].as_array().cloned().unwrap_or_default() {
        let pd = &r["proteinDescription"];
        let named = if pd["recommendedName"].is_object() { &pd["recommendedName"] } else { &pd["submissionNames"][0] };
        let name = named["fullName"]["value"].as_str().unwrap_or("");
        let org = r["organism"]["scientificName"].as_str().unwrap_or("");
        let acc = r["primaryAccession"].as_str().ok_or("UniProt result without primaryAccession")?;
        let uri = normalize("uniprot", acc).ok_or_else(|| format!("not a UniProt accession: {acc:?}"))?;
        out.push(json!({"uri": uri, "label": if org.is_empty() { name.to_string() } else { format!("{name} ({org})") }, "db": "uniprot"}));
    }
    Ok(out)
}

// ponytail: process-wide cache, no expiry; restart the app to refresh
static CACHE: Mutex<Option<HashMap<(String, String), Vec<Value>>>> = Mutex::new(None);

/// `{results:[{uri,label,db}], offline}`; db is chebi (default), go or uniprot.
pub fn search(query: &str, db: &str) -> Result<Value, String> {
    let (query, db) = (query.trim(), if db.is_empty() { "chebi".to_string() } else { db.to_lowercase() });
    if !matches!(db.as_str(), "chebi" | "go" | "uniprot") { return Err(format!("db must be chebi, go or uniprot, got '{db}'")) }
    if query.is_empty() { return Ok(json!({"results": [], "offline": false})) }
    let key = (db.clone(), query.to_string());
    if let Some(hit) = CACHE.lock().unwrap().get_or_insert_default().get(&key) { return Ok(json!({"results": hit, "offline": false})) }
    match if db == "uniprot" { uniprot(query) } else { ols(&db, query) } {
        Ok(r) => {
            CACHE.lock().unwrap().get_or_insert_default().insert(key, r.clone());
            Ok(json!({"results": r, "offline": false}))
        }
        // network, HTTP or JSON failure: report, never fabricate
        Err(e) => Ok(json!({"results": [], "offline": true, "error": e})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_normalize_like_python() {
        assert_eq!(normalize("chebi", "CHEBI_17234").as_deref(), Some("http://identifiers.org/CHEBI:17234"));
        assert_eq!(normalize("go", "go:0006096").as_deref(), Some("http://identifiers.org/GO:0006096"));
        assert_eq!(normalize("chebi", "GO:1"), None);
        assert_eq!(normalize("uniprot", "P12345").as_deref(), Some("http://identifiers.org/uniprot:P12345"));
        assert_eq!(urlencode(&[("q", "glucose 6-p&x")]), "q=glucose+6-p%26x");
        assert_eq!(search("  ", "chebi").unwrap()["offline"], false);
        assert!(search("x", "kegg").is_err());
    }
}
