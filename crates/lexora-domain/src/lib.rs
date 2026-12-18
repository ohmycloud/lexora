//! Portable dictionary records shared by the local engine, native UI and HTTP API.

use serde::{Deserialize, Serialize};

/// The provenance of a separately versioned dictionary package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionarySource {
    /// Stable namespace used by every entry in the package.
    pub id: String,
    /// Human-readable name shown alongside definitions.
    pub name: String,
    /// Source release identifier, preserved during installation.
    pub version: String,
    /// SPDX identifier or a source-specific license description.
    pub license: String,
    /// Required credit and any source-specific notices.
    pub attribution: String,
    /// Original dataset or project page.
    #[serde(default)]
    pub url: String,
    /// Full license text supplied with the dataset.
    #[serde(default)]
    pub license_url: String,
}

/// A recording with explicit redistribution and attribution information.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pronunciation {
    /// HTTPS recording URL or an installed package-relative file.
    pub url: String,
    /// Human-readable accent or region.
    pub label: String,
    /// Recording's own license, independent from dictionary text.
    pub license: String,
    /// Author and original recording page.
    pub attribution: String,
}

/// A bilingual sentence written for a particular sense.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Example {
    /// The English example sentence.
    pub en: String,
    /// Its Chinese translation.
    pub zh: String,
}

/// One meaning, identified independently from its headword for contextual learning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sense {
    /// Source-scoped stable identifier; never derived from display order.
    pub id: String,
    /// Editorial part-of-speech label.
    pub part_of_speech: String,
    /// English definition attributed to the parent lexeme's source.
    pub definition_en: String,
    /// Chinese definition attributed to the parent lexeme's source.
    pub definition_zh: String,
    /// Examples belonging to this meaning rather than the whole headword.
    pub examples: Vec<Example>,
    /// Optional usage guidance or collocations.
    pub usage: Option<String>,
}

/// A dictionary headword with stable, source-scoped identifiers for its meanings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lexeme {
    /// Stable identifier retained by personal learning records.
    pub id: String,
    /// The editorial display form, preserved independently of search normalization.
    pub headword: String,
    /// Language tag for the headword, such as `en`.
    pub language: String,
    /// IPA transcription, when available in the source.
    pub ipa: String,
    /// Namespace identifying the source and its license.
    pub source_id: String,
    /// The separately addressable meanings of this headword.
    pub senses: Vec<Sense>,
    /// Explicit searchable inflections supplied by the source.
    pub forms: Vec<String>,
    /// Related headwords in the current preview package.
    pub related: Vec<String>,
    /// Optional editorial word-origin note.
    pub etymology: Option<String>,
    /// Original source page, including its revision history for attribution.
    #[serde(default)]
    pub original_url: String,
    /// Only recordings with known, redistributable licenses are included.
    #[serde(default)]
    pub pronunciations: Vec<Pronunciation>,
}

/// A portable, provenance-preserving import format; currently schema version one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionaryPackage {
    /// Import format version, currently `1`.
    pub schema_version: u32,
    /// Provenance retained for every imported record.
    pub source: DictionarySource,
    /// Additional independently attributed sources, absent in older single-source packages.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub additional_sources: Vec<DictionarySource>,
    /// Lexemes whose source IDs resolve to the primary or an additional source.
    pub entries: Vec<Lexeme>,
}

/// Why a headword appears in the current search results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    /// The normalized headword equals the query.
    Exact,
    /// An explicit inflected form equals the query.
    Inflection,
    /// The headword starts with the query.
    Prefix,
    /// A Chinese definition contains the query.
    Translation,
    /// A spelling candidate shown when regular search has no results.
    Suggestion,
}

/// A compact search result; full content is loaded by its stable identifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    /// Stable ID used to fetch the complete entry.
    pub lexeme_id: String,
    /// Headword as printed in the source.
    pub headword: String,
    /// Brief Chinese definition for the result list.
    pub summary: String,
    /// Match explanation for the interface.
    pub kind: MatchKind,
}

/// The original sentence and optional reading source attached to a saved meaning.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Context {
    /// The exact sentence the learner saved.
    pub sentence: String,
    /// Optional book title, article name or URL, stored without fetching it.
    pub source: Option<String>,
}

/// A local learning record; saving a meaning again preserves its original creation time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWord {
    /// The dictionary lexeme associated with the learning record.
    pub lexeme_id: String,
    /// The particular meaning the learner wishes to retain.
    pub sense_id: String,
    /// Original reading context, if supplied.
    pub context: Option<Context>,
    /// Personal free-text annotation.
    pub note: String,
    /// Unix milliseconds, supplied by the caller to keep storage deterministic.
    pub created_at: u64,
    /// Unix milliseconds of the latest successful local save.
    pub updated_at: u64,
}
