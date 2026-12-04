//! SBML -> Antimony. Reads SBML with `sbml-io`, builds the `antimony` crate's model, and writes it
//! with that crate's writer. The original Layout/Render packages ride along in the
//! `/* @sbml-layout … */` comment the pathway crate reads. Anything that cannot be carried over is
//! an error (when it changes the simulation) or a named warning (when it does not).
//! [`biomodels`] searches and downloads models from the BioModels REST API.

pub mod annotations;
pub mod biomodels;
pub mod nested;

use antimony::expr::{BinaryOp, Constant, Expr, ExprKind, UnaryOp};
use antimony::model::{
    AlgebraicRule, Constness, Constraint, ConstraintKind, Creator, CvTerm, Event, EventAssignment, Function, Interaction,
    InteractionKind, Metadata, Module, Participant, Qualifier, RawSection, Reaction, ReactionKind, Rule, RuleKind, Symbol, SymbolKind,
    UnitDef,
};
use antimony::Span;
use sbml_io::{Math, Meta, Op};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Imported {
    pub antimony: String,
    pub warnings: Vec<String>,
}

/// Words the Antimony lexer or expression grammar gives a meaning; an SBML id spelled like one is renamed.
const RESERVED: &[&str] = &[
    "model", "module", "end", "function", "import", "species", "compartment", "formula", "reaction", "substanceOnly",
    "const", "var", "unit", "has", "is", "in", "notes", "conversionFactor", "at", "after", "priority", "delay",
    "persistent", "fromTrigger", "t0", "delete", "constraint", "layout", "dna", "maximize", "minimize", "sboTerm", "and",
    "or", "not", "xor", "inf", "INF", "nan", "NaN", "pi", "exponentiale", "true", "false", "time", "avogadro", "gene",
    "operator", "infinity", "notanumber",
];

fn reserved(id: &str) -> bool {
    RESERVED.contains(&id) || antimony::lexer::Keyword::from_word(id).is_some() || antimony::builtins::is_builtin_function(id)
}

pub fn sbml_to_antimony(xml: &str) -> Result<Imported, String> {
    let read = sbml_io::read(xml).map_err(|d| {
        let msgs: Vec<String> = d.iter().take(3).map(|d| format!("{d:?}")).collect();
        format!("Not readable SBML: {}", msgs.join("; "))
    })?;
    let doc = read.document;
    let model = doc.model.as_ref().ok_or("The SBML file has no <model>.")?;
    let mut c = Conv { ns: &doc.namespaces, names: HashMap::new(), warnings: vec![], dropped: BTreeMap::new(), extra_annotations: vec![], bare_modifiers: HashSet::new() };
    let mut module = c.module(&doc, model)?;
    module.unparsed_sections.append(&mut c.extra_annotations);
    let mut text = hwacha_pathway::preserve(&antimony::write_module(&module), xml);
    let meta = nested::block(xml, &c.names, &c.bare_modifiers);
    if !meta.is_empty() { text = format!("{}\n\n{meta}", text.trim_end()); }
    for (old, new) in &c.names {
        if model.species.iter().any(|s| &s.id == old) {
            text = hwacha_pathway::layout::rename_species(&text, old, new);
        }
    }
    let loaded = antimony::parse(&text);
    if loaded.has_errors() {
        return Err(format!("The converted Antimony does not read back (a converter bug):\n{}", loaded.diagnostics));
    }
    let mut warnings = c.warnings;
    warnings.extend(c.dropped.into_iter().map(|(what, n)| format!("Not kept: {what} ({n}×)")));
    Ok(Imported { antimony: text, warnings })
}

struct Conv<'a> {
    ns: &'a [(Option<String>, String)],
    /// SBML id -> Antimony name, only where they differ.
    names: HashMap<String, String>,
    warnings: Vec<String>,
    /// Things not carried over that do not change the simulation, counted by kind.
    dropped: BTreeMap<String, usize>,
    extra_annotations: Vec<RawSection>,
    /// Modifier paths (as `nested` names them) the file gave no SBO term.
    bare_modifiers: HashSet<String>,
}

type Local = HashMap<String, String>;

