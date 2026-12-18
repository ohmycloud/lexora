//! Offline outbox protocol: deterministic conflict ordering, tombstones and immutable review union.
use lexora_domain::{DictionarySource, Lexeme, SavedWord};
use lexora_learning::{Collection, LearningError, ReviewCard, ReviewEvent};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

/// Total ordering for concurrent edits, independent of wall-clock accuracy.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Version {
    /// Lamport counter, advanced after every received event.
    pub counter: u64,
    /// Stable random device identifier, breaking concurrent ties deterministically.
    pub device_id: String,
}

/// One immutable change to a learner's collection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Change {
    /// Creates or edits a saved meaning, preserving the source's attribution.
    Save {
        /// Complete personal annotation.
        word: SavedWord,
        /// Original content for missing or changed dictionary versions.
        snapshot: Option<Box<Lexeme>>,
        /// Source license and credits corresponding to the snapshot.
        source: Option<Box<DictionarySource>>,
    },
    /// A retained tombstone. Later pull/replay cannot resurrect an older annotation.
    Remove {
        /// Removed lexical key.
        lexeme_id: String,
        /// Removed meaning key.
        sense_id: String,
    },
    /// Append-only review; concurrent reviews are unioned and the schedule is rebuilt deterministically.
    Review {
        /// Original immutable state transition.
        event: Box<ReviewEvent>,
    },
}

/// An idempotent operation stored locally before upload and durably recorded by the server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Globally unique operation ID, never reused for different content.
    pub id: String,
    /// Deterministic edit version.
    pub version: Version,
    /// Domain operation.
    pub change: Change,
}
impl Event {
    /// Validates untrusted protocol input before it is stored or applied.
    ///
    /// # Errors
    /// Rejects invalid IDs, counter ranges, malformed records and unsupported review algorithms.
    pub fn validate(&self) -> Result<(), SyncError> {
        if uuid::Uuid::parse_str(&self.id).is_err()
            || uuid::Uuid::parse_str(&self.version.device_id).is_err()
            || self.version.counter == 0
            || self.version.counter > i64::MAX as u64
        {
            return Err(SyncError::Invalid("invalid event identity or clock".into()));
        }
        match &self.change {
            Change::Save {
                word,
                snapshot,
                source,
            } => {
                let collection = Collection {
                    words: vec![word.clone()],
                    ..Collection::default()
                };
                collection.validate()?;
                if snapshot.as_ref().is_some_and(|e| {
                    e.id != word.lexeme_id || !e.senses.iter().any(|s| s.id == word.sense_id)
                }) {
                    return Err(SyncError::Invalid("snapshot key mismatch".into()));
                }
                if source.as_ref().is_some_and(|s| {
                    s.id.is_empty() || s.license.is_empty() || s.attribution.is_empty()
                }) {
                    return Err(SyncError::Invalid("source attribution is missing".into()));
                }
            }
            Change::Remove {
                lexeme_id,
                sense_id,
            } => {
                if lexeme_id.is_empty()
                    || sense_id.is_empty()
                    || lexeme_id.len() > 2048
                    || sense_id.len() > 4096
                {
                    return Err(SyncError::Invalid("invalid deletion key".into()));
                }
            }
            Change::Review { event } => {
                let collection = Collection {
                    reviews: vec![(**event).clone()],
                    ..Collection::default()
                };
                collection.validate()?;
                if event.algorithm != lexora_learning::ALGORITHM {
                    return Err(SyncError::Invalid("unsupported review algorithm".into()));
                }
            }
        }
        if serde_json::to_vec(self)?.len() > 1_048_576 {
            return Err(SyncError::Invalid("event exceeds 1 MiB".into()));
        }
        Ok(())
    }
}

/// Server-assigned cursor wrapped around a preserved client event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteEvent {
    /// Monotonic durable server sequence.
    pub cursor: u64,
    /// Original event, unchanged by transport.
    pub event: Event,
}

/// A bounded upload. Authentication identifies the account; clients never choose another account ID.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushRequest {
    /// Up to 100 immutable events, uploaded in local commit order.
    pub events: Vec<Event>,
}
/// The server acknowledges only event IDs it committed, including byte-identical retries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushResponse {
    /// Successfully committed IDs.
    pub accepted: Vec<String>,
}
/// A pull page that can be retried until its transaction is committed locally.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullResponse {
    /// Ordered changes belonging exclusively to the authenticated account.
    pub events: Vec<RemoteEvent>,
    /// Cursor to persist only after the complete page has been applied.
    pub next_cursor: u64,
    /// More pages may follow.
    pub has_more: bool,
}

