//! SBML Layout geometry and Render defaults shared by the Pathway tab and SBML export
//! (port of server/features/pathway_layout.py).
use crate::py;
use crate::xml::Doc;
use base64::Engine as _;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

pub const LAYOUT: &str = "http://www.sbml.org/sbml/level3/version1/layout/version1";
pub const RENDER: &str = "http://www.sbml.org/sbml/level3/version1/render/version1";
pub const OLD_LAYOUT: &str = "http://projects.eml.org/bcb/sbml/level2";
pub const OLD_RENDER: &str = "http://projects.eml.org/bcb/sbml/render/level2";
pub const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";

fn comment_re() -> regex::Regex { regex::Regex::new(r"/\*\s*@sbml-layout\s+([A-Za-z0-9+/=]+)\s*\*/").unwrap() }

/// list element name -> reference role, in SBML order
const SIDES: [(&str, &str); 3] = [("listOfReactants", "reactant"), ("listOfProducts", "product"), ("listOfModifiers", "modifier")];
fn layout_role(r: &str) -> Option<&'static str> {
    Some(match r {
        "substrate" | "sidesubstrate" => "reactant",
        "product" | "sideproduct" => "product",
        "modifier" | "activator" | "inhibitor" => "modifier",
        _ => return None,
    })
}
fn sbml_role(r: &str) -> &'static str { if r == "reactant" { "substrate" } else if r == "product" { "product" } else { "modifier" } }

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt { pub x: f64, pub y: f64 }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bx { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

#[derive(Clone, Copy, Debug)]
pub struct Seg { pub start: Pt, pub end: Pt, pub bp1: Option<Pt>, pub bp2: Option<Pt> }

/// Python float(v) for an attribute, `default` when missing, unparsable or not finite.
pub fn num(v: Option<&str>, default: f64) -> f64 {
    match v.and_then(|s| s.trim().parse::<f64>().ok()) { Some(f) if f.is_finite() => f, _ => default }
}
fn pmax0(v: f64) -> f64 { if v > 0.0 { v } else { 0.0 } }

pub fn point(d: &Doc, el: Option<usize>) -> Pt { Pt { x: num(d.attr_opt(el, "x"), 0.0), y: num(d.attr_opt(el, "y"), 0.0) } }

pub fn bbox(d: &Doc, el: usize) -> Option<Bx> {
    let b = d.child(el, "boundingBox")?;
    let dims = d.child(b, "dimensions");
    let p = point(d, d.child(b, "position"));
    Some(Bx { x: p.x, y: p.y, w: pmax0(num(d.attr_opt(dims, "width"), 0.0)), h: pmax0(num(d.attr_opt(dims, "height"), 0.0)) })
}

pub fn curve(d: &Doc, glyph: usize) -> Vec<Seg> {
    d.items(d.child(glyph, "curve"), "listOfCurveSegments").into_iter().filter_map(|s| {
        let (a, b) = (d.child(s, "start")?, d.child(s, "end")?);
        let opt = |k| d.child(s, k).map(|e| point(d, Some(e)));
        Some(Seg { start: point(d, Some(a)), end: point(d, Some(b)), bp1: opt("basePoint1"), bp2: opt("basePoint2") })
    }).collect()
}

fn set_xy(d: &mut Doc, el: usize, x: f64, y: f64) {
    d.set(el, LAYOUT, "x", py(x));
    d.set(el, LAYOUT, "y", py(y));
}

fn el(d: &mut Doc, parent: usize, tag: &str, attrs: &[(&str, String)]) -> usize { d.add(parent, LAYOUT, tag, attrs) }
fn rel(d: &mut Doc, parent: usize, tag: &str, attrs: &[(&str, String)]) -> usize { d.add(parent, RENDER, tag, attrs) }

fn container(d: &mut Doc, parent: usize, tag: &str) -> usize {
    match d.child(parent, tag) { Some(c) => c, None => el(d, parent, tag, &[]) }
}

fn box_at(d: &mut Doc, glyph: usize, x: f64, y: f64, w: f64, h: f64) {
    let b = d.new_el(LAYOUT, "boundingBox");
    d.n[glyph].kids.insert(0, b);
    el(d, b, "position", &[("x", py(x)), ("y", py(y))]);
    el(d, b, "dimensions", &[("width", py(w)), ("height", py(h))]);
}

fn move_box(d: &mut Doc, glyph: usize, dx: f64, dy: f64) {
    if let Some(p) = d.child_opt(d.child(glyph, "boundingBox"), "position") {
        let q = point(d, Some(p));
        set_xy(d, p, q.x + dx, q.y + dy);
    }
}

fn move_curve(d: &mut Doc, glyph: usize, start: Pt, end: Pt) {
    let segs = d.items(d.child(glyph, "curve"), "listOfCurveSegments");
    let n = segs.len() as f64;
    for (i, &s) in segs.iter().enumerate() {
        for (key, step) in [("start", 0.0), ("basePoint1", 1.0 / 3.0), ("basePoint2", 2.0 / 3.0), ("end", 1.0)] {
            let Some(e) = d.child(s, key) else { continue };
            let t = (i as f64 + step) / n;
            let p = point(d, Some(e));
            let (dx, dy) = ((1.0 - t) * start.x + t * end.x, (1.0 - t) * start.y + t * end.y);
            set_xy(d, e, p.x + dx, p.y + dy);
        }
    }
}

fn layout_list(d: &Doc, model: usize) -> Option<usize> {
    for parent in [Some(model), d.child(model, "annotation")].into_iter().flatten() {
        for uri in [LAYOUT, OLD_LAYOUT] {
            if let Some(&c) = d.n[parent].kids.iter().find(|&&k| d.n[k].ns == uri && d.n[k].name == "listOfLayouts") {
                return Some(c);
            }
        }
    }
    None
}

fn encode(d: &Doc, layouts: usize) -> String {
    format!("/* @sbml-layout {} */", base64::engine::general_purpose::STANDARD.encode(d.to_string(layouts)))
}

/// The listOfLayouts stored in a `/* @sbml-layout … */` comment, parsed into `d`.
fn stored(d: &mut Doc, source: &str) -> Option<usize> {
    let caps = comment_re().captures(source)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(&caps[1]).ok()?;
    let root = d.parse(std::str::from_utf8(&bytes).ok()?).ok()?;
    let n = &d.n[root];
    ((n.ns == LAYOUT || n.ns == OLD_LAYOUT) && n.name == "listOfLayouts").then_some(root)
}

/// After SBML import: append the file's Layout/Render packages to the Antimony text as a comment.
pub fn preserve(source: &str, sbml: &str) -> String {
    let mut d = Doc::default();
    let Ok(root) = d.parse(sbml) else { return source.into() };
    let Some(layouts) = d.child(root, "model").and_then(|m| layout_list(&d, m)) else { return source.into() };
    if d.child(layouts, "layout").is_none() { return source.into(); }
    format!("{}\n\n{}\n", source.trim_end(), encode(&d, layouts))
}

/// Follow a species rename inside the stored drawing comment.
pub fn rename_species(source: &str, old: &str, new: &str) -> String {
    let mut d = Doc::default();
    let Some(layouts) = stored(&mut d, source) else { return source.into() };
    for e in d.iter(layouts) {
        let key = if d.n[e].name == "speciesGlyph" { "species" } else { "originOfText" };
        for a in d.n[e].attrs.iter_mut() {
            if a.1 == key && a.2 == old { a.2 = new.into(); }
        }
    }
    let block = encode(&d, layouts);
    comment_re().replace(source, regex::NoExpand(&block)).into_owned()
}

/// Move the Level 2 annotation form to the Level 3 package namespaces.
fn upgrade(d: &mut Doc, e: usize) {
    let ns = d.n[e].ns.clone();
    if ns == OLD_LAYOUT || ns == OLD_RENDER {
        let uri = if ns == OLD_LAYOUT { LAYOUT } else { RENDER };
        d.n[e].ns = uri.into();
        for (ans, k, v) in d.n[e].attrs.clone() {
            if k != "metaid" && k != "sboTerm" && (ans.is_empty() || ans == OLD_LAYOUT || ans == OLD_RENDER) {
                d.unset(e, &ans, &k);
                d.set(e, uri, &k, v);
            }
        }
    }
    if let Some(v) = d.n[e].attrs.iter().find(|a| a.0 == OLD_RENDER && a.1 == "objectRole").map(|a| a.2.clone()) {
        d.unset(e, OLD_RENDER, "objectRole");
        d.set(e, RENDER, "objectRole", v);
    }
    if let Some(a) = d.n[e].attrs.iter_mut().find(|a| a.0 == XSI && a.1 == "type") {
        a.2 = a.2.rsplit(':').next().unwrap_or("").to_string();
    }
    for sub in d.n[e].kids.clone() {
        upgrade(d, sub);
        if d.n[sub].name == "annotation" {
            for entry in d.n[sub].kids.clone() {
                if d.n[entry].ns == RENDER && d.n[entry].name.starts_with("listOf") {
                    d.remove(sub, entry);
                    d.n[e].kids.push(entry);
                }
            }
            if d.n[sub].kids.is_empty() { d.remove(e, sub); }
        }
    }
}

type Key = (String, String, &'static str);

/// Species references by (reaction, species, role), in document order.
#[derive(Default)]
struct Refs { keys: Vec<Key>, at: HashMap<Key, Vec<usize>> }
impl Refs {
    fn get(&self, k: &Key) -> &[usize] { self.at.get(k).map(|v| v.as_slice()).unwrap_or(&[]) }
}

fn references(d: &Doc, reactions: &[(String, usize)]) -> Refs {
    let mut r = Refs::default();
    for (rid, rx) in reactions {
        for &lst in &d.n[*rx].kids {
            let Some(&(_, role)) = SIDES.iter().find(|s| s.0 == d.n[lst].name) else { continue };
            for &sr in &d.n[lst].kids {
                let k = (rid.clone(), d.get(sr, "species").unwrap_or("").to_string(), role);
                if !r.at.contains_key(&k) { r.keys.push(k.clone()); }
                r.at.entry(k).or_default().push(sr);
            }
        }
    }
    r
}

/// Layer each connected group left to right, ignoring edges that would make a cycle.
fn auto_positions(species: &[String], reactions: &[String], refs: &Refs) -> HashMap<String, Pt> {
    let spec: HashSet<&str> = species.iter().map(|s| s.as_str()).collect();
    let ridx: HashMap<&str, usize> = reactions.iter().enumerate().map(|(i, r)| (r.as_str(), i)).collect();
    let mut sides: Vec<(Vec<&str>, Vec<&str>)> = vec![(vec![], vec![]); reactions.len()];
    for (rid, sid, role) in &refs.keys {
        if spec.contains(sid.as_str()) && (*role == "reactant" || *role == "product") {
            let s = &mut sides[ridx[rid.as_str()]];
            if *role == "product" { s.1.push(sid) } else { s.0.push(sid) }
        }
    }
    let mut out: HashMap<&str, Vec<&str>> = species.iter().map(|s| (s.as_str(), vec![])).collect();
    let mut inc = out.clone();
    for (rs, ps) in &sides {
        for &a in rs {
            for &b in ps {
                if a != b {
                    let o = out.get_mut(a).unwrap();
                    if !o.contains(&b) { o.push(b) }
                    let i = inc.get_mut(b).unwrap();
                    if !i.contains(&a) { i.push(a) }
                }
            }
        }
    }
    let mut level: HashMap<&str, i64> = species.iter().map(|s| (s.as_str(), 0)).collect();
    let mut pos: HashMap<String, Pt> = HashMap::new();
    let mut unseen: HashSet<&str> = spec.clone();
    let mut top = 80.0;
    for sid in species {
        if !unseen.remove(sid.as_str()) { continue }
        let mut group = vec![sid.as_str()];
        let mut gi = 0;
        while gi < group.len() {
            let s = group[gi];
            for &n in out[s].iter().chain(inc[s].iter()) {
                if unseen.remove(n) { group.push(n) }
            }
            gi += 1;
        }
        let mut pending: HashSet<&str> = group.iter().copied().collect();
        let mut columns: BTreeMap<i64, Vec<&str>> = BTreeMap::new();
        let mut sources: VecDeque<&str> = group.iter().copied().filter(|s| inc[s].is_empty()).collect();
        let mut indeg: HashMap<&str, i64> = group.iter().map(|&s| (s, inc[s].len() as i64)).collect();
        while !pending.is_empty() {
            let s = match sources.pop_front() {
                Some(s) => s,
                None => *pending.iter().min_by(|a, b| (std::cmp::Reverse(out[**a].len()), **a).cmp(&(std::cmp::Reverse(out[**b].len()), **b))).unwrap(),
            };
            pending.remove(s);
            columns.entry(level[s]).or_default().push(s);
            for &n in &out[s] {
                if !pending.contains(n) { continue }
                let l = level[n].max(level[s] + 1);
                level.insert(n, l);
                let k = indeg.get_mut(n).unwrap();
                *k -= 1;
                if *k == 0 { sources.push_back(n) }
            }
        }
        let rows = columns.values().map(|v| v.len()).max().unwrap_or(0);
        for (&column, entries) in &columns {
            let mut e = entries.clone();
            e.sort();
            for (i, s) in e.iter().enumerate() {
                let y = top + 96.0 * (i as f64 + (rows - e.len()) as f64 / 2.0);
                pos.insert(s.to_string(), Pt { x: (120 + 164 * column) as f64, y });
            }
        }
        top += (96 * rows + 76) as f64;
    }
    let mut stacks: Vec<((i64, i64), Vec<&str>)> = vec![];
    for (r, (rs, ps)) in reactions.iter().zip(&sides) {
        let a: Vec<i64> = rs.iter().map(|s| level[s]).collect();
        let b: Vec<i64> = ps.iter().map(|s| level[s]).collect();
        let column = match (a.is_empty(), b.is_empty()) {
            (false, false) => (*a.iter().min().unwrap() + *b.iter().max().unwrap()) as f64 / 2.0,
            (false, true) => *a.iter().max().unwrap() as f64 + 0.5,
            (true, false) => *b.iter().min().unwrap() as f64 - 0.5,
            _ => 0.0,
        };
        let all: Vec<&str> = rs.iter().chain(ps).copied().collect();
        let ys: Vec<f64> = all.iter().map(|s| pos[*s].y).collect();
        let x = 120.0 + 164.0 * column;
        let mut y = if ys.is_empty() { top } else { ys.iter().fold(0.0, |s, v| s + v) / ys.len() as f64 };
        if !a.is_empty() && !b.is_empty() && all.iter().collect::<HashSet<_>>().len() == 1 { y += 46.0 }
        pos.insert(r.clone(), Pt { x, y });
        let key = ((x / 160.0).round_ties_even() as i64, (y / 40.0).round_ties_even() as i64);
        match stacks.iter_mut().find(|s| s.0 == key) { Some(s) => s.1.push(r), None => stacks.push((key, vec![r])) }
    }
    for (_, mut entries) in stacks {
        entries.sort();
        let n = entries.len() as f64;
        for (i, rid) in entries.iter().enumerate() {
            pos.get_mut(*rid).unwrap().y += (i as f64 - (n - 1.0) / 2.0) * 34.0;
        }
    }
    pos
}

#[derive(Clone, Copy, Debug)]
pub struct Center { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }

fn line(d: &mut Doc, glyph: usize, a: Center, b: Center, rank: usize, count: usize) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = { let l = dx.hypot(dy); if l == 0.0 { 1.0 } else { l } };
    let (ux, uy) = (dx / len, dy / len);
    let offset = (rank as f64 - (count as f64 - 1.0) / 2.0) * 7.0;
    let inset = |c: Center| {
        if c.w == 0.0 || c.h == 0.0 { return 0.0 }
        let h = (2.0 * ux / c.w).hypot(2.0 * uy / c.h);
        1.0 / if h == 0.0 { 1.0 } else { h }
    };
    let start = Pt { x: a.x + ux * (inset(a) + 1.5) - uy * offset, y: a.y + uy * (inset(a) + 1.5) + ux * offset };
    let end = Pt { x: b.x - ux * (inset(b) + 3.5) - uy * offset, y: b.y - uy * (inset(b) + 3.5) + ux * offset };
    let c = container(d, glyph, "curve");
    let path = container(d, c, "listOfCurveSegments");
    let seg = el(d, path, "curveSegment", &[]);
    d.set(seg, XSI, "type", "LineSegment");
    el(d, seg, "start", &[("x", py(start.x)), ("y", py(start.y))]);
    el(d, seg, "end", &[("x", py(end.x)), ("y", py(end.y))]);
}

struct Ids(HashSet<String>);
impl Ids {
    fn make(&mut self, label: &str) -> String {
        let base = format!("_hwacha_{label}");
        let (mut new, mut i) = (base.clone(), 1);
        while self.0.contains(&new) {
            i += 1;
            new = format!("{base}_{i}");
        }
        self.0.insert(new.clone());
        new
    }
}

#[derive(Default)]
struct Generated(Vec<(String, Vec<String>)>);
impl Generated {
    fn push(&mut self, kind: &str, id: String) {
        match self.0.iter_mut().find(|g| g.0 == kind) { Some(g) => g.1.push(id), None => self.0.push((kind.into(), vec![id])) }
    }
}

fn default_render(d: &mut Doc, layouts: usize, layout: usize, ids: &mut Ids, generated: &Generated) {
    if generated.0.is_empty() { return }
    let parent = match d.child(layout, "listOfRenderInformation").or_else(|| d.child(layout, "listOfLocalRenderInformation")) {
        Some(p) => p,
        None => rel(d, layout, "listOfRenderInformation", &[]),
    };
    let info = match d.child(parent, "renderInformation") {
        Some(i) => i,
        None => {
            let global = d.child_opt(d.child(layouts, "listOfGlobalRenderInformation"), "renderInformation");
            let inherited = d.attr_opt(global, "id").map(String::from);
            let mut attrs = vec![("id", ids.make("render"))];
            if let Some(i) = inherited { attrs.push(("referenceRenderInformation", i)) }
            rel(d, parent, "renderInformation", &attrs)
        }
    };
    let styles = match d.child(info, "listOfStyles") { Some(s) => s, None => rel(d, info, "listOfStyles", &[]) };
    let endings = match d.child(info, "listOfLineEndings") {
        Some(e) => e,
        None => {
            let e = rel(d, info, "listOfLineEndings", &[]);
            d.remove(info, e);
            let at = d.n[info].kids.iter().position(|&k| k == styles).unwrap();
            d.n[info].kids.insert(at, e);
            e
        }
    };
    let arrow = ids.make("arrow");
    let marker = rel(d, endings, "lineEnding", &[("id", arrow.clone())]);
    box_at(d, marker, -8.0, -4.0, 8.0, 8.0);
    let g = rel(d, marker, "g", &[]);
    let c = rel(d, g, "curve", &[("stroke", "#637084".into()), ("stroke-width", "1.5".into())]);
    let pts = rel(d, c, "listOfElements", &[]);
    for (x, y) in [(0, 0), (8, 4), (0, 8)] {
        let p = rel(d, pts, "element", &[("x", x.to_string()), ("y", y.to_string())]);
        d.set(p, XSI, "type", "RenderPoint");
    }
    let s = |v: &str| v.to_string();
    for (kind, list) in &generated.0 {
        let id = ids.make(&format!("{kind}_style"));
        let style = rel(d, styles, "style", &[("id", id), ("idList", list.join(" "))]);
        let g = rel(d, style, "g", &[]);
        let k = kind.as_str();
        if k == "reaction" {
            rel(d, g, "rectangle", &[("x", s("0")), ("y", s("0")), ("width", s("100%")), ("height", s("100%")),
                                     ("rx", s("1")), ("ry", s("1")), ("fill", s("#344054"))]);
        } else if matches!(k, "species" | "boundary" | "compartment") {
            let mut a = vec![("cx", s("50%")), ("cy", s("50%")), ("rx", s("50%")), ("ry", s("50%")),
                             ("fill", s(if k == "compartment" { "none" } else { "#f7f9fc" })), ("stroke", s("#69788a")), ("stroke-width", s("1.5"))];
            if k == "boundary" { a.push(("stroke-dasharray", s("3, 2"))) }
            rel(d, g, "ellipse", &a);
        } else if k.ends_with("_text") || k == "text" {
            for (key, v) in [("stroke", "#344054"), ("font-family", "monospace"), ("font-size", if k == "reaction_text" { "9.5" } else { "11" }),
                             ("text-anchor", "middle"), ("vtext-anchor", if k == "text" { "middle" } else { "bottom" })] {
                d.set(g, RENDER, key, v);
            }
        } else if k == "reaction_curve" {
            d.set(g, RENDER, "stroke", "#637084");
            d.set(g, RENDER, "stroke-width", "1.4");
        } else {
            if k == "modifier" { d.set(g, RENDER, "stroke-dasharray", "3, 3") } else { d.set(g, RENDER, "endHead", arrow.clone()) }
            d.set(g, RENDER, "stroke", "#637084");
            d.set(g, RENDER, "stroke-width", "1.4");
        }
    }
}

/// A complete Layout package for the current model and its first (active) layout.
pub struct Prepared {
    pub layouts: usize,
    pub layout: usize,
    /// main glyph per model id: species first, then reactions, in SBML order
    pub glyphs: Vec<(String, usize)>,
    pub centers: HashMap<String, Center>,
    /// species reference glyphs by (reaction, species, role)
    pub edge_glyphs: HashMap<(String, String, &'static str), Vec<usize>>,
}

/// Return a complete Layout package and its first drawing, in the current model's IDs.
/// `root` is the parsed SBML of the model; `overrides` the `/* @layout */` node centers.
pub fn prepare(d: &mut Doc, root: usize, source: &str, overrides: &Map<String, Value>) -> Prepared {
    let model = d.child(root, "model").unwrap_or(root);
    let ids_of = |d: &Doc, list: &str| -> Vec<(String, usize)> {
        let mut v: Vec<(String, usize)> = vec![];
        for e in d.items(Some(model), list) {
            let Some(id) = d.get(e, "id") else { continue };
            match v.iter_mut().find(|x| x.0 == id) { Some(x) => x.1 = e, None => v.push((id.into(), e)) }
        }
        v
    };
    let species = ids_of(d, "listOfSpecies");
    let reactions = ids_of(d, "listOfReactions");
    let compartments: HashSet<String> = ids_of(d, "listOfCompartments").into_iter().map(|c| c.0).collect();
    let is_species = |s: &str| species.iter().any(|x| x.0 == s);
    let layouts = match stored(d, source).or_else(|| layout_list(d, model)) {
        Some(l) => l,
        None => d.new_el(LAYOUT, "listOfLayouts"),
    };
    upgrade(d, layouts);
    let mut ids = Ids(d.iter(layouts).iter().filter_map(|&e| d.attr(e, "id").map(String::from))
        .chain(d.iter(root).iter().filter_map(|&e| d.get(e, "id").map(String::from))).collect());
    let mut generated = Generated::default();
    let layout = match d.child(layouts, "layout") {
        Some(l) => l,
        None => { let id = ids.make("layout"); el(d, layouts, "layout", &[("id", id)]) }
    };
    let has_render = [layouts, layout].iter().any(|&p| d.n[p].kids.iter().any(|&e| {
        matches!(d.name(e), "listOfRenderInformation" | "listOfLocalRenderInformation" | "listOfGlobalRenderInformation")
            && d.n[e].kids.iter().any(|&i| d.n[i].ns == RENDER && d.n[i].name == "renderInformation")
    }));
    let refs = references(d, &reactions);
    let sp_ids: Vec<String> = species.iter().map(|s| s.0.clone()).collect();
    let rx_ids: Vec<String> = reactions.iter().map(|s| s.0.clone()).collect();
    let positions = auto_positions(&sp_ids, &rx_ids, &refs);

    let mut glyphs: Vec<(String, usize)> = vec![];
    let mut centers: HashMap<String, Center> = HashMap::new();
    let mut original: HashMap<String, Pt> = HashMap::new();
    let mut moved: HashMap<String, Pt> = HashMap::new();
    let mut species_ids: HashMap<String, String> = HashMap::new();
    let mut added: Vec<String> = vec![];
    for (kind, values) in [("species", &species), ("reaction", &reactions)] {
        let list_name = if kind == "species" { "listOfSpeciesGlyphs" } else { "listOfReactionGlyphs" };
        let glyph_tag = if kind == "species" { "speciesGlyph" } else { "reactionGlyph" };
        let mut mine: Vec<(String, usize)> = vec![];
        let parent = d.child(layout, list_name);
        for g in d.items(Some(layout), list_name) {
            let sid = d.attr(g, kind).map(String::from);
            let gid = d.attr(g, "id").filter(|s| !s.is_empty()).map(String::from);
            match (sid, gid) {
                (Some(sid), Some(gid)) if values.iter().any(|v| v.0 == sid) => {
                    if !mine.iter().any(|m| m.0 == sid) { mine.push((sid.clone(), g)) }
                    if kind == "species" { species_ids.insert(gid, sid); }
                }
                _ => d.remove(parent.unwrap(), g),
            }
        }
        for (sid, entity) in values.iter() {
            let node_kind = if kind == "reaction" { "reaction" } else if d.get(*entity, "boundaryCondition") == Some("true") { "boundary" } else { "species" };
            let width = if kind == "species" { 26.0 } else { 9.0 };
            let glyph = match mine.iter().find(|m| &m.0 == sid) {
                Some(m) => m.1,
                None => {
                    let gid = ids.make(&format!("{sid}_glyph"));
                    let c = container(d, layout, list_name);
                    let g = el(d, c, glyph_tag, &[("id", gid.clone()), (kind, sid.clone())]);
                    mine.push((sid.clone(), g));
                    if kind == "species" { species_ids.insert(gid, sid.clone()); }
                    added.push(sid.clone());
                    g
                }
            };
            let gid = d.attr(glyph, "id").unwrap_or("").to_string();
            let (bounds, segs) = (bbox(d, glyph), curve(d, glyph));
            if added.contains(sid) || !has_render {
                generated.push(if !segs.is_empty() && kind == "reaction" { "reaction_curve" } else { node_kind }, gid.clone());
            }
            let center = match bounds {
                Some(b) if !(!segs.is_empty() && b.w == 0.0 && b.h == 0.0) => Pt { x: b.x + b.w / 2.0, y: b.y + b.h / 2.0 },
                _ if !segs.is_empty() => curve_center(&segs),
                _ => positions[sid],
            };
            let desired = overrides.get(sid).and_then(|v| v.as_object());
            let want = |k: &str, dflt: f64| desired.and_then(|m| m.get(k)).map_or(dflt, |v| value_num(v, dflt));
            let target = Pt { x: want("x", center.x), y: want("y", center.y) };
            let delta = Pt { x: target.x - center.x, y: target.y - center.y };
            original.insert(sid.clone(), center);
            moved.insert(gid.clone(), delta);
            if bounds.is_none() && segs.is_empty() {
                box_at(d, glyph, center.x - width / 2.0, center.y - width / 2.0, width, width);
            }
            move_box(d, glyph, delta.x, delta.y);
            move_curve(d, glyph, delta, delta);
            let b = bbox(d, glyph).unwrap_or_default();
            centers.insert(sid.clone(), Center { x: target.x, y: target.y, w: b.w, h: b.h });
        }
        glyphs.extend(mine);
    }
    let glyph_of = |id: &str| glyphs.iter().find(|g| g.0 == id).map(|g| g.1).unwrap();

    let mut edge_glyphs: HashMap<Key, Vec<usize>> = HashMap::new();
    for rid in &rx_ids {
        let glyph = glyph_of(rid);
        let ggid = d.attr(glyph, "id").unwrap_or("").to_string();
        let list_name = "listOfSpeciesReferenceGlyphs";
        let parent = d.child(glyph, list_name);
        let mut seen: HashMap<Key, usize> = HashMap::new();
        for srg in d.items(Some(glyph), list_name) {
            let sgid = d.attr(srg, "speciesGlyph").map(String::from);
            let sid = sgid.as_ref().and_then(|g| species_ids.get(g)).cloned();
            let mut role = d.attr(srg, "role").and_then(layout_role);
            if role.is_none() {
                let link = d.attr(srg, "speciesReference").filter(|l| !l.is_empty()).map(String::from);
                let key = |r: &'static str| (rid.clone(), sid.clone().unwrap_or_default(), r);
                role = SIDES.iter().map(|s| s.1).find(|&r| sid.is_some() && link.as_ref().is_some_and(|l|
                    refs.get(&key(r)).iter().any(|&x| d.get(x, "id") == Some(l.as_str()))));
                role = role.or_else(|| SIDES.iter().map(|s| s.1).find(|&r| sid.is_some() && refs.at.contains_key(&key(r))));
            }
            let (Some(sid), Some(role)) = (sid, role) else { d.remove(parent.unwrap(), srg); continue };
            let key: Key = (rid.clone(), sid.clone(), role);
            let candidates = refs.get(&key);
            let i = *seen.get(&key).unwrap_or(&0);
            if i >= candidates.len() { d.remove(parent.unwrap(), srg); continue }
            if d.attr(srg, "id").is_none_or(|s| s.is_empty()) {
                let id = ids.make(&format!("{rid}_{sid}_edge"));
                d.set(srg, LAYOUT, "id", id);
            }
            *seen.entry(key.clone()).or_default() += 1;
            d.unset(srg, LAYOUT, "speciesReference");
            if let Some(rf) = d.get(candidates[i], "id").filter(|s| !s.is_empty()).map(String::from) {
                d.set(srg, LAYOUT, "speciesReference", rf);
            }
            if d.attr(srg, "role").is_none_or(|r| r.is_empty() || r == "undefined") {
                d.set(srg, LAYOUT, "role", sbml_role(role));
            }
            let segs = curve(d, srg);
            if !segs.is_empty() {
                let (a, b) = (segs[0].start, segs[segs.len() - 1].end);
                let (rx, sp) = (original[rid], original[&sid]);
                let dist = |p: Pt, q: Pt| (p.x - q.x).hypot(p.y - q.y);
                let at_species = dist(a, sp) + dist(b, rx) <= dist(b, sp) + dist(a, rx);
                let da = sgid.as_ref().and_then(|g| moved.get(g)).copied().unwrap_or_default();
                let db = moved[&ggid];
                if at_species { move_curve(d, srg, da, db) } else { move_curve(d, srg, db, da) }
            }
            if !has_render { generated.push(role, d.attr(srg, "id").unwrap_or("").to_string()); }
            edge_glyphs.entry(key).or_default().push(srg);
        }

        let mut related: Vec<(String, Vec<Key>)> = vec![];
        for key in refs.keys.iter().filter(|k| &k.0 == rid) {
            if !is_species(&key.1) { continue }
            let n = refs.get(key).len();
            let slot = match related.iter().position(|r| r.0 == key.1) {
                Some(p) => p,
                None => { related.push((key.1.clone(), vec![])); related.len() - 1 }
            };
            related[slot].1.extend(std::iter::repeat_n(key.clone(), n));
        }
        for (sid, keys) in related {
            seen.clear();
            for (i, key) in keys.iter().enumerate() {
                let role = key.2;
                let index = *seen.get(key).unwrap_or(&0);
                *seen.entry(key.clone()).or_default() += 1;
                let have = edge_glyphs.entry(key.clone()).or_default().len();
                let srg = if index < have {
                    edge_glyphs[key][index]
                } else {
                    let gid = ids.make(&format!("{rid}_{sid}_edge"));
                    let sg = d.attr(glyph_of(&sid), "id").unwrap_or("").to_string();
                    let c = container(d, glyph, list_name);
                    let srg = el(d, c, "speciesReferenceGlyph", &[("id", gid.clone()), ("speciesGlyph", sg), ("role", sbml_role(role).into())]);
                    if let Some(rf) = d.get(refs.get(key)[index], "id").filter(|s| !s.is_empty()).map(String::from) {
                        d.set(srg, LAYOUT, "speciesReference", rf);
                    }
                    generated.push(role, gid);
                    edge_glyphs.get_mut(key).unwrap().push(srg);
                    srg
                };
                if curve(d, srg).is_empty() {
                    let (a, b) = (centers[&sid], centers[rid]);
                    if role == "product" { line(d, srg, b, a, i, keys.len()) } else { line(d, srg, a, b, i, keys.len()) }
                }
            }
        }
    }

    let mut all_objects: HashSet<String> = glyphs.iter().filter_map(|g| d.attr(g.1, "id").map(String::from)).collect();
    all_objects.extend(species_ids.keys().cloned());
    let comp_parent = d.child(layout, "listOfCompartmentGlyphs");
    for c in d.items(Some(layout), "listOfCompartmentGlyphs") {
        let comp = d.attr(c, "compartment").filter(|s| !s.is_empty());
        if comp.is_none_or(|x| compartments.contains(x)) {
            if let Some(id) = d.attr(c, "id") { all_objects.insert(id.into()); }
            if let Some(id) = d.attr(c, "id").filter(|s| !s.is_empty() && !has_render) { generated.push("compartment", id.into()); }
        } else {
            d.remove(comp_parent.unwrap(), c);
        }
    }
    for lst in ["listOfAdditionalGraphicalObjects", "listOfGeneralGlyphs"] {
        for g in d.items(Some(layout), lst) {
            if let Some(id) = d.attr(g, "id") { all_objects.insert(id.into()); }
        }
    }
    let label_parent = d.child(layout, "listOfTextGlyphs");
    for g in d.items(Some(layout), "listOfTextGlyphs") {
        let linked = d.attr(g, "graphicalObject").filter(|s| !s.is_empty()).map(String::from);
        if linked.as_ref().is_some_and(|l| !all_objects.contains(l)) {
            d.remove(label_parent.unwrap(), g);
        } else {
            let delta = linked.and_then(|l| moved.get(&l).copied()).unwrap_or_default();
            move_box(d, g, delta.x, delta.y);
            if let Some(id) = d.attr(g, "id").filter(|s| !s.is_empty() && !has_render) { generated.push("text", id.into()); }
        }
    }

    added.sort();
    for sid in &added {
        let glyph = glyph_of(sid);
        let is_rx = rx_ids.contains(sid);
        let gid = ids.make(&format!("{sid}_text"));
        let go = d.attr(glyph, "id").unwrap_or("").to_string();
        let c = container(d, layout, "listOfTextGlyphs");
        let label = el(d, c, "textGlyph", &[("id", gid.clone()), ("graphicalObject", go), ("originOfText", sid.clone())]);
        let p = centers[sid];
        box_at(d, label, p.x - 45.0, if is_rx { p.y - 26.0 } else { p.y + 16.0 }, 90.0, 13.0);
        generated.push(if is_rx { "reaction_text" } else { "species_text" }, gid);
    }

    default_render(d, layouts, layout, &mut ids, &generated);
    if d.child(layout, "dimensions").is_none() {
        // Python iterates a dict; max is order-independent
        let w = centers.values().map(|p| p.x + p.w / 2.0 + 50.0).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v)))).unwrap_or(100.0);
        let h = centers.values().map(|p| p.y + p.h / 2.0 + 50.0).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v)))).unwrap_or(100.0);
        let dims = d.new_el(LAYOUT, "dimensions");
        d.set(dims, LAYOUT, "width", py(w.max(1.0)));
        d.set(dims, LAYOUT, "height", py(h.max(1.0)));
        d.n[layout].kids.insert(0, dims);
    }
    fn prune(d: &mut Doc, e: usize) {
        let kids: Vec<usize> = d.n[e].kids.iter().copied().filter(|&k| !(d.n[k].name.starts_with("listOf") && d.n[k].kids.is_empty())).collect();
        d.n[e].kids = kids.clone();
        for k in kids { prune(d, k) }
    }
    prune(d, layout);
    // Layout children occur in SBML's package order, even when editing an imported partial layout.
    let order = ["notes", "annotation", "dimensions", "listOfCompartmentGlyphs", "listOfSpeciesGlyphs",
                 "listOfReactionGlyphs", "listOfTextGlyphs", "listOfAdditionalGraphicalObjects"];
    let mut kids = d.n[layout].kids.clone();
    kids.sort_by_key(|&k| order.iter().position(|o| *o == d.n[k].name).unwrap_or(order.len()));
    d.n[layout].kids = kids;
    Prepared { layouts, layout, glyphs, centers, edge_glyphs }
}

