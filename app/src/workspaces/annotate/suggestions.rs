use std::collections::HashMap;
use std::sync::OnceLock;

use annot_engine::{Candidate, Confidence, Role};
use annot_model::Resolution;
use hwacha_sbml_import::annotations::{Annotation, Qualifier};
use kpack::{Pack, Target};

const REJECTION: &str = "// @hwacha-annotation-rejected ";

pub fn pack() -> Result<&'static Pack, String> {
    static PACK: OnceLock<Result<Pack, String>> = OnceLock::new();
    PACK.get_or_init(|| {
        kpack::decode(include_bytes!("../../../assets/annotate/kpack.bin"))
            .map_err(|error| error.to_string())
    })
    .as_ref()
    .map_err(Clone::clone)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Pack(Target),
    Compartment(u16),
}

#[derive(Default)]
pub struct RowSuggestions {
    pub choices: Vec<Choice>,
    pub identified: Vec<Choice>,
    pub rejected: Vec<Choice>,
    pub confidence: Option<Confidence>,
    identities: Vec<String>,
    evidence: Vec<Candidate>,
}

impl RowSuggestions {
    pub fn evidence(&self, choice: Choice) -> impl Iterator<Item = &str> {
        self.evidence
            .iter()
            .filter_map(move |candidate| {
                (choice == Choice::Pack(candidate.target)).then_some(&candidate.evidence)
            })
            .flatten()
            .map(|evidence| evidence.note.as_str())
    }

    fn set_candidates(&mut self, candidates: Vec<Candidate>) {
        self.confidence = annot_engine::confidence(&candidates);
        self.choices = candidates
            .iter()
            .map(|candidate| Choice::Pack(candidate.target))
            .collect();
        self.evidence = candidates;
    }
}

#[derive(Default)]
pub struct Suggestions {
    rows: HashMap<String, RowSuggestions>,
    model: annot_engine::Model,
}

impl Suggestions {
    pub fn read(source: &str) -> Result<Self, String> {
        let pack = pack()?;
        let workspace = annot_model::load_antimony(source).map_err(|error| error.to_string())?;
        let mut model = workspace.engine_model();
        let mut rows: HashMap<String, RowSuggestions> = HashMap::new();
        let rejected: HashMap<&str, Vec<&str>> = source.lines().filter_map(parse_rejection).fold(
            HashMap::<_, Vec<_>>::new(),
            |mut by_id, (id, key)| {
                by_id.entry(id).or_default().push(key);
                by_id
            },
        );
        for (i, species) in model.species.iter_mut().enumerate() {
            let row = rows.entry(species.id.clone()).or_default();
            let terms = workspace.identity_uris(annot_model::Element::Species(i));
            if let Resolution::Known { targets, .. } = annot_model::resolve(pack, &terms, false) {
                if let [Target::Entity(id)] = targets.as_slice() {
                    species.known = Some(*id);
                }
                row.identified = targets.into_iter().map(Choice::Pack).collect();
            }
            row.identities = terms;
            for key in rejected.get(species.id.as_str()).into_iter().flatten() {
                for (target, _) in pack.find_resource(key) {
                    let choice = Choice::Pack(target);
                    if let Target::Entity(id) = target
                        && choice.key(pack).as_deref() == Some(key)
                    {
                        species.rejected.push(id);
                        row.rejected.push(choice);
                    }
                }
            }
        }
        for (i, reaction) in model.reactions.iter_mut().enumerate() {
            let row = rows.entry(reaction.id.clone()).or_default();
            let terms = workspace.identity_uris(annot_model::Element::Reaction(i));
            if let Resolution::Known { mut targets, .. } = annot_model::resolve(pack, &terms, true)
            {
                targets.sort_by_key(|target| {
                    let uri = Choice::Pack(*target).key(pack).unwrap_or_default();
                    (uri.len(), uri)
                });
                if let Some(Target::Reaction(id)) = targets.first() {
                    reaction.known = Some(*id);
                }
                row.identified = targets.into_iter().map(Choice::Pack).collect();
            }
            for key in rejected.get(reaction.id.as_str()).into_iter().flatten() {
                for (target, _) in pack.find_resource(key) {
                    let choice = Choice::Pack(target);
                    if let Target::Reaction(id) = target
                        && choice.key(pack).as_deref() == Some(key)
                    {
                        reaction.rejected.push(id);
                        row.rejected.push(choice);
                    }
                }
            }
        }
        let ranked = annot_engine::annotate(pack, &model);
        for (species, candidates) in model.species.iter().zip(ranked.species) {
            rows.get_mut(&species.id)
                .unwrap()
                .set_candidates(candidates);
        }
        for (reaction, candidates) in model.reactions.iter().zip(ranked.reactions) {
            rows.get_mut(&reaction.id)
                .unwrap()
                .set_candidates(candidates);
        }
        for (i, compartment) in model.compartments.iter().enumerate() {
            let row = rows.entry(compartment.id.clone()).or_default();
            let terms = workspace.identity_uris(annot_model::Element::Compartment(i));
            let names = [Some(compartment.id.as_str()), compartment.name.as_deref()]
                .into_iter()
                .flatten()
                .map(kpack::normalize_name)
                .filter(|name| !name.is_empty())
                .collect::<Vec<_>>();
            let mut best = None;
            for (index, def) in pack.compartments.iter().enumerate() {
                let Some(go) = def.go else { continue };
                let choice = Choice::Compartment(index as u16);
                let uri = annot_model::uri("go", pack.str(go));
                if terms
                    .iter()
                    .any(|term| kpack::split_resource(term) == kpack::split_resource(&uri))
                {
                    row.identified.push(choice);
                }
                if rejected
                    .get(compartment.id.as_str())
                    .is_some_and(|keys| keys.contains(&uri.as_str()))
                {
                    row.rejected.push(choice);
                    continue;
                }
                let primary = [def.code, def.label].map(|id| kpack::normalize_name(pack.str(id)));
                let level = if names.iter().any(|name| primary.contains(name)) {
                    Confidence::Likely
                } else if def
                    .synonyms
                    .iter()
                    .any(|id| names.contains(&kpack::normalize_name(pack.str(*id))))
                {
                    Confidence::Uncertain
                } else {
                    continue;
                };
                if best.is_none_or(|(_, previous)| {
                    previous == Confidence::Uncertain && level == Confidence::Likely
                }) {
                    best = Some((choice, level));
                }
            }
            if let Some((choice, level)) = best {
                row.choices.push(choice);
                row.confidence = Some(level);
            }
        }
        for row in rows.values_mut() {
            let mut seen = Vec::new();
            row.rejected.retain(|item| {
                if seen.contains(item) {
                    return false;
                }
                seen.push(*item);
                true
            });
        }
        Ok(Self { rows, model })
    }

