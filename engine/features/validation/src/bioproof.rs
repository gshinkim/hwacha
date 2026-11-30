//! BioProof adapter: exact verification of linear conservation laws (port of server/features/val_bioproof.py).
//!
//! Exact rational arithmetic (BigRational) on the model's full stoichiometry matrix N. A law c is
//! "verified" only when c^T N = 0 holds exactly, re-checked by a second, separate routine, and (when the
//! BioProof CLI from $HWACHA_DAVIDSON/bioproof is built) BioProof's own engine + checker agree. Any
//! disagreement downgrades to "unknown". "disproven" means a reaction with a non-zero exact residual exists.
use hwacha_engine::{Ctx, Error};
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::time::Instant;

pub const TOOL: crate::Tool = crate::Tool {
    id: "bioproof", name: "BioProof conservation proofs",
    question: "Which linear conservation laws does the reaction network provably obey?",
    inputs: &["model"], status: "port", ported: true,
};

type Q = BigRational;
type Law = Vec<(String, Q)>; // ordered {species: coefficient}

/// Exact rational of a number as written: "0.1", "1e-3", "-2", "1/2" (Python `Fraction(str)`).
pub(crate) fn frac(s: &str) -> Option<Q> {
    let s = s.trim();
    if let Some((a, b)) = s.split_once('/') {
        let (a, b) = (frac(a)?, frac(b)?);
        return if b.is_zero() { None } else { Some(a / b) };
    }
    let (mant, exp) = match s.find(['e', 'E']) { Some(i) => (&s[..i], s[i + 1..].parse::<i32>().ok()?), None => (s, 0) };
    let (neg, mant) = match mant.strip_prefix('-') { Some(m) => (true, m), None => (false, mant.strip_prefix('+').unwrap_or(mant)) };
    let (int, dec) = mant.split_once('.').unwrap_or((mant, ""));
    if int.is_empty() && dec.is_empty() || !(int.chars().chain(dec.chars())).all(|c| c.is_ascii_digit()) { return None; }
    let digits: num_bigint::BigInt = format!("0{int}{dec}").parse().ok()?;
    let e = exp - dec.len() as i32;
    let ten = Q::from_integer(10.into());
    let mut q = Q::from_integer(digits) * if e >= 0 { num_traits::pow(ten, e as usize) } else { num_traits::pow(ten, (-e) as usize).recip() };
    if neg { q = -q; }
    Some(q)
}

/// Rational of a model float via its shortest round-trip decimal (Python `Fraction(repr(float))`).
fn ffrac(v: f64) -> Result<Q, Error> { frac(&format!("{v}")).ok_or_else(|| Error::value(format!("not a finite number: {v}"))) }

struct Info { species: Vec<String>, reactions: Vec<String>, n: Vec<Vec<Q>>, init: BTreeMap<String, Q>,
              boundary: Vec<String>, events: usize, ruled: HashSet<String>, unit_compartments: bool }

/// Variables set by an SBML element `tag` (attribute `attr`), e.g. assignment rules.
pub(crate) fn sbml_ids(sbml: &str, tag: &str, attr: &str) -> Vec<String> {
    roxmltree::Document::parse(sbml).map(|d| d.descendants().filter(|n| n.tag_name().name() == tag)
        .filter_map(|n| n.attribute(attr).map(String::from)).collect()).unwrap_or_default()
}

fn read_model(ctx: &Ctx) -> Result<Info, Error> {
    ctx.with_model(|rr| {
        let m = rr.stoichiometry_matrix()?;
        let n = (0..m.nr).map(|i| (0..m.nc).map(|j| ffrac(m.get(i, j))).collect()).collect::<Result<_, _>>()?;
        let mut init = BTreeMap::new();
        for s in &m.rows { init.insert(s.clone(), ffrac(rr.get_value(&format!("init({s})"))?)?); }
        let vols = rr.compartment_volumes()?;
        let mut ruled: HashSet<String> = rr.rate_rule_ids().into_iter().collect();
        ruled.extend(sbml_ids(&rr.get_sbml()?, "assignmentRule", "variable"));
        Ok(Info { species: m.rows.clone(), reactions: m.cols.clone(), n, init, boundary: rr.boundary_ids(),
                  events: rr.num_events(), ruled, unit_compartments: vols.iter().all(|&v| v == 1.0) })
    })
}

