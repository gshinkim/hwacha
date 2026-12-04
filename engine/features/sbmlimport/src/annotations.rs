//! Read annotations with Antimony's parser and patch only annotation statements.
use std::fmt::Write as _;
use std::ops::Range;

use antimony::lexer::{tokenize, Keyword, Token, TokenKind};
use antimony::model::{Document, Metadata, Module, SymbolKind};
use antimony::write::quoted;
use hwacha_engine::annotation_terms::{unit_metadata, UNIT_NOTES, UNIT_SBO};

pub use antimony::model::{Creator, Qualifier};
pub use hwacha_engine::annotation_terms::ExtraQualifier;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    Model,
    Element(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub qualifier: Qualifier,
    pub uri: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Annotation {
    pub terms: Vec<Term>,
    pub extra_terms: Vec<(ExtraQualifier, String)>,
    pub sbo: Option<u32>,
    pub notes: Option<String>,
    pub history: Metadata,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Molecule,
    Reaction,
    Compartment,
    Other,
}

#[derive(Clone, Debug)]
pub struct Element {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub annotation: Annotation,
    pub compartment: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Reaction {
    pub id: String,
    pub reactants: Vec<(String, String)>,
    pub products: Vec<(String, String)>,
    pub reversible: bool,
}

pub struct Review {
    pub model: Annotation,
    pub model_name: Option<String>,
    pub elements: Vec<Element>,
    pub reactions: Vec<Reaction>,
}

impl Review {
    pub fn read(source: &str) -> Result<Self, String> {
        let parsed = antimony::parse(source)
            .into_result()
            .map_err(|d| d.to_string())?;
        Ok(Self::from_module(parsed.main_module()))
    }

    fn from_module(module: &Module) -> Self {
        let annotation = |terms: &[antimony::model::CvTerm],
                          sbo,
                          notes: &Option<String>,
                          history: &Metadata| Annotation {
            terms: terms
                .iter()
                .map(|t| Term {
                    qualifier: t.qualifier,
                    uri: t.resource.clone(),
                })
                .collect(),
            extra_terms: Vec::new(),
            sbo,
            notes: notes.clone(),
            history: history.clone(),
        };
        let mut elements: Vec<_> = module
            .symbols
            .iter()
            .map(|s| Element {
                id: s.name.clone(),
                name: s.display_name.clone().unwrap_or_else(|| s.name.clone()),
                kind: match s.kind {
                    SymbolKind::Species => Kind::Molecule,
                    SymbolKind::Reaction => Kind::Reaction,
                    SymbolKind::Compartment => Kind::Compartment,
                    _ => Kind::Other,
                },
                annotation: annotation(&s.cv_terms, s.sbo_term, &s.notes, &s.metadata),
                compartment: s.compartment.clone(),
            })
            .collect();
        for function in &module.functions {
            if !elements.iter().any(|element| element.id == function.name) {
                elements.push(Element {
                    id: function.name.clone(),
                    name: function.name.clone(),
                    kind: Kind::Other,
                    annotation: Annotation::default(),
                    compartment: None,
                });
            }
        }
        let mut units = unit_metadata(module);
        for unit in &module.units {
            let supplemental = units.remove(&unit.name).unwrap_or_default();
            elements.push(Element {
                id: unit.name.clone(),
                name: unit
                    .display_name
                    .clone()
                    .unwrap_or_else(|| unit.name.clone()),
                kind: Kind::Other,
                annotation: annotation(
                    &unit.cv_terms,
                    supplemental.sbo,
                    &supplemental.notes,
                    &unit.metadata,
                ),
                compartment: None,
            });
        }

        let mut reactions = Vec::new();
        for reaction in &module.reactions {
            let side = |participants: &[antimony::model::Participant]| {
                participants
                    .iter()
                    .map(|p| {
                        (
                            p.species.clone(),
                            p.stoichiometry
                                .as_ref()
                                .map(ToString::to_string)
                                .unwrap_or_default(),
                        )
                    })
                    .collect()
            };
            reactions.push(Reaction {
                id: reaction.name.clone(),
                reactants: side(&reaction.reactants),
                products: side(&reaction.products),
                reversible: reaction.kind == antimony::model::ReactionKind::Reversible,
            });
            if let Some(element) = elements.iter_mut().find(|e| e.id == reaction.name) {
                element.kind = Kind::Reaction;
            } else {
                elements.push(Element {
                    id: reaction.name.clone(),
                    name: reaction.name.clone(),
                    kind: Kind::Reaction,
                    annotation: Annotation::default(),
                    compartment: None,
                });
            }
        }
        let mut review = Self {
            model: annotation(
                &module.cv_terms,
                module.sbo_term,
                &module.notes,
                &module.metadata,
            ),
            model_name: module.name.clone(),
            elements,
            reactions,
        };
        for (subject, qualifier, uris) in hwacha_engine::annotation_terms::in_module(module) {
            let target = match subject {
                None => Some(&mut review.model),
                Some(id) => review
                    .elements
                    .iter_mut()
                    .find(|element| element.id == id)
                    .map(|element| &mut element.annotation),
            };
            if let Some(target) = target {
                for uri in uris {
                    if !target.extra_terms.contains(&(qualifier, uri.clone())) {
                        target.extra_terms.push((qualifier, uri));
                    }
                }
            }
        }
        review
    }

    pub fn annotation(&self, subject: &Subject) -> Option<&Annotation> {
        match subject {
            Subject::Model => Some(&self.model),
            Subject::Element(id) => self
                .elements
                .iter()
                .find(|e| &e.id == id)
                .map(|e| &e.annotation),
        }
    }

    pub fn edit(
        source: &str,
        subject: &Subject,
        update: impl FnOnce(&mut Annotation),
    ) -> Result<String, String> {
        Self::revise(source, |review| {
            let target = match subject {
                Subject::Model => &mut review.model,
                Subject::Element(id) => {
                    &mut review
                        .elements
                        .iter_mut()
                        .find(|e| &e.id == id)
                        .ok_or_else(|| format!("The model has no element named {id}."))?
                        .annotation
                }
            };
            let before = target.clone();
            update(target);
            Ok(before != *target)
        })
    }

    /// Applies a group of changes while rewriting the annotation block only once.
    pub fn revise(
        source: &str,
        update: impl FnOnce(&mut Self) -> Result<bool, String>,
    ) -> Result<String, String> {
        let parsed = antimony::parse(source)
            .into_result()
            .map_err(|d| d.to_string())?;
        let module = parsed.main_module();
        let mut review = Self::from_module(module);
        if update(&mut review)? {
            review.write(source, &parsed)
        } else {
            Ok(source.to_owned())
        }
    }

    fn write(&self, source: &str, document: &Document) -> Result<String, String> {
        let (tokens, _) = tokenize(source);
        let module = document.main_module();
        let (ranges, end) = statement_ranges(source, &tokens, document, self);
        let mut block = String::new();
        let indent = if module.name.is_some() { "  " } else { "" };
        append(&mut block, indent, "model", &self.model, false);
        for element in &self.elements {
            let unit = module.units.iter().any(|u| u.name == element.id);
            append(&mut block, indent, &element.id, &element.annotation, unit);
        }
        if !block.is_empty() && end > 0 && !source[..end].ends_with('\n') {
            block.insert(0, '\n');
        }
        let mut result = source.to_owned();
        let relocated_end = end
            - ranges
                .iter()
                .filter(|r| r.end <= end)
                .map(Range::len)
                .sum::<usize>();
        for range in ranges.into_iter().rev() {
            result.replace_range(range, "");
        }
        result.insert_str(relocated_end, &block);
        antimony::parse(&result)
            .into_result()
            .map_err(|d| d.to_string())?;
        Ok(result)
    }
}

fn append(out: &mut String, indent: &str, subject: &str, annotation: &Annotation, unit: bool) {
    for qualifier in Qualifier::ALL {
        let mut terms = annotation
            .terms
            .iter()
            .filter(|t| t.qualifier == qualifier)
            .peekable();
        if terms.peek().is_some() {
            let keyword = if qualifier == Qualifier::Is {
                "identity"
            } else if qualifier == Qualifier::ModelIs {
                qualifier.keyword()
            } else {
                qualifier.element()
            };
            let values = terms.map(|t| quoted(&t.uri)).collect::<Vec<_>>().join(", ");
            let _ = writeln!(out, "{indent}{subject} {keyword} {values};");
        }
    }
    for (qualifier, uri) in &annotation.extra_terms {
        let _ = writeln!(
            out,
            "{indent}{subject} {} {};",
            qualifier.keyword(),
            quoted(uri)
        );
    }
    if let Some(sbo) = annotation.sbo {
        if unit {
            let _ = writeln!(out, "{indent}{subject} {UNIT_SBO} \"{sbo}\";");
        } else {
            let _ = writeln!(out, "{indent}{subject}.sboTerm = {sbo};");
        }
    }
    let mut field = |key: &str, value: &str| {
        let _ = writeln!(out, "{indent}{subject} {key} {};", quoted(value));
    };
    if let Some(notes) = &annotation.notes {
        field(if unit { UNIT_NOTES } else { "notes" }, notes);
    }
    if let Some(date) = &annotation.history.created {
        field("created", date);
    }
    for date in &annotation.history.modified {
        field("modified", date);
    }
    for creator in &annotation.history.creators {
        let prefix = if creator.index == 0 {
            "creator".into()
        } else {
            format!("creator{}", creator.index)
        };
        for (key, value) in [
            ("name", &creator.name),
            ("givenName", &creator.given_name),
            ("familyName", &creator.family_name),
            ("organization", &creator.organization),
            ("email", &creator.email),
        ] {
            if let Some(value) = value {
                field(&format!("{prefix}.{key}"), value);
            }
        }
    }
}

fn statement_ranges(
    source: &str,
    tokens: &[Token],
    document: &Document,
    review: &Review,
) -> (Vec<Range<usize>>, usize) {
    let mut ranges = Vec::new();
    let module = document.main_module();
    let headers: std::collections::HashSet<_> = document
        .modules
        .iter()
        .filter(|module| module.name.is_some())
        .map(|module| module.span.start.offset)
        .collect();
    let mut main = module.name.is_none();
    let mut in_model_block = false;
    let mut in_function = false;
    let mut end = source.len();
    let mut i = 0;
    while i + 1 < tokens.len() {
        let subject = &tokens[i];
        if i > 0 && !tokens[i - 1].is_terminator() {
            i += 1;
            continue;
        }
        if subject.is_keyword(Keyword::Function) {
            in_function = true;
        } else if subject.is_keyword(Keyword::End) {
            if in_function {
                in_function = false;
            } else if main && in_model_block {
                end = subject.span.start.offset;
                let line = source[..end].rfind('\n').map_or(0, |at| at + 1);
                if source[line..end].trim().is_empty() {
                    end = line;
                }
                in_model_block = false;
            }
        } else if headers.contains(&subject.span.start.offset) {
            if main && module.name.is_none() {
                end = subject.span.start.offset;
            }
            main = module.name.is_some() && subject.span.start == module.span.start;
            in_model_block = true;
        } else if !in_function
            && subject.kind == TokenKind::Identifier
            && ((main
                && (subject.text == "model"
                    || review.elements.iter().any(|e| e.id == subject.text)))
                || module.name.as_deref() == Some(subject.text.as_str()))
        {
            if let Some(last) = annotation_end(tokens, i) {
                let start = subject.span.start.offset;
                let stop = tokens[last].span.end.offset;
                let line_start = source[..start].rfind('\n').map_or(0, |at| at + 1);
                let line_end = source[stop..]
                    .find('\n')
                    .map_or(source.len(), |at| at + stop);
                if source[line_start..start].trim().is_empty()
                    && source[stop..line_end].trim().is_empty()
                {
                    ranges.push(line_start..(line_end + 1).min(source.len()));
                } else {
                    ranges.push(start..stop);
                }
                i = last;
            }
        }
        i += 1;
    }
    (ranges, end)
}

fn annotation_end(tokens: &[Token], start: usize) -> Option<usize> {
    let mut key = start + 1;
    if tokens.get(key)?.kind == TokenKind::Dot {
        key += 1;
    }
    let word = &tokens.get(key)?.text;
    let mut value = key + 1;
    if word == "sboTerm" {
        if tokens.get(value)?.kind != TokenKind::Assign
            || tokens.get(value + 1)?.kind != TokenKind::Number
        {
            return None;
        }
        value += 1;
    } else {
        let base = word.trim_end_matches(|c: char| c.is_ascii_digit());
        let history = match base {
            "creator" => {
                if tokens.get(value)?.kind == TokenKind::Dot
                    && ["name", "givenName", "familyName", "organization", "email"]
                        .contains(&tokens.get(value + 1)?.text.as_str())
                {
                    value += 2;
                }
                true
            }
            "created" | "modified" => true,
            _ => false,
        };
        if !(history
            || matches!(word.as_str(), "notes" | UNIT_NOTES | UNIT_SBO)
            || Qualifier::from_word(word).is_some()
            || ExtraQualifier::from_word(word).is_some())
            || tokens.get(value)?.kind != TokenKind::String
        {
            return None;
        }
        while tokens.get(value + 1)?.kind == TokenKind::Comma {
            let mut following = value + 2;
            while tokens.get(following)?.kind == TokenKind::Newline {
                following += 1;
            }
            if tokens.get(following)?.kind != TokenKind::String {
                break;
            }
            value = following;
        }
    }
    if !tokens.get(value + 1)?.is_terminator() {
        return None;
    }
    Some(value + usize::from(tokens[value + 1].kind == TokenKind::Semicolon))
}

/// Copy populated qualifiers, SBO, and notes onto matching IDs, plus the model's history.
pub fn import_annotations(
    source: &str,
    xml: &str,
) -> Result<(String, Vec<String>, Vec<String>), String> {
    let parsed = antimony::parse(source)
        .into_result()
        .map_err(|d| d.to_string())?;
    let module = parsed.main_module();
    let mut review = Review::from_module(module);
    let document = sbml_io::read(xml)
        .map_err(|d| format!("Not readable SBML: {d:?}"))?
        .document;
    let model = document
        .model
        .as_ref()
        .ok_or("The SBML file has no model.")?;
    let mut converter = super::Conv {
        ns: &document.namespaces,
        names: Default::default(),
        warnings: vec![],
        dropped: Default::default(),
        extra_annotations: vec![],
        bare_modifiers: Default::default(),
    };
    let mut copied = Vec::new();
    let mut changed = false;
    let mut missing = Vec::new();
    let mut copy = |target: &mut Annotation, meta: &sbml_io::Meta, name: &str, is_model: bool| {
        let (terms, history) = converter.annotation(meta, is_model, name);
        let extra = extra_terms(meta, &document.namespaces, is_model);
        let sbo = super::sbo(meta);
        if terms.is_empty()
            && extra.is_empty()
            && sbo.is_none()
            && meta.notes.is_none()
            && history.is_empty()
        {
            return;
        }
        let before = target.clone();
        target
            .terms
            .retain(|t| !terms.iter().any(|term| term.qualifier == t.qualifier));
        target
            .extra_terms
            .retain(|(q, _)| !extra.iter().any(|(incoming, _)| incoming == q));
        target.extra_terms.extend(extra);
        for t in terms {
            let term = Term {
                qualifier: t.qualifier,
                uri: t.resource,
            };
            if !target.terms.contains(&term) {
                target.terms.push(term);
            }
        }
        if sbo.is_some() {
            target.sbo = sbo;
        }
        if let Some(notes) = notes_with_namespaces(meta, &document.namespaces) {
            target.notes = Some(notes);
        }
        if !history.is_empty() {
            target.history = history;
        }
        changed |= *target != before;
        copied.push(name.to_owned());
    };
    copy(&mut review.model, &model.meta, "Model", true);
    let elements = model
        .species
        .iter()
        .map(|s| (s.id.as_str(), &s.meta, Kind::Molecule))
        .chain(
            model
                .reactions
                .iter()
                .map(|s| (s.id.as_str(), &s.meta, Kind::Reaction)),
        )
        .chain(
            model
                .compartments
                .iter()
                .map(|s| (s.id.as_str(), &s.meta, Kind::Compartment)),
        )
        .chain(
            model
                .parameters
                .iter()
                .map(|s| (s.id.as_str(), &s.meta, Kind::Other)),
        )
        .chain(
            model
                .unit_definitions
                .iter()
                .map(|s| (s.id.as_str(), &s.meta, Kind::Other)),
        )
        .chain(
            model
                .function_definitions
                .iter()
                .map(|s| (s.id.as_str(), &s.meta, Kind::Other)),
        )
        .chain(
            model
                .events
                .iter()
                .filter_map(|s| Some((s.id.as_deref()?, &s.meta, Kind::Other))),
        );
    for (id, meta, kind) in elements {
        match review
            .elements
            .iter_mut()
            .find(|e| e.id == id && e.kind == kind)
        {
            Some(element) => copy(&mut element.annotation, meta, id, false),
            None => missing.push(id.to_owned()),
        }
    }
    let result = if changed {
        review.write(source, &parsed)?
    } else {
        source.to_owned()
    };
    // objects with no Antimony name: kinetic laws, species references, rules, event parts, units (#66)
    let (result, nested, absent) = super::nested::merge(&result, xml);
    copied.extend(nested);
    missing.extend(absent);
    Ok((result, copied, missing))
}

/// Notes move outside the SBML document when stored in Antimony, so retain
/// prefix declarations the SBML reader could leave on the original root.
pub(crate) fn notes_with_namespaces(
    meta: &sbml_io::Meta,
    ns: &[(Option<String>, String)],
) -> Option<String> {
    let notes = meta.notes.as_deref()?.trim();
    (!notes.is_empty()).then(|| with_namespaces(notes, ns))
}

/// `xml` (notes or annotation content) with the prefix declarations it uses from the document root `ns`
/// added to each top-level element, so it stays valid outside its document.
pub(crate) fn with_namespaces(notes: &str, ns: &[(Option<String>, String)]) -> String {
    fn declaration(prefix: &str, uri: &str) -> String {
        let uri = uri
            .replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;");
        format!(" xmlns:{prefix}=\"{uri}\"")
    }

    let prefixes: std::collections::HashMap<_, _> = ns
        .iter()
        .filter_map(|(prefix, uri)| {
            let prefix = prefix.as_deref()?;
            notes
                .contains(&format!("{prefix}:"))
                .then(|| (prefix, declaration(prefix, uri)))
        })
        .collect();
    if prefixes.is_empty() {
        return notes.to_owned();
    }
    let declarations: String = prefixes.values().map(String::as_str).collect();
    let wrapped = format!("<notes{declarations}>{notes}</notes>");
    let Ok(parsed) = roxmltree::Document::parse(&wrapped) else {
        return notes.to_owned();
    };
    let mut output = notes.to_owned();
    let offset = "<notes>".len() + declarations.len();
    for node in parsed
        .root_element()
        .children()
        .filter(|n| n.is_element())
        .rev()
    {
        let range = node.range();
        let raw = &wrapped[range.clone()];
        let name_end = raw
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .unwrap();
        let mut standalone = raw.to_owned();
        while let Err(roxmltree::Error::UnknownNamespace(prefix, _)) =
            roxmltree::Document::parse(&standalone)
        {
            let Some(declaration) = prefixes.get(prefix.as_str()) else {
                break;
            };
            standalone.insert_str(name_end, declaration);
        }
        if standalone != raw {
            output.replace_range(range.start - offset..range.end - offset, &standalone);
        }
    }
    output
}

fn extra_terms(
    meta: &sbml_io::Meta,
    namespaces: &[(Option<String>, String)],
    model: bool,
) -> Vec<(ExtraQualifier, String)> {
    meta.annotation
        .as_deref()
        .into_iter()
        .flat_map(|xml| sbml_io::miriam::read_annotation(xml, namespaces).terms)
        .filter_map(|term| {
            let qualifier = ExtraQualifier::from_xml(term.model, &term.qualifier, model)?;
            Some(term.resources.into_iter().map(move |uri| (qualifier, uri)))
        })
        .flatten()
        .collect()
}

/// Write supplemental qualifiers from File Import alongside the native annotations.
pub(crate) fn extra_statements<'a>(
    subject: &'a str,
    meta: &sbml_io::Meta,
    namespaces: &[(Option<String>, String)],
    is_model: bool,
) -> impl Iterator<Item = antimony::model::RawSection> + 'a {
    extra_terms(meta, namespaces, is_model)
        .into_iter()
        .map(move |(qualifier, uri)| antimony::model::RawSection {
            kind: antimony::model::RawKind::Annotation,
            text: format!("{subject} {} {};", qualifier.keyword(), quoted(&uri)),
            span: Default::default(),
        })
}