fn curve_center(segs: &[Seg]) -> Pt {
    let ends: Vec<Pt> = segs.iter().flat_map(|s| [s.start, s.end]).collect();
    let mid = |f: fn(&Pt) -> f64| {
        let lo = ends.iter().map(f).fold(f64::INFINITY, f64::min);
        let hi = ends.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
        (lo + hi) / 2.0
    };
    Pt { x: mid(|p| p.x), y: mid(|p| p.y) }
}

/// Python `_num(value, default)` for a JSON value (numbers, numeric strings, booleans).
fn value_num(v: &Value, default: f64) -> f64 {
    let f = match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        Value::Bool(b) => Some(*b as u8 as f64),
        _ => None,
    };
    f.filter(|f| f.is_finite()).unwrap_or(default)
}

/// Replace the model's Layout package with `layouts` and serialize (pathway_layout.write_sbml).
pub fn write_sbml(d: &mut Doc, root: usize, layouts: usize) -> String {
    if let Some(model) = d.child(root, "model") {
        let keep: Vec<usize> = d.n[model].kids.iter().copied().filter(|&k| !(d.n[k].ns == LAYOUT && d.n[k].name == "listOfLayouts")).collect();
        d.n[model].kids = keep;
        d.n[model].kids.push(layouts);
    }
    d.set(root, LAYOUT, "required", "false");
    if d.iter(layouts).iter().any(|&e| d.n[e].ns == RENDER) { d.set(root, RENDER, "required", "false"); }
    format!("<?xml version='1.0' encoding='UTF-8'?>\n{}", d.to_string(root))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn keys(r: &[(&str, &str, &'static str)]) -> Refs {
        let mut refs = Refs::default();
        for (i, (a, b, c)) in r.iter().enumerate() {
            let k = (a.to_string(), b.to_string(), *c);
            refs.keys.push(k.clone());
            refs.at.insert(k, vec![i]);
        }
        refs
    }
    #[test]
    fn chain_is_layered_left_to_right_and_cycles_break() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let p = auto_positions(&s(&["A", "B"]), &s(&["J"]), &keys(&[("J", "A", "reactant"), ("J", "B", "product")]));
        assert_eq!((p["A"], p["B"], p["J"]), (Pt { x: 120.0, y: 80.0 }, Pt { x: 284.0, y: 80.0 }, Pt { x: 202.0, y: 80.0 }));
        // A -> B -> A: the cycle is cut, both still get distinct columns
        let p = auto_positions(&s(&["A", "B"]), &s(&["J1", "J2"]),
            &keys(&[("J1", "A", "reactant"), ("J1", "B", "product"), ("J2", "B", "reactant"), ("J2", "A", "product")]));
        assert_ne!(p["A"].x, p["B"].x);
        // a self reaction sits below its species
        let p = auto_positions(&s(&["A"]), &s(&["J"]), &keys(&[("J", "A", "reactant"), ("J", "A", "product")]));
        assert_eq!(p["J"], Pt { x: 120.0, y: 126.0 });
    }
}