/// A failed protocol validation leaves the caller's collection and outbox intact.
#[derive(Debug, Error)]
pub enum SyncError {
    /// Invalid or colliding event data.
    #[error("invalid sync data: {0}")]
    Invalid(String),
    /// Personal data did not satisfy learning invariants.
    #[error(transparent)]
    Learning(#[from] LearningError),
    /// Protocol data could not be serialized.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// A device's durable outbox and per-meaning versions, saved atomically with personal changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Replica {
    /// Random local installation ID.
    pub device_id: String,
    /// Maximum observed Lamport counter.
    pub clock: u64,
    /// Last completely applied server cursor.
    pub cursor: u64,
    /// Pending immutable uploads; removed only after acknowledgement.
    pub outbox: Vec<Event>,
    /// Latest annotation versions, including retained deletion tombstones.
    pub versions: BTreeMap<String, Version>,
    /// Minimum observed creation time, independent of annotation arrival order.
    #[serde(default)]
    pub creation_times: BTreeMap<String, u64>,
    /// Account namespace associated with the server cursor.
    pub account: Option<String>,
}
impl Default for Replica {
    fn default() -> Self {
        Self {
            device_id: uuid::Uuid::new_v4().to_string(),
            clock: 0,
            cursor: 0,
            outbox: Vec::new(),
            versions: BTreeMap::new(),
            creation_times: BTreeMap::new(),
            account: None,
        }
    }
}
impl Replica {
    /// Records an operation before any network request is made.
    ///
    /// # Errors
    /// Rejects invalid changes or clock overflow without modifying the replica.
    pub fn enqueue(&mut self, change: Change) -> Result<Event, SyncError> {
        let counter = self
            .clock
            .checked_add(1)
            .filter(|v| *v <= i64::MAX as u64)
            .ok_or_else(|| SyncError::Invalid("clock exhausted".into()))?;
        let event = Event {
            id: uuid::Uuid::new_v4().to_string(),
            version: Version {
                counter,
                device_id: self.device_id.clone(),
            },
            change,
        };
        event.validate()?;
        self.clock = counter;
        if let Some(key) = meaning_key(&event.change) {
            if let Change::Save { word, .. } = &event.change {
                self.creation_times
                    .entry(key.clone())
                    .and_modify(|time| *time = (*time).min(word.created_at))
                    .or_insert(word.created_at);
            }
            self.versions.insert(key, event.version.clone());
        }
        self.outbox.push(event.clone());
        Ok(event)
    }

    /// Removes only acknowledged uploads. An unknown acknowledgement is rejected.
    ///
    /// # Errors
    /// Prevents a mismatched response from discarding unsent local work.
    pub fn acknowledge(&mut self, accepted: &[String]) -> Result<(), SyncError> {
        if accepted
            .iter()
            .any(|id| !self.outbox.iter().any(|e| e.id == *id))
        {
            return Err(SyncError::Invalid(
                "acknowledgement contains an unknown event".into(),
            ));
        }
        self.outbox.retain(|e| !accepted.contains(&e.id));
        Ok(())
    }

    /// Applies a complete ordered pull page transactionally in memory before the caller commits it.
    ///
    /// # Errors
    /// Rejects invalid cursors, conflicting review IDs and malformed events without partial changes.
    pub fn apply(
        &mut self,
        collection: &mut Collection,
        page: &PullResponse,
    ) -> Result<(), SyncError> {
        let mut replica = self.clone();
        let mut merged = collection.clone();
        // Older replicas have no creation-time map. Seed it from their committed data.
        for word in &merged.words {
            let key = format!("{}\0{}", word.lexeme_id, word.sense_id);
            replica
                .creation_times
                .entry(key)
                .and_modify(|time| *time = (*time).min(word.created_at))
                .or_insert(word.created_at);
        }
        let mut cursor = replica.cursor;
        for remote in &page.events {
            if remote.cursor <= cursor {
                return Err(SyncError::Invalid("non-monotonic server cursor".into()));
            }
            remote.event.validate()?;
            replica.clock = replica.clock.max(remote.event.version.counter);
            replica.apply_event(&mut merged, &remote.event)?;
            cursor = remote.cursor;
        }
        if page.next_cursor < cursor || page.next_cursor < replica.cursor {
            return Err(SyncError::Invalid("cursor moved backwards".into()));
        }
        for word in &mut merged.words {
            let key = format!("{}\0{}", word.lexeme_id, word.sense_id);
            if let Some(time) = replica.creation_times.get(&key) {
                word.created_at = word.created_at.min(*time);
            }
        }
        rebuild_schedule(&mut merged)?;
        merged.validate()?;
        replica.cursor = page.next_cursor;
        *self = replica;
        *collection = merged;
        Ok(())
    }