/// Basis of {c : c^T N = 0} by exact RREF of N^T; each vector scaled to primitive integers.
fn left_null_space(n: &[Vec<Q>], ns: usize, nr: usize) -> Vec<Vec<Q>> {
    let mut rows: Vec<Vec<Q>> = (0..nr).map(|j| (0..ns).map(|i| n[i][j].clone()).collect()).collect();
    let (mut pivots, mut r) = (vec![], 0);
    for col in 0..ns {
        let Some(p) = (r..rows.len()).find(|&k| !rows[k][col].is_zero()) else { continue };
        rows.swap(r, p);
        let pv = rows[r][col].clone();
        rows[r] = rows[r].iter().map(|x| x / &pv).collect();
        for k in 0..rows.len() {
            if k != r && !rows[k][col].is_zero() {
                let f = rows[k][col].clone();
                rows[k] = rows[k].iter().zip(&rows[r]).map(|(x, y)| x - &f * y).collect();
            }
        }
        pivots.push(col);
        r += 1;
    }
    (0..ns).filter(|c| !pivots.contains(c)).map(|free| {
        let mut v = vec![Q::zero(); ns];
        v[free] = Q::one();
        for (k, &pc) in pivots.iter().enumerate() { v[pc] = -rows[k][free].clone(); }
        primitive(&v)
    }).collect()
}

fn lcm_den(v: &[&Q]) -> num_bigint::BigInt {
    use num_integer::Integer;
    v.iter().fold(1.into(), |a: num_bigint::BigInt, x| a.lcm(x.denom()))
}

fn primitive(v: &[Q]) -> Vec<Q> {
    use num_integer::Integer;
    let d = lcm_den(&v.iter().collect::<Vec<_>>());
    let ints: Vec<num_bigint::BigInt> = v.iter().map(|x| (x * Q::from_integer(d.clone())).to_integer()).collect();
    let mut g = ints.iter().fold(num_bigint::BigInt::zero(), |a, x| a.gcd(x));
    if g.is_zero() { g = 1.into(); }
    if ints.iter().find(|x| !x.is_zero()).is_some_and(|x| x.is_negative()) { g = -g; }
    ints.iter().map(|x| Q::from_integer(x / &g)).collect()
}

/// Independent check: c . N[:, j] for every reaction, plain loop, no shared code with the RREF.
fn residuals(c: &[Q], n: &[Vec<Q>], nr: usize) -> Vec<Q> {
    (0..nr).map(|j| c.iter().enumerate().fold(Q::zero(), |a, (i, ci)| a + ci * &n[i][j])).collect()
}

fn law_text(co: &Law) -> String {
    let parts: Vec<String> = co.iter().filter(|(_, k)| !k.is_zero()).map(|(s, k)| {
        let mag = k.abs();
        let term = if mag.is_one() { s.clone() } else { format!("{mag}*{s}") };
        format!("{}{term}", if k.is_negative() { "- " } else { "+ " })
    }).collect();
    let t = parts.join(" ");
    if let Some(r) = t.strip_prefix("+ ") { r.to_string() } else if t.is_empty() { "0".into() } else { format!("-{}", &t[2..]) }
}

fn bioproof_bin() -> std::path::PathBuf {
    if let Some(b) = std::env::var_os("BIOPROOF_BIN") { return b.into(); }
    let dav = match std::env::var_os("HWACHA_DAVIDSON") {
        Some(d) => std::path::PathBuf::from(d),
        None if cfg!(target_os = "macos") => std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Desktop").join("davidson"),
        None => crate::common::data_dir().join("davidson"),
    };
    dav.join("bioproof").join("target").join("release").join(if cfg!(windows) { "bioproof.exe" } else { "bioproof" })
}

