//! BioModels: the sys-bio metadata index (downloaded once per run, searched in memory) and each
//! model's SBML from the sys-bio BiomodelsStore repository.
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;

pub const INDEX_URL: &str = "https://raw.githubusercontent.com/sys-bio/biomodels_cache/main/cache/biomodels_cache.json";
pub const STORE_URL: &str = "https://api.github.com/repos/sys-bio/BiomodelsStore/contents/biomodels";
pub const SEARCH_LIMIT: usize = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub name: String,
}

/// An index entry: the hit and its lower-case search text (id, name, authors, title, journal, synopsis).
pub type Entry = (Hit, String);

fn get(url: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).build().into();
    let mut resp = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(c) => format!("BioModels answered HTTP {c} for {url}"),
        e => format!("Could not reach BioModels ({e}). Check the internet connection."),
    })?;
    resp.body_mut().with_config().limit(64 << 20).read_to_string().map_err(|e| format!("Download from BioModels failed: {e}"))
}

/// The entries of `biomodels_cache.json`, sorted by id.
pub fn parse_index(json: &str) -> Result<Vec<Entry>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("Unexpected BioModels index: {e}"))?;
    let mut out: Vec<Entry> = v.as_object().ok_or("Unexpected BioModels index: not an object.")?.iter().map(|(id, m)| {
        let s = |k: &str| match &m[k] { Value::String(s) => s.clone(), Value::Null => String::new(), x => x.to_string() };
        let text = [id.clone(), s("name"), s("authors"), s("title"), s("journal"), s("synopsis")].join(" ").to_lowercase();
        (Hit { id: id.clone(), name: s("name") }, text)
    }).collect();
    out.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    Ok(out)
}

static INDEX: OnceLock<Vec<Entry>> = OnceLock::new();

/// The index, downloaded on first use and kept for the rest of the run.
pub fn index() -> Result<&'static [Entry], String> {
    if let Some(i) = INDEX.get() { return Ok(i); }
    let i = parse_index(&get(INDEX_URL)?)?;
    Ok(INDEX.get_or_init(|| i))
}

/// The index if it is already downloaded (never blocks).
pub fn cached() -> Option<&'static [Entry]> { INDEX.get().map(Vec::as_slice) }

/// Test hook: use this index instead of downloading one (no effect once one is set).
pub fn set_index(index: Vec<Entry>) { let _ = INDEX.set(index); }

/// Entries matching every word of `query`, at most `max`. Digits alone are a model number (SPEC §5.4).
pub fn filter(index: &[Entry], query: &str, max: usize) -> Vec<Hit> {
    let q = query.trim().to_lowercase();
    if let Ok(n) = q.parse::<u64>() {
        let id = format!("biomd{n:010}");
        return index.iter().filter(|e| e.0.id.to_lowercase() == id).map(|e| e.0.clone()).collect();
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.is_empty() { return vec![]; }
    index.iter().filter(|(_, t)| words.iter().all(|w| t.contains(w))).take(max).map(|e| e.0.clone()).collect()
}

pub fn search(query: &str) -> Result<Vec<Hit>, String> { Ok(filter(index()?, query, SEARCH_LIMIT)) }

/// The SBML file's download URL in a BiomodelsStore folder listing (file names vary by model).
pub fn sbml_url(listing: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(listing).map_err(|e| format!("Unexpected file list from BiomodelsStore: {e}"))?;
    v.as_array().and_then(|fs| fs.iter().find_map(|f| f["download_url"].as_str().filter(|_| f["name"].as_str().is_some_and(|n| n.ends_with(".xml")))))
        .map(String::from).ok_or_else(|| "This BioModels entry has no SBML file.".into())
}

/// The model's SBML text.
// ponytail: one unauthenticated GitHub API call per download (60/hour per IP), fine for interactive use
pub fn download(id: &str) -> Result<String, String> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return Err(format!("Not a BioModels id: {id:?}")); }
    get(&sbml_url(&get(&format!("{STORE_URL}/{id}"))?)?)
}
