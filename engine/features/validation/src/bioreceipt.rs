//! BioReceipt adapter: a minimal set of contradictory linear assertions about a model
//! (port of server/features/val_bioreceipt.py).
//!
//! Assertions come from the model (parameter values, species initial values, compartment sizes, linear
//! assignment rules and initial assignments, read from the exported SBML) plus user-supplied ones:
//!   {"assertions": [{"id": "sum", "expr": "A + B == 70", "source": "lab notebook p.3"}]}
//! Feasibility is a linear program (dense two-phase simplex, Bland's rule, floating point). When
//! infeasible, a deletion filter yields one inclusion-minimal infeasible subset (a "core").
use hwacha_engine::{Ctx, Error};
use serde_json::{json, Value};
use crate::common::g;
use std::time::Instant;

pub const TOOL: crate::Tool = crate::Tool {
    id: "bioreceipt", name: "BioReceipt",
    question: "Do the model's values, linear rules and stated assertions contradict each other?",
    inputs: &["model"], status: "port", ported: true,
};

const LIMITATIONS: [&str; 6] = [
    "Linear fragment only: nonlinear rules and assertions are listed as not analysed, never approximated.",
    "No dynamics: rate rules, reactions, events and delays are not encoded; a model can be dynamically impossible and still pass.",
    "Floating-point LP (dense simplex) with tolerance ~1e-9, not exact rational arithmetic as in the original BioReceipt.",
    "One deletion-minimal core is reported; other, alternative cores may exist (no MUS enumeration).",
    "A core says these assertions cannot all hold; it does not say which one is wrong.",
    "Conservation laws and unit consistency from the original tool are not ported.",
];

// Linear expressions: ordered (symbol, coef) pairs, "" = constant (Python dict insertion order).
type Lin = Vec<(String, f64)>;
#[derive(Clone, Copy, PartialEq, Debug)]
enum Rel { Eq, Le, Ge, Lt, Gt }
type Atom = (Lin, Rel);

fn add(a: &Lin, b: &Lin, s: f64) -> Lin {
    let mut out = a.clone();
    for (k, v) in b {
        match out.iter_mut().find(|(x, _)| x == k) { Some(e) => e.1 += s * v, None => out.push((k.clone(), s * v)) }
    }
    out
}
fn scale(a: &Lin, c: f64) -> Lin { a.iter().map(|(k, v)| (k.clone(), v * c)).collect() }
fn konst(a: &Lin) -> Option<f64> { a.iter().all(|(k, _)| k.is_empty()).then(|| a.iter().map(|(_, v)| *v).next().unwrap_or(0.0)) }
fn mul(a: &Lin, b: &Lin) -> Result<Lin, String> {
    if let Some(c) = konst(a) { return Ok(scale(b, c)); }
    if let Some(c) = konst(b) { return Ok(scale(a, c)); }
    Err("product of variables".into())
}
fn div(a: &Lin, b: &Lin) -> Result<Lin, String> {
    match konst(b) { Some(c) if c != 0.0 => Ok(scale(a, 1.0 / c)), _ => Err("division by a variable or zero".into()) }
}

// ---- user expressions: tiny parser for the Python-like syntax (never evaluated) ----
#[derive(Clone, PartialEq, Debug)]
enum Tok { Num(f64), Name(String), Op(String) }

