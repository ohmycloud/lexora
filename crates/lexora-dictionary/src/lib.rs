//! Validated dictionary packages and deterministic search, without platform dependencies.

use std::collections::{BTreeMap, HashMap, HashSet};

use lexora_domain::{DictionaryPackage, DictionarySource, Lexeme, MatchKind, SearchHit};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;

/// An invalid import is rejected before it can replace an installed dictionary.
#[derive(Debug, Error)]
pub enum PackageError {
    /// The input was not a well-formed package document.
    #[error("invalid dictionary json: {0}")]
    Json(#[from] serde_json::Error),
    /// A package invariant failed before installation.
    #[error("invalid dictionary package: {0}")]
    Invalid(String),
}

/// Unicode compatibility normalization for English headwords and bilingual search text.
#[must_use]
pub fn normalize(query: &str) -> String {
    query
        .trim()
        .nfkc()
        .flat_map(char::to_lowercase)
        .map(|c| if c == '’' { '\'' } else { c })
        .collect()
}

/// Folds traditional characters for bilingual search, leaving displayed source text unchanged.
/// Uses OpenCC 1.1.9's Apache-2.0 character table; this is not phrase translation.
#[must_use]
pub fn normalize_translation(query: &str) -> String {
    static CHARACTERS: std::sync::OnceLock<HashMap<char, char>> = std::sync::OnceLock::new();
    let characters = CHARACTERS.get_or_init(|| {
        include_str!("../../../data/opencc/TSCharacters.txt")
            .lines()
            .filter_map(|line| {
                let (from, to) = line.split_once('\t')?;
                Some((from.chars().next()?, to.chars().next()?))
            })
            .collect()
    });
    normalize(query)
        .chars()
        .map(|c| characters.get(&c).copied().unwrap_or(c))
        .collect()
}

/// Checks provenance before a package or stream can be installed.
///
/// # Errors
/// Rejects missing attribution, namespace, version or license.
pub fn validate_source(source: &DictionarySource) -> Result<(), PackageError> {
    if [
        &source.id,
        &source.name,
        &source.version,
        &source.license,
        &source.attribution,
    ]
    .iter()
    .any(|v| v.trim().is_empty())
    {
        return Err(PackageError::Invalid(
            "source metadata is incomplete".into(),
        ));
    }
    Ok(())
}

/// Checks one entry without retaining the entire source dataset in memory.
///
/// # Errors
/// Rejects incomplete meanings, unknown sources and unattributed recordings.
pub fn validate_entry(entry: &Lexeme, source: &DictionarySource) -> Result<(), PackageError> {
    let invalid = |message: &str| PackageError::Invalid(message.to_owned());
    if entry.id.trim().is_empty()
        || normalize(&entry.headword).is_empty()
        || entry.language.trim().is_empty()
        || entry.source_id != source.id
        || entry.senses.is_empty()
    {
        return Err(invalid("entry is incomplete or has an unknown source"));
    }
    let mut ids = HashSet::new();
    for sense in &entry.senses {
        if sense.id.trim().is_empty()
            || sense.part_of_speech.trim().is_empty()
            || (sense.definition_en.trim().is_empty() && sense.definition_zh.trim().is_empty())
            || !ids.insert(&sense.id)
        {
            return Err(invalid("sense is incomplete or has a duplicate id"));
        }
        if sense
            .examples
            .iter()
            .any(|e| e.en.trim().is_empty() && e.zh.trim().is_empty())
        {
            return Err(invalid("example contains no text"));
        }
    }
    if entry
        .pronunciations
        .iter()
        .any(|p| p.url.is_empty() || p.license.is_empty() || p.attribution.is_empty())
    {
        return Err(invalid("recording is missing provenance"));
    }
    Ok(())
}

/// A validated package that can be queried in native or browser applications.
#[derive(Debug, Clone)]
pub struct Dictionary {
    package: DictionaryPackage,
    ids: HashMap<String, usize>,
    headwords: BTreeMap<String, usize>,
    forms: HashMap<String, Vec<usize>>,
    translations: HashMap<char, Vec<usize>>,
    spelling: HashMap<String, Vec<usize>>,
}

impl Dictionary {
    /// Parses and validates a package, retaining each entry's provenance.
    ///
    /// # Errors
    /// Rejects malformed JSON, unsupported schemas, missing content and duplicate identifiers.
    pub fn from_json(json: &str) -> Result<Self, PackageError> {
        let package: DictionaryPackage = serde_json::from_str(json)?;
        Self::from_package(package)
    }