    pub fn row(&self, id: &str) -> &RowSuggestions {
        static EMPTY: OnceLock<RowSuggestions> = OnceLock::new();
        self.rows
            .get(id)
            .unwrap_or_else(|| EMPTY.get_or_init(RowSuggestions::default))
    }

    pub fn participants(&self, id: &str, pack: &Pack) -> Vec<annot_online::Participant> {
        let Some(reaction) = self
            .model
            .reactions
            .iter()
            .find(|reaction| reaction.id == id)
        else {
            return Vec::new();
        };
        reaction
            .participants
            .iter()
            .filter(|p| p.role != Role::Modifier)
            .map(|p| {
                let species = &self.model.species[p.species];
                let row = self.row(&species.id);
                let choice = row.identified.first().or_else(|| row.choices.first());
                let mut chebi: Vec<_> = row
                    .identified
                    .iter()
                    .filter_map(|choice| match choice {
                        Choice::Pack(Target::Entity(id)) => Some(*id),
                        _ => None,
                    })
                    .flat_map(|id| pack.entity_xrefs(id, "chebi"))
                    .filter(|xref| xref.scope == kpack::XrefScope::Exact && !xref.secondary)
                    .map(|xref| pack.str(xref.id).to_owned())
                    .collect();
                chebi.extend(row.identities.iter().filter_map(|uri| {
                    let (prefix, id) = kpack::split_resource(uri)?;
                    prefix.eq_ignore_ascii_case("chebi").then(|| {
                        if id.starts_with("CHEBI:") {
                            id
                        } else {
                            format!("CHEBI:{id}")
                        }
                    })
                }));
                chebi.sort();
                chebi.dedup();
                annot_online::Participant {
                    name: species
                        .name
                        .clone()
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or_else(|| annot_online::query_from_id(&species.id)),
                    label: choice.map(|choice| choice.label(pack).to_owned()),
                    chebi,
                    product: p.role == Role::Product,
                    currency: matches!(choice, Some(Choice::Pack(Target::Entity(id)))
                    if pack.entity(*id).flags.contains(kpack::EntityFlags::CURRENCY)),
                }
            })
            .collect()
    }
}

fn parse_rejection(line: &str) -> Option<(&str, &str)> {
    line.trim().strip_prefix(REJECTION)?.split_once(' ')
}

pub fn set_rejected(source: &str, id: &str, key: &str, reject: bool) -> String {
    let mut text: String = source
        .split_inclusive('\n')
        .filter(|line| parse_rejection(line) != Some((id, key)))
        .collect();
    if reject {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!("{REJECTION}{id} {key}\n"));
    }
    text
}

impl Choice {
    pub fn label(self, pack: &Pack) -> &str {
        pack.str(match self {
            Self::Pack(Target::Entity(id)) => pack.entity(id).label,
            Self::Pack(Target::Reaction(id)) => pack.reaction(id).label,
            Self::Compartment(id) => pack.compartments[id as usize].label,
        })
    }

    pub fn synonyms(self, pack: &Pack) -> impl Iterator<Item = &str> {
        match self {
            Self::Pack(Target::Entity(id)) => &pack.entity(id).synonyms,
            Self::Pack(Target::Reaction(id)) => &pack.reaction(id).synonyms,
            Self::Compartment(id) => &pack.compartments[id as usize].synonyms,
        }
        .iter()
        .map(|id| pack.str(*id))
    }