fn tokens(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut out) = (0, vec![]);
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() { i += 1; continue; }
        if ch.is_ascii_digit() || ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == '_') { i += 1; }
            if i < c.len() && (c[i] == 'e' || c[i] == 'E') {
                let mut j = i + 1;
                if j < c.len() && (c[j] == '+' || c[j] == '-') { j += 1; }
                if j < c.len() && c[j].is_ascii_digit() { i = j; while i < c.len() && c[i].is_ascii_digit() { i += 1; } }
            }
            let t: String = c[st..i].iter().filter(|&&x| x != '_').collect();
            out.push(Tok::Num(t.parse().map_err(|_| "invalid decimal literal".to_string())?));
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1; }
            out.push(Tok::Name(c[st..i].iter().collect()));
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            let op = if ["==", "<=", ">=", "!=", "**", "//"].contains(&two.as_str()) { two } else { ch.to_string() };
            if !["==", "<=", ">=", "!=", "**", "//", "<", ">", "+", "-", "*", "/", "%", "(", ")"].contains(&op.as_str()) {
                return Err("invalid syntax".into());
            }
            i += op.len();
            out.push(Tok::Op(op));
        }
    }
    Ok(out)
}

/// A syntax error (Python's SyntaxError); NonLinear terms travel inside the Ok as Err(message).
enum PErr { Syntax(String) }

struct P { t: Vec<Tok>, i: usize }
impl P {
    fn peek(&self) -> Option<&Tok> { self.t.get(self.i) }
    fn op(&self, o: &[&str]) -> Option<String> {
        match self.peek() { Some(Tok::Op(x)) if o.contains(&x.as_str()) => Some(x.clone()), _ => None }
    }
    // Python precedence: comparison < +,- < *,/,//,% < unary < ** < atom. Unsupported operators are parsed
    // so the error is NonLinear (as ast would accept them), not a syntax error.
    fn sum(&mut self) -> Result<Result<Lin, String>, PErr> {
        let mut a = self.prod()?;
        while let Some(o) = self.op(&["+", "-"]) {
            self.i += 1;
            let b = self.prod()?;
            a = a.and_then(|a| b.map(|b| add(&a, &b, if o == "+" { 1.0 } else { -1.0 })));
        }
        Ok(a)
    }
    fn prod(&mut self) -> Result<Result<Lin, String>, PErr> {
        let mut a = self.unary()?;
        while let Some(o) = self.op(&["*", "/", "//", "%"]) {
            self.i += 1;
            let b = self.unary()?;
            a = a.and_then(|a| b.and_then(|b| match o.as_str() { "*" => mul(&a, &b), "/" => div(&a, &b), _ => Err(format!("unsupported term BinOp {o}")) }));
        }
        Ok(a)
    }
    fn unary(&mut self) -> Result<Result<Lin, String>, PErr> {
        if let Some(o) = self.op(&["+", "-"]) {
            self.i += 1;
            return Ok(self.unary()?.map(|v| if o == "-" { scale(&v, -1.0) } else { v }));
        }
        let a = self.atom()?;
        if self.op(&["**"]).is_some() { self.i += 1; let _ = self.unary()?; return Ok(Err("unsupported term BinOp **".into())); }
        Ok(a)
    }
    fn atom(&mut self) -> Result<Result<Lin, String>, PErr> {
        let t = self.peek().cloned().ok_or_else(|| PErr::Syntax("invalid syntax".into()))?;
        self.i += 1;
        match t {
            Tok::Num(v) => Ok(Ok(vec![(String::new(), v)])),
            Tok::Name(n) if matches!(n.as_str(), "True" | "False" | "None") => Ok(Err(format!("unsupported term Constant {n}"))),
            Tok::Name(n) => {
                if self.op(&["("]).is_some() { let _ = self.paren()?; return Ok(Err(format!("unsupported term Call {n}"))); }
                Ok(Ok(vec![(n, 1.0)]))
            }
            Tok::Op(o) if o == "(" => { self.i -= 1; self.paren() }
            _ => Err(PErr::Syntax("invalid syntax".into())),
        }
    }
    fn paren(&mut self) -> Result<Result<Lin, String>, PErr> {
        self.i += 1; // "("
        let v = self.sum()?;
        if self.op(&[")"]).is_none() { return Err(PErr::Syntax("'(' was never closed".into())); }
        self.i += 1;
        Ok(v)
    }
}