    /// Validates a deserialized package before installation or indexing.
    ///
    /// # Errors
    /// Rejects unknown schemas, duplicate IDs and incomplete or incorrectly attributed entries.
    pub fn from_package(package: DictionaryPackage) -> Result<Self, PackageError> {
        let invalid = |message: &str| PackageError::Invalid(message.to_owned());
        if package.schema_version != 1 {
            return Err(invalid("only schema version 1 is supported"));
        }
        validate_source(&package.source)?;
        let mut source_ids = HashSet::from([package.source.id.as_str()]);
        for source in &package.additional_sources {
            validate_source(source)?;
            if !source_ids.insert(source.id.as_str()) {
                return Err(invalid("duplicate source ID"));
            }
        }
        if package.entries.is_empty() {
            return Err(invalid("package contains no entries"));
        }
        let mut lexeme_ids = HashSet::new();
        let mut sense_ids = HashSet::new();
        let mut headwords = HashSet::new();
        for entry in &package.entries {
            let source = std::iter::once(&package.source)
                .chain(&package.additional_sources)
                .find(|source| source.id == entry.source_id)
                .ok_or_else(|| invalid("entry has an unknown source"))?;
            validate_entry(entry, source)?;
            if !lexeme_ids.insert(&entry.id)
                || !headwords.insert((entry.language.as_str(), normalize(&entry.headword)))
            {
                return Err(invalid("duplicate entry id or headword"));
            }
            for sense in &entry.senses {
                if !sense_ids.insert(&sense.id) {
                    return Err(invalid("sense is incomplete or has a duplicate id"));
                }
            }
        }
        let mut dictionary = Self {
            package,
            ids: HashMap::new(),
            headwords: BTreeMap::new(),
            forms: HashMap::new(),
            translations: HashMap::new(),
            spelling: HashMap::new(),
        };
        for (i, entry) in dictionary.package.entries.iter().enumerate() {
            dictionary.ids.insert(entry.id.clone(), i);
            let normalized = normalize(&entry.headword);
            dictionary.headwords.insert(normalized.clone(), i);
            for form in &entry.forms {
                dictionary.forms.entry(normalize(form)).or_default().push(i);
            }
            let characters: HashSet<_> = entry
                .senses
                .iter()
                .flat_map(|s| {
                    normalize_translation(&s.definition_zh)
                        .chars()
                        .collect::<Vec<_>>()
                })
                .collect();
            for c in characters {
                dictionary.translations.entry(c).or_default().push(i);
            }
            for gram in bigrams(&normalized) {
                dictionary.spelling.entry(gram).or_default().push(i);
            }
        }
        Ok(dictionary)
    }

    /// Loads the small original fixture shipped with this technical preview.
    ///
    /// # Errors
    /// Returns an error if the bundled fixture fails validation.
    pub fn demo() -> Result<Self, PackageError> {
        Self::from_json(include_str!("../../../data/demo.json"))
    }

    /// Validated 2,000-word open dictionary shipped for offline first launch.
    ///
    /// # Errors
    /// Rejects a damaged or incorrectly attributed bundled package.
    pub fn bundled() -> Result<Self, PackageError> {
        Self::from_json(include_str!("../../../data/starter.json"))
    }

    /// The validated import package, including source and license metadata.
    #[must_use]
    pub fn package(&self) -> &DictionaryPackage {
        &self.package
    }

    /// Resolves attribution for an entry without assigning it to the primary source.
    #[must_use]
    pub fn source_for(&self, id: &str) -> Option<&DictionarySource> {
        std::iter::once(&self.package.source)
            .chain(&self.package.additional_sources)
            .find(|source| source.id == id)
    }

    /// Resolves a stable lexeme ID without changing the query or guessing a meaning.
    #[must_use]
    pub fn entry(&self, id: &str) -> Option<&Lexeme> {
        self.ids.get(id).map(|i| &self.package.entries[*i])
    }