    fn apply_event(&mut self, collection: &mut Collection, event: &Event) -> Result<(), SyncError> {
        if let Some(key) = meaning_key(&event.change) {
            // Even a losing annotation contributes its creation time. Keeping this
            // minimum through tombstones makes page and device order irrelevant.
            if let Change::Save { word, .. } = &event.change {
                self.creation_times
                    .entry(key.clone())
                    .and_modify(|time| *time = (*time).min(word.created_at))
                    .or_insert(word.created_at);
            }
            let has_pending = self
                .outbox
                .iter()
                .any(|e| e.id != event.id && meaning_key(&e.change).as_ref() == Some(&key));
            if has_pending {
                let (lexeme, sense) = match &event.change {
                    Change::Save { word, .. } => (word.lexeme_id.as_str(), word.sense_id.as_str()),
                    Change::Remove {
                        lexeme_id,
                        sense_id,
                    } => (lexeme_id.as_str(), sense_id.as_str()),
                    Change::Review { .. } => unreachable!("reviews have no annotation key"),
                };
                let old = collection
                    .words
                    .iter()
                    .find(|w| w.lexeme_id == lexeme && w.sense_id == sense);
                if let Some(old) = old {
                    let changed = match &event.change {
                        Change::Save { word, .. } => {
                            word.note != old.note || word.context != old.context
                        }
                        Change::Remove { .. } => true,
                        _ => false,
                    };
                    if changed && !collection.conflicts.contains(old) {
                        collection.conflicts.push(old.clone());
                    }
                }
            }
            if self.versions.get(&key).is_some_and(|v| *v >= event.version) {
                return Ok(());
            }
            match &event.change {
                Change::Save {
                    word,
                    snapshot,
                    source,
                } => {
                    collection.save(word.clone(), snapshot.as_ref().map(|e| (**e).clone()));
                    if let Some(source) = source {
                        collection
                            .sources
                            .insert(source.id.clone(), (**source).clone());
                    }
                }
                Change::Remove {
                    lexeme_id,
                    sense_id,
                } => collection.remove(lexeme_id, sense_id),
                Change::Review { .. } => {}
            }
            self.versions.insert(key, event.version.clone());
        } else if let Change::Review { event } = &event.change {
            match collection.reviews.iter().find(|r| r.id == event.id) {
                Some(old) if *old != **event => {
                    return Err(SyncError::Invalid("review id collision".into()));
                }
                None => collection.reviews.push((**event).clone()),
                _ => {}
            }
        }
        Ok(())
    }
}

fn meaning_key(change: &Change) -> Option<String> {
    match change {
        Change::Save { word, .. } => Some(format!("{}\0{}", word.lexeme_id, word.sense_id)),
        Change::Remove {
            lexeme_id,
            sense_id,
        } => Some(format!("{lexeme_id}\0{sense_id}")),
        Change::Review { .. } => None,
    }
}

/// Replays concurrent immutable ratings in a stable order; deleted meanings remain deleted.
///
/// # Errors
/// Rejects unsupported or invalid review histories.
pub fn rebuild_schedule(collection: &mut Collection) -> Result<(), SyncError> {
    let mut cards = collection
        .words
        .iter()
        .map(|w| ReviewCard::new(&w.lexeme_id, &w.sense_id, w.created_at))
        .collect::<Vec<_>>();
    let mut reviews = collection.reviews.iter().collect::<Vec<_>>();
    reviews.sort_by(|a, b| (a.reviewed_at, &a.id).cmp(&(b.reviewed_at, &b.id)));
    for event in reviews {
        let Some(card) = cards
            .iter_mut()
            .find(|c| c.lexeme_id == event.after.lexeme_id && c.sense_id == event.after.sense_id)
        else {
            continue;
        };
        let next = lexora_learning::review(card, event.rating, event.reviewed_at, &event.id)?;
        *card = next.after;
    }
    collection.cards = cards;
    Ok(())
}