fn sp() -> Span { Span::default() }
fn num(v: f64) -> Expr {
    if v < 0.0 { Expr::unary(UnaryOp::Minus, Expr::number(-v, sp()), sp()) } else { Expr::number(v, sp()) }
}
fn fold(op: BinaryOp, args: Vec<Expr>, empty: Expr) -> Expr {
    args.into_iter().reduce(|a, b| Expr::binary(op, a, b, sp())).unwrap_or(empty)
}
fn sbo(meta: &Meta) -> Option<u32> {
    meta.sbo_term.as_deref().and_then(|s| s.trim_start_matches("SBO:").parse().ok())
}
fn present(s: &Option<String>) -> Option<String> { s.clone().filter(|s| !s.trim().is_empty()) }

impl Conv<'_> {
    fn drop(&mut self, what: impl Into<String>) { *self.dropped.entry(what.into()).or_default() += 1; }

    fn name(&self, id: &str) -> String { self.names.get(id).cloned().unwrap_or_else(|| id.to_string()) }

    /// Give every SBML id an Antimony name, renaming keywords without colliding.
    fn plan_names(&mut self, ids: &[String]) {
        let mut used: HashSet<String> = ids.iter().cloned().collect();
        for id in ids {
            if reserved(id) && !self.names.contains_key(id) {
                let mut new = format!("{id}_");
                while used.contains(&new) || reserved(&new) { new.push('_'); }
                used.insert(new.clone());
                self.warnings.push(format!("Renamed `{id}` to `{new}`: `{id}` is an Antimony keyword."));
                self.names.insert(id.clone(), new);
            }
        }
    }

    fn expr(&self, m: &Math, local: &Local) -> Result<Expr, String> {
        let e = |m: &Math| self.expr(m, local);
        let all = |args: &[Math]| args.iter().map(|a| self.expr(a, local)).collect::<Result<Vec<_>, _>>();
        let call = |name: &str, args: Vec<Expr>| Expr::call(name, args, sp());
        Ok(match m {
            Math::Number { value, units } => {
                let mut x = num(value.value());
                if let (ExprKind::Number { units: u, .. }, Some(un)) = (&mut x.kind, units) { *u = Some(self.name(un)); }
                x
            }
            Math::Ident(id) => Expr::symbol(local.get(id).cloned().unwrap_or_else(|| self.name(id)), sp()),
            Math::Symbol(s) if s.url == sbml_io::Symbol::TIME => Expr::symbol("time", sp()),
            Math::Symbol(s) if s.url == sbml_io::Symbol::AVOGADRO => Expr::symbol("avogadro", sp()),
            Math::Symbol(s) => return Err(format!("unsupported csymbol {}", s.url)),
            Math::Constant(k) => match k {
                sbml_io::Constant::True => Expr::constant(Constant::True, sp()),
                sbml_io::Constant::False => Expr::constant(Constant::False, sp()),
                sbml_io::Constant::Pi => Expr::constant(Constant::Pi, sp()),
                sbml_io::Constant::ExponentialE => Expr::constant(Constant::ExponentialE, sp()),
                sbml_io::Constant::NotANumber => Expr::number(f64::NAN, sp()),
                sbml_io::Constant::Infinity => Expr::number(f64::INFINITY, sp()),
            },
            Math::Apply(op, args) => {
                let a = all(args)?;
                let bin = |o, mut a: Vec<Expr>| -> Result<Expr, String> {
                    if a.len() != 2 { return Err(format!("<{}> with {} arguments", op.tag(), a.len())); }
                    let r = a.pop().unwrap();
                    Ok(Expr::binary(o, a.pop().unwrap(), r, sp()))
                };
                let rel = |o| -> Expr {
                    let pairs: Vec<Expr> = a.windows(2).map(|w| Expr::binary(o, w[0].clone(), w[1].clone(), sp())).collect();
                    fold(BinaryOp::And, pairs, Expr::constant(Constant::True, sp()))
                };
                match op {
                    Op::Plus => fold(BinaryOp::Add, a, num(0.0)),
                    Op::Times => fold(BinaryOp::Multiply, a, num(1.0)),
                    Op::And => fold(BinaryOp::And, a, Expr::constant(Constant::True, sp())),
                    Op::Or => fold(BinaryOp::Or, a, Expr::constant(Constant::False, sp())),
                    Op::Minus if a.len() == 1 => Expr::unary(UnaryOp::Minus, a.into_iter().next().unwrap(), sp()),
                    Op::Not if a.len() == 1 => Expr::unary(UnaryOp::Not, a.into_iter().next().unwrap(), sp()),
                    Op::Minus => bin(BinaryOp::Subtract, a)?,
                    Op::Divide => bin(BinaryOp::Divide, a)?,
                    Op::Power => bin(BinaryOp::Power, a)?,
                    Op::Eq => rel(BinaryOp::Equal),
                    Op::Neq => bin(BinaryOp::NotEqual, a)?,
                    Op::Gt => rel(BinaryOp::Greater),
                    Op::Lt => rel(BinaryOp::Less),
                    Op::Geq => rel(BinaryOp::GreaterEqual),
                    Op::Leq => rel(BinaryOp::LessEqual),
                    // abs, exp, ln, floor, trig, max, rem, xor, implies, …: Antimony calls them by their MathML name
                    other => call(other.tag(), a),
                }
            }
            Math::Call(f, args) => call(&self.name(f), all(args)?),
            Math::CallSymbol(s, args) if s.url == sbml_io::Symbol::DELAY => call("delay", all(args)?),
            Math::CallSymbol(s, args) if s.url == sbml_io::Symbol::RATE_OF => call("rateOf", all(args)?),
            Math::CallSymbol(s, _) => return Err(format!("unsupported csymbol {}", s.url)),
            Math::Root { degree, arg } => match degree.as_deref() {
                None => call("sqrt", vec![e(arg)?]),
                Some(d) if matches!(d, Math::Number { value, .. } if value.value() == 2.0) => call("sqrt", vec![e(arg)?]),
                Some(d) => call("root", vec![e(d)?, e(arg)?]),
            },
            Math::Log { base, arg } => match base.as_deref() {
                // MathML <log/> without <logbase> is base 10
                None => call("log10", vec![e(arg)?]),
                Some(b) if matches!(b, Math::Number { value, .. } if value.value() == 10.0) => call("log10", vec![e(arg)?]),
                Some(b) => call("log", vec![e(b)?, e(arg)?]),
            },
            Math::Piecewise { pieces, otherwise } => {
                let mut a = vec![];
                for (v, c) in pieces { a.push(e(v)?); a.push(e(c)?); }
                if let Some(o) = otherwise { a.push(e(o)?); }
                call("piecewise", a)
            }
            Math::Semantics { math, .. } => e(math)?,
            Math::Lambda { .. } => return Err("<lambda> outside a function definition".into()),
            Math::Raw(x) => return Err(format!("unsupported MathML: {}", x.chars().take(80).collect::<String>())),
        })
    }

    fn math(&self, m: &Option<Math>, local: &Local, what: &str) -> Result<Option<Expr>, String> {
        m.as_ref().map(|m| self.expr(m, local)).transpose().map_err(|e| format!("{what}: {e}"))
    }

    /// Name, notes, SBO term and MIRIAM annotation of an element onto its symbol.
    fn annotate(&mut self, s: &mut Symbol, name: &Option<String>, meta: &Meta, what: &str) {
        s.display_name = present(name);
        s.notes = annotations::notes_with_namespaces(meta, self.ns);
        s.sbo_term = sbo(meta);
        let (terms, _) = self.annotation(meta, false, what);
        s.cv_terms = terms;
        self.extra_annotations.extend(annotations::extra_statements(&s.name, meta, self.ns, false));
        self.extra(&meta.extra, what);
    }

    fn annotation(&mut self, meta: &Meta, for_model: bool, what: &str) -> (Vec<CvTerm>, Metadata) {
        let Some(xml) = &meta.annotation else { return (vec![], Metadata::default()) };
        let a = sbml_io::miriam::read_annotation(xml, self.ns);
        let mut terms = vec![];
        for t in &a.terms {
            if annotations::ExtraQualifier::from_xml(t.model, &t.qualifier, for_model).is_some() {
                continue;
            }
            let q = match (t.model, t.qualifier.as_str()) {
                (true, "is") => Some(Qualifier::ModelIs),
                (true, "isDerivedFrom") => Some(Qualifier::IsDerivedFrom),
                (true, "isDescribedBy") => Some(Qualifier::IsDescribedBy),
                (false, q) => Qualifier::ALL.into_iter().find(|x| !x.is_model_only() && x.element() == q),
                _ => None,
            };
            match q {
                Some(q) => terms.extend(t.resources.iter().map(|r| CvTerm { qualifier: q, resource: r.clone(), spelling: String::new(), span: sp() })),
                None => self.drop(format!("annotation qualifier {}:{}", if t.model { "bqmodel" } else { "bqbiol" }, t.qualifier)),
            }
        }
        let mut md = Metadata::default();
        if for_model {
            md.created = a.history.created.clone();
            md.modified = a.history.modified.clone();
            for (i, c) in a.history.creators.iter().enumerate() {
                md.creators.push(Creator { index: i as u32 + 1, given_name: c.given.clone(), family_name: c.family.clone(),
                    organization: c.organization.clone(), email: c.email.clone(), name: None });
            }
        } else if !a.history.is_empty() {
            self.drop(format!("creator/date history on {what}"));
        }
        for o in a.other.iter().filter(|o| !o.is_rdf()) {
            let ns = o.namespace.as_deref().unwrap_or("unreadable XML");
            if ![hwacha_pathway::layout::LAYOUT, hwacha_pathway::layout::OLD_LAYOUT, hwacha_pathway::layout::RENDER,
                hwacha_pathway::layout::OLD_RENDER].contains(&ns) {
                self.drop(format!("annotation in namespace {ns}"));
            }
        }
        if !a.descriptions.is_empty() { self.drop("RDF statements other than MIRIAM terms"); }
        (terms, md)
    }

    /// Package attributes/elements sbml-io kept raw: not converted.
    fn extra(&mut self, x: &sbml_io::Extra, what: &str) {
        for a in &x.attributes { self.drop(format!("attribute {} (on {what})", a.name)); }
        for el in &x.elements {
            let tag: String = el.trim_start_matches('<').chars().take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/').collect();
            self.drop(format!("element <{tag}>"));
        }
    }

    fn module(&mut self, doc: &sbml_io::Document, m: &sbml_io::Model) -> Result<Module, String> {
        if m.meta.extra.elements.iter().any(|e| e.contains("listOfSubmodels")) {
            return Err("Hierarchical models (SBML comp package submodels) are not supported; flatten the model first.".into());
        }
        // every SBML id shares one namespace with the Antimony symbols
        let mut ids: Vec<String> = vec![];
        ids.extend(m.function_definitions.iter().map(|x| x.id.clone()));
        ids.extend(m.unit_definitions.iter().map(|x| x.id.clone()));
        ids.extend(m.compartments.iter().map(|x| x.id.clone()));
        ids.extend(m.species.iter().map(|x| x.id.clone()));
        ids.extend(m.parameters.iter().map(|x| x.id.clone()));
        ids.extend(m.reactions.iter().map(|x| x.id.clone()));
        ids.extend(m.reactions.iter().flat_map(|r| r.reactants.iter().chain(&r.products)).filter_map(|s| s.id.clone()));
        ids.extend(m.events.iter().filter_map(|e| e.id.clone()));
        ids.extend(m.id.clone());
        self.plan_names(&ids);
        let mut used: HashSet<String> = ids.iter().map(|i| self.name(i)).collect();

        let mut md = Module::new(m.id.as_ref().map(|i| self.name(i)), sp());
        md.is_main = true;
        md.display_name = present(&m.name);
        md.notes = annotations::notes_with_namespaces(&m.meta, self.ns);
        md.sbo_term = sbo(&m.meta);
        md.conversion_factor = m.conversion_factor.as_ref().map(|c| self.name(c));
        (md.cv_terms, md.metadata) = self.annotation(&m.meta, true, "the model");
        self.extra_annotations.extend(annotations::extra_statements("model", &m.meta, self.ns, true));
        self.extra(&m.meta.extra, "the model");
        for (k, v) in [("substanceUnits", &m.substance_units), ("timeUnits", &m.time_units), ("volumeUnits", &m.volume_units),
            ("areaUnits", &m.area_units), ("lengthUnits", &m.length_units), ("extentUnits", &m.extent_units)] {
            if v.is_some() { self.drop(format!("model {k}")); }
        }
        if !m.compartment_types.is_empty() || !m.species_types.is_empty() { self.drop("Level 2 compartment/species types"); }
        for (_, uri) in &doc.namespaces {
            if uri.contains("/package/") || (uri.contains("sbml.org/sbml/level3/version") && !uri.ends_with("/core")
                && !uri.contains("/layout/") && !uri.contains("/render/")) {
                self.drop(format!("SBML package {uri}"));
            }
        }
        let none = Local::new();

        for f in &m.function_definitions {
            let Some(Math::Lambda { args, body }) = &f.math else { return Err(format!("Function definition {} has no <lambda>.", f.id)) };
            let local: Local = args.iter().filter(|a| reserved(a)).map(|a| (a.clone(), format!("{a}_"))).collect();
            let body = self.expr(body, &local).map_err(|e| format!("function {}: {e}", f.id))?;
            let name = self.name(&f.id);
            md.functions.push(Function { name: name.clone(), args: args.iter().map(|a| local.get(a).cloned().unwrap_or(a.clone())).collect(),
                body: Some(body), comment: None, span: sp() });
            if f.name.is_some() || f.meta != Meta::default() {
                let mut s = Symbol::new(name, sp());
                s.kind = SymbolKind::Function;
                self.annotate(&mut s, &f.name, &f.meta, &f.id);
                md.symbols.push(s);
            }
        }

        for u in &m.unit_definitions {
            let (mut top, mut bottom) = (vec![], vec![]);
            for x in &u.units {
                if x.offset.is_some_and(|o| o != 0.0) { self.drop(format!("unit offset in {}", u.id)); }
                let mult = x.multiplier.unwrap_or(1.0) * 10f64.powi(x.scale.unwrap_or(0));
                let e = x.exponent.unwrap_or(1.0);
                let mut f = if mult != 1.0 { format!("{} ", antimony::number::format(mult)) } else { String::new() };
                f.push_str(&x.kind);
                if e.abs() != 1.0 { f.push_str(&format!("^{}", antimony::number::format(e.abs()))); }
                if e < 0.0 { bottom.push(f) } else { top.push(f) }
            }
            let mut def = if top.is_empty() { "dimensionless".to_string() } else { top.join(" ") };
            if !bottom.is_empty() { def = format!("{def} / {}", bottom.join(" ")); }
            let name = self.name(&u.id);
            let (cv_terms, metadata) = self.annotation(&u.meta, false, &u.id);
            self.extra_annotations.extend(annotations::extra_statements(&name, &u.meta, self.ns, false));
            for (key, value) in [
                (hwacha_engine::annotation_terms::UNIT_NOTES, annotations::notes_with_namespaces(&u.meta, self.ns)),
                (hwacha_engine::annotation_terms::UNIT_SBO, sbo(&u.meta).map(|term| term.to_string())),
            ] {
                if let Some(value) = value {
                    self.extra_annotations.push(RawSection {
                        kind: antimony::model::RawKind::Annotation,
                        text: format!("{name} {key} {};", antimony::write::quoted(&value)),
                        span: sp(),
                    });
                }
            }
            md.units.push(UnitDef { name, definition: def, display_name: present(&u.name), cv_terms,
                metadata, comment: None, span: sp() });
        }

        // initial assignments and rules by target, applied as symbols are made
        let mut init: HashMap<&str, &Option<Math>> = m.initial_assignments.iter().map(|a| (a.symbol.as_str(), &a.math)).collect();
        let mut rules: HashMap<&str, (RuleKind, &Option<Math>)> = HashMap::new();
        for r in &m.rules {
            match r {
                sbml_io::Rule::Assignment { variable, math, .. } => { rules.insert(variable, (RuleKind::Assignment, math)); }
                sbml_io::Rule::Rate { variable, math, .. } => { rules.insert(variable, (RuleKind::Rate, math)); }
                sbml_io::Rule::Algebraic { math, .. } => {
                    let i = md.algebraic_rules.len();
                    md.algebraic_rules.push(AlgebraicRule { name: format!("_alg{i}"), expr: self.math(math, &none, "algebraic rule")?, comment: None, span: sp() });
                }
            }
        }
        let event_targets: HashSet<&str> = m.events.iter().flat_map(|e| &e.assignments).map(|a| a.variable.as_str()).collect();
        let comp_size: HashMap<&str, Option<f64>> = m.compartments.iter()
            .map(|c| (c.id.as_str(), c.size.filter(|_| !init.contains_key(c.id.as_str()) && !rules.contains_key(c.id.as_str())))).collect();

        for c in &m.compartments {
            let mut s = Symbol::new(self.name(&c.id), sp());
            s.kind = SymbolKind::Compartment;
            s.initial_value = c.size.map(num);
            s.units = c.units.as_ref().map(|u| self.name(u));
            if c.constant == Some(false) { s.constness = Constness::Var; }
            if c.spatial_dimensions.is_some_and(|d| d != 3.0) { self.drop(format!("spatialDimensions of {} (Antimony writes 3)", c.id)); }
            if c.outside.is_some() { self.drop("compartment `outside`"); }
            self.annotate(&mut s, &c.name, &c.meta, &c.id);
            md.symbols.push(s);
        }
        for x in &m.species {
            let mut s = Symbol::new(self.name(&x.id), sp());
            s.kind = SymbolKind::Species;
            s.compartment = Some(self.name(&x.compartment));
            s.is_boundary = x.boundary_condition == Some(true);
            s.is_substance_only = x.has_only_substance_units == Some(true);
            if x.constant == Some(true) { s.constness = Constness::Const; }
            let comp = || Expr::symbol(self.name(&x.compartment), sp());
            // Antimony holds one number: an amount if substanceOnly, else a concentration
            s.initial_value = match (x.initial_amount, x.initial_concentration, s.is_substance_only) {
                (Some(a), _, true) => Some(num(a)),
                (None, Some(c), false) => Some(num(c)),
                (Some(a), _, false) => Some(match comp_size.get(x.compartment.as_str()).copied().flatten() {
                    Some(size) if size != 0.0 => num(a / size),
                    _ => Expr::binary(BinaryOp::Divide, num(a), comp(), sp()),
                }),
                (None, Some(c), true) => Some(Expr::binary(BinaryOp::Multiply, num(c), comp(), sp())),
                (None, None, _) => None,
            };
            s.units = x.substance_units.as_ref().map(|u| self.name(u));
            s.conversion_factor = x.conversion_factor.as_ref().map(|u| self.name(u));
            if x.charge.is_some() { self.drop("species charge"); }
            self.annotate(&mut s, &x.name, &x.meta, &x.id);
            md.symbols.push(s);
        }
        for p in &m.parameters {
            let mut s = Symbol::new(self.name(&p.id), sp());
            s.kind = SymbolKind::Parameter;
            s.initial_value = p.value.map(num);
            s.units = p.units.as_ref().map(|u| self.name(u));
            if p.constant == Some(false) { s.constness = Constness::Var; }
            self.annotate(&mut s, &p.name, &p.meta, &p.id);
            md.symbols.push(s);
        }

        // ids used anywhere in math: a species reference id named there must stay a symbol
        let mut mentioned: HashSet<String> = HashSet::new();
        let mut see = |x: &Option<Math>| if let Some(x) = x { x.visit_idents(&mut |i| { mentioned.insert(i.to_string()); }) };
        m.initial_assignments.iter().for_each(|a| see(&a.math));
        m.rules.iter().for_each(|r| see(&r.math().cloned()));
        m.reactions.iter().for_each(|r| see(&r.kinetic_law.as_ref().and_then(|k| k.math.clone())));
        m.events.iter().for_each(|e| {
            see(&e.trigger.as_ref().and_then(|t| t.math.clone()));
            e.assignments.iter().for_each(|a| see(&a.math));
        });

        let mut taken_local: HashSet<String> = HashSet::new();
        for r in &m.reactions {
            let rid = self.name(&r.id);
            let mut local = Local::new();
            let mut locals = vec![];
            if let Some(k) = &r.kinetic_law {
                for p in &k.parameters {
                    let mut n = if reserved(&p.id) { format!("{}_{}", rid, p.id) } else { p.id.clone() };
                    if used.contains(&n) || taken_local.contains(&n) { n = format!("{rid}_{}", p.id); }
                    while used.contains(&n) || taken_local.contains(&n) { n.push('_'); }
                    taken_local.insert(n.clone());
                    let mut s = Symbol::new(n.clone(), sp());
                    s.kind = SymbolKind::Parameter;
                    s.initial_value = p.value.map(num);
                    s.units = p.units.as_ref().map(|u| self.name(u));
                    self.annotate(&mut s, &p.name, &p.meta, &p.id);
                    locals.push(s);
                    local.insert(p.id.clone(), n);
                }
                self.extra(&k.meta.extra, &r.id);
            }
            used.extend(local.values().cloned());
            md.symbols.extend(locals);
            let law = self.math(&r.kinetic_law.as_ref().and_then(|k| k.math.clone()), &local, &format!("reaction {}", r.id))?;
            let mut side = |refs: &[sbml_io::SpeciesReference], md: &mut Module, c: &mut Self| -> Result<Vec<Participant>, String> {
                let mut out = vec![];
                for x in refs {
                    let named = x.id.as_ref().filter(|i| init.contains_key(i.as_str()) || rules.contains_key(i.as_str())
                        || event_targets.contains(i.as_str()) || mentioned.contains(*i));
                    let stoichiometry = if let Some(id) = named {
                        let mut s = Symbol::new(c.name(id), sp());
                        s.kind = SymbolKind::Parameter;
                        s.initial_value = x.stoichiometry.map(num);
                        md.symbols.push(s);
                        Some(Expr::symbol(c.name(id), sp()))
                    } else if let Some(sm) = &x.stoichiometry_math {
                        // L2 stoichiometryMath: a stoichiometry that is a continuously evaluated expression
                        let mut n = format!("{rid}_{}_stoich", c.name(&x.species));
                        while used.contains(&n) { n.push('_'); }
                        used.insert(n.clone());
                        let mut s = Symbol::new(n.clone(), sp());
                        s.kind = SymbolKind::Parameter;
                        s.rule = Some(Rule { kind: RuleKind::Assignment, expr: Some(c.expr(sm, &none).map_err(|e| format!("stoichiometryMath in {}: {e}", r.id))?) });
                        md.symbols.push(s);
                        Some(Expr::symbol(n, sp()))
                    } else {
                        if x.stoichiometry.is_none() && doc.level == 3 {
                            c.warnings.push(format!("Reaction {}: {} has no stoichiometry; 1 is used.", r.id, x.species));
                        }
                        x.stoichiometry.filter(|v| *v != 1.0).map(num)
                    };
                    if x.name.is_some() { c.drop("species reference name"); }
                    out.push(Participant { species: c.name(&x.species), stoichiometry, is_boundary: false, span: sp() });
                }
                Ok(out)
            };
            let reactants = side(&r.reactants, &mut md, self)?;
            let products = side(&r.products, &mut md, self)?;
            let in_law: HashSet<&str> = law.as_ref().map(|l| l.symbols()).unwrap_or_default().into_iter().collect();
            for x in &r.modifiers {
                let n = self.name(&x.species);
                let kind = match sbo(&x.meta) { Some(20) => InteractionKind::Inhibits, Some(459) => InteractionKind::Activates, _ => InteractionKind::Unknown };
                // a modifier used in the law is derived again on SBML export; keep the others, and any with a role
                if kind != InteractionKind::Unknown || !in_law.contains(n.as_str()) {
                    // Antimony writes this interaction as SBO:0000019: remember the file had no SBO term (#66)
                    if x.meta.sbo_term.is_none() { self.bare_modifiers.insert(format!("reaction:{rid}/modifier:{n}")); }
                    md.interactions.push(Interaction { name: None, species: n, reaction: rid.clone(), kind, comment: None, span: sp() });
                }
            }
            if r.fast == Some(true) { self.warnings.push(format!("Reaction {} is marked fast; it is simulated as an ordinary reaction.", r.id)); }
            let reversible = r.reversible.unwrap_or(true);
            md.reactions.push(Reaction {
                name: rid.clone(), name_generated: false,
                kind: if reversible { ReactionKind::Reversible } else { ReactionKind::Irreversible },
                reactants, products, modifiers: vec![],
                kinetic_law: law, has_empty_kinetic_law: false,
                compartment: r.compartment.as_ref().map(|c| self.name(c)), comment: None, span: sp(),
            });
            if r.name.is_some() || r.meta != Meta::default() {
                let mut s = Symbol::new(rid, sp());
                s.kind = SymbolKind::Reaction;
                self.annotate(&mut s, &r.name, &r.meta, &r.id);
                md.symbols.push(s);
            }
        }

        // initial assignments and rules land on the symbols they target
        for s in md.symbols.iter_mut() {
            let id = self.names.iter().find(|(_, v)| **v == s.name).map(|(k, _)| k.clone()).unwrap_or(s.name.clone());
            if let Some(math) = init.remove(id.as_str()) {
                s.initial_value = self.math(math, &none, &format!("initial assignment to {id}"))?;
            }
            if let Some((kind, math)) = rules.remove(id.as_str()) {
                s.rule = Some(Rule { kind, expr: self.math(math, &none, &format!("rule for {id}"))? });
            }
            // a parameter nothing sets still has to be written, or it would disappear
            if s.kind == SymbolKind::Parameter && s.initial_value.is_none() && s.rule.is_none() { s.has_empty_value = true; }
        }
        if let Some(id) = init.keys().next() { return Err(format!("Initial assignment to unknown symbol {id}.")); }
        if let Some(id) = rules.keys().next() { return Err(format!("Rule for unknown symbol {id}.")); }

        for (i, e) in m.events.iter().enumerate() {
            let what = format!("event {}", e.id.clone().unwrap_or_else(|| format!("#{}", i + 1)));
            let Some(trigger) = e.trigger.as_ref().and_then(|t| t.math.as_ref()) else {
                self.warnings.push(format!("{what} has no trigger and never fires; it was left out."));
                continue;
            };
            let flag = |b: Option<bool>| (b == Some(false)).then(|| Expr::constant(Constant::False, sp()));
            let t = e.trigger.as_ref().unwrap();
            let mut assignments = vec![];
            for a in &e.assignments {
                assignments.push(EventAssignment { target: self.name(&a.variable), expr: self.math(&a.math, &none, &what)?, span: sp() });
            }
            let name = e.id.as_ref().map(|i| self.name(i));
            md.events.push(Event {
                name: name.clone(),
                trigger: self.expr(trigger, &none).map_err(|x| format!("{what} trigger: {x}"))?,
                delay: self.math(&e.delay.as_ref().and_then(|d| d.math.clone()), &none, &what)?,
                priority: self.math(&e.priority.as_ref().and_then(|d| d.math.clone()), &none, &what)?,
                persistent: flag(t.persistent),
                initial_value: flag(t.initial_value),
                from_trigger: flag(e.use_values_from_trigger_time),
                assignments, comment: None, span: sp(),
            });
            if let Some(n) = name.filter(|_| e.name.is_some() || e.meta != Meta::default()) {
                let mut s = Symbol::new(n, sp());
                s.kind = SymbolKind::Event;
                self.annotate(&mut s, &e.name, &e.meta, &what);
                md.symbols.push(s);
            }
        }

        for (i, c) in m.constraints.iter().enumerate() {
            let Some(e) = self.math(&c.math, &none, "constraint")? else { continue };
            if c.message.is_some() { self.drop("constraint message"); }
            md.constraints.push(Constraint { name: Some(format!("_C{}", i + 1)), kind: ConstraintKind::Expr(e), message: None, comment: None, span: sp() });
        }
        Ok(md)
    }
}