    /// Searches exact forms, inflections, prefixes and translations before spelling suggestions.
    /// Empty queries show the package's editorial ordering; results are bounded to 50 entries.
    #[must_use]
    pub fn search(&self, query: &str, limit: usize) -> Vec<SearchHit> {
        let query = normalize(query);
        let limit = limit.min(50);
        if limit == 0 || query.chars().count() > 256 {
            return Vec::new();
        }
        let mut ranked: BTreeMap<usize, (usize, MatchKind)> = BTreeMap::new();
        if query.is_empty() {
            for i in 0..self.package.entries.len().min(limit) {
                ranked.insert(i, (2, MatchKind::Prefix));
            }
        } else {
            if let Some(i) = self.headwords.get(&query) {
                ranked.insert(*i, (0, MatchKind::Exact));
            }
            if let Some(indices) = self.forms.get(&query) {
                for i in indices {
                    ranked.entry(*i).or_insert((1, MatchKind::Inflection));
                }
            }
            for (word, i) in self.headwords.range(query.clone()..) {
                if !word.starts_with(&query) {
                    break;
                }
                ranked.entry(*i).or_insert((2, MatchKind::Prefix));
                if ranked.len() >= 50 {
                    break;
                }
            }
            if ranked.is_empty() {
                let translated_query = normalize_translation(&query);
                let candidates = translated_query
                    .chars()
                    .filter_map(|c| self.translations.get(&c))
                    .min_by_key(|v| v.len());
                if let Some(candidates) = candidates {
                    for i in candidates {
                        if self.package.entries[*i].senses.iter().any(|s| {
                            normalize_translation(&s.definition_zh).contains(&translated_query)
                        }) {
                            ranked.insert(*i, (3, MatchKind::Translation));
                            if ranked.len() >= 50 {
                                break;
                            }
                        }
                    }
                }
            }
            if ranked.is_empty() && (3..=80).contains(&query.chars().count()) {
                let mut scores: HashMap<usize, usize> = HashMap::new();
                for gram in bigrams(&query) {
                    if let Some(indices) = self.spelling.get(&gram) {
                        for i in indices {
                            *scores.entry(*i).or_default() += 1;
                        }
                    }
                }
                let mut candidates = scores.into_iter().collect::<Vec<_>>();
                candidates.sort_by_key(|(i, n)| (std::cmp::Reverse(*n), *i));
                for (i, _) in candidates.into_iter().take(256) {
                    let distance =
                        strsim::levenshtein(&query, &normalize(&self.package.entries[i].headword));
                    if distance <= 2 {
                        ranked.insert(i, (4 + distance, MatchKind::Suggestion));
                    }
                }
            }
        }
        let mut ranked = ranked.into_iter().collect::<Vec<_>>();
        if !query.is_empty() {
            ranked.sort_by(|(a, (ar, _)), (b, (br, _))| {
                (ar, &self.package.entries[*a].headword)
                    .cmp(&(br, &self.package.entries[*b].headword))
            });
        }
        ranked
            .into_iter()
            .take(limit)
            .map(|(i, (_, kind))| {
                let entry = &self.package.entries[i];
                let sense = &entry.senses[0];
                SearchHit {
                    lexeme_id: entry.id.clone(),
                    headword: entry.headword.clone(),
                    summary: if sense.definition_zh.is_empty() {
                        sense.definition_en.clone()
                    } else {
                        sense.definition_zh.clone()
                    },
                    kind,
                }
            })
            .collect()
    }
}

fn bigrams(text: &str) -> HashSet<String> {
    text.chars()
        .collect::<Vec<_>>()
        .windows(2)
        .map(|pair| pair.iter().collect())
        .collect()
}

/// Adds individually verified recordings, preserving their independent license and artist credit.
pub fn attach_recordings(entry: &mut Lexeme) {
    static RECORDINGS: std::sync::OnceLock<HashMap<String, Vec<lexora_domain::Pronunciation>>> =
        std::sync::OnceLock::new();
    let recordings = RECORDINGS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../data/pronunciations.json"))
            .expect("bundled pronunciation manifest is valid")
    });
    if let Some(verified) = recordings.get(&normalize(&entry.headword)) {
        entry.pronunciations.clone_from(verified);
    }
}
