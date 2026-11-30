//! BioModels REST API: search, and download a model's main SBML file.
use serde_json::Value;
use std::time::Duration;

pub const API: &str = "https://www.ebi.ac.uk/biomodels";

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub id: String,
    pub name: String,
}

fn get(url: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).build().into();
    let mut resp = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(c) => format!("BioModels answered HTTP {c} for {url}"),
        e => format!("Could not reach BioModels ({e}). Check the internet connection."),
    })?;
    resp.body_mut().with_config().limit(64 << 20).read_to_string().map_err(|e| format!("Download from BioModels failed: {e}"))
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The search URL. Digits only are a model number, as in the old app (SPEC §5.4).
pub fn search_url(query: &str) -> String {
    let q = query.trim();
    let q = match q.parse::<u64>() { Ok(n) => format!("BIOMD{n:010}"), Err(_) => q.to_string() };
    format!("{API}/search?query={}&numResults=50&format=json", encode(&q))
}

/// SBML models in a search response.
pub fn parse_search(json: &str) -> Result<Vec<Hit>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("Unexpected search response from BioModels: {e}"))?;
    let models = v["models"].as_array().ok_or("Unexpected search response from BioModels: no `models`.")?;
    Ok(models.iter().filter(|m| m["format"].as_str().is_none_or(|f| f == "SBML"))
        .filter_map(|m| Some(Hit { id: m["id"].as_str()?.into(), name: m["name"].as_str().unwrap_or("").into() })).collect())
}

pub fn search(query: &str) -> Result<Vec<Hit>, String> { parse_search(&get(&search_url(query))?) }

/// The main SBML file's name in a `model/files` response.
pub fn main_file(json: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("Unexpected file list from BioModels: {e}"))?;
    v["main"].as_array().and_then(|m| m.iter().find_map(|f| f["name"].as_str().filter(|n| n.ends_with(".xml") || n.ends_with(".sbml"))))
        .map(String::from).ok_or_else(|| "This BioModels entry has no SBML file.".into())
}

/// The model's SBML text.
pub fn download(id: &str) -> Result<String, String> {
    let file = main_file(&get(&format!("{API}/model/files/{}?format=json", encode(id)))?)?;
    get(&format!("{API}/model/download/{}?filename={}", encode(id), encode(&file)))
}
