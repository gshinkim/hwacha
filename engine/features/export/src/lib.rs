//! Port of server/features/export.py and annotate.py: SBML, Antimony, SED-ML L1V4, COMBINE archive,
//! CSV of results, the @simulate/@scan/@plot metadata parser, and ChEBI/GO/UniProt annotation search.
//! `export.python` only writes script text for the user's own Python; Hwacha never runs Python.
//!
//! Time-course payload shared by sedml/omex: {startTime=0, endTime=20, numberOfPoints=200, selections?:[ids]}.
//! selections default to the floating species. SED-ML targets the SBML from `export.sbml`, so the
//! archive's model.xml and simulation.sedml always agree.
pub mod annotate;

use hwacha_engine::serde_json::{json, Map, Value};
use hwacha_engine::{Ctx, Error, Handler, RoadRunner};
use std::io::Write;

pub const SEDML_NS: &str = "http://sed-ml.org/sed-ml/level1/version4";
const SBML_FMT: &str = "http://identifiers.org/combine.specifications/sbml"; // unversioned: what libcombine KnownFormats matches
const SEDML_FMT: &str = "http://identifiers.org/combine.specifications/sed-ml";
const CVODE: &str = "KISAO:0000019";
pub const OMEX_FILES: [&str; 3] = ["manifest.xml", "model.xml", "simulation.sedml"];

pub fn handlers() -> Vec<(&'static str, Handler)> {
    vec![("export.sbml", sbml), ("export.antimony", antimony), ("export.python", python), ("export.sedml", sedml), ("export.omex", omex),
         ("export.csv", csv), ("export.metadataParse", metadata_parse),
         // pathway.searchAnnotation is registered by hwacha-pathway (same contract); registering it twice panics
         ("pathway.suggestAnnotations", annotate::suggest_annotations)]
}

fn tc(rr: &RoadRunner, p: &Value) -> Result<(f64, f64, usize, Vec<String>), Error> {
    let num = |k, d: f64| p.get(k).map_or(Ok(d), |v| v.as_f64().ok_or_else(|| Error::value(format!("{k} must be a number"))));
    let (start, end, n) = (num("startTime", 0.0)?, num("endTime", 20.0)?, num("numberOfPoints", 200.0)? as i64);
    if n < 2 || end <= start {
        return Err(Error::value("Time course needs numberOfPoints >= 2 and endTime > startTime."));
    }
    let sel: Vec<String> = match p.get("selections").and_then(Value::as_array).filter(|a| !a.is_empty()) {
        Some(a) => a.iter().map(|v| v.as_str().map(String::from).ok_or_else(|| Error::value("selections must be strings"))).collect::<Result<_, _>>()?,
        None => rr.floating_ids(),
    };
    Ok((start, end, n as usize, sel.into_iter().filter(|s| s != "time").collect()))
}

/// The model's SBML with the Layout and Render of the current drawing.
pub fn sbml_of(ctx: &Ctx) -> Result<String, Error> {
    let sbml = ctx.with_model(|rr| Ok(rr.get_sbml()?))?;
    hwacha_pathway::export_sbml(&sbml, &ctx.source().unwrap_or_default())
}

fn sbml(ctx: &Ctx, _: &Value) -> Result<Value, Error> { Ok(json!({"sbml": sbml_of(ctx)?})) }

fn antimony(ctx: &Ctx, _: &Value) -> Result<Value, Error> {
    Ok(json!({"antimony": ctx.source().ok_or_else(|| Error::runtime("No model loaded."))?}))
}

/// Python's repr(float): fixed for exponents -4..16, else `1e-05` / `1e+16`.
pub fn py_float(x: f64) -> String {
    if !x.is_finite() { return if x.is_nan() { "nan".into() } else if x > 0.0 { "inf".into() } else { "-inf".into() }; }
    let s = format!("{x:e}");
    let (m, e) = s.split_once('e').unwrap();
    let e: i32 = e.parse().unwrap();
    if (-4..16).contains(&e) { format!("{x:?}") } else { format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs()) }
}