/// 'A + B == 70' -> atoms (lhs - rhs) REL 0. Chains allowed; a single '=' is accepted too.
fn parse_assertion(expr: &str) -> Result<Vec<Atom>, String> {
    // re.sub(r"(?<![<>=!])=(?!=)", "==", expr.strip())
    let c: Vec<char> = expr.trim().chars().collect();
    let mut src = String::new();
    for (i, &ch) in c.iter().enumerate() {
        let single = ch == '=' && !(i > 0 && "<>=!".contains(c[i - 1])) && c.get(i + 1) != Some(&'=');
        if single { src.push_str("==") } else { src.push(ch) }
    }
    let mut p = P { t: tokens(&src).map_err(|e| format!("cannot parse: {e}"))?, i: 0 };
    let mut terms = vec![p.sum()];
    let mut ops = vec![];
    while let Some(o) = p.op(&["==", "<=", ">=", "<", ">", "!="]) { p.i += 1; ops.push(o); terms.push(p.sum()); }
    let terms = terms.into_iter().collect::<Result<Vec<_>, _>>().map_err(|PErr::Syntax(m)| format!("cannot parse: {m}"))?;
    if p.i != p.t.len() { return Err("cannot parse: invalid syntax".into()); }
    if ops.is_empty() { return Err("not a relation (use ==, <=, >=, <, >)".into()); }
    let mut atoms = vec![];
    for (k, o) in ops.iter().enumerate() {
        let rel = match o.as_str() { "==" => Rel::Eq, "<=" => Rel::Le, ">=" => Rel::Ge, "<" => Rel::Lt, ">" => Rel::Gt, _ => return Err("unsupported relation".into()) };
        let (l, r) = (terms[k].clone()?, terms[k + 1].clone()?);
        atoms.push((add(&l, &r, -1.0), rel));
    }
    Ok(atoms)
}

// ---- model extraction from SBML ----
fn lin_mathml(n: roxmltree::Node) -> Result<Lin, String> {
    let kids = || n.children().filter(|c| c.is_element());
    match n.tag_name().name() {
        "math" => lin_mathml(kids().next().ok_or("list index out of range")?),
        "ci" => Ok(vec![(n.text().unwrap_or("").trim().to_string(), 1.0)]),
        "cn" => {
            let parts: Vec<f64> = n.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).map(str::trim).filter(|s| !s.is_empty())
                .map(|s| s.parse::<f64>().map_err(|_| format!("could not convert string to float: '{s}'"))).collect::<Result<_, _>>()?;
            let at = |i: usize| parts.get(i).copied().ok_or_else(|| "list index out of range".to_string());
            Ok(vec![(String::new(), match n.attribute("type").unwrap_or("real") {
                "e-notation" => at(0)? * 10f64.powf(at(1)?),
                "rational" => at(0)? / at(1)?,
                _ => at(0)?,
            })])
        }
        "pi" => Ok(vec![(String::new(), std::f64::consts::PI)]),
        "exponentiale" => Ok(vec![(String::new(), std::f64::consts::E)]),
        "apply" => {
            let mut it = kids();
            let op = it.next().ok_or("not enough values to unpack")?.tag_name().name().to_string();
            let vals = it.map(lin_mathml).collect::<Result<Vec<_>, _>>()?;
            match op.as_str() {
                "plus" => Ok(vals.iter().fold(vec![], |o, v| add(&o, v, 1.0))),
                "minus" if vals.len() == 1 => Ok(scale(&vals[0], -1.0)),
                "minus" => Ok(add(vals.first().ok_or("list index out of range")?, vals.get(1).ok_or("list index out of range")?, -1.0)),
                "times" => vals.iter().try_fold(vec![(String::new(), 1.0)], |o, v| mul(&o, v)),
                "divide" => div(vals.first().ok_or("list index out of range")?, vals.get(1).ok_or("list index out of range")?),
                _ => Err(format!("MathML <{op}>")),
            }
        }
        t => Err(format!("MathML <{t}>")),
    }
}