    pub fn uris(self, pack: &Pack) -> Vec<String> {
        match self {
            Self::Pack(target) => annot_model::uris_for(pack, target),
            Self::Compartment(id) => pack.compartments[id as usize]
                .go
                .map(|go| annot_model::uri("go", pack.str(go)))
                .into_iter()
                .collect(),
        }
    }

    pub fn key(self, pack: &Pack) -> Option<String> {
        let bigg = match self {
            Self::Pack(Target::Entity(id)) => pack
                .entity_xrefs(id, "bigg.metabolite")
                .next()
                .map(|xref| ("bigg.metabolite", xref)),
            Self::Pack(Target::Reaction(id)) => pack
                .reaction(id)
                .xrefs
                .iter()
                .find(|xref| pack.namespace_prefix(xref.ns) == "bigg.reaction")
                .map(|xref| ("bigg.reaction", xref)),
            Self::Compartment(_) => None,
        };
        bigg.map(|(prefix, xref)| annot_model::uri(prefix, pack.str(xref.id)))
            .or_else(|| self.uris(pack).into_iter().next())
    }

    pub fn accept(self, pack: &Pack, annotation: &mut Annotation) {
        let replace = |uri: &str| {
            !pack.find_resource(uri).is_empty()
                || matches!(self, Self::Compartment(_))
                    && kpack::split_resource(uri)
                        .is_some_and(|(prefix, _)| prefix.eq_ignore_ascii_case("go"))
        };
        annotation.terms.retain(|term| {
            !matches!(term.qualifier, Qualifier::Is | Qualifier::IsVersionOf) || !replace(&term.uri)
        });
        for uri in self.uris(pack) {
            super::add_term(annotation, Qualifier::Is, uri);
        }
        annotation.sbo.get_or_insert(match self {
            Self::Pack(target) => annot_model::sbo_for(pack, target),
            Self::Compartment(_) => annot_online::Db::Go.sbo(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hwacha_sbml_import::annotations::{Kind, Review};

    const GLYCOLYSIS: &str = include_str!(
        "../../../../engine/features/sbmlimport/tests/fixtures/pathwayannotator-glycolysis.ant"
    );

    #[test]
    fn glycolysis_matches_pathwayannotator_and_propagates_confirmed_reactions() {
        let original = Suggestions::read(GLYCOLYSIS).unwrap();
        let pack = pack().unwrap();
        // Expected rankings from the upstream Session on the same pack and model.
        for (id, label, confidence) in [
            ("Glc_ext", "D-glucose", Confidence::Likely),
            ("GLC", "D-glucose", Confidence::High),
            ("ATP", "ATP", Confidence::High),
            ("ADP", "ADP", Confidence::High),
            ("G6P", "alpha-D-glucose 6-phosphate", Confidence::Likely),
            ("X2", "beta-D-fructose 6-phosphate", Confidence::Likely),
            ("FBP", "beta-D-fructose 1,6-bisphosphate", Confidence::High),
            ("DHAP", "glycerone phosphate", Confidence::High),
            ("GAP", "glyceraldehyde 3-phosphate", Confidence::High),
            ("NAD", "NAD", Confidence::High),
            ("NADH", "NADH", Confidence::High),
            ("Pi", "phosphate", Confidence::High),
            ("BPG", "3-phospho-D-glyceroyl phosphate", Confidence::High),
            ("s9", "3-phospho-D-glycerate", Confidence::Uncertain),
            ("vGLT", "glucose transport (uniport)", Confidence::Likely),
            ("vHK", "hexokinase (D-glucose:ATP)", Confidence::Likely),
            (
                "vPGI",
                "alpha-D-Glucose 6-phosphate ketol-isomerase",
                Confidence::Likely,
            ),
            ("vPFK", "phosphofructokinase", Confidence::Likely),
            ("vALD", "fructose-bisphosphate aldolase", Confidence::Likely),
            ("vTPI", "triose-phosphate isomerase", Confidence::Likely),
            (
                "vGAPDH",
                "glyceraldehyde-3-phosphate dehydrogenase",
                Confidence::Likely,
            ),
            ("vPGK", "phosphoglycerate kinase", Confidence::Likely),
        ] {
            let row = original.row(id);
            assert_eq!(row.confidence, Some(confidence), "{id}");
            assert_eq!(row.choices[0].label(pack), label, "{id}");
        }

        let changed = Review::revise(GLYCOLYSIS, |review| {
            for element in &mut review.elements {
                let row = original.row(&element.id);
                if element.kind == Kind::Molecule && row.confidence == Some(Confidence::High)
                    || element.id == "vPGK"
                {
                    row.choices[0].accept(pack, &mut element.annotation);
                }
            }
            Ok(true)
        })
        .unwrap();
        let confirmed = Suggestions::read(&changed).unwrap();
        assert_eq!(confirmed.row("s9").confidence, Some(Confidence::High));
        assert_eq!(
            confirmed.row("s9").choices[0].label(pack),
            "3-phospho-D-glycerate"
        );
    }
}