/// Cross-check with BioProof's own engine/checker on the stoichiometric skeleton of the model.
fn bioproof_cli(info: &Info, laws: &[(String, Law)]) -> Result<BTreeMap<String, (String, Value)>, String> {
    let bin = bioproof_bin();
    if !bin.is_file() { return Err(format!("BioProof CLI not built at {}", bin.display())); }
    let (sp, n) = (&info.species, &info.n);
    let mut lines = vec!["model nitro_skeleton".to_string(), "compartment cell = 1".into()];
    lines.extend(sp.iter().map(|s| format!("var {s} = {}", info.init[s])));
    for (j, r) in info.reactions.iter().enumerate() {
        lines.push(format!("const v_{j} = 1"));
        let side = |pos: bool| (0..sp.len()).filter(|&i| if pos { n[i][j].is_positive() } else { n[i][j].is_negative() })
            .map(|i| format!("{} {}", n[i][j].abs(), sp[i])).collect::<Vec<_>>().join(" + ");
        lines.push(format!("{r}: {} -> {}; v_{j}", side(false), side(true)));
    }
    // integer coefficients only (scaling by a positive constant does not change whether c^T N = 0)
    let props: Vec<String> = laws.iter().map(|(name, co)| {
        let d = Q::from_integer(lcm_den(&co.iter().map(|(_, k)| k).collect::<Vec<_>>()));
        let body = co.iter().map(|(s, k)| (s, k * &d)).filter(|(_, k)| !k.is_zero())
            .map(|(s, k)| format!("{} {}*{s}", if k.is_negative() { '-' } else { '+' }, k.abs())).collect::<Vec<_>>().join(" ");
        format!("conserved {name} = {}", body.trim_start_matches(['+', ' ']))
    }).collect();
    let dir = std::env::temp_dir().join(format!("hwacha-bioproof-{}-{:?}", std::process::id(), std::thread::current().id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("BioProof CLI failed to run: {e}"))?;
    let (mp, pp) = (dir.join("m.ant"), dir.join("m.props"));
    let out = std::fs::write(&mp, lines.join("\n") + "\n").and_then(|_| std::fs::write(&pp, props.join("\n") + "\n"))
        .and_then(|_| std::process::Command::new(&bin).arg("verify").arg(&mp).arg("--properties").arg(&pp).arg("--json").output());
    let _ = std::fs::remove_dir_all(&dir);
    // ponytail: no 30 s timeout as in Python (std has no wait-with-timeout); add a watchdog thread if the CLI ever hangs.
    let out = out.map_err(|e| format!("BioProof CLI failed to run: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("BioProof CLI rejected the exported model: {}", err.trim().lines().last().unwrap_or("?")));
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("BioProof CLI output unreadable: {e}"))?;
    Ok(v.as_array().into_iter().flatten().map(|o| {
        let msg = o.get("statement").filter(|s| !s.is_null() && s != &"").or(o.get("reason")).cloned().unwrap_or(Value::Null);
        (o["property"]["name"].as_str().unwrap_or("").to_string(), (o["status"].as_str().unwrap_or("").to_string(), msg))
    }).collect())
}

fn evaluate(info: &Info, co: &Law) -> (&'static str, Value) {
    let (sp, rx, n) = (&info.species, &info.reactions, &info.n);
    let unknown: Vec<&str> = co.iter().map(|(s, _)| s.as_str()).filter(|s| !sp.iter().any(|x| x == s)).collect();
    let text = law_text(co);
    if !unknown.is_empty() {
        let why = if unknown.iter().all(|s| info.boundary.iter().any(|b| b == s)) { "boundary species (held constant, not in N)" }
                  else { "not floating species of this model" };
        return ("unknown", json!({"severity": "warning", "where": null, "evidence": {"law": text},
                                  "message": format!("{text}: unknown, {} {why}", unknown.join(", "))}));
    }
    let c: Vec<Q> = sp.iter().map(|s| co.iter().find(|(x, _)| x == s).map_or(Q::zero(), |(_, k)| k.clone())).collect();
    let res = residuals(&c, n, rx.len());
    let total = c.iter().zip(sp).fold(Q::zero(), |a, (ci, s)| a + ci * &info.init[s]);
    let coef: Map<String, Value> = co.iter().filter(|(_, k)| !k.is_zero()).map(|(s, k)| (s.clone(), k.to_string().into())).collect();
    let resid: Map<String, Value> = rx.iter().zip(&res).map(|(r, v)| (r.clone(), v.to_string().into())).collect();
    let mut ev = json!({"law": text, "coefficients": coef, "residuals": resid, "totalAmount": total.to_string(),
                        "check": "c . N[:, j] recomputed exactly (Fraction) for every reaction"});
    if let Some((r, v)) = rx.iter().zip(&res).find(|(_, v)| !v.is_zero()) {
        return ("disproven", json!({"severity": "error", "where": format!("reaction {r}"), "evidence": ev,
                                    "message": format!("{text} is not conserved: reaction {r} changes it by {v} per unit flux")}));
    }
    let mut blockers = vec![];
    if info.events > 0 { blockers.push(format!("model has {} event(s), which may reassign species outside N", info.events)); }
    let ruled: Vec<&str> = co.iter().map(|(s, _)| s.as_str()).filter(|s| info.ruled.contains(*s)).collect();
    if !ruled.is_empty() { blockers.push(format!("{} also set by a rule", ruled.join(", "))); }
    if !blockers.is_empty() {
        return ("unknown", json!({"severity": "warning", "where": null, "evidence": ev,
                                  "message": format!("{text}: c . N = 0 exactly, but unknown overall: {}", blockers.join("; "))}));
    }
    ev["certificate"] = json!({"c": c.iter().map(|x| x.to_string()).collect::<Vec<_>>(), "species": sp,
                               "cTN": res.iter().map(|x| x.to_string()).collect::<Vec<_>>()});
    ("verified", json!({"severity": "info", "where": null, "evidence": ev,
                        "message": format!("{text} = {total} (amount) is invariant: c . N = 0 over all {} reactions", rx.len())}))
}

pub fn run(ctx: &Ctx, payload: &Value) -> Result<Value, Error> {
    let t0 = Instant::now();
    let info = read_model(ctx)?;
    let sp = &info.species;
    let claims = payload.get("claims").and_then(Value::as_array).filter(|c| !c.is_empty());
    let discovered = claims.is_none();
    let kind = |c: &Value| c.get("kind").and_then(Value::as_str).unwrap_or("conserved").to_string();
    let mut laws: Vec<(String, Law)> = vec![];
    match claims {
        None => for (k, v) in left_null_space(&info.n, sp.len(), info.reactions.len()).into_iter().enumerate() {
            laws.push((format!("law{}", k + 1), sp.iter().cloned().zip(v).filter(|(_, x)| !x.is_zero()).collect()));
        },
        Some(cl) => for (k, c) in cl.iter().enumerate() {
            if kind(c) != "conserved" { continue; }
            let co: Law = match c.get("coefficients").and_then(Value::as_object).filter(|o| !o.is_empty()) {
                Some(o) => o.iter().map(|(s, x)| {
                    let t = x.as_str().map(String::from).unwrap_or_else(|| x.to_string());
                    frac(&t).map(|q| (s.clone(), q)).ok_or_else(|| Error::value(format!("Invalid literal for Fraction: '{t}'")))
                }).collect::<Result<_, _>>()?,
                None => c.get("species").and_then(Value::as_array).into_iter().flatten()
                    .map(|s| (s.as_str().unwrap_or("").to_string(), Q::one())).collect(),
            };
            let name = c.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from).unwrap_or(format!("claim{}", k + 1));
            laws.retain(|(n, _)| *n != name); // a repeated name replaces the earlier claim (Python dict)
            laws.push((name, co));
        },
    }
    let (mut findings, mut statuses): (Vec<Value>, Vec<(String, &str)>) = (vec![], vec![]);
    for (name, co) in &laws {
        let (st, mut f) = evaluate(&info, co);
        f["evidence"]["name"] = name.clone().into();
        statuses.push((name.clone(), st));
        findings.push(f);
    }
    for c in claims.into_iter().flatten().filter(|c| kind(c) != "conserved") {
        statuses.push((format!("skip{}", statuses.len()), "unknown"));
        let k = c.get("kind").map_or("None".to_string(), |k| k.as_str().map_or(k.to_string(), |s| format!("'{s}'")));
        findings.push(json!({"severity": "warning", "where": null, "evidence": {"claim": c},
                             "message": format!("claim kind {k} is not supported by this adapter: unknown")}));
    }
    let mut limitations = vec!["Linear conservation laws only; rate laws are not used (c^T N = 0 depends only on N).".to_string(),
                               "Laws are over species amounts; concentration sums are only conserved when compartments are equal.".into()];
    if !info.unit_compartments { limitations.push("Model has non-unit compartment volumes: totals are amounts, not concentrations.".into()); }

    let checkable: Vec<(String, Law)> = laws.iter().filter(|(n, co)| statuses.iter().any(|(m, s)| m == n && matches!(*s, "verified" | "disproven"))
        && co.iter().all(|(s, _)| sp.contains(s))).cloned().collect();
    if !checkable.is_empty() {
        match bioproof_cli(&info, &checkable) {
            Err(why) => limitations.push(format!("Independent BioProof cross-check skipped: {why}.")),
            Ok(cli) => {
                limitations.push("BioProof cross-check runs on the model's stoichiometric skeleton (rate laws replaced by constants).".into());
                for f in &mut findings {
                    let Some(n) = f["evidence"]["name"].as_str().map(String::from) else { continue };
                    if !checkable.iter().any(|(c, _)| *c == n) { continue; }
                    let (st, msg) = cli.get(&n).cloned().unwrap_or(("missing".into(), "no result".into()));
                    f["evidence"]["bioproof"] = json!({"status": st, "statement": msg});
                    let s = statuses.iter_mut().find(|(m, _)| *m == n).unwrap();
                    if st != s.1 {
                        f["severity"] = "warning".into();
                        f["message"] = format!("engine disagreement (Fraction: {}, BioProof: {st}), downgraded to unknown: {}", s.1, f["message"].as_str().unwrap_or("")).into();
                        s.1 = "unknown";
                    }
                }
            }
        }
    }
    let vals: Vec<&str> = statuses.iter().map(|(_, s)| *s).collect();
    let count = |x: &str| vals.iter().filter(|v| **v == x).count();
    let (verdict, summary);
    if discovered {
        let nv = count("verified");
        verdict = if nv == vals.len() { "pass" } else { "inconclusive" };
        let rank = sp.len() - laws.len();
        summary = if laws.is_empty() { format!("No conservation laws: N has full row rank {rank} over {} species.", sp.len()) }
                  else { format!("{} independent conservation law(s) found (rank N = {rank}, {} species); {nv} verified.", laws.len(), sp.len()) };
        findings.insert(0, json!({"severity": "info", "where": null, "message": format!("rank(N) = {rank} computed exactly"),
                                  "evidence": {"species": sp, "reactions": info.reactions, "rank": rank}}));
    } else {
        verdict = if vals.contains(&"disproven") { "fail" } else if !vals.is_empty() && vals.iter().all(|v| *v == "verified") { "pass" } else { "inconclusive" };
        summary = format!("{} verified, {} disproven, {} unknown of {} claim(s).", count("verified"), count("disproven"), count("unknown"), vals.len());
    }
    Ok(json!({"tool": "bioproof", "verdict": verdict, "summary": summary, "findings": findings, "limitations": limitations,
              "runtimeSec": (t0.elapsed().as_secs_f64() * 1e4).round() / 1e4}))
}

/// Parity helpers shared by this crate's tool tests: golden Reports from the old Python in tests/fixtures/<tool>/.
#[cfg(test)]
pub(crate) mod parity {
    use serde_json::Value;
    pub fn fixture(tool: &str, name: &str) -> Value {
        let p = format!("{}/tests/fixtures/{tool}/{name}.json", env!("CARGO_MANIFEST_DIR"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap()
    }
    /// Field-by-field equality; numbers within `rtol` relative (plus `rtol` absolute near 0). Returns max rel diff.
    pub fn compare(got: &Value, want: &Value, rtol: f64, path: &str, skip: &[&str]) -> f64 {
        match (got, want) {
            (Value::Number(a), Value::Number(b)) => {
                let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
                let d = (a - b).abs() / (1.0 + a.abs().max(b.abs()));
                assert!(d <= rtol, "{path}: {a} vs golden {b}");
                d
            }
            (Value::Array(a), Value::Array(b)) => {
                assert_eq!(a.len(), b.len(), "{path}: length");
                a.iter().zip(b).enumerate().map(|(i, (x, y))| compare(x, y, rtol, &format!("{path}[{i}]"), skip)).fold(0.0, f64::max)
            }
            (Value::Object(a), Value::Object(b)) => {
                let keys = |m: &serde_json::Map<String, Value>| { let mut k: Vec<_> = m.keys().filter(|k| !skip.contains(&k.as_str())).cloned().collect(); k.sort(); k };
                assert_eq!(keys(a), keys(b), "{path}: keys");
                keys(b).iter().map(|k| compare(&a[k], &b[k], rtol, &format!("{path}.{k}"), skip)).fold(0.0, f64::max)
            }
            _ => { assert_eq!(got, want, "{path}"); 0.0 }
        }
    }
    pub fn check(tool: &str, name: &str, run: hwacha_engine::Handler, rtol: f64, skip: &[&str]) -> (Value, f64) {
        let fx = fixture(tool, name);
        let ctx = hwacha_engine::Ctx::for_source(fx["model"].as_str().unwrap()).unwrap();
        let got = run(&ctx, &fx["payload"]).unwrap();
        let mut skip = skip.to_vec();
        skip.push("runtimeSec");
        let d = compare(&got, &fx["report"], rtol, name, &skip);
        eprintln!("parity {tool}/{name}: ok, max rel diff {d:.2e}");
        (got, d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHAIN: &str = "J1: A -> B; k1*A; J2: B -> C; k2*B; k1=1; k2=0.5; A=10; B=0; C=0";

    #[test]
    fn parity() {
        for n in ["chain_claim", "leak_claim", "chain_discover", "leak_discover", "dimer", "events", "unknown_species", "cycle_discover"] {
            // the golden run had the BioProof CLI built; without it only the cross-check evidence/limitation differ
            let skip: &[&str] = if bioproof_bin().is_file() { &[] } else { &["bioproof", "limitations"] };
            parity::check("bioproof", n, run, 0.0, skip);
        }
    }

    #[test]
    fn python_test_assertions() {
        let r = |ant: &str, p: Value| run(&Ctx::for_source(ant).unwrap(), &p).unwrap();
        let abc = json!({"claims": [{"kind": "conserved", "species": ["A", "B", "C"]}]});
        let x = r(CHAIN, abc.clone());
        assert_eq!(x["verdict"], "pass");
        assert_eq!(x["findings"][0]["evidence"]["certificate"]["cTN"], json!(["0", "0"]));
        assert_eq!(x["findings"][0]["evidence"]["totalAmount"], "10");
        let leak = format!("{CHAIN}; J3: C -> ; k3*C; k3=0.1");
        let x = r(&leak, abc.clone());
        assert!(x["verdict"] == "fail" && x["findings"][0]["where"] == "reaction J3" && x["findings"][0]["evidence"]["residuals"]["J3"] == "-1");
        let x = r(CHAIN, json!({}));
        let laws: Vec<&Value> = x["findings"].as_array().unwrap().iter().filter_map(|f| f["evidence"].get("coefficients")).collect();
        assert!(x["verdict"] == "pass" && laws == vec![&json!({"A": "1", "B": "1", "C": "1"})]);
        let x = r(&leak, json!({}));
        assert!(x["verdict"] == "pass" && x["summary"].as_str().unwrap().contains("No conservation laws"));
        let x = r("J1: 2 M -> D; k*M^2; J2: D -> 2 M; q*D; k=1; q=1; M=4; D=1",
                  json!({"claims": [{"kind": "conserved", "coefficients": {"M": "1/2", "D": 1}}]}));
        assert!(x["verdict"] == "pass" && x["findings"][0]["evidence"]["totalAmount"] == "3");
        assert_eq!(r(&format!("{CHAIN}; at time > 1: A = 5"), abc)["verdict"], "inconclusive");
        assert_eq!(r(CHAIN, json!({"claims": [{"kind": "conserved", "species": ["A", "Z"]}]}))["verdict"], "inconclusive");
        assert_eq!(frac("1e-3").unwrap(), Q::new(1.into(), 1000.into()));
        assert_eq!(frac("-2.50").unwrap().to_string(), "-5/2");
    }
}