struct Item { id: String, expr: String, category: &'static str, source: String, atoms: Vec<Atom> }

fn extract_model(sbml: &str) -> Result<(Vec<Item>, Vec<String>, Vec<String>), String> {
    let doc = roxmltree::Document::parse(sbml).map_err(|e| e.to_string())?;
    let by = |name: &'static str| doc.descendants().filter(move |e| e.is_element() && e.tag_name().name() == name);
    let (mut found, mut symbols, mut skipped) = (vec![], vec![], vec![]);
    let mut sizes = std::collections::HashMap::new();
    let num = |s: &str| s.trim().parse::<f64>().map_err(|_| format!("could not convert string to float: '{s}'"));
    let add_v = |found: &mut Vec<Item>, aid: String, sym: &str, val: f64, cat, loc: String| found.push(Item {
        id: aid, expr: format!("{sym} == {}", g(val, 6)), category: cat, source: format!("model {loc}"),
        atoms: vec![(vec![(sym.to_string(), 1.0), (String::new(), -val)], Rel::Eq)] });
    for c in by("compartment") {
        let id = c.attribute("id").unwrap_or("");
        symbols.push(id.to_string());
        if let Some(s) = c.attribute("size") {
            let v = num(s)?;
            sizes.insert(id.to_string(), v);
            add_v(&mut found, format!("value:{id}"), id, v, "compartment_size", format!("compartment {id} size"));
        }
    }
    for p in by("parameter") {
        let id = p.attribute("id").unwrap_or("");
        symbols.push(id.to_string());
        if let Some(s) = p.attribute("value") {
            add_v(&mut found, format!("value:{id}"), id, num(s)?, "parameter_value", format!("parameter {id} value"));
        }
    }
    for s in by("species") {
        let sid = s.attribute("id").unwrap_or("");
        symbols.push(sid.to_string());
        let conc_basis = s.attribute("hasOnlySubstanceUnits") != Some("true");
        let size = s.attribute("compartment").and_then(|c| sizes.get(c).copied());
        let v = if let Some(x) = s.attribute("initialConcentration") {
            let v = num(x)?;
            if conc_basis { v } else if let Some(z) = size { v * z } else {
                skipped.push(format!("init:{sid} (substance-only species with unknown compartment size)")); continue;
            }
        } else if let Some(x) = s.attribute("initialAmount") {
            let v = num(x)?;
            if !conc_basis { v } else if let Some(z) = size.filter(|z| *z != 0.0) { v / z } else {
                skipped.push(format!("init:{sid} (amount with unknown compartment size)")); continue;
            }
        } else { continue };
        add_v(&mut found, format!("init:{sid}"), sid, v, "initial_value", format!("species {sid} initial value"));
    }
    for (tag, prefix, cat) in [("assignmentRule", "rule", "assignment_rule"), ("initialAssignment", "initassign", "initial_assignment")] {
        for r in by(tag) {
            let var = r.attribute("variable").or(r.attribute("symbol")).unwrap_or("None");
            let rhs = match r.children().find(|c| c.is_element() && c.tag_name().name() == "math") {
                Some(m) => lin_mathml(m),
                None => Err("'NoneType' object has no attribute 'tag'".into()),
            };
            let rhs = match rhs { Ok(v) => v, Err(e) => { skipped.push(format!("{prefix}:{var} ({e})")); continue; } };
            let terms = rhs.iter().filter(|(k, _)| !k.is_empty()).map(|(k, v)| format!("{}*{k}", g(*v, 6))).collect::<Vec<_>>().join(" + ");
            let c = rhs.iter().find(|(k, _)| k.is_empty()).map_or(0.0, |x| x.1);
            let shown = if terms.is_empty() { g(c, 6) } else if c != 0.0 { format!("{terms} + {}", g(c, 6)) } else { terms };
            let sep = if tag == "assignmentRule" { ":=" } else { "= (at t0)" };
            found.push(Item { id: format!("{prefix}:{var}"), expr: format!("{var} {sep} {shown}"), category: cat,
                              source: format!("model {tag} for {var}"), atoms: vec![(add(&vec![(var.to_string(), 1.0)], &rhs, -1.0), Rel::Eq)] });
        }
    }
    for r in by("rateRule") {
        skipped.push(format!("rate rule d{}/dt (differential, not algebraic)", r.attribute("variable").unwrap_or("None")));
    }
    Ok((found, symbols, skipped))
}

// ---- feasibility ----
/// Maximise t over {A_ub z <= b_ub, A_eq z = b_eq, x free, 0 <= t <= 1}; None if infeasible.
/// Dense two-phase simplex on x = x+ - x-, Bland's rule (no cycling).
fn lp_max_t(ub: &[(Vec<f64>, f64)], eq: &[(Vec<f64>, f64)], m: usize) -> Option<f64> {
    const TOL: f64 = 1e-9;
    // columns: x+ (m), x- (m), t, slacks (one per ub row + t<=1), artificials (one per row)
    let mut rows: Vec<(Vec<f64>, f64, bool)> = ub.iter().map(|(a, b)| (a.clone(), *b, true)).collect();
    let mut tbound = vec![0.0; m + 1];
    tbound[m] = 1.0;
    rows.push((tbound, 1.0, true));
    rows.extend(eq.iter().map(|(a, b)| (a.clone(), *b, false)));
    let nr = rows.len();
    let ns = rows.iter().filter(|r| r.2).count();
    let (nx, art0) = (2 * m + 1, 2 * m + 1 + ns);
    let nc = art0 + nr;
    let mut tab = vec![vec![0.0; nc + 1]; nr];
    let mut basis = vec![0; nr];
    let mut s = 0;
    for (i, (a, b, is_ub)) in rows.iter().enumerate() {
        let r = &mut tab[i];
        for j in 0..m { r[j] = a[j]; r[m + j] = -a[j]; }
        r[2 * m] = a[m];
        if *is_ub { r[nx + s] = 1.0; s += 1; }
        r[nc] = *b;
        if *b < 0.0 { for v in r.iter_mut() { *v = -*v; } }
        r[art0 + i] = 1.0;
        basis[i] = art0 + i;
    }
    let scale = 1.0 + rows.iter().map(|r| r.1.abs()).fold(0.0, f64::max);
    let pivot = |tab: &mut Vec<Vec<f64>>, basis: &mut Vec<usize>, r: usize, c: usize| {
        let pv = tab[r][c];
        for v in tab[r].iter_mut() { *v /= pv; }
        let pr = tab[r].clone();
        for (i, row) in tab.iter_mut().enumerate() {
            let f = row[c];
            if i != r && f != 0.0 { for (v, p) in row.iter_mut().zip(&pr) { *v -= f * p; } }
        }
        basis[r] = c;
    };
    // minimise cost.z over columns < ncols with Bland's rule
    let simplex = |tab: &mut Vec<Vec<f64>>, basis: &mut Vec<usize>, cost: &[f64], ncols: usize| -> bool {
        for _ in 0..50_000 {
            let red = |j: usize, tab: &Vec<Vec<f64>>| cost[j] - (0..nr).map(|i| cost[basis[i]] * tab[i][j]).sum::<f64>();
            let Some(c) = (0..ncols).find(|&j| !basis.contains(&j) && red(j, tab) < -TOL) else { return true };
            let r = (0..nr).filter(|&i| tab[i][c] > TOL)
                .min_by(|&a, &b| (tab[a][nc] / tab[a][c]).partial_cmp(&(tab[b][nc] / tab[b][c])).unwrap().then(basis[a].cmp(&basis[b])));
            let Some(r) = r else { return false }; // unbounded (cannot happen: t <= 1)
            pivot(tab, basis, r, c);
        }
        false
    };
    let mut cost = vec![0.0; nc];
    for c in &mut cost[art0..] { *c = 1.0; }
    if !simplex(&mut tab, &mut basis, &cost, nc) { return None; }
    let infeas: f64 = (0..nr).filter(|&i| basis[i] >= art0).map(|i| tab[i][nc]).sum();
    if infeas > TOL * scale { return Some(f64::NAN); } // infeasible marker
    // drive zero-level artificials out of the basis (rows with no other entry are redundant: drop them)
    let mut i = 0;
    while i < tab.len() {
        if basis[i] >= art0 {
            match (0..art0).find(|&j| tab[i][j].abs() > TOL) {
                Some(j) => pivot(&mut tab, &mut basis, i, j),
                None => { tab.remove(i); basis.remove(i); continue; }
            }
        }
        i += 1;
    }
    let nr2 = tab.len();
    let mut cost = vec![0.0; nc];
    cost[2 * m] = -1.0;
    // phase 2 over the non-artificial columns
    let ok = {
        let simplex2 = |tab: &mut Vec<Vec<f64>>, basis: &mut Vec<usize>| -> bool {
            for _ in 0..50_000 {
                let red = |j: usize, tab: &Vec<Vec<f64>>| cost[j] - (0..nr2).map(|i| cost[basis[i]] * tab[i][j]).sum::<f64>();
                let Some(c) = (0..art0).find(|&j| !basis.contains(&j) && red(j, tab) < -TOL) else { return true };
                let r = (0..nr2).filter(|&i| tab[i][c] > TOL)
                    .min_by(|&a, &b| (tab[a][nc] / tab[a][c]).partial_cmp(&(tab[b][nc] / tab[b][c])).unwrap().then(basis[a].cmp(&basis[b])));
                let Some(r) = r else { return false };
                pivot(tab, basis, r, c);
            }
            false
        };
        simplex2(&mut tab, &mut basis)
    };
    if !ok { return None; }
    Some((0..nr2).find(|&i| basis[i] == 2 * m).map_or(0.0, |i| tab[i][nc]))
}

/// Some(true/false) or None (solver failed). Strict inequalities via a bounded slack t in [0, 1] that must be > 0.
fn feasible(items: &[&Item]) -> Option<bool> {
    let rows: Vec<&Atom> = items.iter().flat_map(|a| &a.atoms).collect();
    if rows.is_empty() { return Some(true); }
    let mut syms: Vec<&str> = rows.iter().flat_map(|(l, _)| l.iter().map(|(k, _)| k.as_str())).filter(|k| !k.is_empty()).collect();
    syms.sort();
    syms.dedup();
    let m = syms.len();
    let (mut ub, mut eq, mut strict) = (vec![], vec![], false);
    for (lin, rel) in rows {
        let mut r = vec![0.0; m + 1];
        for (k, v) in lin { if !k.is_empty() { r[syms.binary_search(&k.as_str()).unwrap()] += v; } }
        let mut c = -lin.iter().filter(|(k, _)| k.is_empty()).map(|x| x.1).sum::<f64>();
        if *rel == Rel::Eq { eq.push((r, c)); continue; }
        if matches!(rel, Rel::Ge | Rel::Gt) { for v in &mut r { *v = -*v; } c = -c; }
        if matches!(rel, Rel::Lt | Rel::Gt) { r[m] = 1.0; strict = true; }
        ub.push((r, c));
    }
    let t = lp_max_t(&ub, &eq, m)?;
    if t.is_nan() { return Some(false); }
    Some(if strict { t > 1e-9 } else { true })
}

/// Deletion filter: drop each assertion whose removal keeps the set infeasible. Result is inclusion-minimal.
/// (The Python compared `numpy.bool_ is False`, which never held after a strict-inequality LP, so its core
/// was not minimised in that case; here it is.)
fn deletion_core<'a>(items: &[&'a Item], cancelled: impl Fn() -> bool) -> (Vec<&'a Item>, bool) {
    let mut core: Vec<&Item> = items.to_vec();
    for a in items {
        if cancelled() { return (core, false); }
        let trial: Vec<&Item> = core.iter().copied().filter(|b| !std::ptr::eq(*b, *a)).collect();
        if feasible(&trial) == Some(false) { core = trial; }
    }
    (core, true)
}