/// A script for the user's own Python + tellurium_nitro that repeats the time course (text only).
fn python(ctx: &Ctx, p: &Value) -> Result<Value, Error> {
    let src = ctx.source().unwrap_or_default().replace("\"\"\"", "\\\"\\\"\\\"");
    let (start, end, n, cols) = ctx.with_model(|rr| {
        let (start, end, n, sel) = tc(rr, p)?;
        let species = [rr.floating_ids(), rr.boundary_ids()].concat();
        let cols: Vec<String> = std::iter::once("'time'".to_string())
            .chain(sel.iter().map(|s| if species.contains(s) { format!("'[{s}]'") } else { format!("'{s}'") })).collect();
        Ok((start, end, n, cols))
    })?;
    Ok(json!({"python": format!(r#""""Exported from Hwacha: reproduces the current time course."""
import tellurium_nitro as te

model = """
{src}
"""

r = te.loada(model)
r.timeCourseSelections = [{}]
result = r.simulate({}, {}, {n})
r.plot(result)
"#, cols.join(", "), py_float(start), py_float(end))}))
}

/// xml.sax.saxutils.quoteattr for our values (ids and XPaths, never containing `"`).
fn q(s: &str) -> String { format!("\"{}\"", s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")) }

fn target(rr: &RoadRunner, s: &str) -> Result<String, Error> {
    let species = [rr.floating_ids(), rr.boundary_ids()].concat();
    let kinds = [(species, "listOfSpecies/sbml:species"), (rr.global_parameter_ids(), "listOfParameters/sbml:parameter"),
                 (rr.reaction_ids(), "listOfReactions/sbml:reaction"), (rr.compartment_ids(), "listOfCompartments/sbml:compartment")];
    kinds.iter().find(|(ids, _)| ids.iter().any(|i| i == s))
        .map(|(_, path)| format!("/sbml:sbml/sbml:model/sbml:{path}[@id='{s}']"))
        .ok_or_else(|| Error::value(format!("'{s}' is not a species, parameter, reaction or compartment; SED-ML cannot target it.")))
}

pub fn sedml_of(rr: &RoadRunner, p: &Value) -> Result<String, Error> {
    let (start, end, n, sel) = tc(rr, p)?;
    let (mut dgs, mut curves) = (vec![], vec![]);
    let vars = std::iter::once(Ok(("time".to_string(), None))).chain(sel.into_iter().map(|s| target(rr, &s).map(|t| (s, Some(t)))));
    for (i, v) in vars.enumerate() {
        let (var, tgt) = v?;
        let r = match tgt { None => "symbol=\"urn:sedml:symbol:time\"".to_string(), Some(t) => format!("target={}", q(&t)) };
        dgs.push(format!("    <dataGenerator id=\"dg_{var}\" name={}>\n      <listOfVariables><variable id=\"v_{var}\" {r} taskReference=\"task1\" modelReference=\"model1\"/></listOfVariables>\n      <math xmlns=\"http://www.w3.org/1998/Math/MathML\"><ci>v_{var}</ci></math>\n    </dataGenerator>", q(&var)));
        if i > 0 {
            curves.push(format!("      <curve id=\"c_{var}\" name={} xDataReference=\"dg_time\" yDataReference=\"dg_{var}\" type=\"points\"/>", q(&var)));
        }
    }
    Ok(format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<sedML xmlns="{SEDML_NS}" xmlns:sbml="http://www.sbml.org/sbml/level3/version2/core" level="1" version="4">
  <listOfModels>
    <model id="model1" language="urn:sedml:language:sbml.level-3.version-2" source="model.xml"/>
  </listOfModels>
  <listOfSimulations>
    <uniformTimeCourse id="sim1" initialTime="{s}" outputStartTime="{s}" outputEndTime="{e}" numberOfSteps="{}">
      <algorithm kisaoID="{CVODE}"/>
    </uniformTimeCourse>
  </listOfSimulations>
  <listOfTasks>
    <task id="task1" modelReference="model1" simulationReference="sim1"/>
  </listOfTasks>
  <listOfDataGenerators>
{}
  </listOfDataGenerators>
  <listOfOutputs>
    <plot2D id="plot1" name="Time course">
      <listOfCurves>
{}
      </listOfCurves>
    </plot2D>
  </listOfOutputs>
</sedML>
"#, n - 1, dgs.join("\n"), curves.join("\n"), s = py_float(start), e = py_float(end)))
}

fn sedml(ctx: &Ctx, p: &Value) -> Result<Value, Error> { Ok(json!({"sedml": ctx.with_model(|rr| sedml_of(rr, p))?})) }

/// The COMBINE archive's zip bytes (manifest, model.xml, simulation.sedml).
pub fn omex_bytes(ctx: &Ctx, p: &Value) -> Result<Vec<u8>, Error> {
    let manifest = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<omexManifest xmlns="http://identifiers.org/combine.specifications/omex-manifest">
  <content location="." format="http://identifiers.org/combine.specifications/omex"/>
  <content location="./model.xml" format="{SBML_FMT}"/>
  <content location="./simulation.sedml" format="{SEDML_FMT}" master="true"/>
</omexManifest>
"#);
    let files = [manifest, sbml_of(ctx)?, ctx.with_model(|rr| sedml_of(rr, p))?];
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let zerr = |e: zip::result::ZipError| Error::runtime(e.to_string());
    for (name, text) in OMEX_FILES.iter().zip(&files) {
        z.start_file(*name, opt).map_err(zerr)?;
        z.write_all(text.as_bytes()).map_err(|e| Error::runtime(e.to_string()))?;
    }
    Ok(z.finish().map_err(zerr)?.into_inner())
}

fn omex(ctx: &Ctx, p: &Value) -> Result<Value, Error> {
    Ok(json!({"omex": base64(&omex_bytes(ctx, p)?), "files": OMEX_FILES}))
}

pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            s.push(if k <= c.len() { A[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// {columnNames, rows} (a TimeCourse as the engine returns it) -> {csv}; quoting as the old UI's csv.ts.
fn csv(_: &Ctx, p: &Value) -> Result<Value, Error> {
    let cell = |s: String| if s.contains(['"', ',', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s };
    let cols = p["columnNames"].as_array().ok_or_else(|| Error::value("columnNames must be a list"))?;
    let rows = p["rows"].as_array().ok_or_else(|| Error::value("rows must be a list"))?;
    let mut lines = vec![cols.iter().map(|c| cell(c.as_str().map_or_else(|| c.to_string(), String::from))).collect::<Vec<_>>().join(",")];
    for r in rows {
        let r = r.as_array().ok_or_else(|| Error::value("each row must be a list"))?;
        // null is how JSON carries NaN/inf from the engine
        lines.push(r.iter().map(|v| cell(v.as_f64().map_or("NaN".into(), |x| x.to_string()))).collect::<Vec<_>>().join(","));
    }
    Ok(json!({"csv": lines.join("\n")}))
}

// ---------- metadata (@simulate / @scan / @plot ...) ----------

const KNOWN: [&str; 6] = ["simulate", "scan", "plot", "meta", "output", "steadystate"];

#[derive(Debug, Clone, Copy, PartialEq)]
enum K { Str, Num, Hex, Id, P, End }

fn word(c: char) -> bool { c.is_alphanumeric() || c == '_' }

/// Ends of `-?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?` from `s`'s start, longest first.
fn num_ends(s: &[char]) -> Vec<usize> {
    let digits = |i: usize| (i..=s.len()).take_while(|&j| j == i || s[j - 1].is_ascii_digit()).last().unwrap();
    let mut i = (s.first() == Some(&'-')) as usize;
    let mut mant = vec![];
    if s.get(i).is_some_and(|c| c.is_ascii_digit()) {
        let d = digits(i);
        mant.extend((i + 1..=d).rev());
        if s.get(d) == Some(&'.') { mant.splice(0..0, (d + 1..=digits(d + 1)).rev()); }
    } else if s.get(i) == Some(&'.') && s.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
        i += 1;
        mant.extend((i + 1..=digits(i)).rev());
    }
    let mut out = vec![];
    for m in mant {
        if matches!(s.get(m), Some('e' | 'E')) {
            let e = m + 1 + matches!(s.get(m + 1), Some('+' | '-')) as usize;
            if s.get(e).is_some_and(|c| c.is_ascii_digit()) { out.extend((e + 1..=digits(e)).rev()); }
        }
        out.push(m);
    }
    out
}

fn tokens(text: &str) -> Result<Vec<(K, String)>, String> {
    let s: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (vec![], 0);
    let take = |a: usize, b: usize| s[a..b].iter().collect::<String>();
    while i < s.len() {
        let c = s[i];
        if c.is_whitespace() { i += 1; continue; }
        if c == '/' && s.get(i + 1) == Some(&'/') {
            while i < s.len() && s[i] != '\n' { i += 1; }
            continue;
        }
        if c == '"' || c == '\'' {
            if let Some(j) = s[i + 1..].iter().position(|&x| x == c) {
                out.push((K::Str, take(i + 1, i + 1 + j)));
                i += j + 2;
                continue;
            }
        }
        if let Some(e) = num_ends(&s[i..]).into_iter().find(|&e| !s.get(i + e).is_some_and(|&x| word(x) || x == '+')) {
            out.push((K::Num, take(i, i + e)));
            i += e;
            continue;
        }
        if c == '#' {
            let h = s[i + 1..].iter().take(8).take_while(|x| x.is_ascii_hexdigit()).count();
            if h >= 6 {
                let h = if h == 8 { 8 } else { 6 };
                out.push((K::Hex, take(i, i + 1 + h)));
                i += 1 + h;
                continue;
            }
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let j = i + s[i..].iter().take_while(|&&x| word(x) || x == '+').count();
            out.push((K::Id, take(i, j)));
            i = j;
            continue;
        }
        if "{}[]:=,@".contains(c) { out.push((K::P, c.to_string())); i += 1; continue; }
        return Err(format!("unexpected character '{c}'"));
    }
    Ok(out)
}

type Toks = [(K, String)];
fn at(t: &Toks, i: usize) -> Result<&(K, String), String> { t.get(i).ok_or_else(|| "unexpected end of block".to_string()) }
fn is(t: &Toks, i: usize, v: &str) -> Result<bool, String> { Ok(at(t, i)?.1 == v) }

fn value(t: &Toks, i: usize) -> Result<(Value, usize), String> {
    let (k, v) = at(t, i)?;
    match (k, v.as_str()) {
        (K::P, "{") => object(t, i),
        (K::P, "[") => {
            let (mut items, mut i) = (vec![], i + 1);
            while !is(t, i, "]")? {
                let (x, j) = value(t, i)?;
                items.push(x);
                i = j + is(t, j, ",")? as usize;
            }
            Ok((Value::Array(items), i + 1))
        }
        (K::Num, _) => {
            let int = v.trim_start_matches('-').chars().all(|c| c.is_ascii_digit());
            let f: f64 = v.parse().map_err(|_| format!("unexpected '{v}'"))?;
            Ok((match v.parse::<i64>() { Ok(n) if int => json!(n), _ => json!(f) }, i + 1))
        }
        (K::Id, _) if v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("false") => Ok((json!(v.eq_ignore_ascii_case("true")), i + 1)),
        (K::Str | K::Id | K::Hex, _) => Ok((json!(v), i + 1)),
        _ => Err(format!("unexpected '{v}'")),
    }
}

fn object(t: &Toks, i: usize) -> Result<(Value, usize), String> {
    let (mut obj, mut i) = (Map::new(), i + 1); // past '{'
    while !is(t, i, "}")? {
        let (k, key) = at(t, i)?;
        if *k != K::Id || !(is(t, i + 1, ":")? || is(t, i + 1, "=")?) {
            return Err(format!("expected 'key:' near '{key}'"));
        }
        let (v, j) = value(t, i + 2)?;
        obj.insert(key.clone(), v);
        i = j + is(t, j, ",")? as usize;
    }
    Ok((Value::Object(obj), i + 1))
}

/// One `@command name?: {...}` sequence; unknown commands are parsed, then reported.
fn block(body: &str, line: usize, blocks: &mut Vec<Value>, diags: &mut Vec<Value>) -> Result<(), String> {
    let mut t = tokens(body)?;
    t.push((K::End, String::new()));
    let mut i = 0;
    while t[i].0 != K::End {
        if !is(&t, i, "@")? || at(&t, i + 1)?.0 != K::Id {
            return Err(format!("expected '@command' near '{}'", t[i].1));
        }
        let cmd = t[i + 1].1.to_lowercase();
        i += 2;
        let mut name = Value::Null;
        if t[i].0 == K::Id { name = json!(t[i].1); i += 1; }
        if !is(&t, i, ":")? { return Err(format!("expected ':' after @{cmd}")); }
        if !is(&t, i + 1, "{")? { return Err(format!("expected '{{' after @{cmd}:")); }
        let (obj, j) = object(&t, i + 1)?;
        i = j;
        if !KNOWN.contains(&cmd.as_str()) {
            diags.push(json!({"severity": "warning", "line": line, "message": format!("@{cmd} is not supported; skipped.")}));
            continue;
        }
        // time_start and timestart are the same key (spec 3.2); top level only so series ids survive
        let props: Map<String, Value> = obj.as_object().unwrap().iter().map(|(k, v)| (k.replace('_', "").to_lowercase(), v.clone())).collect();
        blocks.push(json!({"command": cmd, "name": name, "properties": props, "line": line}));
    }
    Ok(())
}

pub fn parse_metadata(text: &str) -> Value {
    let (mut blocks, mut diags, mut from) = (vec![], vec![], 0);
    while let Some(a) = text[from..].find("/*").map(|a| a + from) {
        let Some(b) = text[a + 2..].find("*/").map(|b| b + a + 2) else { break };
        let (body, line) = (&text[a + 2..b], text[..a].matches('\n').count() + 1);
        from = b + 2;
        let head = body.trim_start();
        let tag = head.strip_prefix('@').unwrap_or("");
        if ["sbml-layout", "layout"].iter().any(|p| tag.strip_prefix(p).is_some_and(|r| r.starts_with(char::is_whitespace))) {
            continue;
        }
        if !head.starts_with('@') {
            if body.lines().any(|l| l.trim_start().strip_prefix('@').is_some_and(|r| r.starts_with(word))) {
                diags.push(json!({"severity": "warning", "line": line,
                                  "message": "Comment contains @commands but does not start with '@', so it is not metadata."}));
            }
            continue;
        }
        if let Err(e) = block(body, line, &mut blocks, &mut diags) {
            diags.push(json!({"severity": "error", "line": line, "message": format!("Metadata block not parsed: {e}")}));
        }
    }
    json!({"blocks": blocks, "diagnostics": diags})
}

fn metadata_parse(ctx: &Ctx, p: &Value) -> Result<Value, Error> {
    let text = match p.get("text") { Some(t) => t.as_str().ok_or_else(|| Error::value("text must be a string"))?.to_string(), None => ctx.source().unwrap_or_default() };
    Ok(parse_metadata(&text))
}
