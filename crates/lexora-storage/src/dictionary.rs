//! Disk indexes and staged dictionary installation.

use crate::StorageError;
use lexora_dictionary::{
    Dictionary, normalize, normalize_translation, validate_entry, validate_source,
};
use lexora_domain::{DictionaryPackage, DictionarySource, Lexeme, MatchKind, SearchHit};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::{
    cell::Cell,
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;

const SCHEMA: &str = "2";

/// A staged import. Dropping it leaves the currently installed dictionary untouched.
#[derive(Debug)]
pub struct DictionaryImport {
    connection: Connection,
    temporary: NamedTempFile,
    destination: PathBuf,
    source: DictionarySource,
    additional_sources: BTreeMap<String, DictionarySource>,
    failed: Cell<bool>,
}

impl DictionaryImport {
    /// Creates a sibling staging database; individual entries can then be streamed into it.
    ///
    /// # Errors
    /// Rejects missing attribution and unavailable destinations before changing an installed package.
    pub fn begin(destination: &Path, source: DictionarySource) -> Result<Self, StorageError> {
        validate_source(&source)?;
        if destination.exists() {
            DictionaryStore::open(destination)?.verify()?;
        }
        let parent = destination
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let temporary = NamedTempFile::new_in(parent)?;
        let connection = Connection::open(temporary.path())?;
        connection.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;
            CREATE TABLE metadata(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            CREATE TABLE lexemes(id TEXT PRIMARY KEY, language TEXT NOT NULL, normalized TEXT NOT NULL,
                headword TEXT NOT NULL, summary TEXT NOT NULL, record TEXT NOT NULL, UNIQUE(language,normalized));
            CREATE INDEX headwords ON lexemes(normalized);
            CREATE TABLE senses(id TEXT PRIMARY KEY,lexeme_id TEXT NOT NULL REFERENCES lexemes(id));
            CREATE TABLE forms(form TEXT NOT NULL,lexeme_id TEXT NOT NULL REFERENCES lexemes(id),PRIMARY KEY(form,lexeme_id));
            CREATE TABLE spelling(gram TEXT NOT NULL,lexeme_id TEXT NOT NULL REFERENCES lexemes(id),PRIMARY KEY(gram,lexeme_id));
            CREATE VIRTUAL TABLE search_fts USING fts5(headword,definitions,cjk,tokenize='unicode61');
            BEGIN IMMEDIATE;")?;
        Ok(Self {
            connection,
            temporary,
            destination: destination.to_owned(),
            source,
            additional_sources: BTreeMap::new(),
            failed: Cell::new(false),
        })
    }

    /// Registers another source before inserting its entries, preserving its own attribution.
    ///
    /// # Errors
    /// Rejects missing provenance or a source ID with different metadata.
    pub fn add_source(&mut self, source: DictionarySource) -> Result<(), StorageError> {
        validate_source(&source)?;
        let old = if source.id == self.source.id {
            Some(&self.source)
        } else {
            self.additional_sources.get(&source.id)
        };
        if let Some(old) = old {
            if *old != source {
                return Err(StorageError::Invalid(
                    "source ID has conflicting metadata".into(),
                ));
            }
        } else {
            self.additional_sources.insert(source.id.clone(), source);
        }
        Ok(())
    }

    /// Validates and inserts one lexeme, enforcing global ID uniqueness in SQLite.
    ///
    /// # Errors
    /// Fails on invalid entries and duplicate IDs; no staging database is promoted on failure.
    pub fn insert(&self, entry: &Lexeme) -> Result<(), StorageError> {
        let result = self.insert_inner(entry);
        if result.is_err() {
            self.failed.set(true);
        }
        result
    }

    fn insert_inner(&self, entry: &Lexeme) -> Result<(), StorageError> {
        let source = if entry.source_id == self.source.id {
            &self.source
        } else {
            self.additional_sources
                .get(&entry.source_id)
                .ok_or_else(|| StorageError::Invalid("entry has an unknown source".into()))?
        };
        validate_entry(entry, source)?;
        let summary = summary(entry);
        let normalized = normalize(&entry.headword);
        self.connection.execute("INSERT INTO lexemes(id,language,normalized,headword,summary,record) VALUES (?1,?2,?3,?4,?5,?6)",
            params![entry.id,entry.language,normalized,entry.headword,summary,serde_json::to_string(entry)?])?;
        let rowid = self.connection.last_insert_rowid();
        let mut definitions = String::new();
        for sense in &entry.senses {
            self.connection.execute(
                "INSERT INTO senses VALUES (?1,?2)",
                params![sense.id, entry.id],
            )?;
            definitions.push_str(&sense.definition_en);
            definitions.push(' ');
            definitions.push_str(&sense.definition_zh);
            definitions.push(' ');
        }
        for form in &entry.forms {
            let form = normalize(form);
            if !form.is_empty() {
                self.connection.execute(
                    "INSERT OR IGNORE INTO forms VALUES (?1,?2)",
                    params![form, entry.id],
                )?;
            }
        }
        for gram in grams(&normalized) {
            self.connection.execute(
                "INSERT OR IGNORE INTO spelling VALUES (?1,?2)",
                params![gram, entry.id],
            )?;
        }
        let normalized_definitions = normalize_translation(&definitions);
        let mut cjk_tokens = grams(&normalized_definitions);
        cjk_tokens.extend(
            normalized_definitions
                .chars()
                .filter(|c| is_cjk(*c))
                .map(|c| c.to_string()),
        );
        let cjk = cjk_tokens
            .into_iter()
            .filter(|s| s.chars().all(is_cjk))
            .collect::<Vec<_>>()
            .join(" ");
        self.connection.execute(
            "INSERT INTO search_fts(rowid,headword,definitions,cjk) VALUES (?1,?2,?3,?4)",
            params![rowid, entry.headword, definitions, cjk],
        )?;
        Ok(())
    }

    /// Merges source records for multiple parts of speech into one normalized headword.
    ///
    /// # Errors
    /// Returns validation or SQLite failures. Sense IDs must identify content independently of order.
    pub fn merge(&self, entry: &Lexeme) -> Result<(), StorageError> {
        let result = self.merge_inner(entry);
        if result.is_err() {
            self.failed.set(true);
        }
        result
    }

    fn merge_inner(&self, entry: &Lexeme) -> Result<(), StorageError> {
        let existing: Option<(i64, String)> = self
            .connection
            .query_row(
                "SELECT rowid,record FROM lexemes WHERE id=?1",
                [&entry.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((rowid, json)) = existing else {
            return self.insert(entry);
        };
        let mut combined: Lexeme = serde_json::from_str(&json)?;
        for sense in &entry.senses {
            if !combined.senses.iter().any(|s| s.id == sense.id) {
                combined.senses.push(sense.clone());
            }
        }
        combined.forms.extend(entry.forms.iter().cloned());
        combined.forms.sort();
        combined.forms.dedup();
        combined.related.extend(entry.related.iter().cloned());
        combined.related.sort();
        combined.related.dedup();
        if combined.ipa.is_empty() {
            combined.ipa.clone_from(&entry.ipa);
        }
        if combined.etymology.is_none() {
            combined.etymology.clone_from(&entry.etymology);
        }
        self.connection
            .execute("DELETE FROM search_fts WHERE rowid=?1", [rowid])?;
        for table in ["senses", "forms", "spelling"] {
            self.connection.execute(
                &format!("DELETE FROM {table} WHERE lexeme_id=?1"),
                [&entry.id],
            )?;
        }
        self.connection
            .execute("DELETE FROM lexemes WHERE id=?1", [&entry.id])?;
        self.insert(&combined)
    }

    /// Commits, checks integrity, retains the previous package, then atomically promotes the stage.
    ///
    /// # Errors
    /// Refuses empty or corrupt imports. A failed import preserves the installed package.
    pub fn finish(self) -> Result<usize, StorageError> {
        if self.failed.get() {
            return Err(StorageError::Invalid(
                "staged import previously failed".into(),
            ));
        }
        let count = self
            .connection
            .query_row("SELECT count(*) FROM lexemes", [], |r| r.get::<_, u32>(0))?
            as usize;
        if count == 0 {
            return Err(StorageError::Invalid("empty dictionary".into()));
        }
        for (key, value) in [
            ("schema", SCHEMA.to_owned()),
            ("source", serde_json::to_string(&self.source)?),
            ("entry_count", count.to_string()),
            (
                "additional_sources",
                serde_json::to_string(&self.additional_sources.into_values().collect::<Vec<_>>())?,
            ),
        ] {
            self.connection
                .execute("INSERT INTO metadata VALUES (?1,?2)", params![key, value])?;
        }
        self.connection.execute_batch(
            "COMMIT; INSERT INTO search_fts(search_fts) VALUES('optimize'); ANALYZE;",
        )?;
        let check: String = self
            .connection
            .query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if check != "ok" {
            return Err(StorageError::Invalid(check));
        }
        self.connection.close().map_err(|(_, e)| e)?;
        self.temporary.as_file().sync_all()?;
        if self.destination.exists() {
            let backup =
                NamedTempFile::new_in(self.temporary.path().parent().unwrap_or(Path::new(".")))?;
            std::fs::copy(&self.destination, backup.path())?;
            backup.as_file().sync_all()?;
            backup
                .persist(previous_path(&self.destination))
                .map_err(|e| e.error)?;
        }
        self.temporary
            .persist(&self.destination)
            .map_err(|e| e.error)?;
        Ok(count)
    }
}

fn previous_path(path: &Path) -> PathBuf {
    path.with_extension("sqlite.previous")
}

fn summary(entry: &Lexeme) -> String {
    let sense = &entry.senses[0];
    if sense.definition_zh.is_empty() {
        sense.definition_en.clone()
    } else {
        sense.definition_zh.clone()
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x9fff | 0x20000..=0x3134f)
}

fn grams(text: &str) -> HashSet<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut result = HashSet::new();
    for pair in chars.windows(2) {
        result.insert(pair.iter().collect());
    }
    if chars.len() == 1 {
        result.insert(text.to_owned());
    }
    result
}

/// An installed dictionary. Only requested entries and bounded search results enter memory.
#[derive(Debug)]
pub struct DictionaryStore {
    connection: Connection,
    source: DictionarySource,
    count: usize,
    additional_sources: Vec<DictionarySource>,
    legacy: Option<Dictionary>,
}

impl DictionaryStore {
    /// Rebuilds indexes and applies the verified recording manifest without downloading the source again.
    ///
    /// # Errors
    /// A failed rebuild leaves the currently installed package and its records intact.
    pub fn rebuild(path: &Path) -> Result<usize, StorageError> {
        Self::rebuild_with(path, None)
    }

    /// Adds a disjoint attributed package through a complete atomic rebuild.
    ///
    /// # Errors
    /// Duplicate headwords/IDs and conflicting sources abort the stage, preserving the active file.
    pub fn supplement(path: &Path, supplement: &Dictionary) -> Result<usize, StorageError> {
        Self::rebuild_with(path, Some(supplement))
    }

    fn rebuild_with(path: &Path, supplement: Option<&Dictionary>) -> Result<usize, StorageError> {
        let current = Self::open(path)?;
        let mut stage = DictionaryImport::begin(path, current.source.clone())?;
        for source in &current.additional_sources {
            stage.add_source(source.clone())?;
        }
        if let Some(supplement) = supplement {
            stage.add_source(supplement.package().source.clone())?;
            for source in &supplement.package().additional_sources {
                stage.add_source(source.clone())?;
            }
        }
        let mut statement = current
            .connection
            .prepare("SELECT record FROM lexemes ORDER BY rowid")?;
        let rows = statement.query_map([], |r| r.get::<_, String>(0))?;
        for row in rows {
            let mut entry: Lexeme = serde_json::from_str(&row?)?;
            lexora_dictionary::attach_recordings(&mut entry);
            stage.insert(&entry)?;
        }
        drop(statement);
        drop(current);
        if let Some(supplement) = supplement {
            for entry in &supplement.package().entries {
                stage.insert(entry)?;
            }
        }
        stage.finish()
    }

    /// Installs a validated in-memory package through the same staged, disk-indexed path.
    ///
    /// # Errors
    /// Returns validation, IO and database errors without promoting incomplete content.
    pub fn install(path: &Path, dictionary: &Dictionary) -> Result<(), StorageError> {
        let mut stage = DictionaryImport::begin(path, dictionary.package().source.clone())?;
        for source in &dictionary.package().additional_sources {
            stage.add_source(source.clone())?;
        }
        for entry in &dictionary.package().entries {
            stage.insert(entry)?;
        }
        stage.finish()?;
        Ok(())
    }

    /// Opens format two read-only without loading the package JSON or scanning every entry.
    ///
    /// # Errors
    /// Rejects missing, unsupported or invalid dictionary metadata.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        connection.busy_timeout(Duration::from_secs(3))?;
        let schema: Option<String> = connection
            .query_row("SELECT value FROM metadata WHERE key='schema'", [], |r| {
                r.get(0)
            })
            .optional()?;
        let Some(schema) = schema else {
            let json: String = connection.query_row(
                "SELECT value FROM metadata WHERE key='package'",
                [],
                |r| r.get(0),
            )?;
            let dictionary = Dictionary::from_json(&json)?;
            return Ok(Self {
                source: dictionary.package().source.clone(),
                count: dictionary.package().entries.len(),
                additional_sources: dictionary.package().additional_sources.clone(),
                connection,
                legacy: Some(dictionary),
            });
        };
        if schema != SCHEMA {
            return Err(StorageError::Invalid(format!(
                "unsupported dictionary schema {schema}"
            )));
        }
        let json: String =
            connection.query_row("SELECT value FROM metadata WHERE key='source'", [], |r| {
                r.get(0)
            })?;
        let source = serde_json::from_str(&json)?;
        validate_source(&source)?;
        let count: String = connection.query_row(
            "SELECT value FROM metadata WHERE key='entry_count'",
            [],
            |r| r.get(0),
        )?;
        let count = count
            .parse()
            .map_err(|_| StorageError::Invalid("invalid entry count".into()))?;
        let additional: Option<String> = connection
            .query_row(
                "SELECT value FROM metadata WHERE key='additional_sources'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let additional_sources: Vec<DictionarySource> = additional
            .map(|json| serde_json::from_str(&json))
            .transpose()?
            .unwrap_or_default();
        let mut ids = HashSet::from([source.id.clone()]);
        for source in &additional_sources {
            validate_source(source)?;
            if !ids.insert(source.id.clone()) {
                return Err(StorageError::Invalid("duplicate source ID".into()));
            }
        }
        Ok(Self {
            connection,
            source,
            count,
            additional_sources,
            legacy: None,
        })
    }

    /// Original source and redistribution terms of the active package.
    #[must_use]
    pub fn source(&self) -> &DictionarySource {
        &self.source
    }
    /// Independently attributed supplementary sources in this installed package.
    #[must_use]
    pub fn additional_sources(&self) -> &[DictionarySource] {
        &self.additional_sources
    }

    /// Resolves the original source associated with a particular entry.
    #[must_use]
    pub fn source_for(&self, id: &str) -> Option<&DictionarySource> {
        std::iter::once(&self.source)
            .chain(&self.additional_sources)
            .find(|source| source.id == id)
    }

    /// Number of installed headwords, read from committed package metadata.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count
    }
    /// Whether the installed package contains no headwords.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Loads a single stable ID through a bound SQL parameter.
    ///
    /// # Errors
    /// Returns SQLite or JSON errors. A missing ID is `Ok(None)`.
    pub fn entry(&self, id: &str) -> Result<Option<Lexeme>, StorageError> {
        if let Some(dictionary) = &self.legacy {
            return Ok(dictionary.entry(id).cloned());
        }
        let record: Option<String> = self
            .connection
            .query_row("SELECT record FROM lexemes WHERE id=?1", [id], |r| r.get(0))
            .optional()?;
        record
            .map(|v| serde_json::from_str(&v))
            .transpose()
            .map_err(Into::into)
    }

    /// Queries indexed exact forms, inflections, prefixes, definitions and bounded spelling candidates.
    ///
    /// # Errors
    /// Reports index/read errors instead of presenting them as empty search results.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, StorageError> {
        if let Some(dictionary) = &self.legacy {
            return Ok(dictionary.search(query, limit));
        }
        let query = normalize(query);
        let limit = limit.min(50);
        if limit == 0 || query.chars().count() > 256 {
            return Ok(Vec::new());
        }
        let mut hits = Vec::new();
        let mut seen = HashSet::new();
        if query.is_empty() {
            self.collect(
                "SELECT id,headword,summary FROM lexemes ORDER BY rowid LIMIT ?1",
                [limit as i64],
                MatchKind::Prefix,
                &mut hits,
                &mut seen,
            )?;
            return Ok(hits);
        }
        self.collect(
            "SELECT id,headword,summary FROM lexemes WHERE normalized=?1 ORDER BY headword",
            [&query],
            MatchKind::Exact,
            &mut hits,
            &mut seen,
        )?;
        self.collect("SELECT l.id,l.headword,l.summary FROM forms f JOIN lexemes l ON l.id=f.lexeme_id WHERE f.form=?1 ORDER BY l.headword LIMIT 50",[&query],MatchKind::Inflection,&mut hits,&mut seen)?;
        self.collect("SELECT id,headword,summary FROM lexemes WHERE normalized>=?1 AND normalized<?2 ORDER BY normalized LIMIT 50",params![query,format!("{query}\u{10ffff}")],MatchKind::Prefix,&mut hits,&mut seen)?;
        if hits.is_empty() {
            let variants = if query.chars().any(is_cjk) {
                vec![query.clone(), normalize_translation(&query)]
            } else {
                vec![query.clone()]
            };
            let expression = variants
                .iter()
                .map(|variant| {
                    let tokens = if variant.chars().any(is_cjk) {
                        grams(variant).into_iter().collect::<Vec<_>>()
                    } else {
                        variant.split_whitespace().map(str::to_owned).collect()
                    };
                    tokens
                        .iter()
                        .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
                        .collect::<Vec<_>>()
                        .join(" AND ")
                })
                .filter(|s| !s.is_empty())
                .map(|s| format!("({s})"))
                .collect::<Vec<_>>()
                .join(" OR ");
            if !expression.is_empty() {
                self.collect("SELECT l.id,l.headword,l.summary FROM search_fts f JOIN lexemes l ON l.rowid=f.rowid WHERE search_fts MATCH ?1 ORDER BY rank LIMIT 50",[expression],MatchKind::Translation,&mut hits,&mut seen)?;
            }
        }
        if hits.is_empty() && (3..=80).contains(&query.chars().count()) {
            let grams = grams(&query);
            let mut statement=self.connection.prepare("SELECT l.id,l.headword,l.summary,l.normalized FROM (SELECT lexeme_id,count(*) AS score FROM spelling WHERE gram IN (SELECT value FROM json_each(?1)) GROUP BY lexeme_id ORDER BY score DESC,lexeme_id LIMIT 256) s JOIN lexemes l ON l.id=s.lexeme_id")?;
            let candidates = statement.query_map([serde_json::to_string(&grams)?], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?;
            let mut ranked = Vec::new();
            for candidate in candidates {
                let (id, headword, summary, normalized) = candidate?;
                let distance = strsim::levenshtein(&query, &normalized);
                if distance <= 2 {
                    ranked.push((
                        distance,
                        SearchHit {
                            lexeme_id: id,
                            headword,
                            summary,
                            kind: MatchKind::Suggestion,
                        },
                    ));
                }
            }
            ranked.sort_by(|a, b| (a.0, &a.1.headword).cmp(&(b.0, &b.1.headword)));
            hits = ranked.into_iter().map(|(_, hit)| hit).collect();
        }
        hits.truncate(limit);
        Ok(hits)
    }

    fn collect<P: rusqlite::Params>(
        &self,
        sql: &str,
        params: P,
        kind: MatchKind,
        hits: &mut Vec<SearchHit>,
        seen: &mut HashSet<String>,
    ) -> Result<(), StorageError> {
        let mut statement = self.connection.prepare(sql)?;
        let rows = statement.query_map(params, |r| {
            Ok(SearchHit {
                lexeme_id: r.get(0)?,
                headword: r.get(1)?,
                summary: r.get(2)?,
                kind,
            })
        })?;
        for row in rows {
            let hit = row?;
            if seen.insert(hit.lexeme_id.clone()) {
                hits.push(hit);
            }
        }
        Ok(())
    }

    /// Checks the complete database and metadata; intended for import/diagnostics, not every keystroke.
    ///
    /// # Errors
    /// Returns an error on corrupted pages, missing rows or foreign-key failures.
    pub fn verify(&self) -> Result<(), StorageError> {
        let check: String = self
            .connection
            .query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        let actual = self
            .connection
            .query_row("SELECT count(*) FROM lexemes", [], |r| r.get::<_, u32>(0))?
            as usize;
        if check != "ok" || actual != self.count {
            return Err(StorageError::Invalid(format!(
                "integrity={check}, count={actual}/{}",
                self.count
            )));
        }
        if self.legacy.is_none() {
            let mut rows = self.connection.prepare("SELECT id,record FROM lexemes")?;
            let records = rows.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for record in records {
                let (id, json) = record?;
                let entry: Lexeme = serde_json::from_str(&json)?;
                let source = self
                    .source_for(&entry.source_id)
                    .ok_or_else(|| StorageError::Invalid("entry has an unknown source".into()))?;
                if entry.id != id {
                    return Err(StorageError::Invalid("entry key mismatch".into()));
                }
                validate_entry(&entry, source)?;
            }
        }
        Ok(())
    }

    /// Exports a bounded portable package for the Web starter dictionary or source inspection.
    ///
    /// # Errors
    /// Returns SQLite/JSON errors. The source attribution is always retained.
    pub fn package(&self, limit: usize) -> Result<DictionaryPackage, StorageError> {
        if let Some(dictionary) = &self.legacy {
            let mut package = dictionary.package().clone();
            package.entries.truncate(limit);
            return Ok(package);
        }
        let mut statement = self
            .connection
            .prepare("SELECT record FROM lexemes ORDER BY rowid LIMIT ?1")?;
        let rows = statement.query_map([i64::try_from(limit).unwrap_or(i64::MAX)], |r| {
            r.get::<_, String>(0)
        })?;
        let entries = rows
            .map(|r| Ok(serde_json::from_str(&r?)?))
            .collect::<Result<Vec<_>, StorageError>>()?;
        Ok(DictionaryPackage {
            schema_version: 1,
            source: self.source.clone(),
            additional_sources: self.additional_sources.clone(),
            entries,
        })
    }

    /// Restores the last successfully replaced package through atomic promotion.
    ///
    /// # Errors
    /// Rejects a missing or invalid previous version and leaves the active dictionary intact.
    pub fn rollback(path: &Path) -> Result<(), StorageError> {
        let previous = previous_path(path);
        Self::open(&previous)?.verify()?;
        let stage = NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        std::fs::copy(previous, stage.path())?;
        stage.as_file().sync_all()?;
        stage.persist(path).map_err(|e| e.error)?;
        Ok(())
    }
}