pub fn run(ctx: &Ctx, payload: &Value) -> Result<Value, Error> {
    let t0 = Instant::now();
    let rt = || t0.elapsed().as_secs_f64();
    let mut findings: Vec<Value> = vec![];
    let (mut model_items, mut symbols, mut skipped) = (vec![], None, vec![]);
    if ctx.source().is_some_and(|s| !s.is_empty()) {
        match ctx.with_model(|rr| Ok(rr.get_sbml()?)).and_then(|s| extract_model(&s).map_err(Error::value)) {
            Ok((f, s, k)) => { model_items = f; symbols = Some(s); skipped = k; }
            Err(e) => return Ok(json!({"tool": "bioreceipt", "verdict": "error", "summary": format!("Could not read the model: {}", e.message),
                                       "findings": [], "limitations": LIMITATIONS, "runtimeSec": rt()})),
        }
    }
    let mut user_items = vec![];
    for (i, u) in payload.get("assertions").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let sv = |k: &str| u.get(k).filter(|v| !v.is_null() && v != &"" && v != &0).map(|v| v.as_str().map_or(v.to_string(), String::from));
        let aid = sv("id").unwrap_or(format!("user{}", i + 1));
        let expr = sv("expr").or(sv("expression")).unwrap_or_default();
        let atoms = match parse_assertion(&expr) {
            Ok(a) => a,
            Err(e) => { findings.push(json!({"severity": "warning", "message": format!("Assertion {aid} '{expr}' rejected: {e}"), "where": aid, "evidence": {}})); continue; }
        };
        if let Some(sy) = &symbols {
            let mut unknown: Vec<&str> = atoms.iter().flat_map(|(l, _)| l.iter().map(|(k, _)| k.as_str())).filter(|k| !k.is_empty() && !sy.iter().any(|s| s == k)).collect();
            unknown.sort();
            unknown.dedup();
            if !unknown.is_empty() {
                findings.push(json!({"severity": "warning", "where": aid, "evidence": {"unknown": unknown},
                                     "message": format!("Assertion {aid} '{expr}' rejected: unknown symbol(s) {}", unknown.join(", "))}));
                continue;
            }
        }
        user_items.push(Item { id: format!("claim:{aid}"), expr, category: "user_assertion",
                               source: sv("source").unwrap_or("user-supplied, no source given".into()), atoms });
    }
    let all: Vec<&Item> = model_items.iter().chain(&user_items).collect();
    for s in &skipped { findings.push(json!({"severity": "info", "message": format!("Not analysed: {s}"), "where": null, "evidence": {}})); }
    let counts = json!({"model": model_items.len(), "user": user_items.len(), "notAnalysed": skipped.len()});
    let base = |verdict: &str, summary: String, findings: Vec<Value>| json!({"tool": "bioreceipt", "limitations": LIMITATIONS,
        "verdict": verdict, "summary": summary, "findings": findings, "runtimeSec": rt(), "counts": counts});
    match feasible(&all) {
        None => return Ok(base("inconclusive", format!("LP solver could not decide feasibility of {} assertions.", all.len()), findings)),
        Some(true) => return Ok(base("pass", format!("{} linear assertions ({} user-supplied) are jointly satisfiable.", all.len(), user_items.len()), findings)),
        Some(false) => {}
    }
    let (core, complete) = deletion_core(&all, || ctx.cancelled());
    let public: Vec<Value> = core.iter().map(|a| json!({"id": a.id, "expr": a.expr, "category": a.category, "source": a.source})).collect();
    let lines = core.iter().map(|a| format!("{}: {}", a.id, a.expr)).collect::<Vec<_>>().join("; ");
    findings.insert(0, json!({"severity": "error", "where": core.iter().map(|a| a.id.as_str()).collect::<Vec<_>>().join(", "),
        "message": format!("These {} assertions cannot all hold: {lines}", core.len()),
        "evidence": {"core": public, "minimality": if complete { "inclusion-minimal (deletion filter)" } else { "not minimal (cancelled)" }}}));
    let mut out = base("fail", format!("Contradiction: {} of {} assertions cannot hold together ({lines}).", core.len(), all.len()), findings);
    if !complete { out["cancelled"] = true.into(); }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bioproof::parity;
    const ANT: &str = "A = 20; B = 30; k = 0.3; compartment c = 2; S in c; S = 4; J: S -> ; k*S; T := A + B";

    #[test]
    fn parity() {
        for n in ["planted", "consistent", "rule_fail", "nonstrict_pass", "nonlinear", "arith"] {
            // limitations differ only in naming the LP solver (HiGHS there, dense simplex here)
            parity::check("bioreceipt", n, run, 1e-12, &["limitations"]);
        }
        // Python never minimised a core after a strict-inequality LP (numpy.bool_ `is False`): all but the core match.
        let (got, _) = parity::check("bioreceipt", "strict_fail", run, 1e-12, &["findings", "summary", "limitations"]);
        let ids: Vec<&str> = got["findings"][0]["evidence"]["core"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["value:k", "claim:x"]);
        assert_eq!(got["summary"], "Contradiction: 2 of 7 assertions cannot hold together (value:k: k == 0.3; claim:x: k < 0.3).");
    }

    #[test]
    fn python_test_assertions() {
        let r = |ant: &str, p: Value| run(&Ctx::for_source(ant).unwrap(), &p).unwrap();
        let ids = |r: &Value| -> std::collections::BTreeSet<String> { r["findings"][0]["evidence"]["core"].as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap().to_string()).collect() };
        let x = r(ANT, json!({"assertions": [{"id": "sum", "expr": "A + B == 70", "source": "notebook p.3"}, {"id": "kpos", "expr": "k > 0"}]}));
        assert_eq!(x["verdict"], "fail");
        assert_eq!(ids(&x), ["value:A", "value:B", "claim:sum"].map(String::from).into());
        assert!(x["findings"][0]["evidence"]["core"].as_array().unwrap().iter().any(|a| a["source"] == "notebook p.3"));
        assert_eq!(r(ANT, json!({"assertions": [{"id": "t", "expr": "T = 50"}, {"id": "s", "expr": "0 <= S <= 5"}]}))["verdict"], "pass");
        let x = r(ANT, json!({"assertions": [{"id": "t", "expr": "T > 60"}]}));
        assert!(x["verdict"] == "fail" && ids(&x) == ["value:A", "value:B", "rule:T", "claim:t"].map(String::from).into());
        assert_eq!(r(ANT, json!({"assertions": [{"id": "x", "expr": "k < 0.3"}]}))["verdict"], "fail");
        assert_eq!(r(ANT, json!({"assertions": [{"id": "x", "expr": "k <= 0.3"}]}))["verdict"], "pass");
        let x = r(&format!("{ANT}; P := A*k"), json!({"assertions": [{"id": "n", "expr": "A*k == 6"}, {"id": "u", "expr": "Z == 1"}]}));
        let f = x["findings"].as_array().unwrap();
        assert!(x["verdict"] == "pass" && f.iter().filter(|f| f["severity"] == "warning").count() == 2);
        assert!(f.iter().any(|f| f["severity"] == "info" && f["message"].as_str().unwrap().contains("rule:P")));
        assert!(parse_assertion("A +").is_err() && parse_assertion("A + 1").is_err() && parse_assertion("A != 1").is_err());
    }
}
