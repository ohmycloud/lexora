//! Transactional personal records, migrations and recovery exports.
use crate::StorageError;
use lexora_domain::{DictionarySource, Lexeme, SavedWord};
use lexora_learning::{Backup, Collection, ReviewCard, ReviewEvent};
use lexora_sync::{Change, Replica};
use rusqlite::{Connection, OptionalExtension, params};
use std::{path::Path, time::Duration};

const PERSONAL_SCHEMA: u32 = 2;

/// A writable personal database, independent of installed dictionary packages.
#[derive(Debug)]
pub struct Wordbook {
    connection: Connection,
}

impl Wordbook {
    /// Opens personal data, preserving version-one records while adding review and snapshot tables.
    ///
    /// # Errors
    /// Refuses newer schemas or corrupt databases without deleting or downgrading them.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        let mut connection = Connection::open(path)?;
        let version: u32 = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version > PERSONAL_SCHEMA {
            return Err(StorageError::UnsupportedSchema(version));
        }
        connection.busy_timeout(Duration::from_secs(3))?;
        connection.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        let tx = connection.transaction()?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS saved_words(lexeme_id TEXT NOT NULL,sense_id TEXT NOT NULL,record TEXT NOT NULL,created_at INTEGER NOT NULL,updated_at INTEGER NOT NULL,PRIMARY KEY(lexeme_id,sense_id));
            CREATE TABLE IF NOT EXISTS cards(lexeme_id TEXT NOT NULL,sense_id TEXT NOT NULL,due_at INTEGER NOT NULL,record TEXT NOT NULL,PRIMARY KEY(lexeme_id,sense_id));
            CREATE INDEX IF NOT EXISTS due_cards ON cards(due_at);
            CREATE TABLE IF NOT EXISTS reviews(id TEXT PRIMARY KEY,reviewed_at INTEGER NOT NULL,record TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS snapshots(lexeme_id TEXT PRIMARY KEY,record TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS sources(id TEXT PRIMARY KEY,record TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS outbox(sequence INTEGER PRIMARY KEY,event_id TEXT NOT NULL UNIQUE,record TEXT NOT NULL);")?;
        if version < 2 {
            let mut statement = tx.prepare("SELECT record FROM saved_words")?;
            let rows = statement.query_map([], |r| r.get::<_, String>(0))?;
            for row in rows {
                let word: SavedWord = serde_json::from_str(&row?)?;
                let card = ReviewCard::new(&word.lexeme_id, &word.sense_id, word.created_at);
                tx.execute(
                    "INSERT OR IGNORE INTO cards VALUES(?1,?2,?3,?4)",
                    params![
                        card.lexeme_id,
                        card.sense_id,
                        card.due_at as i64,
                        serde_json::to_string(&card)?
                    ],
                )?;
            }
        }
        let replica_json: Option<String> = tx
            .query_row(
                "SELECT value FROM settings WHERE key='sync.replica'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(json) = replica_json {
            let mut replica: Replica = serde_json::from_str(&json)?;
            for event in replica.outbox.drain(..) {
                tx.execute(
                    "INSERT OR IGNORE INTO outbox(event_id,record) VALUES(?1,?2)",
                    params![event.id, serde_json::to_string(&event)?],
                )?;
            }
            tx.execute(
                "UPDATE settings SET value=?1 WHERE key='sync.replica'",
                [serde_json::to_string(&replica)?],
            )?;
        } else {
            tx.execute(
                "INSERT INTO settings VALUES('sync.replica',?1)",
                [serde_json::to_string(&Replica::default())?],
            )?;
            let mut statement = tx.prepare("SELECT record FROM saved_words")?;
            let records = statement.query_map([], |r| r.get::<_, String>(0))?;
            for record in records {
                enqueue(
                    &tx,
                    Change::Save {
                        word: serde_json::from_str(&record?)?,
                        snapshot: None,
                        source: None,
                    },
                )?;
            }
        }
        tx.pragma_update(None, "user_version", PERSONAL_SCHEMA)?;
        tx.commit()?;
        Ok(Self { connection })
    }

    /// Saves a meaning atomically, preserving creation time and creating its due card once.
    ///
    /// # Errors
    /// Rejects invalid identifiers/timestamps and returns serialization or SQLite failures.
    pub fn save(&self, word: &SavedWord) -> Result<(), StorageError> {
        self.save_with_snapshot(word, None)
    }

    /// Saves a meaning together with its original dictionary content for future source changes.
    ///
    /// # Errors
    /// Rejects mismatched snapshots before writing any personal data.
    pub fn save_with_snapshot(
        &self,
        word: &SavedWord,
        snapshot: Option<&Lexeme>,
    ) -> Result<(), StorageError> {
        self.save_attributed(word, snapshot, None)
    }

    /// Saves a meaning, its source attribution and a durable outbox operation in one transaction.
    ///
    /// # Errors
    /// Rejects invalid personal data and preserves all records if the commit fails.
    pub fn save_attributed(
        &self,
        word: &SavedWord,
        snapshot: Option<&Lexeme>,
        source: Option<&DictionarySource>,
    ) -> Result<(), StorageError> {
        let mut validation = Collection::default();
        validation.words.push(word.clone());
        validation.validate()?;
        if snapshot.is_some_and(|e| {
            e.id != word.lexeme_id || !e.senses.iter().any(|s| s.id == word.sense_id)
        }) {
            return Err(StorageError::Invalid(
                "snapshot does not contain the saved meaning".into(),
            ));
        }
        let tx = self.connection.unchecked_transaction()?;
        let mut record = word.clone();
        let existing: Option<String> = tx
            .query_row(
                "SELECT record FROM saved_words WHERE lexeme_id=?1 AND sense_id=?2",
                params![word.lexeme_id, word.sense_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(old) = existing {
            record.created_at = serde_json::from_str::<SavedWord>(&old)?.created_at;
        }
        tx.execute("INSERT INTO saved_words VALUES(?1,?2,?3,?4,?5) ON CONFLICT(lexeme_id,sense_id) DO UPDATE SET record=excluded.record,updated_at=excluded.updated_at",params![record.lexeme_id,record.sense_id,serde_json::to_string(&record)?,record.created_at as i64,record.updated_at as i64])?;
        let card = ReviewCard::new(&record.lexeme_id, &record.sense_id, record.created_at);
        tx.execute(
            "INSERT OR IGNORE INTO cards VALUES(?1,?2,?3,?4)",
            params![
                card.lexeme_id,
                card.sense_id,
                card.due_at as i64,
                serde_json::to_string(&card)?
            ],
        )?;
        if let Some(entry) = snapshot {
            let old: Option<String> = tx
                .query_row(
                    "SELECT record FROM snapshots WHERE lexeme_id=?1",
                    [&entry.id],
                    |r| r.get(0),
                )
                .optional()?;
            let mut merged = entry.clone();
            if let Some(old) = old {
                let old: Lexeme = serde_json::from_str(&old)?;
                for sense in old.senses {
                    if !merged.senses.iter().any(|s| s.id == sense.id) {
                        merged.senses.push(sense);
                    }
                }
            }
            tx.execute("INSERT INTO snapshots VALUES(?1,?2) ON CONFLICT(lexeme_id) DO UPDATE SET record=excluded.record",params![entry.id,serde_json::to_string(&merged)?])?;
        }
        if let Some(source) = source {
            tx.execute("INSERT INTO sources VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET record=excluded.record",params![source.id,serde_json::to_string(source)?])?;
        }
        enqueue(
            &tx,
            Change::Save {
                word: record,
                snapshot: snapshot.cloned().map(Box::new),
                source: source.cloned().map(Box::new),
            },
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Loads one saved meaning by both stable keys.
    ///
    /// # Errors
    /// Returns database or record decoding failures.
    pub fn find(&self, lexeme: &str, sense: &str) -> Result<Option<SavedWord>, StorageError> {
        let json: Option<String> = self
            .connection
            .query_row(
                "SELECT record FROM saved_words WHERE lexeme_id=?1 AND sense_id=?2",
                params![lexeme, sense],
                |r| r.get(0),
            )
            .optional()?;
        json.map(|v| serde_json::from_str(&v))
            .transpose()
            .map_err(Into::into)
    }

    /// Lists saved meanings in deterministic recent-first order.
    ///
    /// # Errors
    /// Returns database or record decoding failures.
    pub fn list(&self) -> Result<Vec<SavedWord>, StorageError> {
        self.records("SELECT record FROM saved_words ORDER BY updated_at DESC,lexeme_id,sense_id")
    }

    /// Removes a saved meaning and its card, retaining immutable review history and original content.
    ///
    /// # Errors
    /// A failed transaction leaves both the word and its card unchanged.
    pub fn remove(&self, lexeme: &str, sense: &str) -> Result<(), StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        for table in ["saved_words", "cards"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE lexeme_id=?1 AND sense_id=?2"),
                params![lexeme, sense],
            )?;
        }
        enqueue(
            &tx,
            Change::Remove {
                lexeme_id: lexeme.to_owned(),
                sense_id: sense.to_owned(),
            },
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Returns the source snapshot retained with an existing personal record.
    ///
    /// # Errors
    /// Returns database or JSON failures; missing snapshots are `Ok(None)`.
    pub fn snapshot(&self, id: &str) -> Result<Option<Lexeme>, StorageError> {
        let json: Option<String> = self
            .connection
            .query_row(
                "SELECT record FROM snapshots WHERE lexeme_id=?1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        json.map(|v| serde_json::from_str(&v))
            .transpose()
            .map_err(Into::into)
    }

    /// Reads the due queue using its on-disk timestamp index.
    ///
    /// # Errors
    /// Returns SQLite/record errors or a timestamp outside SQLite's range.
    pub fn due(&self, now: u64, limit: usize) -> Result<Vec<ReviewCard>, StorageError> {
        let now = i64::try_from(now).map_err(|_| StorageError::Timestamp)?;
        let mut statement = self.connection.prepare(
            "SELECT record FROM cards WHERE due_at<=?1 ORDER BY due_at,lexeme_id,sense_id LIMIT ?2",
        )?;
        let rows = statement.query_map(params![now, limit.min(200) as i64], |r| {
            r.get::<_, String>(0)
        })?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }

    /// Commits an immutable review and its memory state together, with replay-safe event IDs.
    ///
    /// # Errors
    /// Rejects stale or altered events; a failed update changes neither state nor history.
    pub fn apply_review(&self, event: &ReviewEvent) -> Result<(), StorageError> {
        let tx = self.connection.unchecked_transaction()?;
        let old: Option<String> = tx
            .query_row("SELECT record FROM reviews WHERE id=?1", [&event.id], |r| {
                r.get(0)
            })
            .optional()?;
        if let Some(old) = old {
            if serde_json::from_str::<ReviewEvent>(&old)? != *event {
                return Err(StorageError::Invalid("review id collision".into()));
            }
            return Ok(());
        }
        let json: String = tx.query_row(
            "SELECT record FROM cards WHERE lexeme_id=?1 AND sense_id=?2",
            params![event.before.lexeme_id, event.before.sense_id],
            |r| r.get(0),
        )?;
        let mut check = Collection {
            words: vec![SavedWord {
                lexeme_id: event.before.lexeme_id.clone(),
                sense_id: event.before.sense_id.clone(),
                context: None,
                note: String::new(),
                created_at: 0,
                updated_at: 0,
            }],
            cards: vec![serde_json::from_str(&json)?],
            ..Collection::default()
        };
        check.apply_review(event.clone())?;
        check.validate()?;
        tx.execute(
            "UPDATE cards SET due_at=?1,record=?2 WHERE lexeme_id=?3 AND sense_id=?4",
            params![
                event.after.due_at as i64,
                serde_json::to_string(&event.after)?,
                event.after.lexeme_id,
                event.after.sense_id
            ],
        )?;
        tx.execute(
            "INSERT INTO reviews VALUES(?1,?2,?3)",
            params![
                event.id,
                event.reviewed_at as i64,
                serde_json::to_string(event)?
            ],
        )?;
        enqueue(
            &tx,
            Change::Review {
                event: Box::new(event.clone()),
            },
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Loads all personal data for an explicit backup or sync operation.
    ///
    /// # Errors
    /// Returns errors rather than exporting a partially decoded collection.
    pub fn collection(&self) -> Result<Collection, StorageError> {
        let snapshots: Vec<Lexeme> =
            self.records("SELECT record FROM snapshots ORDER BY lexeme_id")?;
        let sources: Vec<DictionarySource> =
            self.records("SELECT record FROM sources ORDER BY id")?;
        let collection = Collection {
            conflicts: self
                .setting("sync.conflicts")?
                .map(|s| serde_json::from_str(&s))
                .transpose()?
                .unwrap_or_default(),
            sources: sources.into_iter().map(|s| (s.id.clone(), s)).collect(),
            words: self.list()?,
            snapshots: snapshots.into_iter().map(|e| (e.id.clone(), e)).collect(),
            cards: self.records("SELECT record FROM cards ORDER BY lexeme_id,sense_id")?,
            reviews: self.records("SELECT record FROM reviews ORDER BY reviewed_at,id")?,
        };
        collection.validate()?;
        Ok(collection)
    }

    /// Merges a validated backup transactionally. Newer local notes and review states are retained.
    ///
    /// # Errors
    /// Rejects damaged backup data and review ID collisions before modifying the database.
    pub fn restore(&self, backup: &Backup) -> Result<(), StorageError> {
        let backup = Backup::from_json(&serde_json::to_string(backup)?)?;
        // Read and merge under the write reservation so another process cannot lose an edit.
        let tx = rusqlite::Transaction::new_unchecked(
            &self.connection,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let mut merged = self.collection()?;
        lexora_learning::merge(&mut merged, &backup.collection)?;
        tx.execute("INSERT INTO settings VALUES('sync.conflicts',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(&merged.conflicts)?])?;
        for word in &merged.words {
            tx.execute(
                "INSERT OR REPLACE INTO saved_words VALUES(?1,?2,?3,?4,?5)",
                params![
                    word.lexeme_id,
                    word.sense_id,
                    serde_json::to_string(word)?,
                    word.created_at as i64,
                    word.updated_at as i64
                ],
            )?;
        }
        for card in &merged.cards {
            tx.execute(
                "INSERT OR REPLACE INTO cards VALUES(?1,?2,?3,?4)",
                params![
                    card.lexeme_id,
                    card.sense_id,
                    card.due_at as i64,
                    serde_json::to_string(card)?
                ],
            )?;
        }
        for event in &merged.reviews {
            tx.execute(
                "INSERT OR IGNORE INTO reviews VALUES(?1,?2,?3)",
                params![
                    event.id,
                    event.reviewed_at as i64,
                    serde_json::to_string(event)?
                ],
            )?;
        }
        for source in merged.sources.values() {
            tx.execute(
                "INSERT OR REPLACE INTO sources VALUES(?1,?2)",
                params![source.id, serde_json::to_string(source)?],
            )?;
        }
        for word in &backup.collection.words {
            // Backup restores are explicit edits, so they also synchronize to the learner's other devices.
            if let Some(current) = merged
                .words
                .iter()
                .find(|w| w.lexeme_id == word.lexeme_id && w.sense_id == word.sense_id)
            {
                let snapshot = merged.snapshots.get(&current.lexeme_id).cloned();
                let source = snapshot
                    .as_ref()
                    .and_then(|e| merged.sources.get(&e.source_id))
                    .cloned();
                enqueue(
                    &tx,
                    Change::Save {
                        word: current.clone(),
                        snapshot: snapshot.map(Box::new),
                        source: source.map(Box::new),
                    },
                )?;
            }
        }
        for event in &merged.reviews {
            enqueue(
                &tx,
                Change::Review {
                    event: Box::new(event.clone()),
                },
            )?;
        }
        for entry in merged.snapshots.values() {
            tx.execute(
                "INSERT OR REPLACE INTO snapshots VALUES(?1,?2)",
                params![entry.id, serde_json::to_string(entry)?],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Atomically writes a complete, checksummed JSON backup to a user-selected path.
    ///
    /// # Errors
    /// An unsuccessful write never replaces the previous backup file.
    pub fn export(&self, path: &Path, now: u64) -> Result<(), StorageError> {
        let backup = Backup::new(self.collection()?, now)?;
        let stage = tempfile::NamedTempFile::new_in(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )?;
        std::fs::write(stage.path(), serde_json::to_vec_pretty(&backup)?)?;
        stage.as_file().sync_all()?;
        stage.persist(path).map_err(|e| e.error)?;
        Ok(())
    }

    /// Counts reviews since a caller-defined day boundary for the learning summary.
    ///
    /// # Errors
    /// Returns SQLite failures or timestamp overflow.
    pub fn reviews_since(&self, since: u64) -> Result<u64, StorageError> {
        let since = i64::try_from(since).map_err(|_| StorageError::Timestamp)?;
        Ok(self.connection.query_row(
            "SELECT count(*) FROM reviews WHERE reviewed_at>=?1",
            [since],
            |r| r.get::<_, u32>(0),
        )? as u64)
    }

    /// Persists a small application setting such as a sync cursor.
    ///
    /// # Errors
    /// Returns database failures.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), StorageError> {
        self.connection.execute("INSERT INTO settings VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,value])?;
        Ok(())
    }
    /// Loads a previously committed application setting.
    ///
    /// # Errors
    /// Returns database failures.
    pub fn setting(&self, key: &str) -> Result<Option<String>, StorageError> {
        Ok(self
            .connection
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// Loads the durable outbox without exposing credentials.
    ///
    /// # Errors
    /// Returns database and protocol decoding failures.
    pub fn replica(&self) -> Result<Replica, StorageError> {
        let json = self.setting("sync.replica")?;
        let mut replica: Replica = json
            .map(|s| serde_json::from_str(&s))
            .transpose()?
            .unwrap_or_default();
        replica.outbox = self.records("SELECT record FROM outbox ORDER BY sequence LIMIT 100")?;
        Ok(replica)
    }

    /// Applies one pull page and acknowledgements atomically with the materialized personal state.
    ///
    /// # Errors
    /// Rejects invalid remote events or acknowledgements without advancing the cursor.
    pub fn commit_sync(
        &self,
        expected: &Replica,
        replica: &Replica,
        collection: &Collection,
        accepted: &[String],
    ) -> Result<(), StorageError> {
        collection.validate()?;
        let tx = self.connection.unchecked_transaction()?;
        let stored: String = tx.query_row(
            "SELECT value FROM settings WHERE key='sync.replica'",
            [],
            |r| r.get(0),
        )?;
        let current: Replica = serde_json::from_str(&stored)?;
        if current.clock != expected.clock
            || current.cursor != expected.cursor
            || current.account != expected.account
            || current.device_id != expected.device_id
        {
            return Err(StorageError::Invalid(
                "local data changed during sync; retry".into(),
            ));
        }
        // The caller serializes local edits and network completion with a UI busy guard.
        for table in ["saved_words", "cards", "reviews", "snapshots", "sources"] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        for word in &collection.words {
            tx.execute(
                "INSERT INTO saved_words VALUES(?1,?2,?3,?4,?5)",
                params![
                    word.lexeme_id,
                    word.sense_id,
                    serde_json::to_string(word)?,
                    word.created_at as i64,
                    word.updated_at as i64
                ],
            )?;
        }
        for card in &collection.cards {
            tx.execute(
                "INSERT INTO cards VALUES(?1,?2,?3,?4)",
                params![
                    card.lexeme_id,
                    card.sense_id,
                    card.due_at as i64,
                    serde_json::to_string(card)?
                ],
            )?;
        }
        for event in &collection.reviews {
            tx.execute(
                "INSERT INTO reviews VALUES(?1,?2,?3)",
                params![
                    event.id,
                    event.reviewed_at as i64,
                    serde_json::to_string(event)?
                ],
            )?;
        }
        for entry in collection.snapshots.values() {
            tx.execute(
                "INSERT INTO snapshots VALUES(?1,?2)",
                params![entry.id, serde_json::to_string(entry)?],
            )?;
        }
        for source in collection.sources.values() {
            tx.execute(
                "INSERT INTO sources VALUES(?1,?2)",
                params![source.id, serde_json::to_string(source)?],
            )?;
        }
        tx.execute("INSERT INTO settings VALUES('sync.conflicts',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(&collection.conflicts)?])?;
        for id in accepted {
            tx.execute("DELETE FROM outbox WHERE event_id=?1", [id])?;
        }
        let mut stored = replica.clone();
        stored.outbox.clear();
        tx.execute("INSERT INTO settings VALUES('sync.replica',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(&stored)?])?;
        tx.commit()?;
        Ok(())
    }

    fn records<T: serde::de::DeserializeOwned>(&self, query: &str) -> Result<Vec<T>, StorageError> {
        let mut statement = self.connection.prepare(query)?;
        let rows = statement.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|r| Ok(serde_json::from_str(&r?)?)).collect()
    }
}

fn enqueue(connection: &Connection, change: Change) -> Result<(), StorageError> {
    let json: Option<String> = connection
        .query_row(
            "SELECT value FROM settings WHERE key='sync.replica'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let mut replica: Replica = json
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default();
    let event = replica
        .enqueue(change)
        .map_err(|e| StorageError::Invalid(e.to_string()))?;
    connection.execute(
        "INSERT INTO outbox(event_id,record) VALUES(?1,?2)",
        params![event.id, serde_json::to_string(&event)?],
    )?;
    replica.outbox.clear();
    connection.execute("INSERT INTO settings VALUES('sync.replica',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[serde_json::to_string(&replica)?])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_database_preserves_the_previous_note_and_sync_queue_until_retry() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("personal.sqlite");
        let book = Wordbook::open(&path).unwrap();
        let original = SavedWord {
            lexeme_id: "demo:run".into(),
            sense_id: "demo:run:1".into(),
            context: None,
            note: "已提交的笔记".into(),
            created_at: 100,
            updated_at: 100,
        };
        book.save(&original).unwrap();
        let before = book.collection().unwrap();
        let pending = book.replica().unwrap();
        let previous_limit: u32 = book
            .connection
            .pragma_query_value(None, "max_page_count", |row| row.get(0))
            .unwrap();
        let pages: u32 = book
            .connection
            .pragma_query_value(None, "page_count", |row| row.get(0))
            .unwrap();
        // Exercise SQLite's actual SQLITE_FULL path without filling the user's filesystem.
        book.connection
            .pragma_update(None, "max_page_count", pages)
            .unwrap();
        let mut draft = original;
        draft.note = "续写内容".repeat(30_000);
        draft.updated_at = 200;
        let error = book.save(&draft).unwrap_err();
        assert!(
            matches!(
                error,
                StorageError::Sqlite(rusqlite::Error::SqliteFailure(ref code, _))
                    if code.code == rusqlite::ErrorCode::DiskFull
            ),
            "expected SQLITE_FULL, got {error}"
        );
        assert_eq!(book.collection().unwrap(), before);
        assert_eq!(book.replica().unwrap(), pending);
        let reopened = Wordbook::open(&path).unwrap();
        assert_eq!(reopened.collection().unwrap(), before);
        assert_eq!(reopened.replica().unwrap(), pending);
        drop(reopened);

        book.connection
            .pragma_update(None, "max_page_count", previous_limit)
            .unwrap();
        book.save(&draft).unwrap();
        drop(book);
        let reopened = Wordbook::open(&path).unwrap();
        assert_eq!(reopened.list().unwrap(), vec![draft]);
        let retried = reopened.replica().unwrap();
        assert_eq!(retried.outbox.len(), pending.outbox.len() + 1);
        assert_eq!(retried.clock, pending.clock + 1);
    }
}
