//! Antimony retains unknown annotation statements as raw sections. Hwacha
//! interprets these spellings for standard MIRIAM qualifiers the parser lacks.
use antimony::lexer::{tokenize, Token, TokenKind};
use antimony::model::{Module, RawKind};

pub const UNIT_NOTES: &str = "hwachaUnitNotes";
pub const UNIT_SBO: &str = "hwachaUnitSboTerm";

#[derive(Default)]
pub struct UnitMetadata {
    pub notes: Option<String>,
    pub sbo: Option<u32>,
}

/// Antimony's unit definition has CV terms but no fields for notes or SBO.
pub fn unit_metadata(module: &Module) -> std::collections::HashMap<String, UnitMetadata> {
    let mut result = std::collections::HashMap::<_, UnitMetadata>::new();
    for section in module
        .unparsed_sections
        .iter()
        .filter(|s| s.kind == RawKind::Annotation)
    {
        let (tokens, _) = tokenize(&section.text);
        let [id, key, value, ..] = tokens.as_slice() else {
            continue;
        };
        if value.kind != TokenKind::String || !module.units.iter().any(|u| u.name == id.text) {
            continue;
        }
        match key.text.as_str() {
            UNIT_NOTES => {
                result.entry(id.text.clone()).or_default().notes = Some(value.text.clone())
            }
            UNIT_SBO => {
                if let Ok(term) = value.text.parse() {
                    result.entry(id.text.clone()).or_default().sbo = Some(term);
                }
            }
            _ => {}
        }
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtraQualifier {
    BiologicalDescription,
    ModelIdentity,
    ModelDescription,
    ModelOrigin,
    IsInstanceOf,
    HasInstance,
}

impl ExtraQualifier {
    pub const ALL: [Self; 6] = [
        Self::BiologicalDescription,
        Self::ModelIdentity,
        Self::ModelDescription,
        Self::ModelOrigin,
        Self::IsInstanceOf,
        Self::HasInstance,
    ];

    pub fn keyword(self) -> &'static str {
        match self {
            Self::BiologicalDescription => "biological_entity_isDescribedBy",
            Self::ModelIdentity => "bqmodel_is",
            Self::ModelDescription => "bqmodel_isDescribedBy",
            Self::ModelOrigin => "bqmodel_isDerivedFrom",
            Self::IsInstanceOf => "isInstanceOf",
            Self::HasInstance => "hasInstance",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|q| q.keyword() == word)
    }

    pub fn xml(self) -> (bool, &'static str) {
        match self {
            Self::BiologicalDescription => (false, "isDescribedBy"),
            Self::ModelIdentity => (true, "is"),
            Self::ModelDescription => (true, "isDescribedBy"),
            Self::ModelOrigin => (true, "isDerivedFrom"),
            Self::IsInstanceOf => (true, "isInstanceOf"),
            Self::HasInstance => (true, "hasInstance"),
        }
    }

    pub fn from_xml(model_qualifier: bool, name: &str, model_subject: bool) -> Option<Self> {
        Self::ALL
            .into_iter()
            .filter(|qualifier| match qualifier {
                Self::BiologicalDescription => model_subject,
                Self::ModelIdentity | Self::ModelDescription | Self::ModelOrigin => !model_subject,
                _ => true,
            })
            .find(|qualifier| qualifier.xml() == (model_qualifier, name))
    }
}

/// A subject and the extra qualifier resources specified in the main model.
pub fn in_module(
    module: &Module,
) -> impl Iterator<Item = (Option<String>, ExtraQualifier, Vec<String>)> + '_ {
    module.unparsed_sections.iter().filter_map(move |section| {
        if section.kind != RawKind::Annotation {
            return None;
        }
        let (tokens, _) = tokenize(&section.text);
        let mut tokens = tokens.into_iter().filter(|t| t.kind != TokenKind::Newline);
        let subject = tokens.next()?.text;
        let key = tokens.next()?;
        let key = if key.kind == TokenKind::Dot {
            tokens.next()?
        } else {
            key
        };
        let qualifier = ExtraQualifier::from_word(&key.text)?;
        let resources = tokens
            .filter(|t: &Token| t.kind == TokenKind::String)
            .map(|t| t.text)
            .collect::<Vec<_>>();
        let subject =
            (subject != "model" && module.name.as_deref() != Some(&subject)).then_some(subject);
        Some((subject, qualifier, resources))
    })
}

pub fn from_antimony(source: &str) -> Vec<(Option<String>, ExtraQualifier, Vec<String>)> {
    if !ExtraQualifier::ALL
        .iter()
        .any(|q| source.contains(q.keyword()))
    {
        return Vec::new();
    }
    let parsed = antimony::parse(source);
    in_module(parsed.document.main_module()).collect()
}

pub fn units_from_antimony(source: &str) -> std::collections::HashMap<String, UnitMetadata> {
    if !source.contains(UNIT_NOTES) && !source.contains(UNIT_SBO) {
        return Default::default();
    }
    let parsed = antimony::parse(source);
    unit_metadata(parsed.document.main_module())
}

/// RoadRunner supplies SBO terms for some implicit elements. Only explicitly
/// annotated subjects in the source need a new standalone SBO metaid.
pub fn explicit_sbo(source: &str) -> (bool, std::collections::HashSet<String>) {
    if !source.contains("sboTerm") {
        return (false, Default::default());
    }
    let parsed = antimony::parse(source);
    let module = antimony::flatten::flatten(&parsed.document);
    (
        module.sbo_term.is_some(),
        module
            .symbols
            .into_iter()
            .filter(|symbol| symbol.sbo_term.is_some())
            .map(|symbol| symbol.name)
            .collect(),
    )
}
